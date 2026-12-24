//! Surface and subsurface management for the compositor.
//!
//! Contains `CompositorState` methods for managing wl_surface lifecycle,
//! wl_subsurface relationships, buffer handling, and surface commit logic.

use super::*;

impl CompositorState {
    // =========================================================================
    // Surface Management
    // =========================================================================

    /// Generate next surface ID
    pub fn next_surface_id(&mut self) -> u32 {
        let id = self.next_surface_id;
        self.next_surface_id += 1;
        id
    }

    /// Add a surface
    pub fn add_surface(&mut self, surface: Surface) -> u32 {
        let id = surface.id;
        self.surfaces.insert(id, Arc::new(RwLock::new(surface)));
        tracing::debug!("Added surface {}", id);
        id
    }

    /// Remove a surface
    pub fn remove_surface(&mut self, surface_id: u32) {
        self.end_touches_on_surface(surface_id);
        if self.seat.pointer.focus == Some(surface_id) {
            let serial = self.next_serial();
            self.leave_pointer_surface(surface_id, serial);
        }
        if self.seat.keyboard.focus == Some(surface_id) {
            self.seat.keyboard.focus = None;
            self.sync_pointer_constraints();
        }
        self.surfaces.remove(&surface_id);
        self.frame_callbacks.remove(&surface_id);
        self.ext.presentation.discard_for_surface(surface_id);

        if self.focus.grabbed_surface == Some(surface_id) {
            self.focus.grabbed_surface = None;
        }

        tracing::debug!("Removed surface {}", surface_id);

        if self.headless_host {
            self.repick_headless_global_pointer();
        }
    }

    /// A destroyed surface can no longer be touched: send `wl_touch.up`
    /// (and `frame`) for every contact that went down on it.
    fn end_touches_on_surface(&mut self, surface_id: u32) {
        let mut touched: Vec<i32> = self
            .seat
            .touch
            .active_points
            .values()
            .filter(|point| point.surface_id == surface_id)
            .map(|point| point.id)
            .collect();
        if touched.is_empty() {
            return;
        }
        touched.sort_unstable();
        let time = crate::core::compositor::Compositor::timestamp_ms();
        for id in touched {
            self.inject_touch_up(id, time);
        }
        self.inject_touch_frame();
    }

    /// Get a surface
    pub fn get_surface(&self, surface_id: u32) -> Option<Arc<RwLock<Surface>>> {
        self.surfaces.get(&surface_id).cloned()
    }

    // =========================================================================
    // Subsurface Management
    // =========================================================================

    pub fn add_subsurface_resource(
        &mut self,
        surface_id: u32,
        parent_id: u32,
        _subsurface: wayland_server::protocol::wl_subsurface::WlSubsurface,
    ) {
        self.subsurface_children
            .entry(parent_id)
            .or_default()
            .push(surface_id);
    }

    /// Add a subsurface relationship
    pub fn add_subsurface(&mut self, surface_id: u32, parent_id: u32) {
        let z_order = self
            .subsurface_children
            .get(&parent_id)
            .map(|c| c.len() as i32)
            .unwrap_or(0);

        let state = SubsurfaceState {
            surface_id,
            parent_id,
            position: (0, 0),
            pending_position: (0, 0),
            committed_position: (0, 0),
            sync: true,
            z_order,
        };

        self.subsurfaces.insert(surface_id, state);
        self.subsurface_children
            .entry(parent_id)
            .or_insert_with(Vec::new)
            .push(surface_id);

        tracing::debug!(
            "Subsurface {} added to parent {} (z-order: {})",
            surface_id,
            parent_id,
            z_order
        );
    }

    /// Remove a subsurface
    pub fn remove_subsurface(&mut self, surface_id: u32) {
        if let Some(state) = self.subsurfaces.remove(&surface_id) {
            if let Some(children) = self.subsurface_children.get_mut(&state.parent_id) {
                children.retain(|&id| id != surface_id);
            }
            tracing::debug!(
                "Subsurface {} removed from parent {}",
                surface_id,
                state.parent_id
            );
        }
    }

    /// Set subsurface pending position
    pub fn set_subsurface_position(&mut self, surface_id: u32, x: i32, y: i32) {
        if let Some(state) = self.subsurfaces.get_mut(&surface_id) {
            state.pending_position = (x, y);
        }
    }

