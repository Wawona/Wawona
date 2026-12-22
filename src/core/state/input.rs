//! Input injection and processing for the compositor.
//!
//! Contains all `CompositorState` methods related to keyboard, pointer,
//! touch input injection and the high-level `process_input_event` dispatcher.

use super::*;
use wayland_server::protocol::{wl_keyboard, wl_pointer};
use wayland_server::Resource;

impl CompositorState {
    // =========================================================================
    // Input Injection
    // =========================================================================

    /// Inject a key event and broadcast to all bound keyboards
    pub fn inject_key(&mut self, key: u32, key_state: wl_keyboard::KeyState, time: u32) {
        self.ext.idle_notify.record_activity();
        let time_ns = time as u64 * 1_000_000;
        self.ext.input_timestamps.broadcast_timestamp(
            crate::core::wayland::ext::input_timestamps::InputTimestampKind::Keyboard,
            time_ns,
        );

        // Instrumentation for remote-compositor keyboard bugs (issues #55/#56).
        // `key` is a Linux evdev scancode; the XKB keycode is `key + 8`. Logging
        // both, plus which delivery path is taken, separates a keymap/translation
        // bug (wrong keysym for a given scancode) from a transport bug (waypipe
        // relay dropping or reordering events). Enable with RUST_LOG=trace.
        tracing::trace!(
            evdev = key,
            xkb = key.saturating_add(8),
            state = ?key_state,
            path = if self.smithay_runtime.seat.is_some() { "smithay" } else { "legacy" },
            "inject_key",
        );

        // Keyboard delivery is owned by smithay's seat: keys reach the
        // focused surface's wl_keyboard with correct XKB modifier tracking.
        // `key` is a Linux evdev scancode; smithay expects XKB codes (+8).
        let serial = self.next_serial();
        if let Some(keyboard) = self
            .smithay_runtime
            .seat
            .as_ref()
            .and_then(|seat| seat.get_keyboard())
        {
            let smithay_state = match key_state {
                wl_keyboard::KeyState::Pressed => smithay::backend::input::KeyState::Pressed,
                _ => smithay::backend::input::KeyState::Released,
            };
            keyboard.input(
                self,
                key.saturating_add(8).into(),
                smithay_state,
                serial.into(),
                time,
                |_, _, _| smithay::input::keyboard::FilterResult::<()>::Forward,
            );
            return;
        }

        tracing::warn!("inject_key: no Smithay seat; dropping key (no legacy XKB)");
        let _ = serial;
        let _ = key;
        let _ = key_state;
        let _ = time;
    }

    /// Inject modifier state and broadcast to all bound keyboards
    pub fn inject_modifiers(&mut self, depressed: u32, latched: u32, locked: u32, group: u32) {
        self.seat.keyboard.mods_depressed = depressed;
        self.seat.keyboard.mods_latched = latched;
        self.seat.keyboard.mods_locked = locked;
        self.seat.keyboard.mods_group = group;

        let serial = self.next_serial();
        self.seat.cleanup_resources();
        for keyboard in &self.seat.keyboard.resources {
            keyboard.modifiers(serial, depressed, latched, locked, group);
        }
    }

    /// Inject relative pointer motion and broadcast to all bound pointers
    pub fn inject_pointer_motion_relative(&mut self, dx: f64, dy: f64, time: u32) {
        self.seat.pointer.x += dx;
        self.seat.pointer.y += dy;

        self.ext
            .relative_pointers
            .broadcast_relative_motion(0, 0, time, dx, dy, dx, dy);

        if let Some(surface_id) = self.seat.pointer.focus {
            let client_id = self
                .surfaces
                .get(&surface_id)
                .and_then(|s| s.read().unwrap().client_id.clone());
            if let Some(cid) = client_id {
                if self
                    .ext
                    .pointer_constraints
                    .is_pointer_locked(cid, surface_id)
                {
                    return;
                }
            }
        }

        self.seat.cleanup_resources();
        let x = self.seat.pointer.x;
        let y = self.seat.pointer.y;
        for pointer in &self.seat.pointer.resources {
            pointer.motion(time, x, y);
        }
    }

    /// Scale factor from compositor-global logical coordinates to wl_surface
    /// buffer-pixel coordinates for pointer/touch delivery.
    ///
    /// Platform input (iOS points, macOS view coords, Android after /density)
    /// lives in output logical space.  wl_pointer surface-local coords must
    /// match the committed buffer.  Nested compositors like Weston often
    /// commit at output scale without calling wl_surface.set_buffer_scale.
    ///
    /// Single source of truth for the view -> surface coordinate transform,
    /// used by both scene hit-testing and host input injection (macOS, iOS,
    /// Android, Linux). Platform layers pass *logical view-local* coordinates
    /// (Android JNI already divides raw pixels by density; macOS/GTK views are
    /// natively logical), so this transform must never apply a platform
    /// density factor. It is idempotent w.r.t. platform pre-scaling.
    ///
    /// wl_pointer coordinates are surface-local *logical* coordinates per the
    /// core protocol: an explicit wl_surface.set_buffer_scale changes the
    /// buffer size, not the logical size, so it never affects this mapping.
    /// Exactly two corrections apply:
    ///  - crop inset: when presentation crops the buffer to xdg window
    ///    geometry (CSD chrome), view (0,0) is the visible content origin and
    ///    the geometry offset must be added back;
    ///  - implicit HiDPI: the client committed a buffer N x the presented view
    ///    size without declaring a buffer scale (weston-style output-scale
    ///    commits), so its logical size really is N x the view size.
    pub fn view_to_surface_coords(
        &self,
        surface_id: u32,
        view_w: f64,
        view_h: f64,
        view_x: f64,
        view_y: f64,
    ) -> (f64, f64) {
        let (inset_x, inset_y) = self
            .surface_to_window
            .get(&surface_id)
            .and_then(|wid| self.get_window(*wid))
            .and_then(|w| {
                let w = w.read().ok()?;
                Some((w.geometry_x as f64, w.geometry_y as f64))
            })
            .unwrap_or((0.0, 0.0));
        if inset_x != 0.0 || inset_y != 0.0 {
            // Cropped presentation maps 1:1 into the visible region.
            return (view_x + inset_x, view_y + inset_y);
        }
        let scale = self.view_to_surface_scale(surface_id, view_w, view_h);
        (view_x * scale, view_y * scale)
    }

