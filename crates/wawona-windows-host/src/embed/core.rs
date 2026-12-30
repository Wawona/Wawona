//! The compositor core on its own thread. It owns one WawonaCore, composites
//! the shown toplevel with the desktop host's scene code, and hands copied
//! frames to the UI thread through the host's HostEvent frame type. It never
//! touches a window except to post one wake message to the presenter.
//!
//! Input from the presenter window arrives in a [Pending] queue. Each loop
//! turn routes it through this generation's [Router] and injects the result
//! with the desktop host's seat code ([crate::inject]). When the loop ends,
//! for close, restart, retirement or a destroyed parent, everything the
//! client still holds is released before the core stops.
//!
//! The desktop host's clipboard bridge ([crate::clipboard]) is synced on
//! every turn; its listener window lives on the UI thread (see presenter.rs).
//! IME text arrives through the same queue and is applied with the desktop
//! host's text-input code; the focused client's text field goes back to the
//! presenter ([TextField]), which places and opens its IME context.

use super::input::{Pending, Router, TextField};
use super::model::{Delivery, Message, Pacer, Scale, Session, SlotGuard, Toplevels, Unavailable};
use crate::frame::ShmFrame;
use crate::input::HostInput;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{
    MsgWaitForMultipleObjects, PeekMessageW, PostMessageW, MSG, PM_NOREMOVE, PM_QS_SENDMESSAGE,
    QS_SENDMESSAGE,
};

/// How long open waits for the core to bind its socket.
const START_TIMEOUT: Duration = Duration::from_secs(10);

/// UI to core.
pub(crate) enum Command {
    Place {
        width: u32,
        height: u32,
        scale: Scale,
    },
}

/// Posts the presenter's wake message. The window clears the target under the
/// same lock during WM_DESTROY, so a wake can never be posted to a destroyed
/// (or recycled) window handle.
#[derive(Clone)]
pub(crate) struct Waker {
    target: Arc<Mutex<isize>>,
    pending: Arc<AtomicBool>,
    message: u32,
    /// Frames the presenter has taken from the queue, for [Pacer].
    taken: Arc<AtomicU64>,
}

impl Waker {
    pub(crate) fn new(hwnd: isize, message: u32) -> Self {
        Self {
            target: Arc::new(Mutex::new(hwnd)),
            pending: Arc::new(AtomicBool::new(false)),
            message,
            taken: Arc::new(AtomicU64::new(0)),
        }
    }

    /// One wake is queued at a time; the presenter drains everything per wake.
    fn wake(&self) {
        if self.pending.swap(true, Ordering::AcqRel) {
            return;
        }
        let Ok(guard) = self.target.lock() else {
            return;
        };
        if *guard == 0 {
            return;
        }
        // SAFETY: the target is a live window: WM_DESTROY clears it under this lock first.
        let posted = unsafe {
            PostMessageW(
                Some(HWND(*guard as *mut core::ffi::c_void)),
                self.message,
                WPARAM(0),
                LPARAM(0),
            )
        };
        if posted.is_err() {
            self.pending.store(false, Ordering::Release);
        }
    }

    /// Called by the presenter before it drains.
    pub(crate) fn rearm(&self) {
        self.pending.store(false, Ordering::Release);
    }

    /// Called by the presenter once it has drawn what it drained: it took
    /// `frames` frames, including superseded ones.
    pub(crate) fn took(&self, frames: u64) {
        if frames > 0 {
            self.taken.fetch_add(frames, Ordering::AcqRel);
        }
    }

    fn taken(&self) -> u64 {
        self.taken.load(Ordering::Acquire)
    }

    /// Called by the presenter in WM_DESTROY.
    pub(crate) fn detach(&self) {
        if let Ok(mut target) = self.target.lock() {
            *target = 0;
        }
    }
}

pub(crate) struct CoreThread {
    stop: Arc<AtomicBool>,
    commands: Sender<Command>,
    join: Option<JoinHandle<()>>,
}