    /// The client committed `parent_id`: capture its children's pending
    /// positions into the parent's committed state.
    pub fn capture_subsurface_positions(&mut self, parent_id: u32) {
        let Some(children) = self.subsurface_children.get(&parent_id) else {
            return;
        };
        for child_id in children {
            if let Some(state) = self.subsurfaces.get_mut(child_id) {
                state.committed_position = state.pending_position;
            }
        }
    }

    /// The parent's state was applied: its children take the positions
    /// captured by the parent's last client commit.
    pub fn commit_subsurface_position(&mut self, surface_id: u32) {
        if let Some(state) = self.subsurfaces.get_mut(&surface_id) {
            state.position = state.committed_position;
        }
    }

    /// Copy `xdg_surface.set_window_geometry` from Smithay into our xdg surface
    /// bookkeeping so scene building and host window sizing can crop CSD chrome.
    pub fn sync_xdg_window_geometry_from_surface(
        &mut self,
        wl_surface: &smithay::reexports::wayland_server::protocol::wl_surface::WlSurface,
        surface_id: u32,
    ) {
        use smithay::utils::Rectangle;
        use smithay::wayland::compositor::with_states;
        use smithay::wayland::shell::xdg::SurfaceCachedState;

        let geometry: Option<Rectangle<i32, smithay::utils::Logical>> =
            with_states(wl_surface, |states| {
                states
                    .cached_state
                    .get::<SurfaceCachedState>()
                    .current()
                    .geometry
            });

        let Some(geometry) = geometry else {
            return;
        };

        for data in self.xdg.surfaces.values_mut() {
            if data.surface_id == surface_id {
                data.geometry = Some((
                    geometry.loc.x,
                    geometry.loc.y,
                    geometry.size.w,
                    geometry.size.h,
                ));
                return;
            }
        }
    }

    /// Copy committed `xdg_toplevel` min and max size into the clamp used by
    /// `send_toplevel_configure`. Pending limits stay unused until this commit.
    pub fn sync_xdg_size_limits_from_surface(
        &mut self,
        wl_surface: &smithay::reexports::wayland_server::protocol::wl_surface::WlSurface,
        surface_id: u32,
    ) {
        use smithay::wayland::compositor::with_states;
        use smithay::wayland::shell::xdg::SurfaceCachedState;

        let (min_size, max_size) = with_states(wl_surface, |states| {
            let mut cached = states.cached_state.get::<SurfaceCachedState>();
            let current = cached.current();
            (current.min_size, current.max_size)
        });
        for data in self.xdg.toplevels.values_mut() {
            if data.surface_id == surface_id {
                data.min_width = min_size.w.max(0);
                data.min_height = min_size.h.max(0);
                data.max_width = max_size.w.max(0);
                data.max_height = max_size.h.max(0);
                return;
            }
        }
    }

    /// Handle a surface commit request
    pub fn handle_surface_commit(&mut self, surface_id: u32) {
        if let Some((_, xdg_surface_data)) = self
            .xdg
            .surfaces
            .iter()
            .find(|(_, data)| data.surface_id == surface_id)
        {
            if xdg_surface_data.pending_serial != 0 {
                self.commit_before_ack_count = self.commit_before_ack_count.saturating_add(1);
                crate::wlog_hot!(
                    crate::util::logging::STATE,
                    "Commit arrived before latest ack: surface={} pending_serial={} count={}",
                    surface_id,
                    xdg_surface_data.pending_serial,
                    self.commit_before_ack_count
                );
            }
        }

        // Smithay owns sync-subsurface caching: this handler is only invoked
        // once a surface's state has actually been applied (for sync
        // subsurfaces that happens on the ancestor's commit, and smithay
        // re-invokes CompositorHandler::commit for each surface in the
        // transaction). So the shadow state always does a direct commit here.
        let (release_id, output_presence) = if let Some(surface) = self.get_surface(surface_id) {
            let mut surface = surface.write().unwrap();
            let release_id = surface.commit();
            self.ext
                .viewporter
                .apply_on_surface_commit(surface_id, &mut surface.current);
            let mapped = !matches!(
                surface.current.buffer,
                crate::core::surface::BufferType::None
            );
            (
                release_id,
                surface.resource.clone().map(|res| (res, mapped)),
            )
        } else {
            (None, None)
        };
        if let Some((resource, mapped)) = output_presence {
            self.sync_surface_outputs(&resource, mapped);
        }

        let client_id = if let Some(surface) = self.get_surface(surface_id) {
            surface.read().unwrap().client_id.clone()
        } else {
            None
        };

        if let Some(bid) = release_id {
            if let Some(cid) = client_id {
                self.queue_buffer_release(cid, bid);
            }
        }

        if let Some(children) = self.subsurface_children.get(&surface_id).cloned() {
            for child_id in children {
                self.commit_subsurface_position(child_id);
            }
        }

        let allow_tearing = self.ext.tearing_control.prefers_tearing(surface_id);
        let _content_seq = self
            .ext
            .presentation
            .mark_committed(surface_id, allow_tearing);
        // Latch commit-timing hold-until-target for this surface.
        let now_ns = crate::core::Compositor::timestamp_ms() as u64 * 1_000_000;
        let _ = self.ext.commit_timing.latch_on_commit(surface_id, now_ns);
        self.finalize_surface_commit(surface_id);
        self.repick_headless_global_pointer();
    }