    /// Ratio converting presented (view) coordinates into surface-local
    /// logical coordinates. 1.0 unless the client committed an implicitly
    /// HiDPI buffer (see [`Self::view_to_surface_coords`]).
    fn view_to_surface_scale(&self, surface_id: u32, view_w: f64, view_h: f64) -> f64 {
        let Some(surf) = self.surfaces.get(&surface_id) else {
            return 1.0;
        };
        let Ok(guard) = surf.read() else {
            return 1.0;
        };
        // current.width/height are logical (buffer / declared scale).
        let logical_w = guard.current.width.max(0) as f64;
        let logical_h = guard.current.height.max(0) as f64;
        if view_w <= 0.0 || view_h <= 0.0 || logical_w <= 0.0 || logical_h <= 0.0 {
            return 1.0;
        }
        let sx = logical_w / view_w;
        let sy = logical_h / view_h;
        // >= 1.45 so right/bottom-only geometry crops (small ratios) never
        // misclassify as HiDPI; real implicit scales are 1.5x, 2x, 3x.
        if sx >= 1.45 && (sx - sy).abs() < 0.05 {
            sx
        } else {
            1.0
        }
    }

    /// Find the surface at the given absolute coordinates.
    /// Phase E: Respects subsurface input region clipping. A point is only accepted
    /// if it lies within the surface's input_region (None = whole surface).
    pub fn find_surface_at(&mut self, x: f64, y: f64) -> Option<(u32, f64, f64)> {
        self.build_scene();
        let flattened = self.scene.flatten();

        for surface in flattened.iter().rev() {
            let has_viewport = self
                .ext
                .viewporter
                .for_surface(surface.surface_id)
                .is_some();
            let (sx, sy, sw, sh, cropped) = input_bounds(surface, has_viewport);

            if x >= sx && x < sx + sw && y >= sy && y < sy + sh {
                let (local_x, local_y) = if cropped {
                    let scale = self.view_to_surface_scale(surface.surface_id, sw, sh);
                    ((x - sx) * scale, (y - sy) * scale)
                } else {
                    self.view_to_surface_coords(surface.surface_id, sw, sh, x - sx, y - sy)
                };
                let lx = local_x as i32;
                let ly = local_y as i32;

                if let Some(surf) = self.surfaces.get(&surface.surface_id) {
                    let guard = surf.read().unwrap();
                    if let Some(regions) = &guard.current.input_region {
                        let inside = regions.iter().any(|r| r.contains_point(lx, ly));
                        if !inside {
                            continue;
                        }
                    }
                }
                return Some((surface.surface_id, local_x, local_y));
            }
        }

        None
    }

    /// Inject absolute pointer motion and broadcast to all bound pointers.
    /// During an active drag, sends wl_data_device enter/leave/motion instead.
    pub fn inject_pointer_motion_absolute(&mut self, x: f64, y: f64, time: u32) {
        self.ext.idle_notify.record_activity();
        let time_ns = time as u64 * 1_000_000;
        self.ext.input_timestamps.broadcast_timestamp(
            crate::core::wayland::ext::input_timestamps::InputTimestampKind::Pointer,
            time_ns,
        );
        self.seat.pointer.x = x;
        self.seat.pointer.y = y;
        self.seat.cleanup_resources();

        let picking_res = self.find_surface_at(x, y);
        let old_focus = self.seat.pointer.focus;

        // Drag-and-drop enter/leave/motion during an active drag is owned by
        // Smithay's DnD pointer grab (wl_data_device.start_drag dispatch);
        // xdg_toplevel_drag window positioning follows the same grab.
        if let Some(attachment) = &self.xdg.toplevel_drag.active {
            if let Some(wid) = attachment.window_id {
                let new_x = x as i32 + attachment.x_offset;
                let new_y = y as i32 + attachment.y_offset;
                if let Some(window) = self.get_window(wid) {
                    let mut window = window.write().unwrap();
                    window.x = new_x;
                    window.y = new_y;
                }
            }
        }

        if let Some((surface_id, lx, ly)) = picking_res {
            if Some(surface_id) != old_focus {
                if let Some(old_id) = old_focus {
                    if let Some(surface) = self.get_surface(old_id) {
                        let surface = surface.read().unwrap();
                        if let Some(res) = &surface.resource {
                            let serial = self.next_serial();
                            for pointer in &self.seat.pointer.resources {
                                pointer.leave(serial, res);
                            }
                        }
                    }
                }

                if let Some(surface) = self.get_surface(surface_id) {
                    let surface = surface.read().unwrap();
                    if let Some(res) = &surface.resource {
                        let serial = self.next_serial();
                        self.seat.pointer.last_enter_serial = serial;
                        for pointer in &self.seat.pointer.resources {
                            pointer.enter(serial, res, lx, ly);
                        }
                    }
                }
                self.seat.pointer.focus = Some(surface_id);
                self.focus
                    .set_pointer_focus(self.surface_to_window.get(&surface_id).copied());
                self.sync_pointer_constraints();
            }

            for pointer in &self.seat.pointer.resources {
                pointer.motion(time, lx, ly);
            }
        } else {
            if let Some(old_id) = old_focus {
                if let Some(surface) = self.get_surface(old_id) {
                    let surface = surface.read().unwrap();
                    if let Some(res) = &surface.resource {
                        let serial = self.next_serial();
                        for pointer in &self.seat.pointer.resources {
                            pointer.leave(serial, res);
                        }
                    }
                }
            }
            self.seat.pointer.focus = None;
            self.focus.set_pointer_focus(None);
            self.sync_pointer_constraints();
        }
    }

    /// Inject a pointer button event and broadcast to all bound pointers.
    pub fn inject_pointer_button(
        &mut self,
        button: u32,
        state: wl_pointer::ButtonState,
        time: u32,
    ) {
        self.ext.idle_notify.record_activity();
        let serial = self.next_serial();
        self.seat.pointer.last_button_serial = serial;
        self.seat.cleanup_resources();

        if state == wl_pointer::ButtonState::Pressed {
            self.seat.pointer.button_count += 1;
            self.maybe_dismiss_popup_grab_on_press();
        } else {
            self.seat.pointer.button_count = self.seat.pointer.button_count.saturating_sub(1);
        }

        for pointer in &self.seat.pointer.resources {
            pointer.button(serial, time, button, state);
        }
    }

    /// Flush pending pointer events (send frame event)
    pub fn flush_pointer_events(&mut self) {
        self.seat.cleanup_resources();
        let client = self.focused_pointer_client();
        self.seat.broadcast_pointer_frame(client.as_ref());
    }