impl CoreThread {
    /// Start a core for the session and wait until its socket is bound.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn spawn(
        session: &Session,
        scale: Scale,
        logical: (u32, u32),
        generation: u64,
        slot: SlotGuard<'static>,
        frames: Sender<Delivery<ShmFrame>>,
        waker: Waker,
        input: Arc<Mutex<Pending>>,
    ) -> Result<Self, Unavailable> {
        let stop = Arc::new(AtomicBool::new(false));
        let (commands, inbox) = mpsc::channel();
        let (ready_tx, ready_rx) = mpsc::channel::<Result<(), String>>();
        let display = session.display.clone();
        let thread_stop = stop.clone();
        let join = std::thread::Builder::new()
            .name(format!("wawona-embed-core-{generation}"))
            .spawn(move || {
                let _slot = slot;
                let run = catch_unwind(AssertUnwindSafe(|| {
                    run(
                        &display,
                        scale,
                        logical,
                        generation,
                        &thread_stop,
                        &inbox,
                        &ready_tx,
                        &frames,
                        &waker,
                        &input,
                    )
                }));
                let why = match run {
                    Ok(Ok(())) => None,
                    Ok(Err(why)) => Some(why),
                    Err(_) => Some("the compositor thread panicked".to_string()),
                };
                if let Some(why) = why {
                    let _ = ready_tx.send(Err(why.clone()));
                    if !thread_stop.load(Ordering::Acquire) {
                        let _ = frames.send(Delivery {
                            generation,
                            message: Message::Stopped(why),
                        });
                        waker.wake();
                    }
                }
            })
            .map_err(|err| Unavailable::Core(format!("thread: {err}")))?;
        let mut thread = Self {
            stop,
            commands,
            join: Some(join),
        };
        match ready_rx.recv_timeout(START_TIMEOUT) {
            Ok(Ok(())) => Ok(thread),
            Ok(Err(why)) => {
                thread.stop();
                Err(Unavailable::Core(why))
            }
            Err(_) => {
                // Do not block the embedder's UI thread on a hung start. The
                // thread sees the stop flag, posts nothing, and frees the
                // process slot when it ends; until then a new open is Busy.
                thread.signal();
                thread.join.take();
                Err(Unavailable::Core("did not start within 10 s".into()))
            }
        }
    }

    pub(crate) fn place(&self, width: u32, height: u32, scale: Scale) {
        let _ = self.commands.send(Command::Place {
            width,
            height,
            scale,
        });
    }

    /// Signal only. Safe inside a window procedure.
    pub(crate) fn signal(&self) {
        self.stop.store(true, Ordering::Release);
    }

    /// A stop signal the window can fire when it is destroyed first.
    pub(crate) fn stop_signal(&self) -> impl Fn() + 'static {
        let stop = self.stop.clone();
        move || stop.store(true, Ordering::Release)
    }

    /// Signal and join. Idempotent. The loop checks the flag at least every
    /// dispatch timeout, so this returns within a frame.
    pub(crate) fn stop(&mut self) {
        self.signal();
        if let Some(join) = self.join.take() {
            answer_sends_until_finished(&join);
            let _ = join.join();
        }
    }
}

/// Wait for the compositor thread to end while answering messages other
/// threads send to this one. The clipboard bridge runs on the compositor
/// thread, and the clipboard sends to windows synchronously: EmptyClipboard
/// sends WM_DESTROYCLIPBOARD to the previous owner and GetClipboardData can
/// send WM_RENDERFORMAT, and that owner can be a window of this thread (the
/// listener, or one of the embedder's). A plain join would then never
/// return. Posted messages stay queued for the embedder's loop.
fn answer_sends_until_finished(join: &JoinHandle<()>) {
    while !join.is_finished() {
        // SAFETY: waits on and peeks this thread's own queue; PM_NOREMOVE with
        // PM_QS_SENDMESSAGE only dispatches messages sent from other threads.
        unsafe {
            let _ = MsgWaitForMultipleObjects(None, false, 5, QS_SENDMESSAGE);
            let mut msg = MSG::default();
            let _ = PeekMessageW(&raw mut msg, None, 0, 0, PM_NOREMOVE | PM_QS_SENDMESSAGE);
        }
    }
}

