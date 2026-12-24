//! Wayland Protocol Implementation
//!
//! This module organizes the various Wayland protocol implementations into
//! logical categories for better maintainability.

use smithay::reexports::wayland_server::Resource;

pub mod catalog;
pub mod cosmic;
pub mod experimental;
pub mod ext;
pub mod external;
pub mod host_im;
pub mod hyprland;
pub mod im_relay;
pub mod plasma;
pub mod protocol;
pub mod protocol_proofs;
pub mod river;
pub mod selection_proxy;
pub mod treeland;
pub mod wayland;
pub mod wl_shell;
pub mod wlr;
pub mod xdg;

impl smithay::wayland::buffer::BufferHandler for crate::core::state::CompositorState {
    fn buffer_destroyed(
        &mut self,
        buffer: &smithay::reexports::wayland_server::protocol::wl_buffer::WlBuffer,
    ) {
        // Protocol ids are recycled; a stale entry would hand the next buffer
        // with this id the old buffer's size, stride, and format.
        use smithay::reexports::wayland_server::Resource;
        if let Some(client) = buffer.client() {
            self.remove_buffer(client.id(), buffer.id().protocol_id());
        }
    }
}

impl smithay::wayland::shm::ShmHandler for crate::core::state::CompositorState {
    fn shm_state(&self) -> &smithay::wayland::shm::ShmState {
        self.smithay_runtime
            .shm
            .as_ref()
            .expect("smithay shm state must be initialized before dispatch")
    }
}

smithay::delegate_shm!(crate::core::state::CompositorState);

/// Smithay `BufferAccessError` name. Call sites keep Smithay's result.
pub(crate) fn shm_buffer_access_variant(
    err: &smithay::wayland::shm::BufferAccessError,
) -> &'static str {
    match err {
        smithay::wayland::shm::BufferAccessError::NotManaged => "NotManaged",
        smithay::wayland::shm::BufferAccessError::BadMap => "BadMap",
        smithay::wayland::shm::BufferAccessError::NotReadable => "NotReadable",
        smithay::wayland::shm::BufferAccessError::NotWritable => "NotWritable",
    }
}

fn opt_diag<T: std::fmt::Display>(value: Option<T>) -> String {
    match value {
        Some(value) => value.to_string(),
        None => "unavailable".to_string(),
    }
}

/// Log an SHM access failure. Missing fields stay `unavailable`.
/// Does not map the pool and does not turn the error into success.
pub(crate) fn log_shm_buffer_access_error(
    site: &'static str,
    buffer_id: u32,
    err: &smithay::wayland::shm::BufferAccessError,
    pool_size: Option<usize>,
    width: Option<i32>,
    height: Option<i32>,
    stride: Option<i32>,
    format: Option<u32>,
    fd_valid: Option<bool>,
) {
    let fd = match fd_valid {
        Some(true) => "valid",
        Some(false) => "invalid",
        None => "unavailable",
    };
    crate::wlog!(
        crate::util::logging::WAYLAND,
        "R6-SHM site={} buffer_id={} variant={} pool_size={} width={} height={} stride={} format={} fd={}",
        site,
        buffer_id,
        shm_buffer_access_variant(err),
        opt_diag(pool_size),
        opt_diag(width),
        opt_diag(height),
        opt_diag(stride),
        opt_diag(format),
        fd
    );
}

/// `F_GETFD` on a pool fd already held by Wawona. Not an mmap.
pub(crate) fn shm_pool_fd_valid(pool: &crate::core::state::ShmPool) -> bool {
    use wawona_portable_io::AsRawFd;
    #[cfg(unix)]
    {
        unsafe { libc::fcntl(pool.fd.as_raw_fd(), libc::F_GETFD) >= 0 }
    }
    #[cfg(not(unix))]
    {
        pool.fd.as_raw_fd() != 0 && pool.fd.as_raw_fd() != -1
    }
}

impl smithay::wayland::output::OutputHandler for crate::core::state::CompositorState {}

smithay::delegate_output!(crate::core::state::CompositorState);

impl smithay::wayland::compositor::CompositorHandler for crate::core::state::CompositorState {
    fn compositor_state(&mut self) -> &mut smithay::wayland::compositor::CompositorState {
        self.smithay_runtime
            .compositor
            .as_mut()
            .expect("smithay compositor state must be initialized before dispatch")
    }