    /// wl_surface.enter/leave. A surface with content is on every output; an
    /// unmapped one is on none. Smithay dedupes and replays enter for outputs
    /// the client binds later.
    pub fn sync_surface_outputs(
        &self,
        surface: &wayland_server::protocol::wl_surface::WlSurface,
        mapped: bool,
    ) {
        for output in &self.smithay_runtime.smithay_outputs {
            if mapped {
                output.enter(surface);
            } else {
                output.leave(surface);
            }
        }
    }

    /// Queue a buffer for release after next frame presentation
    pub fn queue_buffer_release(&mut self, client_id: ClientId, buffer_id: u32) {
        if !self
            .pending_buffer_releases
            .contains(&(client_id.clone(), buffer_id))
        {
            self.pending_buffer_releases.push((client_id, buffer_id));
        }
    }

    /// Flush all pending buffer releases (called after frame presentation)
    pub fn flush_buffer_releases(&mut self) {
        let releases: Vec<_> = self.pending_buffer_releases.drain(..).collect();
        if !releases.is_empty() {
            tracing::debug!("Flushing {} queued buffer releases", releases.len());
        }
        for (cid, bid) in releases {
            self.release_buffer(cid, bid);
        }
    }

    /// Finalize commit logic (emits events, handles window/layer mapping)
    fn finalize_surface_commit(&mut self, id: u32) {
        let surface_ref = if let Some(s) = self.get_surface(id) {
            s
        } else {
            return;
        };
        let surface = surface_ref.write().unwrap();

        let direct_window_id = self.surface_to_window.get(&id).copied();
        let mut window_id = direct_window_id;

        let client_id = surface.client_id.clone();
        let layer_id = if let Some(cid) = &client_id {
            self.wlr.surface_to_layer.get(&(cid.clone(), id)).copied()
        } else {
            None
        };

        if window_id.is_none() && layer_id.is_none() {
            if let Some(sub) = self.subsurfaces.get(&id) {
                let mut parent_id = sub.parent_id;
                for _ in 0..10 {
                    if let Some(wid) = self.surface_to_window.get(&parent_id) {
                        window_id = Some(*wid);
                        break;
                    }
                    if let Some(psub) = self.subsurfaces.get(&parent_id) {
                        parent_id = psub.parent_id;
                    } else {
                        break;
                    }
                }
            }
        }

        let is_cursor = self.seat.pointer.cursor_surface == Some(id);
        let client_id = if let Some(cid) = client_id {
            cid
        } else {
            return;
        };

        if let Some(wid) = window_id {
            // Only the root/toplevel wl_surface that is directly mapped to a host window
            // may drive platform window-size synchronization.
            //
            // Subsurfaces can resolve to the parent window_id above, but their commit
            // buffer sizes/geometries are not the host toplevel size. Letting subsurface
            // commits emit WindowSizeChanged can make host windows oscillate between
            // unrelated dimensions (seen as flicker with nested clients).
            let should_sync_host_window_size = direct_window_id.is_some();
            self.apply_v6_commit(
                id,
                surface.current.buffer != crate::core::surface::BufferType::None,
            );
            // Synchronize window dimensions with surface dimensions.
            //
            // When xdg_surface geometry is set, use the geometry width/height
            // so the platform window matches the content area (excluding the
            // CSD shadow).  Store the geometry origin so pointer coordinates
            // can be offset to surface-local coords.
            let mut size_changed = false;
            let (xdg_geometry, xdg_pending_serial, xdg_last_acked_serial) = self
                .xdg
                .surfaces
                .values()
                .find(|s| s.surface_id == id)
                .map(|s| (s.geometry, s.pending_serial, s.last_acked_serial))
                .unwrap_or((None, 0, 0));
            let (
                expected_toplevel_size,
                toplevel_pending_serial,
                toplevel_last_acked_serial,
                interactive_resize,
            ) = self
                .xdg
                .toplevels
                .values()
                .find(|tl| tl.surface_id == id)
                .map(|tl| {
                    (
                        Some((tl.width as i32, tl.height as i32)),
                        tl.pending_serial,
                        tl.last_acked_serial,
                        tl.interactive_resize,
                    )
                })
                .unwrap_or((None, 0, 0, false));
            if should_sync_host_window_size {
                if let Some(window) = self.get_window(wid) {
                    let mut window = window.write().unwrap();
                    let old_w = window.width;
                    let old_h = window.height;
                    let is_kiosk_window = Self::is_host_locked_window_flags(
                        wid,
                        window.host_locked,
                        self.ext.fullscreen_shell.presented_window_id,
                    );
                    let window_policy = window.decoration_policy.unwrap_or(self.decoration_policy);
                    let should_apply_window_geometry =
                        crate::core::wayland::xdg::decoration::should_crop_buffer_to_window_geometry(
                            window_policy,
                            window.decoration_mode,
                        );
                    if is_kiosk_window {
                        if let Some(output) = self.outputs.get(self.primary_output) {
                            window.width = output.width as i32;
                            window.height = output.height as i32;
                        }
                        window.geometry_x = 0;
                        window.geometry_y = 0;
                    } else {
                        // SizeAuthority owns host↔client ping-pong. Do not blanket-block
                        // on pending_serial: the initial xdg configure is 0×0 with a
                        // non-zero serial, and many clients (weston family) commit the
                        // first buffer before that serial is cleared. Blocking here left
                        // the host stuck on the 64×64 placeholder while the buffer was
                        // already client-sized. Or never adopted the real size at all.
                        let awaiting_first = !window.has_committed_buffer
                            || matches!(
                                window.size_authority,
                                crate::core::window::SizeAuthority::AwaitingFirstCommit
                            );
                        if xdg_pending_serial == 0 || awaiting_first {
                            let mut target_width = surface.current.width;
                            let mut target_height = surface.current.height;
                            let mut target_geometry_x = 0;
                            let mut target_geometry_y = 0;

                            if should_apply_window_geometry {
                                let app_id = window.app_id.clone();
                                let decoration_mode = window.decoration_mode;
                                let buf_w = surface.current.width as i32;
                                let buf_h = surface.current.height as i32;
                                if let Some((inter_x1, inter_y1, inter_w, inter_h)) =
                                    crate::core::wayland::xdg::decoration::resolve_window_content_geometry(
                                        window_policy,
                                        &app_id,
                                        decoration_mode,
                                        buf_w,
                                        buf_h,
                                        xdg_geometry,
                                    )
                                {
                                    target_width = inter_w;
                                    target_height = inter_h;
                                    target_geometry_x = inter_x1;
                                    target_geometry_y = inter_y1;
                                }
                            } else if window.decoration_mode
                                == crate::core::window::DecorationMode::ClientSide
                            {
                                // Logical size stays the window geometry. The
                                // buffer may be larger because of CSD shadows.
                                // Presentation still shows the full surface.
                                if let Some((gx, gy, gw, gh)) = xdg_geometry {
                                    if gw > 0 && gh > 0 {
                                        target_width = gw;
                                        target_height = gh;
                                        target_geometry_x = gx;
                                        target_geometry_y = gy;
                                    }
                                }
                            }

                            // Permanent size-authority state machine. See
                            // `core::window::size_authority`. Exactly one side
                            // may change agreed size; no host↔client ping-pong.
                            let client_may_refuse = !window.fills_host;
                            let decision = window.size_authority.clone().on_client_commit(
                                target_width,
                                target_height,
                                window.width,
                                window.height,
                                xdg_pending_serial,
                                window.has_committed_buffer,
                                interactive_resize,
                                client_may_refuse,
                            );
                            crate::wlog_hot!(
                                crate::util::logging::STATE,
                                "SizeAuthority decision: window={} surf={} reason={} apply={} emit={} stretch={} pending_serial={} committed={}x{} current={}x{} auth_host={}",
                                wid,
                                id,
                                decision.reason,
                                decision.apply_client_size,
                                decision.emit_size_changed,
                                decision.stretch_present_to_host,
                                xdg_pending_serial,
                                target_width,
                                target_height,
                                window.width,
                                window.height,
                                decision.authority.is_host()
                            );

                            window.size_authority = decision.authority;
                            if decision.apply_client_size {
                                if decision.emit_size_changed
                                    || window.width != target_width
                                    || window.height != target_height
                                {
                                    size_changed = true;
                                }
                                window.width = target_width;
                                window.height = target_height;
                                window.geometry_x = target_geometry_x;
                                window.geometry_y = target_geometry_y;
                                let first_map = !window.has_committed_buffer;
                                window.has_committed_buffer = true;
                                // The headless window manager stacks a window
                                // when it maps, not when its role is created.
                                if first_map && self.headless_host {
                                    self.window_tree.bring_to_front(wid);
                                }
                                // Placement ≠ sizing: center client-constrained
                                // surfaces in the output (flower/smoke 200×200)
                                // once, when they map. Later commits must not
                                // undo a compositor or user move.
                                if first_map
                                    && window.size_authority.is_client()
                                    && !self.headless_host
                                {
                                    let (ow, oh) = self
                                        .outputs
                                        .get(self.primary_output)
                                        .map(|o| (o.width as i32, o.height as i32))
                                        .unwrap_or((0, 0));
                                    crate::core::window::apply_placement(
                                        &mut window,
                                        crate::core::window::PlacementPolicy::Center,
                                        ow,
                                        oh,
                                    );
                                }
                                for tl in self.xdg.toplevels.values_mut() {
                                    if tl.surface_id == id {
                                        tl.width = target_width.max(0) as u32;
                                        tl.height = target_height.max(0) as u32;
                                        break;
                                    }
                                }
                            } else {
                                crate::wlog!(
                                    crate::util::logging::STATE,
                                    "SizeAuthority hold: window={} reason={} committed={}x{} expected_toplevel={:?} pending_serial={} tl_pending_serial={}",
                                    wid,
                                    decision.reason,
                                    target_width,
                                    target_height,
                                    expected_toplevel_size,
                                    xdg_pending_serial,
                                    toplevel_pending_serial
                                );
                            }
                        } else {
                            crate::wlog!(
                                crate::util::logging::STATE,
                                "Deferring host sync due to pending configure: window={} surf={} pending_serial={} last_acked_serial={} tl_pending_serial={} tl_last_acked_serial={} committed={}x{} expected_toplevel={:?}",
                                wid,
                                id,
                                xdg_pending_serial,
                                xdg_last_acked_serial,
                                toplevel_pending_serial,
                                toplevel_last_acked_serial,
                                surface.current.width,
                                surface.current.height,
                                expected_toplevel_size
                            );
                        }
                    }
                    if window.width != old_w || window.height != old_h {
                        size_changed = true;
                    }
                }
            }

            // Notify the platform when the committed surface size differs from
            // the window size the platform created.  Fullscreen-shell windows
            // are excluded: their size is dictated by the output, not the
            // client buffer.
            if should_sync_host_window_size && size_changed && !self.is_host_locked_window(wid) {
                if let Some(window) = self.get_window(wid) {
                    let window = window.read().unwrap();
                    if window.width > 0 && window.height > 0 {
                        self.pending_compositor_events.push(
                            crate::core::compositor::CompositorEvent::WindowSizeChanged {
                                window_id: wid,
                                width: window.width as u32,
                                height: window.height as u32,
                            },
                        );
                    }
                }
            }

            let buffer_id = surface.current.buffer_id.map(|id| id as u64);
            let committed_w = surface.current.width as i32;
            let committed_h = surface.current.height as i32;
            if direct_window_id.is_some() && committed_w > 0 && committed_h > 0 {
                if let Some(popup) = self.xdg.popups.values_mut().find(|p| p.surface_id == id) {
                    let (px, py, gw, gh) = popup.geometry;
                    if committed_w != gw || committed_h != gh {
                        popup.geometry = (px, py, committed_w, committed_h);
                        self.pending_compositor_events.push(
                            crate::core::compositor::CompositorEvent::PopupRepositioned {
                                window_id: popup.window_id,
                                x: px,
                                y: py,
                                width: committed_w.max(1) as u32,
                                height: committed_h.max(1) as u32,
                            },
                        );
                    }
                }
            }
            self.pending_compositor_events.push(
                crate::core::compositor::CompositorEvent::SurfaceCommitted {
                    client_id: client_id.clone(),
                    surface_id: id,
                    buffer_id,
                },
            );
        } else if layer_id.is_some() {
            let buffer_id = surface.current.buffer_id.map(|id| id as u64);
            self.pending_compositor_events.push(
                crate::core::compositor::CompositorEvent::LayerSurfaceCommitted {
                    client_id: client_id.clone(),
                    surface_id: id,
                    buffer_id,
                },
            );
        } else if is_cursor {
            let buffer_id = surface.current.buffer_id.map(|id| id as u64);
            self.pending_compositor_events.push(
                crate::core::compositor::CompositorEvent::CursorCommitted {
                    client_id: client_id.clone(),
                    surface_id: id,
                    buffer_id,
                    hotspot_x: self.seat.pointer.cursor_hotspot_x as i32,
                    hotspot_y: self.seat.pointer.cursor_hotspot_y as i32,
                },
            );
        }
    }