impl Drop for CoreThread {
    fn drop(&mut self) {
        self.stop();
    }
}

#[allow(clippy::too_many_arguments)]
fn run(
    display: &str,
    scale: Scale,
    logical: (u32, u32),
    generation: u64,
    stop: &AtomicBool,
    inbox: &Receiver<Command>,
    ready: &Sender<Result<(), String>>,
    frames: &Sender<Delivery<ShmFrame>>,
    waker: &Waker,
    input: &Mutex<Pending>,
) -> Result<(), String> {
    let core = wawona::WawonaCore::new();
    core.set_output_size(logical.0, logical.1, scale.factor());
    let (rate, delay) = crate::desktop::keyboard_repeat();
    core.set_keyboard_repeat(rate, delay);
    core.start(Some(display.to_string()))
        .map_err(|err| format!("start: {err:?}"))?;
    let _ = ready.send(Ok(()));
    let mut tops = Toplevels::default();
    let mut size = logical;
    let mut scale = scale;
    let mut seq = 0u64;
    let mut router = Router::new(generation);
    let mut keyboard_focus = None;
    let mut pacer = Pacer::new(Pacer::FALLBACK);
    let mut shown_last = None;
    // Commits not composited yet. Their buffers stay attached and unreleased
    // until a frame copies them.
    let mut held = Vec::new();
    // Scene damage since the last frame, which the next frame carries.
    let mut damage = Vec::new();
    let mut full = true;
    while !stop.load(Ordering::Acquire) {
        while let Ok(command) = inbox.try_recv() {
            match command {
                Command::Place {
                    width,
                    height,
                    scale: next,
                } => {
                    size = (width, height);
                    scale = next;
                    core.set_output_size(width, height, next.factor());
                    pacer.damage();
                }
            }
        }
        let _ = core.dispatch_events(8);
        let _ = core.poll_client_events();
        for event in core.poll_window_events() {
            match event {
                wawona::WindowEvent::Created { window_id, .. } => tops.created(window_id.id),
                wawona::WindowEvent::Destroyed { window_id } => tops.destroyed(window_id.id),
                _ => {}
            }
        }
        if let Some(id) = tops.resize(size) {
            core.resize_window(wawona::WindowId::new(id), size.0, size.1);
        }
        let mut seat = router.show(tops.current());
        seat.extend(route_pending(&mut router, input));
        deliver(&core, seat, &mut keyboard_focus, &mut router, input);
        // The desktop host's clipboard bridge, tied to this view's keyboard
        // focus: Windows text is offered to the focused client, and text a
        // client copies goes to the Windows clipboard.
        crate::clipboard::sync(&core, keyboard_focus.is_some());
        let field = text_field(&core, keyboard_focus);
        if input
            .lock()
            .is_ok_and(|mut pending| pending.set_field(field))
        {
            waker.wake();
        }
        let commits = core.take_pending_commits();
        let scene = core.get_render_scene();
        let shown = tops.current();
        if !commits.is_empty() || !scene.damage.is_empty() || shown != shown_last {
            pacer.damage();
        }
        if shown != shown_last {
            full = true;
        }
        shown_last = shown;
        held.extend(commits);
        damage.extend(scene.damage);
        let nodes: Vec<wawona::RenderNode> = scene
            .nodes
            .into_iter()
            .filter(|node| Some(node.window_id.id) == shown)
            .collect();
        let mut presented = Vec::new();
        let now = Instant::now();
        let drawable = shown.filter(|_| !nodes.is_empty());
        if drawable.is_some() && !pacer.due(waker.taken(), now) {
            // Unchanged, or the presenter has not taken the last frame yet.
            continue;
        }
        if let Some(id) = drawable {
            seq = seq.saturating_add(1);
            // A frame the presenter may draw instead of one it has not taken
            // yet, or the first of a toplevel, is a full frame (no damage).
            if full || pacer.behind(waker.taken()) {
                damage.clear();
            }
            full = false;
            let frame_damage = std::mem::take(&mut damage);
            match crate::desktop::composite_window(
                &core,
                id,
                &nodes,
                String::new(),
                seq,
                scale.factor(),
                &frame_damage,
            ) {
                Ok(Some((frame, surfaces))) => {
                    presented = surfaces;
                    if frames
                        .send(Delivery {
                            generation,
                            message: Message::Frame(frame),
                        })
                        .is_err()
                    {
                        break;
                    }
                    pacer.sent(now);
                    waker.wake();
                }
                Ok(None) => pacer.idle(),
                Err(reason) => {
                    pacer.idle();
                    eprintln!("[wawona-embed] dropped scene window={id}: {reason}");
                }
            }
        } else {
            pacer.idle();
        }
        let pending = std::mem::take(&mut held);
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_millis() as u32);
        // Every committed buffer is released: frames are copies.
        for buf in &pending {
            core.notify_buffer_consumed(buf.surface_id, Some(buf.buffer_id), stamp);
        }
        for (surface_id, buffer_id) in &presented {
            if !pending.iter().any(|buf| buf.surface_id.id == surface_id.id) {
                core.notify_buffer_consumed(*surface_id, Some(*buffer_id), stamp);
            }
            core.notify_frame_paced(*surface_id, stamp);
        }
    }
    // Releases already queued go first, then everything still held.
    let mut seat = route_pending(&mut router, input);
    seat.extend(router.release_all());
    deliver(&core, seat, &mut keyboard_focus, &mut router, input);
    let _ = core.stop();
    Ok(())
}