    fn client_compositor_state<'a>(
        &self,
        client: &'a smithay::reexports::wayland_server::Client,
    ) -> &'a smithay::wayland::compositor::CompositorClientState {
        // Preferred path: every client accepted by the compositor's socket loop
        // carries a per-client CompositorClientState in its backend client data,
        // so each client gets isolated surface/subsurface cached state and the
        // borrow is naturally scoped to `client` (no unsafe lifetime extension).
        if let Some(data) = client.get_data::<crate::core::compositor::WawonaBackendClientData>() {
            return &data.compositor_state;
        }
        if let Some(data) = client.get_data::<crate::core::wayland::host_im::HostImClientData>() {
            return &data.compositor_state;
        }
        // Fallback for clients inserted without Wawona backend data (test
        // harnesses / legacy paths): a single process-lifetime shared instance.
        unsafe {
            // SAFETY: storage is owned by `self.smithay_runtime` which lives for
            // the compositor's lifetime; we only widen the borrow to match the
            // trait's `'a` shape.
            &*(&self.smithay_runtime.client_compositor_state
                as *const smithay::wayland::compositor::CompositorClientState)
        }
    }

    fn new_surface(
        &mut self,
        surface: &smithay::reexports::wayland_server::protocol::wl_surface::WlSurface,
    ) {
        let Some(client_id) = surface.client().map(|c| c.id()) else {
            return;
        };
        self.ensure_internal_surface_mapping(client_id, surface);
    }

    fn new_subsurface(
        &mut self,
        surface: &smithay::reexports::wayland_server::protocol::wl_surface::WlSurface,
        parent: &smithay::reexports::wayland_server::protocol::wl_surface::WlSurface,
    ) {
        let Some(client_id) = surface.client().map(|c| c.id()) else {
            return;
        };
        let surface_id = self.ensure_internal_surface_mapping(client_id.clone(), surface);
        let parent_id = self.ensure_internal_surface_mapping(client_id, parent);
        self.remove_subsurface(surface_id);
        self.add_subsurface(surface_id, parent_id);
    }

    fn commit(
        &mut self,
        surface: &smithay::reexports::wayland_server::protocol::wl_surface::WlSurface,
    ) {
        use smithay::wayland::compositor::{
            with_states, BufferAssignment, Damage, SurfaceAttributes,
        };
        use smithay::wayland::shm::with_buffer_contents;

        let Some(client_id) = surface.client().map(|c| c.id()) else {
            return;
        };
        let surface_id = self.ensure_internal_surface_mapping(client_id.clone(), surface);

        let attrs = with_states(surface, |states| {
            let mut cache_guard = states.cached_state.get::<SurfaceAttributes>();
            let attrs = cache_guard.current();
            (
                attrs.buffer.take(),
                attrs.buffer_delta.take(),
                attrs.buffer_scale,
                attrs.buffer_transform,
                attrs.input_region.clone(),
                attrs.opaque_region.clone(),
                std::mem::take(&mut attrs.damage),
                std::mem::take(&mut attrs.frame_callbacks),
            )
        });

        let (
            buffer_assignment,
            buffer_delta,
            buffer_scale,
            buffer_transform,
            input_region,
            opaque_region,
            damage,
            frame_callbacks,
        ) = attrs;

        if let Some(surface_ref) = self.get_surface(surface_id) {
            let mut surface_state = surface_ref.write().unwrap();

            surface_state.pending.scale = buffer_scale;
            surface_state.pending.transform = buffer_transform;
            if let Some(delta) = buffer_delta {
                surface_state.pending.offset = (delta.x, delta.y);
            }

            surface_state.pending.input_region = input_region.map(|region| {
                region
                    .rects
                    .into_iter()
                    .filter_map(|(kind, rect)| {
                        matches!(kind, smithay::wayland::compositor::RectangleKind::Add).then_some(
                            crate::core::surface::damage::DamageRegion::new(
                                rect.loc.x,
                                rect.loc.y,
                                rect.size.w,
                                rect.size.h,
                            ),
                        )
                    })
                    .collect()
            });

            surface_state.pending.opaque_region = opaque_region.map(|region| {
                region
                    .rects
                    .into_iter()
                    .filter_map(|(kind, rect)| {
                        matches!(kind, smithay::wayland::compositor::RectangleKind::Add).then_some(
                            crate::core::surface::damage::DamageRegion::new(
                                rect.loc.x,
                                rect.loc.y,
                                rect.size.w,
                                rect.size.h,
                            ),
                        )
                    })
                    .collect()
            });
            surface_state.pending.opaque = surface_state.pending.opaque_region.is_some();

            for item in damage {
                match item {
                    Damage::Surface(rect) => surface_state.pending.damage.push(
                        crate::core::surface::damage::DamageRegion::new(
                            rect.loc.x,
                            rect.loc.y,
                            rect.size.w,
                            rect.size.h,
                        ),
                    ),
                    Damage::Buffer(rect) => surface_state.pending.buffer_damage.push(
                        crate::core::surface::damage::DamageRegion::new(
                            rect.loc.x,
                            rect.loc.y,
                            rect.size.w,
                            rect.size.h,
                        ),
                    ),
                }
            }

            if let Some(assignment) = buffer_assignment {
                match assignment {
                    BufferAssignment::Removed => {
                        surface_state.pending.buffer = crate::core::surface::BufferType::None;
                        surface_state.pending.buffer_id = None;
                    }
                    BufferAssignment::NewBuffer(buffer_resource) => {
                        let buffer_id = buffer_resource.id().protocol_id();
                        surface_state.pending.buffer_id = Some(buffer_id);

                        let known = self.get_buffer(client_id.clone(), buffer_id).filter(|b| {
                            b.read()
                                .unwrap()
                                .resource
                                .as_ref()
                                .is_none_or(|res| res == &buffer_resource)
                        });
                        if let Some(buffer_ref) = known {
                            let mut buf = buffer_ref.write().unwrap();
                            buf.released = false;
                            buf.resource = Some(buffer_resource.clone());
                            surface_state.pending.buffer = buf.buffer_type.clone();
                            if matches!(
                                surface_state.pending.buffer,
                                crate::core::surface::BufferType::Native(_)
                            ) {
                                eprintln!(
                                    "R6-TXN site=darwin-buffer state=COMMITTED id={buffer_id}"
                                );
                            }
                        } else {
                            // Geometry is logged before the guarded read so a
                            // Smithay BadMap (SIGBUS) still records pool size
                            // and dimensions. The fd stays inside Smithay.
                            let contents = with_buffer_contents(
                                &buffer_resource,
                                |ptr, len, data| {
                                    let format =
                                        crate::core::surface::buffer::wl_shm_format_to_legacy_u32(
                                            data.format,
                                        );
                                    crate::wlog!(
                                    crate::util::logging::WAYLAND,
                                    "R6-SHM site=commit-contents buffer_id={} pool_size={} width={} height={} stride={} format={} offset={} fd=unavailable",
                                    buffer_id,
                                    len,
                                    data.width,
                                    data.height,
                                    data.stride,
                                    format,
                                    data.offset
                                );
                                    // Touch the buffer's last byte so a pool truncated
                                    // after creation faults here, inside Smithay's
                                    // SIGBUS guard, which posts wl_shm.invalid_fd.
                                    if let Some(last) = crate::core::surface::buffer::shm_last_byte(
                                        data.offset,
                                        data.stride,
                                        data.height,
                                    )
                                    .filter(|&last| last < len)
                                    {
                                        // SAFETY: `last < len` keeps the read inside the
                                        // pool mapping Smithay holds for this closure.
                                        std::hint::black_box(unsafe {
                                            std::ptr::read_volatile(ptr.add(last))
                                        });
                                    }
                                    (data.width, data.height, data.stride, data.offset, format)
                                },
                            );
                            match contents {
                                Ok((width, height, stride, offset, format)) => {
                                    let shm = crate::core::surface::buffer::ShmBufferData {
                                        width,
                                        height,
                                        stride,
                                        format,
                                        offset,
                                        pool_id: 0,
                                    };
                                    self.add_buffer(
                                        client_id.clone(),
                                        crate::core::surface::Buffer::new(
                                            buffer_id,
                                            crate::core::surface::BufferType::Shm(shm.clone()),
                                            Some(buffer_resource.clone()),
                                        ),
                                    );
                                    surface_state.pending.buffer =
                                        crate::core::surface::BufferType::Shm(shm);
                                }
                                Err(err) => {
                                    log_shm_buffer_access_error(
                                        "commit", buffer_id, &err, None, None, None, None, None,
                                        None,
                                    );
                                    surface_state.pending.buffer =
                                        crate::core::surface::BufferType::None;
                                }
                            }
                        }

                        if let Some((w, h)) = surface_state.pending.buffer.dimensions() {
                            surface_state.pending.width = w;
                            surface_state.pending.height = h;
                        }
                    }
                }
            }
        }

        for callback in frame_callbacks {
            self.queue_frame_callback(surface_id, callback);
        }

        self.sync_xdg_window_geometry_from_surface(surface, surface_id);
        self.sync_xdg_size_limits_from_surface(surface, surface_id);
        self.handle_surface_commit(surface_id);
        // Smithay's xdg post-commit hook has already copied the acked
        // decoration mode into current state.
        self.commit_decoration_mode(surface);
        self.commit_layer_surface(surface, surface_id);
        self.configure_parentless_popup_on_commit(surface);
    }

    fn destroyed(
        &mut self,
        surface: &smithay::reexports::wayland_server::protocol::wl_surface::WlSurface,
    ) {
        let Some(client_id) = surface.client().map(|c| c.id()) else {
            return;
        };
        let protocol_id = surface.id().protocol_id();
        if let Some(surface_id) = self
            .protocol_to_internal_surface
            .remove(&(client_id, protocol_id))
        {
            self.remove_surface(surface_id);
        }
    }
}

// `delegate_compositor!` minus `wl_surface`, which runs through
// `xdg::surface_validation` before reaching Smithay.
smithay::reexports::wayland_server::delegate_global_dispatch!(crate::core::state::CompositorState: [
    smithay::reexports::wayland_server::protocol::wl_compositor::WlCompositor: ()
] => smithay::wayland::compositor::CompositorState);
smithay::reexports::wayland_server::delegate_global_dispatch!(crate::core::state::CompositorState: [
    smithay::reexports::wayland_server::protocol::wl_subcompositor::WlSubcompositor: ()
] => smithay::wayland::compositor::CompositorState);
smithay::reexports::wayland_server::delegate_dispatch!(crate::core::state::CompositorState: [
    smithay::reexports::wayland_server::protocol::wl_compositor::WlCompositor: ()
] => smithay::wayland::compositor::CompositorState);
smithay::reexports::wayland_server::delegate_dispatch!(crate::core::state::CompositorState: [
    smithay::reexports::wayland_server::protocol::wl_region::WlRegion: smithay::wayland::compositor::RegionUserData
] => smithay::wayland::compositor::CompositorState);
smithay::reexports::wayland_server::delegate_dispatch!(crate::core::state::CompositorState: [
    smithay::reexports::wayland_server::protocol::wl_callback::WlCallback: ()
] => smithay::wayland::compositor::CompositorState);
smithay::reexports::wayland_server::delegate_dispatch!(crate::core::state::CompositorState: [
    smithay::reexports::wayland_server::protocol::wl_subcompositor::WlSubcompositor: ()
] => smithay::wayland::compositor::CompositorState);
impl smithay::input::SeatHandler for crate::core::state::CompositorState {
    type KeyboardFocus = smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
    type PointerFocus = smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
    type TouchFocus = smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;

    fn seat_state(&mut self) -> &mut smithay::input::SeatState<Self> {
        self.smithay_runtime
            .seat_state
            .as_mut()
            .expect("smithay seat state must be initialized before dispatch")
    }

    fn cursor_image(
        &mut self,
        seat: &smithay::input::Seat<Self>,
        image: smithay::input::pointer::CursorImageStatus,
    ) {
        crate::core::wayland::wayland::input::pointer::on_cursor_image(self, seat, image);
    }

    fn focus_changed(
        &mut self,
        seat: &smithay::input::Seat<Self>,
        focused: Option<&smithay::reexports::wayland_server::protocol::wl_surface::WlSurface>,
    ) {
        // Clipboard focus tracks keyboard. Smithay KeyboardTarget also
        // sets text-input enter/leave on the same surface (not touch focus).
        // OSK waits for committed zwp_text_input_v3.enable after that enter.
        use smithay::reexports::wayland_server::Resource;
        let Some(dh) = self.smithay_runtime.display_handle.clone() else {
            return;
        };
        let client = focused.and_then(|surface| surface.client());
        self.ext
            .pointer_constraints
            .sync_activation(self.seat.pointer.focus);
        smithay::wayland::selection::data_device::set_data_device_focus(&dh, seat, client.clone());
        if self.smithay_runtime.primary_selection.is_some() {
            smithay::wayland::selection::primary_selection::set_primary_focus(&dh, seat, client);
        }
    }
}