    /// Look up a surface's absolute position in the scene graph.
    fn surface_position_in_scene(&mut self, surface_id: u32) -> Option<(i32, i32, f64, f64, f32)> {
        self.build_scene();
        let flattened = self.scene.flatten();
        for node in &flattened {
            if node.surface_id == surface_id {
                return Some((
                    node.x,
                    node.y,
                    node.width as f64,
                    node.height as f64,
                    node.scale,
                ));
            }
        }
        None
    }

    pub(crate) fn wl_surface_for(
        &self,
        surface_id: u32,
    ) -> Option<wayland_server::protocol::wl_surface::WlSurface> {
        self.surfaces
            .get(&surface_id)
            .and_then(|surf| surf.read().ok()?.resource.clone())
    }

    fn surface_is_nested_compositor(&self, surface_id: u32) -> bool {
        let Some(window) = self.get_window_by_surface(surface_id) else {
            return false;
        };
        let Ok(window) = window.read() else {
            return false;
        };
        crate::core::wayland::xdg::decoration::is_nested_compositor_app_id(&window.app_id)
            || crate::core::wayland::xdg::decoration::is_nested_weston_compositor(
                &window.app_id,
                &window.title,
            )
    }

    fn should_mirror_pointer_for_touch(&self, surface_id: u32) -> bool {
        let nested = self.surface_is_nested_compositor(surface_id);
        // Weston Terminal and foot implement drag selection through their
        // wl_pointer path.  Preserve the real wl_touch sequence, then provide
        // the matching Wayland pointer drag solely for those terminal clients.
        // This is a client-compatibility bridge, not a host text-selection UI.
        let terminal_selection = self
            .get_window_by_surface(surface_id)
            .and_then(|window| {
                window.read().ok().map(|window| {
                    crate::core::wayland::ext::text_input::is_terminal_text_entry_app_id(
                        &window.app_id,
                    )
                })
            })
            .unwrap_or(false);
        terminal_selection
            || crate::core::input::touch::should_mirror_pointer_for_chrome(nested)
            || crate::core::input::touch::should_emulate_pointer(
                self.touch_pointer_emulation,
                nested,
            )
    }

    fn smithay_pointer_mirror_motion(
        &mut self,
        surface: &wayland_server::protocol::wl_surface::WlSurface,
        x: f64,
        y: f64,
        time: u32,
    ) {
        let Some(seat) = self.smithay_runtime.seat.clone() else {
            return;
        };
        let Some(pointer) = seat.get_pointer() else {
            return;
        };
        let event = smithay::input::pointer::MotionEvent {
            location: (x, y).into(),
            serial: smithay::utils::SERIAL_COUNTER.next_serial(),
            time,
        };
        pointer.motion(self, Some((surface.clone(), (0.0, 0.0).into())), &event);
        pointer.frame(self);
    }

    fn smithay_pointer_mirror_button(&mut self, pressed: bool, time: u32) {
        if self.seat.touch.pointer_button_held == pressed {
            return;
        }
        let Some(seat) = self.smithay_runtime.seat.clone() else {
            return;
        };
        let Some(pointer) = seat.get_pointer() else {
            return;
        };
        let event = smithay::input::pointer::ButtonEvent {
            button: 0x110,
            state: if pressed {
                smithay::backend::input::ButtonState::Pressed
            } else {
                smithay::backend::input::ButtonState::Released
            },
            serial: smithay::utils::SERIAL_COUNTER.next_serial(),
            time,
        };
        pointer.button(self, &event);
        pointer.frame(self);
        self.seat.touch.pointer_button_held = pressed;
    }

    fn smithay_touch_down(
        &mut self,
        id: i32,
        surface: wayland_server::protocol::wl_surface::WlSurface,
        x: f64,
        y: f64,
        time: u32,
    ) {
        let Some(seat) = self.smithay_runtime.seat.clone() else {
            return;
        };
        let Some(touch) = seat.get_touch() else {
            return;
        };
        touch.down(
            self,
            Some((surface, (0.0, 0.0).into())),
            &smithay::input::touch::DownEvent {
                slot: smithay::backend::input::TouchSlot::from(Some(id as u32)),
                location: (x, y).into(),
                serial: smithay::utils::SERIAL_COUNTER.next_serial(),
                time,
            },
        );
    }

    fn smithay_touch_motion(
        &mut self,
        id: i32,
        surface: wayland_server::protocol::wl_surface::WlSurface,
        x: f64,
        y: f64,
        time: u32,
    ) {
        let Some(seat) = self.smithay_runtime.seat.clone() else {
            return;
        };
        let Some(touch) = seat.get_touch() else {
            return;
        };
        touch.motion(
            self,
            Some((surface, (0.0, 0.0).into())),
            &smithay::input::touch::MotionEvent {
                slot: smithay::backend::input::TouchSlot::from(Some(id as u32)),
                location: (x, y).into(),
                time,
            },
        );
    }

    fn smithay_touch_up(&mut self, id: i32, time: u32) {
        let Some(seat) = self.smithay_runtime.seat.clone() else {
            return;
        };
        let Some(touch) = seat.get_touch() else {
            return;
        };
        touch.up(
            self,
            &smithay::input::touch::UpEvent {
                slot: smithay::backend::input::TouchSlot::from(Some(id as u32)),
                serial: smithay::utils::SERIAL_COUNTER.next_serial(),
                time,
            },
        );
    }

    /// Deliver `wl_touch.down` on a known surface (window-scoped host path).
    /// Hosts must still call `inject_touch_frame`.
    pub fn inject_touch_down_on_surface(
        &mut self,
        id: i32,
        surface_id: u32,
        x: f64,
        y: f64,
        time: u32,
    ) {
        self.ext.idle_notify.record_activity();
        self.seat.cleanup_resources();
        if !self.seat.touch.can_accept_down(id) {
            tracing::debug!(id, "touch down ignored: concurrent contact cap");
            return;
        }

        if let Some(&window_id) = self.surface_to_window.get(&surface_id) {
            self.set_focused_window(Some(window_id));
            self.window_tree.bring_to_front(window_id);
        }

        self.seat.touch.touch_down(id, surface_id, x, y);
        let Some(surface) = self.wl_surface_for(surface_id) else {
            return;
        };
        self.smithay_touch_down(id, surface.clone(), x, y, time);
        if self.seat.touch.pointer_mirror_id == Some(id)
            && self.should_mirror_pointer_for_touch(surface_id)
        {
            self.smithay_pointer_mirror_motion(&surface, x, y, time);
            self.smithay_pointer_mirror_button(true, time);
        }
    }