fn route_pending(router: &mut Router, input: &Mutex<Pending>) -> Vec<HostInput> {
    let taken = input
        .lock()
        .map_or_else(|_| Vec::new(), |mut pending| pending.take());
    taken
        .into_iter()
        .flat_map(|event| router.route(event))
        .collect()
}

/// The text-input state of the client with keyboard focus.
fn text_field(core: &wawona::WawonaCore, keyboard_focus: Option<u64>) -> TextField {
    let Some(id) = keyboard_focus else {
        return TextField::default();
    };
    let (_hint, purpose) = core.text_input_get_content_type();
    TextField::new(
        core.text_input_is_enabled(),
        purpose,
        core.text_input_get_cursor_rect(),
        crate::inject::presented_origin(core, wawona::WindowId::new(id)),
    )
}

/// Inject routed seat events with the desktop host's code. Focus is handled
/// here without the desktop host's IME step: the presenter's window
/// procedure cancels composition on focus loss and queues that cancel ahead
/// of the focus change.
fn deliver(
    core: &wawona::WawonaCore,
    seat: Vec<HostInput>,
    keyboard_focus: &mut Option<u64>,
    router: &mut Router,
    input: &Mutex<Pending>,
) {
    let now = crate::inject::now_ms();
    let delivered = seat.len() as u64;
    for event in seat {
        let window = wawona::WindowId::new(event.surface());
        match event {
            HostInput::Focus { focused: true, .. } => {
                core.set_window_activated(window, true, true);
                crate::inject::keyboard_enter(core, window, keyboard_focus);
            }
            HostInput::Focus { focused: false, .. } => {
                core.set_window_activated(window, false, true);
                crate::inject::focus_out(core, window, now, keyboard_focus);
            }
            HostInput::Text {
                surface,
                text,
                preedit,
                cancel,
                cursor_begin,
                cursor_end,
                ..
            } => {
                // The router sends composition only to the entered toplevel.
                // A cancel only clears a preedit, so it may follow a focus change.
                if cancel || *keyboard_focus == Some(surface) {
                    crate::inject::text_input(
                        core,
                        &text,
                        preedit,
                        cancel,
                        cursor_begin,
                        cursor_end,
                    );
                }
                continue;
            }
            other => {
                crate::inject::seat(core, &other, now, keyboard_focus);
            }
        }
        core.inject_pointer_frame(window);
    }
    let (late, stale) = router.take_counts();
    if delivered + late + stale > 0 {
        if let Ok(mut pending) = input.lock() {
            pending.record(delivered, late, stale, router.held());
        }
    }
}