impl smithay::wayland::selection::SelectionHandler for crate::core::state::CompositorState {
    type SelectionUserData = selection_proxy::SelectionOwner;

    /// A client set the clipboard (or primary) selection. Pull its text
    /// so the native platform layer can push it into NSPasteboard /
    /// UIPasteboard / ClipboardManager (see `ClipboardBridge`).
    fn new_selection(
        &mut self,
        ty: smithay::wayland::selection::SelectionTarget,
        source: Option<smithay::wayland::selection::SelectionSource>,
        _seat: smithay::input::Seat<Self>,
    ) {
        self.cancel_proxied_selection(ty);
        // The native pasteboard has one slot: only the clipboard feeds it.
        // Primary stays Wayland-internal (the request below reads the
        // clipboard selection, so bridging Primary would copy the wrong data).
        if ty != smithay::wayland::selection::SelectionTarget::Clipboard {
            return;
        }
        let Some(source) = source else {
            // Selection cleared client-side; nothing to push natively.
            return;
        };
        // Smithay calls new_selection before the seat selection is replaced.
        // Reading the seat here would see the previous owner, often the host
        // selection, and fail with ServerSideSelection.
        let source = source.clone();
        self.bridge_client_clipboard(&source.mime_types(), |mime, writer| {
            source.send(mime, writer);
            Ok(())
        });
    }

    /// A client requested to read a compositor-owned selection: either the
    /// native pasteboard content most recently pushed via
    /// `WWNCoreSetClipboardText`, or a selection proxied for an unfocused
    /// client (forwarded to its source).
    fn send_selection(
        &mut self,
        ty: smithay::wayland::selection::SelectionTarget,
        mime_type: String,
        fd: wawona_portable_io::OwnedFd,
        _seat: smithay::input::Seat<Self>,
        user_data: &Self::SelectionUserData,
    ) {
        if user_data.forward_request(mime_type, &fd) {
            return;
        }
        if ty != smithay::wayland::selection::SelectionTarget::Clipboard
            && ty != smithay::wayland::selection::SelectionTarget::Primary
        {
            return;
        }
        let text = self
            .clipboard_bridge
            .read()
            .ok()
            .and_then(|bridge| bridge.outgoing_to_client.clone());
        if let Some(text) = text {
            use std::io::Write;
            let mut file = std::fs::File::from(fd);
            let _ = file.write_all(text.as_bytes());
        }
    }
}

impl crate::core::state::CompositorState {
    /// Pull a client clipboard selection as text into `ClipboardBridge` so
    /// the native platform layer can push it into its pasteboard.
    /// `request` asks the client source to write `mime` into the fd.
    ///
    /// The actual read happens on a background thread: the request only
    /// queues a `send` to the client, which won't reach it until the
    /// compositor flushes/dispatches again, so blocking here would deadlock.
    pub(crate) fn bridge_client_clipboard(
        &self,
        mimes: &[String],
        request: impl FnOnce(String, wawona_portable_io::OwnedFd) -> Result<(), String>,
    ) {
        let mime = [
            "text/plain;charset=utf-8",
            "text/plain",
            "UTF8_STRING",
            "STRING",
        ]
        .into_iter()
        .find(|candidate| mimes.iter().any(|m| m == candidate))
        .map(str::to_string);
        let Some(mime) = mime else {
            tracing::warn!("Clipboard bridge: client offered no text mime");
            return;
        };

        let (reader, writer) = match wawona_portable_io::pipe() {
            Ok(fds) => fds,
            Err(err) => {
                tracing::warn!("Clipboard bridge: failed to create pipe: {err}");
                return;
            }
        };
        if let Err(err) = request(mime, writer) {
            tracing::warn!("Clipboard bridge: failed to request client selection: {err}");
            return;
        }

        let bridge = self.clipboard_bridge.clone();
        std::thread::Builder::new()
            .name("wwn-clipboard-read".into())
            .spawn(move || {
                let Ok(buf) = wawona_portable_io::read_transfer(reader, 8 * 1024 * 1024) else {
                    return;
                };
                if let Ok(text) = String::from_utf8(buf) {
                    if let Ok(mut bridge) = bridge.write() {
                        bridge.pending_from_client = Some(text);
                    }
                }
            })
            .ok();
    }
}

/// Decode percent-encoded URI path components (e.g. `%20` → ` `).
/// Minimal implementation sufficient for file:// URIs; does not handle
/// full RFC 3986 (query strings, fragments, etc.).
fn percent_decode(input: &str) -> String {
    let mut result = Vec::with_capacity(input.len());
    let bytes = input.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                result.push(hi << 4 | lo);
                i += 3;
                continue;
            }
        }
        result.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(result).unwrap_or_else(|_| input.to_string())
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

impl smithay::wayland::selection::data_device::ClientDndGrabHandler
    for crate::core::state::CompositorState
{
}

impl smithay::wayland::selection::data_device::ServerDndGrabHandler
    for crate::core::state::CompositorState
{
    fn accept(
        &mut self,
        mime_type: Option<String>,
        seat: smithay::input::Seat<Self>,
        generation: u64,
        client: wayland_server::backend::ClientId,
        offer_id: u32,
        serial: u32,
    ) {
        tracing::debug!(
            "DnD server: accept mime_type={:?}, seat={} generation={} offer={}",
            mime_type,
            seat.name(),
            generation,
            offer_id
        );
        if let Ok(mut bridge) = self.dnd_bridge.write() {
            let Some(offer) = bridge.offers.get_mut(&generation) else {
                return;
            };
            if !reply_matches_offer(offer, seat.name(), &client, offer_id) {
                return;
            }
            if serial == 0 {
                return;
            }
            if offer.enter_serial != 0 && offer.enter_serial != serial {
                return;
            }
            offer.enter_serial = serial;
            offer.offer_id = Some(offer_id);
            let accepted = mime_type.as_ref().is_some_and(|mime| {
                offer.mime_types.iter().any(|offered| offered == mime)
            });
            offer.accepted = Some(accepted);
            offer.accepted_mime = accepted.then(|| mime_type.clone()).flatten();
        }
    }

    fn action(
        &mut self,
        action: wayland_server::protocol::wl_data_device_manager::DndAction,
        seat: smithay::input::Seat<Self>,
        generation: u64,
        client: wayland_server::backend::ClientId,
        offer_id: u32,
    ) {
        tracing::debug!(
            "DnD server: action={:?}, seat={} generation={} offer={}",
            action,
            seat.name(),
            generation,
            offer_id
        );
        if let Ok(mut bridge) = self.dnd_bridge.write() {
            let Some(offer) = bridge.offers.get_mut(&generation) else {
                return;
            };
            if !reply_matches_offer(offer, seat.name(), &client, offer_id) {
                return;
            }
            offer.offer_id = Some(offer_id);
            offer.action_copy =
                action == wayland_server::protocol::wl_data_device_manager::DndAction::Copy;
        }
    }

    fn dropped(&mut self, seat: smithay::input::Seat<Self>, generation: u64) {
        tracing::debug!(
            "DnD server: dropped, seat={} generation={}",
            seat.name(),
            generation
        );
    }

    fn cancelled(&mut self, seat: smithay::input::Seat<Self>, generation: u64) {
        tracing::debug!(
            "DnD server: cancelled, seat={} generation={}",
            seat.name(),
            generation
        );
        remove_dnd_offer(self, generation);
    }

    fn offer_destroyed(
        &mut self,
        generation: u64,
        client: wayland_server::backend::ClientId,
        offer_id: u32,
    ) {
        tracing::debug!(
            "DnD server: offer destroyed generation={} offer={}",
            generation,
            offer_id
        );
        if let Ok(mut bridge) = self.dnd_bridge.write() {
            let Some(offer) = bridge.offers.get(&generation) else {
                return;
            };
            if offer.client.as_deref() != Some(client_key(&client).as_str()) {
                return;
            }
            if offer.offer_id.is_some_and(|bound| bound != offer_id) {
                return;
            }
        }
        remove_dnd_offer(self, generation);
    }

    fn send(
        &mut self,
        mime_type: String,
        fd: wawona_portable_io::OwnedFd,
        seat: smithay::input::Seat<Self>,
        generation: u64,
    ) {
        tracing::debug!(
            "DnD server: send requested for mime_type={} generation={}",
            mime_type,
            generation
        );

        let snapshot = self.dnd_bridge.read().ok().and_then(|bridge| {
            bridge.offers.get(&generation).map(|offer| {
                (
                    offer.payload.clone(),
                    offer.mime_types.clone(),
                    offer.payload_kind,
                    offer.seat.is_empty() || offer.seat == seat.name(),
                )
            })
        });
        let Some((bridge_data, offered, payload_kind, seat_ok)) = snapshot else {
            tracing::warn!("DnD send: refused missing offer generation={generation}");
            return;
        };

        if !seat_ok {
            tracing::warn!("DnD send: refused offer for a different seat");
            return;
        }
        if !mime_was_offered(&offered, &mime_type) {
            tracing::warn!("DnD send: refused unoffered mime");
            return;
        }

        if let Some(data) = bridge_data {
            if data.len() > 1024 * 1024 {
                tracing::warn!("DnD send: refused oversized drop payload");
                return;
            }
            let Some(payload) = payload_for_mime(&data, payload_kind, &offered, &mime_type) else {
                return;
            };
            if payload.len() > 1024 * 1024 {
                tracing::warn!("DnD send: refused oversized drop payload");
                return;
            }
            if !reserve_send_worker() {
                tracing::warn!("DnD send: refused because the worker bound is full");
                return;
            }
            // Write on a worker so a stalled reader cannot block the compositor.
            let spawned = std::thread::Builder::new()
                .name("wwn-dnd-send".into())
                .spawn(move || {
                    struct WorkerGuard;
                    impl Drop for WorkerGuard {
                        fn drop(&mut self) {
                            DND_SEND_WORKERS.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
                        }
                    }
                    let _guard = WorkerGuard;
                    if let Err(err) = wawona_portable_io::write_all_deadline(
                        fd,
                        &payload,
                        std::time::Duration::from_millis(1500),
                    ) {
                        tracing::warn!("DnD send: failed to write to fd: {}", err);
                    }
                });
            if spawned.is_err() {
                DND_SEND_WORKERS.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
            }
        } else {
            tracing::warn!(
                "DnD send: no pending drop data available for mime={}",
                mime_type
            );
        }
    }

    fn finished(&mut self, seat: smithay::input::Seat<Self>, generation: u64) {
        tracing::debug!(
            "DnD server: finished, seat={} generation={}",
            seat.name(),
            generation
        );
        remove_dnd_offer(self, generation);
    }
}