    /// Inject touch down event.
    /// Performs surface hit-testing at (x, y) to find the target surface,
    /// records the touch point, sets keyboard focus, and sends wl_touch.down.
    pub fn inject_touch_down(&mut self, id: i32, x: f64, y: f64, time: u32) {
        self.ext.idle_notify.record_activity();
        self.seat.cleanup_resources();

        if let Some((surface_id, local_x, local_y)) = self.find_surface_at(x, y) {
            self.inject_touch_down_on_surface(id, surface_id, local_x, local_y, time);
            if let Some(point) = self.seat.touch.active_points.get_mut(&id) {
                point.global = Some((x, y));
            }
        }
    }

    /// Inject touch up event.
    /// Looks up the target surface from the active touch state (not pointer focus).
    pub fn inject_touch_up(&mut self, id: i32, time: u32) {
        self.seat.cleanup_resources();
        if self.seat.touch.get_touch_surface(id).is_none() {
            return;
        }
        let release_pointer =
            self.seat.touch.pointer_mirror_id == Some(id) && self.seat.touch.pointer_button_held;
        self.smithay_touch_up(id, time);
        if release_pointer {
            self.smithay_pointer_mirror_button(false, time);
        }
        self.seat.touch.touch_up(id);
    }

    /// Surface-local motion (window-scoped host path).
    pub fn inject_touch_motion_local(&mut self, id: i32, x: f64, y: f64, time: u32) {
        self.seat.cleanup_resources();
        let Some(surface_id) = self.seat.touch.get_touch_surface(id) else {
            return;
        };
        self.seat.touch.touch_motion(id, x, y);
        let Some(surface) = self.wl_surface_for(surface_id) else {
            return;
        };
        self.smithay_touch_motion(id, surface.clone(), x, y, time);
        if self.seat.touch.pointer_mirror_id == Some(id) && self.seat.touch.pointer_button_held {
            self.smithay_pointer_mirror_motion(&surface, x, y, time);
        }
    }

    /// Inject touch motion event.
    /// Computes surface-local coordinates from the scene graph for the
    /// surface that originally received the touch-down.
    pub fn inject_touch_motion(&mut self, id: i32, x: f64, y: f64, time: u32) {
        self.seat.cleanup_resources();

        let Some(sid) = self.seat.touch.get_touch_surface(id) else {
            return;
        };
        if let Some(point) = self.seat.touch.active_points.get_mut(&id) {
            point.global = Some((x, y));
        }
        let pos = self.surface_position_in_scene(sid);
        if let Some((sx, sy, node_w, node_h, _flat_scale)) = pos {
            let (local_x, local_y) =
                self.view_to_surface_coords(sid, node_w, node_h, x - sx as f64, y - sy as f64);
            self.inject_touch_motion_local(id, local_x, local_y, time);
        }
    }

    /// Re-send `wl_touch` when a commit moves or restacks the surface under a
    /// contact that did not itself move. The down was delivered before this
    /// commit was read. Pointer motion already does this re-pick.
    pub(crate) fn repick_headless_touches(&mut self) {
        if !self.headless_host {
            return;
        }
        let contacts: Vec<(i32, f64, f64)> = self
            .seat
            .touch
            .active_points
            .iter()
            .filter_map(|(id, point)| point.global.map(|(x, y)| (*id, x, y)))
            .collect();
        let time = crate::core::compositor::Compositor::timestamp_ms();
        for (id, x, y) in contacts {
            let Some((surface_id, local_x, local_y)) = self.find_surface_at(x, y) else {
                continue;
            };
            let Some(point) = self.seat.touch.active_points.get(&id) else {
                continue;
            };
            let same_surface = point.surface_id == surface_id;
            let same_local = (point.x - local_x).abs() < 0.01 && (point.y - local_y).abs() < 0.01;
            if same_surface && same_local {
                continue;
            }
            if same_surface {
                self.inject_touch_motion_local(id, local_x, local_y, time);
                self.inject_touch_frame();
                continue;
            }
            let global = point.global;
            self.smithay_touch_up(id, time);
            self.inject_touch_frame();
            self.seat.touch.touch_up(id);
            self.inject_touch_down_on_surface(id, surface_id, local_x, local_y, time);
            if let Some(point) = self.seat.touch.active_points.get_mut(&id) {
                point.global = global;
            }
            self.inject_touch_frame();
        }
    }

    /// Inject touch frame event. Smithay `TouchHandle` owns `wl_touch.frame`.
    pub fn inject_touch_frame(&mut self) {
        self.seat.cleanup_resources();
        let Some(seat) = self.smithay_runtime.seat.clone() else {
            return;
        };
        if let Some(touch) = seat.get_touch() {
            touch.frame(self);
        }
    }

    /// Inject touch cancel event.
    /// Sends cancel to all clients with active touch points, then clears state.
    pub fn inject_touch_cancel(&mut self) {
        self.seat.cleanup_resources();
        if self.seat.touch.pointer_button_held {
            self.smithay_pointer_mirror_button(false, 0);
        }
        if let Some(seat) = self.smithay_runtime.seat.clone() {
            if let Some(touch) = seat.get_touch() {
                touch.cancel(self);
            }
        }
        self.seat.touch.touch_cancel();
    }

    pub fn set_touch_pointer_emulation(&mut self, enabled: bool) {
        self.touch_pointer_emulation = enabled;
    }

    /// `0` multi-touch, `1` single-touch (`wl_touch` + `wl_pointer`),
    /// `2` touchpad (`wl_pointer` and `zwp_relative_pointer_v1` only).
    pub fn set_host_seat_mode(&mut self, mode: u32) {
        use crate::core::input::touch::HostSeatMode;
        let mode = HostSeatMode::from_u32(mode);
        self.host_seat_mode = mode as u32;
        self.seat.touch.max_concurrent = mode.max_concurrent();
        if mode.force_pointer_emulation() {
            self.touch_pointer_emulation = true;
        }
        if mode.max_concurrent() == 0 && self.seat.touch.has_active_touches() {
            self.inject_touch_cancel();
        }
    }

    // =========================================================================
    // Focus Management
    // =========================================================================

    /// Set focused window
    pub fn set_focused_window(&mut self, window_id: Option<u32>) {
        let window_id = match window_id {
            None => None,
            Some(id) => {
                let eligible: Vec<u32> = self.windows.keys().copied().collect();
                match wawona_laws::select_window(&eligible, id) {
                    Some(id) => Some(id),
                    None => return,
                }
            }
        };
        if self.focus_change_ends_popup_grab(window_id) {
            self.dismiss_popup_grab_without_refocus();
        }
        self.focus.set_keyboard_focus(window_id);

        let target = match window_id {
            Some(wid) => match self.windows.get(&wid) {
                Some(window) => Some(window.read().unwrap().surface_id),
                None => return,
            },
            None => None,
        };
        let target = self.exclusive_layer_focus().or(target);
        self.set_keyboard_focus_surface(target);
        tracing::debug!("Focus changed to window: {:?}", window_id);
    }