    /// Set subsurface sync mode
    pub fn set_subsurface_sync(&mut self, surface_id: u32, sync: bool) {
        if let Some(state) = self.subsurfaces.get_mut(&surface_id) {
            state.sync = sync;
        }
    }

    /// Place subsurface above sibling
    pub fn place_subsurface_above(&mut self, surface_id: u32, sibling_id: u32) {
        if let Some(state) = self.subsurfaces.get(&surface_id) {
            let parent_id = state.parent_id;
            if let Some(children) = self.subsurface_children.get_mut(&parent_id) {
                if let Some(sibling_pos) = children.iter().position(|&id| id == sibling_id) {
                    children.retain(|&id| id != surface_id);
                    let insert_pos = (sibling_pos + 1).min(children.len());
                    children.insert(insert_pos, surface_id);

                    for (i, &id) in children.iter().enumerate() {
                        if let Some(s) = self.subsurfaces.get_mut(&id) {
                            s.z_order = i as i32;
                        }
                    }
                }
            }
        }
    }

    /// Place subsurface below sibling
    pub fn place_subsurface_below(&mut self, surface_id: u32, sibling_id: u32) {
        if let Some(state) = self.subsurfaces.get(&surface_id) {
            let parent_id = state.parent_id;
            if let Some(children) = self.subsurface_children.get_mut(&parent_id) {
                if let Some(sibling_pos) = children.iter().position(|&id| id == sibling_id) {
                    children.retain(|&id| id != surface_id);
                    children.insert(sibling_pos, surface_id);

                    for (i, &id) in children.iter().enumerate() {
                        if let Some(s) = self.subsurfaces.get_mut(&id) {
                            s.z_order = i as i32;
                        }
                    }
                }
            }
        }
    }