static DND_SEND_WORKERS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
const DND_SEND_WORKER_LIMIT: usize = 4;

fn mime_was_offered(offered: &[String], requested: &str) -> bool {
    offered.iter().any(|mime| mime == requested)
}

fn client_key(client: &wayland_server::backend::ClientId) -> String {
    format!("{client:?}")
}

fn reply_matches_offer(
    offer: &crate::core::state::DndOffer,
    seat: &str,
    client: &wayland_server::backend::ClientId,
    offer_id: u32,
) -> bool {
    if !offer.seat.is_empty() && offer.seat != seat {
        return false;
    }
    if offer.client.as_deref() != Some(client_key(client).as_str()) {
        return false;
    }
    offer.offer_id.is_none_or(|bound| bound == offer_id)
}

fn remove_dnd_offer(state: &crate::core::state::CompositorState, generation: u64) {
    if let Ok(mut bridge) = state.dnd_bridge.write() {
        bridge.offers.remove(&generation);
        if bridge.active_generation == Some(generation) {
            bridge.active_generation = None;
        }
    }
}

fn reserve_send_worker() -> bool {
    loop {
        let current = DND_SEND_WORKERS.load(std::sync::atomic::Ordering::SeqCst);
        if current >= DND_SEND_WORKER_LIMIT {
            return false;
        }
        if DND_SEND_WORKERS
            .compare_exchange(
                current,
                current + 1,
                std::sync::atomic::Ordering::SeqCst,
                std::sync::atomic::Ordering::SeqCst,
            )
            .is_ok()
        {
            return true;
        }
    }
}

fn payload_for_mime(
    data: &str,
    kind: Option<crate::core::state::DndPayloadKind>,
    offered: &[String],
    requested: &str,
) -> Option<Vec<u8>> {
    if requested == "text/uri-list" {
        return Some(data.as_bytes().to_vec());
    }
    if requested.starts_with("text/plain") {
        let original_text = matches!(kind, Some(crate::core::state::DndPayloadKind::Text))
            || offered.iter().any(|mime| mime.starts_with("text/plain"));
        if original_text {
            return Some(data.as_bytes().to_vec());
        }
        if matches!(kind, Some(crate::core::state::DndPayloadKind::UriList))
            || offered.iter().any(|mime| mime == "text/uri-list")
        {
            let lines: Vec<String> = data
                .lines()
                .filter(|line| !line.is_empty())
                .map(|line| {
                    let trimmed = line.trim();
                    if let Some(path) = trimmed.strip_prefix("file://") {
                        percent_decode(path)
                    } else {
                        trimmed.to_string()
                    }
                })
                .collect();
            return Some(lines.join("\n").into_bytes());
        }
        return Some(data.as_bytes().to_vec());
    }
    if requested == "image/png" {
        if !offered.iter().any(|mime| mime == "image/png") {
            tracing::warn!("DnD send: refused file read for unoffered image");
            return None;
        }
        let uri = data.lines().next().unwrap_or("").trim();
        if let Some(path) = uri.strip_prefix("file://") {
            let decoded_path = percent_decode(path);
            return match std::fs::read(&decoded_path) {
                Ok(bytes) if bytes.len() <= 8 * 1024 * 1024 => Some(bytes),
                Ok(_) => None,
                Err(err) => {
                    tracing::warn!("DnD send: failed to read image at {}: {}", decoded_path, err);
                    None
                }
            };
        }
        return Some(data.as_bytes().to_vec());
    }
    Some(data.as_bytes().to_vec())
}

#[cfg(test)]
mod dnd_payload_tests {
    use super::payload_for_mime;
    use crate::core::state::DndPayloadKind;

    #[test]
    fn text_plain_keeps_original_bytes() {
        let text = "  keep\nlines  \nfile://literal\nα";
        let offered = vec![
            "text/plain;charset=utf-8".to_string(),
            "text/plain".to_string(),
        ];
        let bytes = payload_for_mime(
            text,
            Some(DndPayloadKind::Text),
            &offered,
            "text/plain;charset=utf-8",
        )
        .unwrap();
        assert_eq!(bytes, text.as_bytes());
    }

    #[test]
    fn uri_list_text_conversion_stays_separate() {
        let offered = vec!["text/uri-list".to_string()];
        let bytes = payload_for_mime(
            "file:///C:/tmp/a.txt\r\n",
            Some(DndPayloadKind::UriList),
            &offered,
            "text/plain",
        )
        .unwrap();
        assert_eq!(bytes, b"/C:/tmp/a.txt");
        let uri = payload_for_mime(
            "file:///C:/tmp/a.txt\r\n",
            Some(DndPayloadKind::UriList),
            &offered,
            "text/uri-list",
        )
        .unwrap();
        assert_eq!(uri, b"file:///C:/tmp/a.txt\r\n");
    }
}

impl smithay::wayland::selection::data_device::DataDeviceHandler
    for crate::core::state::CompositorState
{
    fn data_device_state(&self) -> &smithay::wayland::selection::data_device::DataDeviceState {
        self.smithay_runtime
            .data_device
            .as_ref()
            .expect("smithay data device state must be initialized before dispatch")
    }
}

impl smithay::wayland::selection::primary_selection::PrimarySelectionHandler
    for crate::core::state::CompositorState
{
    fn primary_selection_state(
        &self,
    ) -> &smithay::wayland::selection::primary_selection::PrimarySelectionState {
        self.smithay_runtime
            .primary_selection
            .as_ref()
            .expect("smithay primary selection used before init")
    }
}