    /// Move `wl_keyboard` (and text-input) focus to `target`. Activation
    /// follows the toplevel that owns the surface, so focusing a grabbing
    /// popup keeps its parent window activated.
    pub(crate) fn set_keyboard_focus_surface(&mut self, target: Option<u32>) {
        if self.seat.keyboard.focus == target {
            return;
        }
        let resource_of = |state: &Self, sid: Option<u32>| {
            sid.and_then(|sid| state.surfaces.get(&sid))
                .and_then(|s| s.read().unwrap().resource.clone())
        };
        let old_target = self.seat.keyboard.focus;
        let old_res = resource_of(self, old_target);
        let new_res = resource_of(self, target);
        self.seat.keyboard.focus = target;
        let old_active = old_target.and_then(|sid| self.activation_surface(sid));
        let new_active = target.and_then(|sid| self.activation_surface(sid));
        if old_active != new_active {
            if let Some(sid) = old_active {
                self.set_toplevel_activated(sid, false);
            }
            if let Some(sid) = new_active {
                self.set_toplevel_activated(sid, true);
            }
        }

        if let Some(res) = &old_res {
            self.ext.text_input.leave(res);
        }
        let serial = self.next_serial();
        if let Some(keyboard) = self
            .smithay_runtime
            .seat
            .as_ref()
            .and_then(|s| s.get_keyboard())
        {
            keyboard.set_focus(self, new_res.clone(), serial.into());
        } else {
            if let Some(res) = &old_res {
                self.seat.broadcast_keyboard_leave(serial, res);
            }
            if let Some(res) = &new_res {
                let keys = self.seat.keyboard.pressed_keys.clone();
                self.seat.broadcast_keyboard_enter(serial, res, &keys);
            }
        }
        if let Some(res) = &new_res {
            self.ext.text_input.enter(res, target);
        }
        crate::core::wayland::ext::text_input_v2::notify_focus_changed(self, old_target, target);
        self.sync_pointer_constraints();
    }

    /// Surface under a global point, or `grabbed` when an implicit grab pins
    /// it, with the point in that surface's local coordinates.
    pub fn pointer_target_at_global(
        &mut self,
        x: f64,
        y: f64,
        grabbed: Option<u32>,
    ) -> Option<(u32, f64, f64)> {
        let Some(surface_id) = grabbed else {
            return self.find_surface_at(x, y);
        };
        let (sx, sy, w, h, _) = self.surface_position_in_scene(surface_id)?;
        let (lx, ly) =
            self.view_to_surface_coords(surface_id, w, h, x - f64::from(sx), y - f64::from(sy));
        Some((surface_id, lx, ly))
    }

    /// Window owning `surface_id`, following subsurfaces up to their root.
    pub fn root_window_of_surface(&self, mut surface_id: u32) -> Option<u32> {
        // Bounded walk: a malformed parent cycle must not hang input.
        for _ in 0..64 {
            if let Some(&window_id) = self.surface_to_window.get(&surface_id) {
                return Some(window_id);
            }
            surface_id = match self.subsurfaces.get(&surface_id) {
                Some(sub) => sub.parent_id,
                None => {
                    let parent = smithay::wayland::compositor::get_parent(
                        &self.wl_surface_for(surface_id)?,
                    )?;
                    self.internal_surface_id(&parent)?
                }
            };
        }
        None
    }

    /// Internal id of an already-mapped protocol surface.
    pub fn internal_surface_id(
        &self,
        surface: &wayland_server::protocol::wl_surface::WlSurface,
    ) -> Option<u32> {
        let client = surface.client()?.id();
        self.protocol_to_internal_surface
            .get(&(client, surface.id().protocol_id()))
            .copied()
    }

    /// Clear pointer focus and send `wl_pointer.leave` (and `frame` on v5+)
    /// for `surface_id`.
    pub fn leave_pointer_surface(&mut self, surface_id: u32, serial: u32) {
        self.seat.pointer.focus = None;
        self.sync_pointer_constraints();

        let resource = self
            .surfaces
            .get(&surface_id)
            .and_then(|surface| surface.read().ok().and_then(|s| s.resource.clone()));
        let Some(resource) = resource else {
            return;
        };
        let Some(client) = resource.client() else {
            return;
        };
        if self.send_pointer_leave(&client, serial, &resource) > 0 {
            self.send_pointer_frame(&client);
        } else {
            self.seat.broadcast_pointer_leave(serial, &resource);
        }
    }

    /// Start a compositor-owned interactive move (`edges == None`) or resize
    /// of `window_id`. Headless hosts only, and only while a button is held.
    /// The compositor takes the button over, so the client's implicit grab
    /// ends and the pointer leaves the surface on the next re-pick.
    pub fn start_interactive_grab(
        &mut self,
        window_id: u32,
        edges: Option<crate::core::input::interactive_grab::GrabEdges>,
    ) -> bool {
        if !self.headless_host || self.seat.pointer.button_count == 0 {
            return false;
        }
        let Some(start_pointer) = self.seat.pointer.global_position else {
            return false;
        };
        let Some(window) = self.get_window(window_id) else {
            return false;
        };
        let Ok(start_rect) = window.read().map(|w| (w.x, w.y, w.width, w.height)) else {
            return false;
        };
        self.seat.pointer.interactive_grab =
            Some(crate::core::input::interactive_grab::InteractiveGrab {
                window_id,
                start_pointer,
                start_rect,
                edges,
            });
        self.seat.pointer.button_count = 0;
        // The compositor owns the pointer for the whole grab, so the client
        // loses pointer focus now, not on the next motion.
        if let Some(focus) = self.seat.pointer.focus {
            let serial = self.next_serial();
            self.leave_pointer_surface(focus, serial);
        }
        self.seat.pointer.global_target = None;
        true
    }

    /// Apply the interactive grab to a global pointer position. Returns
    /// `false` when no grab is active (the motion belongs to clients).
    pub fn update_interactive_grab(&mut self, pointer: (f64, f64)) -> bool {
        let Some(grab) = self.seat.pointer.interactive_grab else {
            return false;
        };
        let Some(window) = self.get_window(grab.window_id) else {
            self.seat.pointer.interactive_grab = None;
            return false;
        };
        let (x, y, w, h) = crate::core::input::interactive_grab::grab_rect(&grab, pointer);
        {
            let mut window = window.write().unwrap();
            window.x = x;
            window.y = y;
        }
        self.reconstrain_reactive_popups(grab.window_id);
        self.seat.pointer.global_position = Some(pointer);
        self.seat.pointer.global_raw = Some(pointer);
        if grab.edges.is_some() {
            self.configure_interactive_resize(grab.window_id, (w, h), true);
        }
        true
    }