    /// Get subsurface state
    pub fn get_subsurface(&self, surface_id: u32) -> Option<&SubsurfaceState> {
        self.subsurfaces.get(&surface_id)
    }

    /// Get children of a surface (subsurfaces)
    pub fn get_subsurface_children(&self, parent_id: u32) -> Option<&Vec<u32>> {
        self.subsurface_children.get(&parent_id)
    }

    /// Check if surface is a subsurface
    pub fn is_subsurface(&self, surface_id: u32) -> bool {
        self.subsurfaces.contains_key(&surface_id)
    }

    // =========================================================================
    // Buffer Management
    // =========================================================================

    /// Add a buffer
    pub fn add_buffer(&mut self, client_id: ClientId, buffer: crate::core::surface::Buffer) {
        let id = buffer.id;
        self.buffers
            .insert((client_id, id), Arc::new(RwLock::new(buffer)));
        tracing::debug!("Added buffer {}", id);
    }

    /// Get a buffer by ID
    pub fn get_buffer(
        &self,
        client_id: ClientId,
        id: u32,
    ) -> Option<Arc<RwLock<crate::core::surface::Buffer>>> {
        self.buffers.get(&(client_id, id)).cloned()
    }

    /// Release a buffer (notify client we are done with it)
    pub fn release_buffer(&mut self, client_id: ClientId, buffer_id: u32) {
        let key = (client_id.clone(), buffer_id);
        let mut retire_entry = false;
        if let Some(buffer) = self.buffers.get(&key) {
            let mut buffer = buffer.write().unwrap();
            buffer.release();
            retire_entry = buffer
                .resource
                .as_ref()
                .map(|res| !res.is_alive())
                .unwrap_or(true);
            tracing::debug!("Released buffer {}", buffer_id);
        }
        // Retire dead entries so repeated release attempts do not keep hitting
        // stale wl_buffer resources.
        if retire_entry {
            self.buffers.remove(&key);
        }
    }

    /// Remove a buffer
    pub fn remove_buffer(&mut self, client_id: ClientId, id: u32) {
        self.buffers.remove(&(client_id, id));
        tracing::debug!("Removed buffer {}", id);
    }
}