smithay::delegate_seat!(crate::core::state::CompositorState);
// Expanded `delegate_data_device!` / `delegate_primary_selection!`: the
// devices and sources dispatch through `selection_proxy`.
smithay::reexports::wayland_server::delegate_global_dispatch!(crate::core::state::CompositorState: [
    smithay::reexports::wayland_server::protocol::wl_data_device_manager::WlDataDeviceManager: ()
] => smithay::wayland::selection::data_device::DataDeviceState);
smithay::reexports::wayland_server::delegate_dispatch!(crate::core::state::CompositorState: [
    smithay::reexports::wayland_server::protocol::wl_data_device_manager::WlDataDeviceManager: ()
] => smithay::wayland::selection::data_device::DataDeviceState);
smithay::reexports::wayland_server::delegate_global_dispatch!(crate::core::state::CompositorState: [
    smithay::reexports::wayland_protocols::wp::primary_selection::zv1::server::zwp_primary_selection_device_manager_v1::ZwpPrimarySelectionDeviceManagerV1: smithay::wayland::selection::primary_selection::PrimaryDeviceManagerGlobalData
] => smithay::wayland::selection::primary_selection::PrimarySelectionState);
smithay::reexports::wayland_server::delegate_dispatch!(crate::core::state::CompositorState: [
    smithay::reexports::wayland_protocols::wp::primary_selection::zv1::server::zwp_primary_selection_device_manager_v1::ZwpPrimarySelectionDeviceManagerV1: ()
] => smithay::wayland::selection::primary_selection::PrimarySelectionState);
// `delegate_xdg_shell!` minus `xdg_wm_base`, `xdg_positioner`, `xdg_surface`,
// `xdg_popup`, and `xdg_toplevel` requests, which run through
// `xdg::surface_validation` before reaching Smithay.
smithay::reexports::wayland_server::delegate_global_dispatch!(crate::core::state::CompositorState: [
    smithay::reexports::wayland_protocols::xdg::shell::server::xdg_wm_base::XdgWmBase: ()
] => smithay::wayland::shell::xdg::XdgShellState);
// `delegate_xdg_decoration!` minus manager requests (orphan tracking in
// `xdg::surface_validation`).
smithay::reexports::wayland_server::delegate_global_dispatch!(crate::core::state::CompositorState: [
    smithay::reexports::wayland_protocols::xdg::decoration::zv1::server::zxdg_decoration_manager_v1::ZxdgDecorationManagerV1: smithay::wayland::shell::xdg::decoration::XdgDecorationManagerGlobalData
] => smithay::wayland::shell::xdg::decoration::XdgDecorationState);
// zxdg_toplevel_decoration_v1 requests run through surface_validation so
// destroy can defer the client-side switch until the next commit.
smithay::delegate_xdg_foreign!(crate::core::state::CompositorState);
smithay::delegate_xdg_activation!(crate::core::state::CompositorState);
smithay::delegate_xdg_dialog!(crate::core::state::CompositorState);
smithay::delegate_xdg_system_bell!(crate::core::state::CompositorState);
smithay::delegate_xdg_toplevel_icon!(crate::core::state::CompositorState);
smithay::delegate_xdg_toplevel_tag!(crate::core::state::CompositorState);
// Expanded `delegate_text_input_manager!` minus `zwp_text_input_v3`, which
// `im_relay` wraps to deactivate the IM when the active text input dies.
smithay::reexports::wayland_server::delegate_global_dispatch!(crate::core::state::CompositorState: [
    smithay::reexports::wayland_protocols::wp::text_input::zv3::server::zwp_text_input_manager_v3::ZwpTextInputManagerV3: ()
] => smithay::wayland::text_input::TextInputManagerState);
smithay::reexports::wayland_server::delegate_dispatch!(crate::core::state::CompositorState: [
    smithay::reexports::wayland_protocols::wp::text_input::zv3::server::zwp_text_input_manager_v3::ZwpTextInputManagerV3: ()
] => smithay::wayland::text_input::TextInputManagerState);
// Expanded `delegate_input_method_manager!` minus the manager `Dispatch`:
// `im_relay` routes external `get_input_method` through the host stand-in.
smithay::reexports::wayland_server::delegate_global_dispatch!(crate::core::state::CompositorState: [
    smithay::reexports::wayland_protocols_misc::zwp_input_method_v2::server::zwp_input_method_manager_v2::ZwpInputMethodManagerV2:
    smithay::wayland::input_method::InputMethodManagerGlobalData
] => smithay::wayland::input_method::InputMethodManagerState);
smithay::reexports::wayland_server::delegate_dispatch!(crate::core::state::CompositorState: [
    smithay::reexports::wayland_protocols_misc::zwp_input_method_v2::server::zwp_input_method_v2::ZwpInputMethodV2:
    smithay::wayland::input_method::InputMethodUserData<crate::core::state::CompositorState>
] => smithay::wayland::input_method::InputMethodManagerState);
smithay::reexports::wayland_server::delegate_dispatch!(crate::core::state::CompositorState: [
    smithay::reexports::wayland_protocols_misc::zwp_input_method_v2::server::zwp_input_method_keyboard_grab_v2::ZwpInputMethodKeyboardGrabV2:
    smithay::wayland::input_method::InputMethodKeyboardUserData<crate::core::state::CompositorState>
] => smithay::wayland::input_method::InputMethodManagerState);
smithay::reexports::wayland_server::delegate_dispatch!(crate::core::state::CompositorState: [
    smithay::reexports::wayland_protocols_misc::zwp_input_method_v2::server::zwp_input_popup_surface_v2::ZwpInputPopupSurfaceV2:
    smithay::wayland::input_method::InputMethodPopupSurfaceUserData
] => smithay::wayland::input_method::InputMethodManagerState);
smithay::delegate_virtual_keyboard_manager!(crate::core::state::CompositorState);

impl smithay::wayland::input_method::InputMethodHandler for crate::core::state::CompositorState {
    fn new_popup(&mut self, _surface: smithay::wayland::input_method::PopupSurface) {}

    fn dismiss_popup(&mut self, _surface: smithay::wayland::input_method::PopupSurface) {}

    fn popup_repositioned(&mut self, _surface: smithay::wayland::input_method::PopupSurface) {}

    fn parent_geometry(
        &self,
        _parent: &smithay::reexports::wayland_server::protocol::wl_surface::WlSurface,
    ) -> smithay::utils::Rectangle<i32, smithay::utils::Logical> {
        smithay::utils::Rectangle::default()
    }
}

pub mod smithay_runtime {
    //! Runtime Smithay protocol ownership boundary.
    //!
    //! This module owns the runtime state objects that register Smithay-backed
    //! globals used by Wawona. The canonical interface map is retained for CI
    //! contract checks.

    use wayland_server::DisplayHandle;

    use crate::core::state::CompositorState;

    /// Protocol-to-module mapping used by coverage checks.
    #[derive(Debug, Clone, Copy)]
    pub struct SmithayRuntimeBinding {
        pub interface: &'static str,
        pub module_path: &'static str,
    }