    /// End the interactive grab. Returns `false` when none was active.
    pub fn end_interactive_grab(&mut self) -> bool {
        let Some(grab) = self.seat.pointer.interactive_grab.take() else {
            return false;
        };
        if grab.edges.is_some() {
            let pointer = self
                .seat
                .pointer
                .global_position
                .unwrap_or(grab.start_pointer);
            let (_, _, w, h) = crate::core::input::interactive_grab::grab_rect(&grab, pointer);
            self.configure_interactive_resize(grab.window_id, (w, h), false);
        }
        true
    }

    fn configure_interactive_resize(&mut self, window_id: u32, (w, h): (i32, i32), resizing: bool) {
        let Some((key, unchanged)) = self
            .xdg
            .toplevels
            .iter_mut()
            .find(|(_, tl)| tl.window_id == window_id)
            .map(|(key, tl)| {
                let unchanged = tl.interactive_resize == resizing
                    && (tl.width as i32, tl.height as i32) == (w, h);
                tl.interactive_resize = resizing;
                (key.clone(), unchanged)
            })
        else {
            return;
        };
        if unchanged {
            return;
        }
        let _ = self.send_toplevel_configure(key.0, key.1, w.max(1) as u32, h.max(1) as u32);
    }

    /// Mirror keyboard focus into the toplevel's xdg `activated` state. Only a
    /// real state change produces a configure.
    fn set_toplevel_activated(&mut self, surface_id: u32, activated: bool) {
        use wayland_protocols::xdg::shell::server::xdg_toplevel::State;

        let Some((key, toplevel_surface, xdg_surface_id)) = self
            .xdg
            .toplevels
            .iter()
            .find(|(_, tl)| tl.surface_id == surface_id)
            .map(|(key, tl)| (key.clone(), tl.toplevel_surface.clone(), tl.xdg_surface_id))
        else {
            return;
        };
        let window_id = self.xdg.toplevels.get_mut(&key).map(|tl| {
            tl.activated = activated;
            tl.window_id
        });
        if let Some(window_id) = window_id {
            if let Some(Ok(mut window)) = self.get_window(window_id).as_ref().map(|w| w.write()) {
                window.activated = activated;
            }
            self.refresh_foreign_toplevel(window_id);
        }
        let Some(toplevel_surface) = toplevel_surface else {
            if let Some(tl_data) = self.xdg.toplevels.get(&key) {
                if tl_data.v6_resource.is_some() {
                    let configured = self
                        .xdg
                        .surfaces
                        .get(&(key.0.clone(), xdg_surface_id))
                        .map(|s| s.configured || s.last_acked_serial > 0)
                        .unwrap_or(false);
                    if configured {
                        let (w, h) = (tl_data.width, tl_data.height);
                        self.send_toplevel_configure(key.0.clone(), key.1, w, h);
                    }
                }
            }
            return;
        };
        toplevel_surface.with_pending_state(|state| {
            if activated {
                state.states.set(State::Activated);
            } else {
                state.states.unset(State::Activated);
            }
        });
        // Focus can land inside `new_toplevel` before its initial configure;
        // that configure carries the pending state, so do not send another.
        if !toplevel_surface.is_initial_configure_sent() {
            return;
        }
        let Some(serial) = toplevel_surface.send_pending_configure() else {
            return;
        };
        let serial = u32::from(serial);
        if let Some(tl) = self.xdg.toplevels.get_mut(&key) {
            tl.pending_serial = serial;
        }
        if let Some(surface_data) = self.xdg.surfaces.get_mut(&(key.0, xdg_surface_id)) {
            surface_data.pending_serial = serial;
            surface_data.pending_serials.push(serial);
            surface_data.configured = false;
        }
    }

    /// Get the client of the currently focused keyboard surface
    pub fn focused_keyboard_client(&self) -> Option<wayland_server::Client> {
        self.seat
            .keyboard
            .focus
            .and_then(|sid| {
                self.surfaces.get(&sid).and_then(|surf| {
                    surf.read()
                        .unwrap()
                        .resource
                        .as_ref()
                        .and_then(|res| res.client())
                })
            })
            .filter(|client| !self.input_inhibited_for(client))
    }

    /// Get the client of the currently focused pointer surface
    pub fn focused_pointer_client(&self) -> Option<wayland_server::Client> {
        self.seat
            .pointer
            .focus
            .and_then(|sid| {
                self.surfaces.get(&sid).and_then(|surf| {
                    surf.read()
                        .unwrap()
                        .resource
                        .as_ref()
                        .and_then(|res| res.client())
                })
            })
            .filter(|client| !self.input_inhibited_for(client))
    }

    /// Get focused window
    pub fn focused_window(&self) -> Option<u32> {
        self.focus.keyboard_focus
    }

    // =========================================================================
    // Input Processing
    // =========================================================================

    /// Recompute pointer-constraint activation from the current pointer focus.
    pub fn sync_pointer_constraints(&mut self) {
        let pointer = self.seat.pointer.focus;
        self.ext.pointer_constraints.sync_activation(pointer);
    }

    /// Apply the active pointer constraint to a global motion target.
    /// Returns `None` when the pointer is locked (position must not change);
    /// otherwise the position, clamped into the focused window when confined.
    pub fn constrain_global_pointer(&mut self, x: f64, y: f64, time_ms: u32) -> Option<(f64, f64)> {
        use crate::core::wayland::ext::pointer_constraints::{
            clamp_to_confinement, ActiveConstraint,
        };
        let (raw_x, raw_y) = self.seat.pointer.global_raw.unwrap_or((x, y));
        self.seat.pointer.global_raw = Some((x, y));
        let (dx, dy) = (x - raw_x, y - raw_y);
        let moved = dx.is_finite() && dy.is_finite() && (dx != 0.0 || dy != 0.0);
        if moved {
            self.ext
                .relative_pointers
                .broadcast_relative_motion(0, 0, time_ms, dx, dy, dx, dy);
        }
        let Some(focus) = self.seat.pointer.focus else {
            return Some((x, y));
        };
        match self.ext.pointer_constraints.active_on(focus) {
            Some(ActiveConstraint::Locked) => None,
            Some(ActiveConstraint::Confined) => {
                let (cx, cy) = self.seat.pointer.global_position.unwrap_or((x, y));
                let (tx, ty) = if moved { (cx + dx, cy + dy) } else { (cx, cy) };
                Some(
                    self.get_window_by_surface(focus)
                        .map(|window| {
                            let g = window.read().unwrap().geometry();
                            let w = i32::try_from(g.width).unwrap_or(i32::MAX);
                            let h = i32::try_from(g.height).unwrap_or(i32::MAX);
                            clamp_to_confinement(tx, ty, (g.x, g.y, w, h))
                        })
                        .unwrap_or((tx, ty)),
                )
            }
            None => Some((x, y)),
        }
    }

    /// Process a raw input event from the platform/FFI
    pub fn process_input_event(&mut self, event: crate::core::input::InputEvent) {
        use crate::core::input::InputEvent;
        use wayland_server::protocol::wl_keyboard::KeyState;
        use wayland_server::protocol::wl_pointer::ButtonState;

        match event {
            InputEvent::TouchDown { id, x, y, time_ms } => {
                self.inject_touch_down(id, x, y, time_ms);
            }
            InputEvent::TouchUp { id, time_ms } => {
                self.inject_touch_up(id, time_ms);
            }
            InputEvent::TouchMotion { id, x, y, time_ms } => {
                self.inject_touch_motion(id, x, y, time_ms);
            }
            InputEvent::TouchFrame => {
                self.inject_touch_frame();
            }
            InputEvent::TouchCancel => {
                self.inject_touch_cancel();
            }
            InputEvent::PointerMotion { x, y, time_ms } => {
                let (prev_x, prev_y) = (self.seat.pointer.x, self.seat.pointer.y);
                self.seat.pointer.x = x;
                self.seat.pointer.y = y;

                let window_info = {
                    let under = self.window_tree.window_under(x, y, &self.windows);
                    if let Some(wid) = under {
                        if let Some(window) = self.windows.get(&wid) {
                            let w = window.read().unwrap();
                            Some((wid, w.surface_id, w.geometry()))
                        } else {
                            None
                        }
                    } else {
                        None
                    }
                };

                if let Some((_window_id, surface_id, win_geo)) = window_info {
                    if self.seat.pointer.focus != Some(surface_id) {
                        if let Some(old_focus) = self.seat.pointer.focus {
                            let old_resource = if let Some(surf) = self.surfaces.get(&old_focus) {
                                let surf = surf.read().unwrap();
                                surf.resource.clone()
                            } else {
                                None
                            };

                            if let Some(res) = old_resource {
                                self.serial += 1;
                                let serial = self.serial;
                                self.seat.broadcast_pointer_leave(serial, &res);
                            }
                        }

                        let new_resource = if let Some(surf) = self.surfaces.get(&surface_id) {
                            let surf = surf.read().unwrap();
                            surf.resource.clone()
                        } else {
                            None
                        };

                        if let Some(res) = new_resource {
                            let lx = x - win_geo.x as f64;
                            let ly = y - win_geo.y as f64;

                            self.serial += 1;
                            let serial = self.serial;
                            self.seat.pointer.last_enter_serial = serial;
                            self.seat.broadcast_pointer_enter(serial, &res, lx, ly);
                        }

                        self.seat.pointer.focus = Some(surface_id);
                        self.sync_pointer_constraints();
                    }
                    self.seat.pointer.focus_x = x - win_geo.x as f64;
                    self.seat.pointer.focus_y = y - win_geo.y as f64;

                    let dx = x - prev_x;
                    let dy = y - prev_y;
                    if dx != 0.0 || dy != 0.0 {
                        self.ext
                            .relative_pointers
                            .broadcast_relative_motion(0, 0, time_ms, dx, dy, dx, dy);
                    }

                    let client_id = self
                        .surfaces
                        .get(&surface_id)
                        .and_then(|s| s.read().unwrap().client_id.clone());
                    let locked = if let Some(cid) = client_id {
                        self.ext
                            .pointer_constraints
                            .is_pointer_locked(cid, surface_id)
                    } else {
                        false
                    };
                    if !locked {
                        let lx = x - win_geo.x as f64;
                        let ly = y - win_geo.y as f64;

                        let client = if let Some(sid) = self.seat.pointer.focus {
                            if let Some(surf) = self.surfaces.get(&sid) {
                                surf.read()
                                    .unwrap()
                                    .resource
                                    .as_ref()
                                    .and_then(|res| res.client())
                            } else {
                                None
                            }
                        } else {
                            None
                        };

                        self.seat
                            .broadcast_pointer_motion(time_ms, lx, ly, client.as_ref());
                    }
                } else {
                    if let Some(old_focus) = self.seat.pointer.focus {
                        let old_resource = if let Some(surf) = self.surfaces.get(&old_focus) {
                            let surf = surf.read().unwrap();
                            surf.resource.clone()
                        } else {
                            None
                        };

                        if let Some(res) = old_resource {
                            self.serial += 1;
                            let serial = self.serial;
                            self.seat.broadcast_pointer_leave(serial, &res);
                        }
                    }
                    self.seat.pointer.focus = None;
                    self.sync_pointer_constraints();
                }
            }
            InputEvent::PointerButton {
                button,
                state,
                time_ms,
            } => {
                let wl_state = if state == crate::core::input::KeyState::Pressed {
                    ButtonState::Pressed
                } else {
                    ButtonState::Released
                };

                if wl_state == ButtonState::Pressed {
                    let window_under = self.window_tree.window_under(
                        self.seat.pointer.x,
                        self.seat.pointer.y,
                        &self.windows,
                    );
                    if let Some(window_id) = window_under {
                        self.set_focused_window(Some(window_id));
                        self.window_tree.bring_to_front(window_id);
                    }
                }

                let client = if let Some(sid) = self.seat.pointer.focus {
                    if let Some(surf) = self.surfaces.get(&sid) {
                        surf.read()
                            .unwrap()
                            .resource
                            .as_ref()
                            .and_then(|res| res.client())
                    } else {
                        None
                    }
                } else {
                    None
                };

                self.serial += 1;
                let serial = self.serial;
                self.seat.pointer.last_button_serial = serial;
                self.seat.broadcast_pointer_button(
                    serial,
                    time_ms,
                    button,
                    wl_state,
                    client.as_ref(),
                );
            }
            InputEvent::PointerAxis {
                horizontal,
                vertical,
                time_ms,
            } => {
                self.ext.idle_notify.record_activity();
                let client = self.seat.pointer.focus.as_ref().and_then(|s| {
                    self.get_surface(*s).and_then(|sf| {
                        let sf = sf.read().unwrap();
                        sf.resource.as_ref().and_then(|r| r.client())
                    })
                });
                if vertical != 0.0 {
                    self.seat.broadcast_pointer_axis(
                        time_ms,
                        wl_pointer::Axis::VerticalScroll,
                        vertical,
                        wl_pointer::AxisSource::Wheel,
                        client.as_ref(),
                    );
                }
                if horizontal != 0.0 {
                    self.seat.broadcast_pointer_axis(
                        time_ms,
                        wl_pointer::Axis::HorizontalScroll,
                        horizontal,
                        wl_pointer::AxisSource::Wheel,
                        client.as_ref(),
                    );
                }
                self.seat.broadcast_pointer_frame(client.as_ref());
            }
            InputEvent::KeyboardKey {
                keycode,
                state,
                time_ms,
            } => {
                let wl_state = if state == crate::core::input::KeyState::Pressed {
                    KeyState::Pressed
                } else {
                    KeyState::Released
                };

                let client = if let Some(sid) = self.seat.keyboard.focus {
                    if let Some(surf) = self.surfaces.get(&sid) {
                        surf.read()
                            .unwrap()
                            .resource
                            .as_ref()
                            .and_then(|res| res.client())
                    } else {
                        None
                    }
                } else {
                    None
                };

                self.serial += 1;
                let serial = self.serial;
                self.seat
                    .broadcast_key(serial, time_ms, keycode, wl_state, client.as_ref());
            }
            InputEvent::KeyboardModifiers {
                depressed,
                latched,
                locked,
                group,
            } => {
                self.seat.keyboard.mods_depressed = depressed;
                self.seat.keyboard.mods_latched = latched;
                self.seat.keyboard.mods_locked = locked;
                self.seat.keyboard.mods_group = group;

                let client = if let Some(sid) = self.seat.keyboard.focus {
                    if let Some(surf) = self.surfaces.get(&sid) {
                        surf.read()
                            .unwrap()
                            .resource
                            .as_ref()
                            .and_then(|res| res.client())
                    } else {
                        None
                    }
                } else {
                    None
                };

                self.serial += 1;
                let serial = self.serial;
                self.seat.broadcast_modifiers(
                    serial,
                    depressed,
                    latched,
                    locked,
                    group,
                    client.as_ref(),
                );
            }
        }
    }
}