    /// Canonical Smithay runtime targets.
    pub const SMITHAY_RUNTIME_BINDINGS: &[SmithayRuntimeBinding] = &[
        SmithayRuntimeBinding {
            interface: "wl_compositor",
            module_path: "smithay::wayland::compositor",
        },
        SmithayRuntimeBinding {
            interface: "wl_subcompositor",
            module_path: "smithay::wayland::compositor",
        },
        SmithayRuntimeBinding {
            interface: "wl_shm",
            module_path: "smithay::wayland::shm",
        },
        SmithayRuntimeBinding {
            interface: "wl_seat",
            module_path: "smithay::wayland::seat",
        },
        SmithayRuntimeBinding {
            interface: "wl_output",
            module_path: "smithay::wayland::output",
        },
        SmithayRuntimeBinding {
            interface: "zxdg_output_manager_v1",
            module_path: "smithay::wayland::output",
        },
        SmithayRuntimeBinding {
            interface: "wl_data_device_manager",
            module_path: "smithay::wayland::selection::data_device",
        },
        SmithayRuntimeBinding {
            interface: "wl_fixes",
            module_path: "crate::core::wayland::ext::wl_fixes (smithay 0.7 has no fixes module)",
        },
        SmithayRuntimeBinding {
            interface: "xdg_wm_base",
            module_path: "smithay::wayland::shell::xdg",
        },
        SmithayRuntimeBinding {
            interface: "xdg_wm_dialog_v1",
            module_path: "smithay::wayland::shell::xdg::dialog",
        },
        SmithayRuntimeBinding {
            interface: "zwlr_layer_shell_v1",
            module_path: "smithay::wayland::shell::wlr_layer",
        },
        SmithayRuntimeBinding {
            interface: "zwlr_screencopy_manager_v1",
            module_path: "smithay::wayland::image_copy_capture (wlr equivalent)",
        },
        SmithayRuntimeBinding {
            interface: "zwlr_export_dmabuf_manager_v1",
            module_path: "smithay::wayland::dmabuf export path",
        },
        SmithayRuntimeBinding {
            interface: "zwlr_virtual_pointer_manager_v1",
            module_path: "smithay::wayland::virtual_pointer",
        },
        SmithayRuntimeBinding {
            interface: "zxdg_toplevel_decoration_v1",
            module_path: "smithay::wayland::shell::xdg::decoration",
        },
        SmithayRuntimeBinding {
            interface: "xdg_activation_v1",
            module_path: "smithay::wayland::xdg_activation",
        },
        SmithayRuntimeBinding {
            interface: "zxdg_exporter_v2",
            module_path: "smithay::wayland::xdg_foreign",
        },
        SmithayRuntimeBinding {
            interface: "zxdg_importer_v2",
            module_path: "smithay::wayland::xdg_foreign",
        },
        SmithayRuntimeBinding {
            interface: "xdg_system_bell_v1",
            module_path: "smithay::wayland::xdg_system_bell",
        },
        SmithayRuntimeBinding {
            interface: "xdg_toplevel_icon_v1",
            module_path: "smithay::wayland::xdg_toplevel_icon",
        },
        SmithayRuntimeBinding {
            interface: "xdg_toplevel_tag_manager_v1",
            module_path: "smithay::wayland::xdg_toplevel_tag",
        },
        SmithayRuntimeBinding {
            interface: "zwp_linux_dmabuf_v1",
            module_path: "smithay::wayland::dmabuf",
        },
        SmithayRuntimeBinding {
            interface: "wp_presentation",
            module_path: "smithay::wayland::presentation",
        },
        SmithayRuntimeBinding {
            interface: "ext_foreign_toplevel_list_v1",
            module_path: "smithay::wayland::foreign_toplevel_list",
        },
        SmithayRuntimeBinding {
            interface: "wp_cursor_shape_manager_v1",
            module_path: "smithay::wayland::cursor_shape",
        },
        SmithayRuntimeBinding {
            interface: "zwp_pointer_constraints_v1",
            module_path: "smithay::wayland::pointer_constraints",
        },
        SmithayRuntimeBinding {
            interface: "zwp_pointer_gestures_v1",
            module_path: "smithay::wayland::pointer_gestures",
        },
        SmithayRuntimeBinding {
            interface: "zwp_relative_pointer_manager_v1",
            module_path: "smithay::wayland::relative_pointer",
        },
        SmithayRuntimeBinding {
            interface: "zwp_tablet_manager_v2",
            module_path: "smithay::wayland::tablet_manager",
        },
        SmithayRuntimeBinding {
            interface: "zwp_text_input_manager_v3",
            module_path: "smithay::wayland::text_input",
        },
        SmithayRuntimeBinding {
            interface: "zwp_input_method_manager_v2",
            module_path: "smithay::wayland::input_method",
        },
        SmithayRuntimeBinding {
            interface: "zwp_virtual_keyboard_manager_v1",
            module_path: "smithay::wayland::virtual_keyboard",
        },
        SmithayRuntimeBinding {
            interface: "zwlr_data_control_manager_v1",
            module_path: "smithay::wayland::selection::wlr_data_control",
        },
        SmithayRuntimeBinding {
            interface: "ext_data_control_manager_v1",
            module_path: "smithay::wayland::selection::ext_data_control",
        },
        SmithayRuntimeBinding {
            interface: "zwp_primary_selection_device_manager_v1",
            module_path: "smithay::wayland::selection::primary_selection",
        },
        SmithayRuntimeBinding {
            interface: "wp_fractional_scale_manager_v1",
            module_path: "smithay::wayland::fractional_scale",
        },
        SmithayRuntimeBinding {
            interface: "wp_viewporter",
            module_path: "smithay::wayland::viewporter",
        },
        SmithayRuntimeBinding {
            interface: "wp_single_pixel_buffer_manager_v1",
            module_path: "smithay::wayland::single_pixel_buffer",
        },
        SmithayRuntimeBinding {
            interface: "wp_alpha_modifier_v1",
            module_path: "smithay::wayland::alpha_modifier",
        },
        SmithayRuntimeBinding {
            interface: "wp_content_type_manager_v1",
            module_path: "smithay::wayland::content_type",
        },
        SmithayRuntimeBinding {
            interface: "wp_commit_timing_manager_v1",
            module_path: "smithay::wayland::commit_timing",
        },
        SmithayRuntimeBinding {
            interface: "wp_fifo_manager_v1",
            module_path: "smithay::wayland::fifo",
        },
        SmithayRuntimeBinding {
            interface: "ext_background_effect_manager_v1",
            module_path: "smithay::wayland::background_effect",
        },
        SmithayRuntimeBinding {
            interface: "zwp_idle_inhibit_manager_v1",
            module_path: "smithay::wayland::idle_inhibit",
        },
        SmithayRuntimeBinding {
            interface: "zwp_keyboard_shortcuts_inhibit_manager_v1",
            module_path: "smithay::wayland::keyboard_shortcuts_inhibit",
        },
        SmithayRuntimeBinding {
            interface: "ext_idle_notifier_v1",
            module_path: "smithay::wayland::idle_notify",
        },
        SmithayRuntimeBinding {
            interface: "wp_security_context_manager_v1",
            module_path: "smithay::wayland::security_context",
        },
        SmithayRuntimeBinding {
            interface: "ext_session_lock_manager_v1",
            module_path: "smithay::wayland::session_lock",
        },
        SmithayRuntimeBinding {
            interface: "xwayland_shell_v1",
            module_path: "smithay::wayland::xwayland_shell",
        },
        SmithayRuntimeBinding {
            interface: "zwp_xwayland_keyboard_grab_manager_v1",
            module_path: "smithay::wayland::xwayland_keyboard_grab",
        },
        SmithayRuntimeBinding {
            interface: "wp_drm_lease_device_v1",
            module_path: "smithay::wayland::drm_lease",
        },
        SmithayRuntimeBinding {
            interface: "wp_linux_drm_syncobj_manager_v1",
            module_path: "smithay::wayland::drm_syncobj",
        },
    ];