/// Global input bounds `(x, y, w, h, cropped)` of a presented surface.
///
/// Presentation may crop a toplevel to its xdg window geometry, but input
/// still covers the whole surface (client-side shadows and resize borders,
/// limited only by the input region), so the crop is undone here. Bounds are
/// rounded because surface sizes and offsets are integral while the
/// normalized content rect is `f32`.
fn uncropped_input_bounds(
    surface: &crate::core::render::scene::FlattenedSurface,
) -> (f64, f64, f64, f64, bool) {
    let (x, y) = (f64::from(surface.x), f64::from(surface.y));
    let (w, h) = (f64::from(surface.width), f64::from(surface.height));
    let rect = &surface.content_rect;
    let (cx, cy) = (f64::from(rect.x), f64::from(rect.y));
    let (cw, ch) = (f64::from(rect.w), f64::from(rect.h));
    let full = cx <= 0.0 && cy <= 0.0 && cw >= 1.0 && ch >= 1.0;
    if full || cw <= 0.0 || ch <= 0.0 {
        return (x, y, w, h, false);
    }
    let full_w = (w / cw).round();
    let full_h = (h / ch).round();
    (
        x - (cx * full_w).round(),
        y - (cy * full_h).round(),
        full_w,
        full_h,
        true,
    )
}

/// Viewport state defines the surface's logical bounds. Other content crops
/// (such as xdg window geometry) only affect presentation, so their input
/// bounds expand back to the full client surface.
fn input_bounds(
    surface: &crate::core::render::scene::FlattenedSurface,
    has_viewport: bool,
) -> (f64, f64, f64, f64, bool) {
    if has_viewport {
        (
            f64::from(surface.x),
            f64::from(surface.y),
            f64::from(surface.width),
            f64::from(surface.height),
            false,
        )
    } else {
        uncropped_input_bounds(surface)
    }
}

#[cfg(test)]
mod uncropped_input_bounds_tests {
    use super::{input_bounds, uncropped_input_bounds};
    use crate::core::render::scene::FlattenedSurface;
    use crate::ffi::types::ContentRect;

    fn presented(x: i32, y: i32, w: u32, h: u32, content_rect: ContentRect) -> FlattenedSurface {
        FlattenedSurface {
            surface_id: 1,
            x,
            y,
            width: w,
            height: h,
            opacity: 1.0,
            scale: 1.0,
            content_rect,
        }
    }

    #[test]
    fn uncropped_surface_keeps_presented_bounds() {
        let bounds = uncropped_input_bounds(&presented(10, 20, 100, 50, ContentRect::default()));
        assert_eq!(bounds, (10.0, 20.0, 100.0, 50.0, false));
    }

    #[test]
    fn geometry_cropped_surface_takes_input_on_whole_surface() {
        // 215x108 surface, window geometry (12, 5, 183, 97), geometry at (76, 54).
        let rect = ContentRect {
            x: 12.0 / 215.0,
            y: 5.0 / 108.0,
            w: 183.0 / 215.0,
            h: 97.0 / 108.0,
        };
        let bounds = uncropped_input_bounds(&presented(76, 54, 183, 97, rect));
        assert_eq!(bounds, (64.0, 49.0, 215.0, 108.0, true));
    }

    #[test]
    fn degenerate_content_rect_falls_back_to_presented_bounds() {
        let rect = ContentRect {
            x: 0.5,
            y: 0.0,
            w: 0.0,
            h: 1.0,
        };
        let bounds = uncropped_input_bounds(&presented(0, 0, 10, 10, rect));
        assert_eq!(bounds, (0.0, 0.0, 10.0, 10.0, false));
    }

    #[test]
    fn viewport_keeps_presented_bounds_for_input() {
        let surface = presented(
            10,
            20,
            83,
            20,
            ContentRect {
                x: 0.0,
                y: 0.0,
                w: 0.83,
                h: 0.2,
            },
        );
        assert_eq!(
            input_bounds(&surface, true),
            (10.0, 20.0, 83.0, 20.0, false)
        );
        assert_eq!(
            input_bounds(&surface, false),
            (10.0, 20.0, 100.0, 100.0, true)
        );
    }
}