    /// Register Smithay-owned core + shell runtime globals.
    pub fn register_core_shell(state: &mut CompositorState, dh: &DisplayHandle) {
        if state.smithay_runtime.display_handle.is_none() {
            state.smithay_runtime.display_handle = Some(dh.clone());
        }
        if state.smithay_runtime.compositor.is_none() {
            state.smithay_runtime.compositor =
                Some(smithay::wayland::compositor::CompositorState::new_v6::<
                    CompositorState,
                >(dh));
        }
        if state.smithay_runtime.xdg_shell.is_none() {
            state.smithay_runtime.xdg_shell =
                Some(smithay::wayland::shell::xdg::XdgShellState::new::<
                    CompositorState,
                >(dh));
        }
        if state.smithay_runtime.shm.is_none() {
            state.smithay_runtime.shm = Some(
                smithay::wayland::shm::ShmState::new::<CompositorState>(dh, []),
            );
        }
        if state.smithay_runtime.output_manager.is_none() {
            state.smithay_runtime.output_manager = Some(
                smithay::wayland::output::OutputManagerState::new_with_xdg_output::<CompositorState>(
                    dh,
                ),
            );
        }
        if state.smithay_runtime.smithay_outputs.is_empty() {
            for output_state in &state.outputs {
                let output = smithay::output::Output::new(
                    output_state.name.clone(),
                    smithay::output::PhysicalProperties {
                        size: (
                            output_state.physical_width as i32,
                            output_state.physical_height as i32,
                        )
                            .into(),
                        subpixel: smithay::output::Subpixel::Unknown,
                        make: output_state.name.clone(),
                        model: output_state.name.clone(),
                    },
                );
                // Establish a current + preferred mode BEFORE exposing the
                // global. Without a current mode, smithay's Output sends
                // geometry/scale but never a wl_output.mode event, so clients
                // that require modes (notably weston's nested wayland-backend,
                // which reports "No valid modes found" and skips the output)
                // cannot create an output. wl_output.mode carries physical
                // pixels (logical * scale); refresh stays in mHz.
                let scale_int = if output_state.scale < 1.0 {
                    1
                } else {
                    output_state.scale.round() as i32
                };
                let mode = smithay::output::Mode {
                    size: (
                        (output_state.width as f32 * output_state.scale).round() as i32,
                        (output_state.height as f32 * output_state.scale).round() as i32,
                    )
                        .into(),
                    refresh: output_state.refresh as i32,
                };
                output.change_current_state(
                    Some(mode),
                    Some(smithay::utils::Transform::Normal),
                    Some(smithay::output::Scale::Integer(scale_int)),
                    None,
                );
                output.set_preferred(mode);
                let _ = output.create_global::<CompositorState>(dh);
                state.smithay_runtime.smithay_outputs.push(output);
            }
        }
        if state.smithay_runtime.seat_state.is_none() {
            let mut seat_state = smithay::input::SeatState::<CompositorState>::new();
            let mut seat = seat_state.new_wl_seat(dh, "seat0");
            // Smithay fetches these with thread-bound `insert_if_missing`.
            // Embedders start the compositor on one thread and dispatch or
            // inject input on another, which would split text-input and
            // input-method state into per-thread copies.
            seat.user_data().insert_if_missing_threadsafe(
                smithay::wayland::text_input::TextInputHandle::default,
            );
            seat.user_data().insert_if_missing_threadsafe(
                smithay::wayland::input_method::InputMethodHandle::default,
            );
            let _ = seat.add_pointer();
            let _ = seat.add_touch();
            // Keyboard capability is added on EVERY platform. Smithay is the
            // only seat. Keymap comes from HostKeymapBridge (phase 1 may be
            // MINIMAL_KEYMAP). Nested weston/niri still use XKB_CONFIG_ROOT.
            crate::core::input::xkb::ensure_xkb_data_root();
            let repeat_delay = state.keyboard_repeat_delay;
            let repeat_rate = state.keyboard_repeat_rate;
            let keymap = match crate::core::input::xkb::compile_seat_keymap() {
                Ok(text) => text,
                Err(fault) => {
                    tracing::error!(
                        "seat0: bundled keymap compile failed ({fault:?}); keyboard unavailable"
                    );
                    String::new()
                }
            };
            use smithay::input::keyboard::XkbConfig;
            let xkb_config = XkbConfig {
                rules: "evdev",
                model: "pc105",
                layout: crate::core::input::xkb::SEAT_LAYOUT_DEFAULT,
                variant: "",
                options: None,
            };
            let kbd = if keymap.is_empty() {
                Err(smithay::input::keyboard::Error::BadKeymap)
            } else {
                seat.add_keyboard(xkb_config, repeat_delay, repeat_rate)
            };
            // SeatHandler::seat_state() is used by set_keymap_from_string and
            // set_data_device_focus. Store before those calls. iOS launch
            // panicked with "smithay seat state must be initialized before
            // dispatch" when keymap ran against a still-None Option.
            state.smithay_runtime.seat_state = Some(seat_state);
            state.smithay_runtime.seat = Some(seat.clone());
            match kbd {
                Ok(handle) => {
                    if let Err(e) = handle.set_keymap_from_string(state, keymap) {
                        tracing::error!(
                            "seat0: bundled keymap install failed ({e:?}); \
                             removing keyboard (no silent default keymap)"
                        );
                        seat.remove_keyboard();
                    } else {
                        tracing::info!("xkb: seat using compiled bundle keymap");
                    }
                }
                Err(e) => {
                    tracing::error!(
                        "seat0: failed to add keyboard: {e:?}; \
                         keyboard input unavailable"
                    );
                }
            }
            // Eagerly create the seat's selection SeatData so wl_data_device
            // requests (notably Release) can never observe a seat without it.
            // Smithay 0.7 unwraps that user-data in the Release handler; a
            // missing entry panics dispatch and poisons compositor locks.
            smithay::wayland::selection::data_device::set_data_device_focus(dh, &seat, None);
        }
        if state.smithay_runtime.text_input.is_none() {
            state.smithay_runtime.text_input =
                Some(smithay::wayland::text_input::TextInputManagerState::new::<
                    CompositorState,
                >(dh));
        }
        if state.smithay_runtime.input_method.is_none() {
            let profile = state.protocol_profile;
            state.smithay_runtime.input_method = Some(
                smithay::wayland::input_method::InputMethodManagerState::new::<CompositorState, _>(
                    dh,
                    move |client| {
                        crate::core::wayland::host_im::is_trusted_input_method(client, profile)
                    },
                ),
            );
        }
        if crate::core::wayland::policy::allow_privileged_wlr(state.protocol_profile)
            && state.smithay_runtime.virtual_keyboard.is_none()
        {
            let profile = state.protocol_profile;
            state.smithay_runtime.virtual_keyboard = Some(
                smithay::wayland::virtual_keyboard::VirtualKeyboardManagerState::new::<
                    CompositorState,
                    _,
                >(dh, move |client| {
                    crate::core::wayland::host_im::is_trusted_virtual_keyboard(client, profile)
                }),
            );
        }
        if state.smithay_runtime.data_device.is_none() {
            state.smithay_runtime.data_device = Some(
                smithay::wayland::selection::data_device::DataDeviceState::new::<CompositorState>(
                    dh,
                ),
            );
        }
        if crate::core::wayland::policy::allow_privileged_wlr(state.protocol_profile)
            && state.smithay_runtime.primary_selection.is_none()
        {
            state.smithay_runtime.primary_selection = Some(
                smithay::wayland::selection::primary_selection::PrimarySelectionState::new::<
                    CompositorState,
                >(dh),
            );
        }
        state.smithay_runtime.core_shell_initialized = true;
    }

    /// Register Smithay-owned XDG desktop extension globals (desktop profile only).
    pub fn register_xdg_extensions(state: &mut CompositorState, dh: &DisplayHandle) {
        use crate::core::wayland::policy;

        if !policy::allow_desktop_extensions(state.protocol_profile) {
            return;
        }

        if state.smithay_runtime.xdg_decoration.is_none() {
            state.smithay_runtime.xdg_decoration = Some(
                smithay::wayland::shell::xdg::decoration::XdgDecorationState::new::<CompositorState>(
                    dh,
                ),
            );
        }
        if state.smithay_runtime.xdg_foreign.is_none() {
            state.smithay_runtime.xdg_foreign =
                Some(smithay::wayland::xdg_foreign::XdgForeignState::new::<
                    CompositorState,
                >(dh));
        }
        if state.smithay_runtime.xdg_activation.is_none() {
            state.smithay_runtime.xdg_activation =
                Some(smithay::wayland::xdg_activation::XdgActivationState::new::<
                    CompositorState,
                >(dh));
        }
        if state.smithay_runtime.xdg_dialog.is_none() {
            state.smithay_runtime.xdg_dialog =
                Some(smithay::wayland::shell::xdg::dialog::XdgDialogState::new::<
                    CompositorState,
                >(dh));
        }
        if state.smithay_runtime.xdg_system_bell.is_none() {
            state.smithay_runtime.xdg_system_bell = Some(
                smithay::wayland::xdg_system_bell::XdgSystemBellState::new::<CompositorState>(dh),
            );
        }
        if state.smithay_runtime.xdg_toplevel_icon.is_none() {
            state.smithay_runtime.xdg_toplevel_icon = Some(
                smithay::wayland::xdg_toplevel_icon::XdgToplevelIconManager::new::<CompositorState>(
                    dh,
                ),
            );
        }
        if state.smithay_runtime.xdg_toplevel_tag.is_none() {
            state.smithay_runtime.xdg_toplevel_tag = Some(
                smithay::wayland::xdg_toplevel_tag::XdgToplevelTagManager::new::<CompositorState>(
                    dh,
                ),
            );
        }
    }

    /// Mark extension/wlr registration boundary as runtime initialized.
    pub fn register_extensions_wlr(state: &mut CompositorState) {
        state.smithay_runtime.extension_wlr_initialized = true;
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn core_shell_runtime_set_has_required_interfaces() {
            let required = [
                "wl_compositor",
                "wl_subcompositor",
                "wl_shm",
                "wl_seat",
                "wl_output",
                "zxdg_output_manager_v1",
                "wl_data_device_manager",
                "wl_fixes",
                "xdg_wm_base",
                "xdg_wm_dialog_v1",
                "zxdg_toplevel_decoration_v1",
            ];
            for iface in required {
                assert!(
                    SMITHAY_RUNTIME_BINDINGS
                        .iter()
                        .any(|entry| entry.interface == iface),
                    "missing core/shell runtime binding for {iface}"
                );
            }
        }

        #[test]
        fn extension_runtime_set_has_required_interfaces() {
            let required = [
                "zwp_linux_dmabuf_v1",
                "wp_presentation",
                "ext_data_control_manager_v1",
                "zwlr_data_control_manager_v1",
                "wp_fractional_scale_manager_v1",
                "wp_viewporter",
                "wp_content_type_manager_v1",
                "zwp_idle_inhibit_manager_v1",
                "wp_security_context_manager_v1",
                "ext_session_lock_manager_v1",
            ];
            for iface in required {
                assert!(
                    SMITHAY_RUNTIME_BINDINGS
                        .iter()
                        .any(|entry| entry.interface == iface),
                    "missing extension runtime binding for {iface}"
                );
            }
        }
    }
}

// Re-exports for common types if needed
pub use crate::core::state::CompositorState as CompositorData;
pub use crate::core::state::OutputState as OutputData;
pub use wayland::display::WawonaDisplay as WaylandDisplay;
// SeatData is in state.rs too
pub use crate::core::state::SeatState as SeatData;

pub mod presentation_time {
    pub use crate::core::wayland::ext::presentation_time::*;
}

/// Wayland protocol exposure policy and canonical manifest.
pub mod policy {
    /// Runtime protocol exposure profile.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum ProtocolProfile {
        /// Store-compliant local profile for Apple/Play distributions.
        StoreSafe,
        /// Store-compliant profile intended for remote-heavy workflows.
        StoreSafeRemote,
        /// Non-store desktop distribution profile.
        DesktopHost,
        /// Internal development profile (superset).
        FullDev,
    }

    impl ProtocolProfile {
        /// Parse profile name from string.
        pub fn from_str(raw: &str) -> Option<Self> {
            match raw {
                "store-safe" => Some(Self::StoreSafe),
                "store-safe-remote" => Some(Self::StoreSafeRemote),
                "desktop-host" => Some(Self::DesktopHost),
                "full-dev" => Some(Self::FullDev),
                _ => None,
            }
        }

        /// Stable profile identifier.
        pub fn as_str(self) -> &'static str {
            match self {
                Self::StoreSafe => "store-safe",
                Self::StoreSafeRemote => "store-safe-remote",
                Self::DesktopHost => "desktop-host",
                Self::FullDev => "full-dev",
            }
        }
    }

    impl Default for ProtocolProfile {
        fn default() -> Self {
            if cfg!(feature = "profile-store-safe-remote") {
                Self::StoreSafeRemote
            } else if cfg!(feature = "profile-store-safe") {
                Self::StoreSafe
            } else if cfg!(feature = "profile-full-dev") {
                Self::FullDev
            } else {
                // Keep desktop host as baseline for developer builds.
                Self::DesktopHost
            }
        }
    }

    /// Policy category for a protocol.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum ExposureClass {
        StoreSafeCore,
        StoreSafeConditional,
        DesktopOnly,
        InternalOnly,
    }

    /// Canonical manifest entry.
    #[derive(Debug, Clone, Copy)]
    pub struct ProtocolManifestEntry {
        pub interface: &'static str,
        pub smithay_module: &'static str,
        pub exposure: ExposureClass,
        pub notes: &'static str,
    }

    /// Canonical protocol manifest used by compliance tooling and tests.
    pub const PROTOCOL_MANIFEST: &[ProtocolManifestEntry] = &[
        ProtocolManifestEntry {
            interface: "wl_compositor",
            smithay_module: "wayland::compositor",
            exposure: ExposureClass::StoreSafeCore,
            notes: "Core compositor object",
        },
        ProtocolManifestEntry {
            interface: "wl_shm",
            smithay_module: "wayland::shm",
            exposure: ExposureClass::StoreSafeCore,
            notes: "Core shared-memory buffers",
        },
        ProtocolManifestEntry {
            interface: "wl_output",
            smithay_module: "wayland::output",
            exposure: ExposureClass::StoreSafeCore,
            notes: "Core output advertising",
        },
        ProtocolManifestEntry {
            interface: "wl_seat",
            smithay_module: "wayland::seat",
            exposure: ExposureClass::StoreSafeCore,
            notes: "Core input seat",
        },
        ProtocolManifestEntry {
            interface: "xdg_wm_base",
            smithay_module: "wayland::shell::xdg",
            exposure: ExposureClass::StoreSafeCore,
            notes: "Baseline desktop shell role support",
        },
        ProtocolManifestEntry {
            interface: "zwlr_layer_shell_v1",
            smithay_module: "wayland::shell::wlr_layer",
            exposure: ExposureClass::StoreSafeConditional,
            notes: "Enable with explicit UX policy in store profiles",
        },
        ProtocolManifestEntry {
            interface: "zwlr_screencopy_manager_v1",
            smithay_module: "wayland::image_copy_capture / wlr equivalent",
            exposure: ExposureClass::DesktopOnly,
            notes: "Screen capture restricted from store-safe profiles",
        },
        ProtocolManifestEntry {
            interface: "zwlr_export_dmabuf_manager_v1",
            smithay_module: "wayland::dmabuf / export path",
            exposure: ExposureClass::DesktopOnly,
            notes: "Buffer export restricted from store-safe profiles",
        },
        ProtocolManifestEntry {
            interface: "zwlr_virtual_pointer_manager_v1",
            smithay_module: "wayland::virtual_pointer",
            exposure: ExposureClass::DesktopOnly,
            notes: "Synthetic input restricted from store-safe profiles",
        },
        ProtocolManifestEntry {
            interface: "zwp_virtual_keyboard_manager_v1",
            smithay_module: "wayland::virtual_keyboard",
            exposure: ExposureClass::DesktopOnly,
            notes: "Synthetic keyboard restricted from store-safe profiles",
        },
        ProtocolManifestEntry {
            interface: "zwlr_data_control_manager_v1",
            smithay_module: "wayland::selection::wlr_data_control",
            exposure: ExposureClass::DesktopOnly,
            notes: "Clipboard-manager class protocol",
        },
        ProtocolManifestEntry {
            interface: "ext_data_control_manager_v1",
            smithay_module: "wayland::selection::ext_data_control",
            exposure: ExposureClass::StoreSafeConditional,
            notes: "Allowed only with strict consent/data policy",
        },
        ProtocolManifestEntry {
            interface: "xwayland_shell_v1",
            smithay_module: "wayland::xwayland_shell",
            exposure: ExposureClass::DesktopOnly,
            notes: "Desktop/X11 interoperability only",
        },
        ProtocolManifestEntry {
            interface: "wp_drm_lease_device_v1",
            smithay_module: "wayland::drm_lease",
            exposure: ExposureClass::DesktopOnly,
            notes: "Linux DRM only",
        },
        ProtocolManifestEntry {
            interface: "wp_linux_drm_syncobj_manager_v1",
            smithay_module: "wayland::drm_syncobj",
            exposure: ExposureClass::DesktopOnly,
            notes: "Linux explicit sync object only",
        },
    ];

    /// Whether wlroots screencopy/export/virtual-input class protocols are allowed.
    pub fn allow_privileged_wlr(profile: ProtocolProfile) -> bool {
        matches!(
            profile,
            ProtocolProfile::DesktopHost | ProtocolProfile::FullDev
        )
    }

    /// Whether desktop-specific extension protocols are allowed.
    pub fn allow_desktop_extensions(profile: ProtocolProfile) -> bool {
        matches!(
            profile,
            ProtocolProfile::DesktopHost | ProtocolProfile::FullDev
        )
    }

    /// Whether KDE/Plasma non-smithay extension suite should be exposed.
    pub fn allow_plasma_extensions(profile: ProtocolProfile) -> bool {
        matches!(
            profile,
            ProtocolProfile::DesktopHost | ProtocolProfile::FullDev
        )
    }

    /// Resolve profile from env override if present.
    pub fn resolve_profile(default_profile: ProtocolProfile) -> ProtocolProfile {
        let raw = std::env::var("WAWONA_PROTOCOL_PROFILE").ok();
        raw.as_deref()
            .and_then(ProtocolProfile::from_str)
            .unwrap_or(default_profile)
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn test_privileged_wlr_policy() {
            assert!(!allow_privileged_wlr(ProtocolProfile::StoreSafe));
            assert!(!allow_privileged_wlr(ProtocolProfile::StoreSafeRemote));
            assert!(allow_privileged_wlr(ProtocolProfile::DesktopHost));
            assert!(allow_privileged_wlr(ProtocolProfile::FullDev));
        }

        #[test]
        fn test_manifest_has_core_interfaces() {
            let has_wl = PROTOCOL_MANIFEST
                .iter()
                .any(|e| e.interface == "wl_compositor");
            let has_xdg = PROTOCOL_MANIFEST
                .iter()
                .any(|e| e.interface == "xdg_wm_base");
            assert!(has_wl, "manifest must include wl_compositor");
            assert!(has_xdg, "manifest must include xdg_wm_base");
        }
    }
}
