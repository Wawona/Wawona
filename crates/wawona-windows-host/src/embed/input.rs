//! Portable input rules for the embedded presenter.
//!
//! The presenter window turns Win32 messages into [Input] with the desktop
//! host's translation ([crate::input]) and stamps each one with the
//! compositor generation and the toplevel it saw. A bounded [Pending] queue
//! carries them to the compositor thread, where a [Router] decides what the
//! Wayland seat sees and emits it as the desktop host's [HostInput], which
//! the shared injection ([crate::inject] on Windows) delivers. Nothing here
//! calls Win32, so the rules are unit tested on every host.

use crate::input::HostInput;
use std::collections::{BTreeSet, VecDeque};

/// Queue length at which droppable input (motion, wheel, presses) is shed.
pub const QUEUE_LIMIT: usize = 256;
/// Length at which even releases are collapsed into one [Cancel::Overflow],
/// which releases everything the client holds. Only a stalled compositor
/// thread gets here.
pub const HARD_LIMIT: usize = 1024;

/// Why the presenter withdrew held input without a matching Win32 release.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cancel {
    /// Mouse capture went elsewhere (WM_CAPTURECHANGED, WM_CANCELMODE).
    Capture,
    /// The presenter was hidden by an empty area.
    Hidden,
    /// The queue overflowed; what it held was replaced by this cancel.
    Overflow,
}

/// One input event from the presenter window, in logical surface pixels.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Input {
    Motion { x: i32, y: i32 },
    Leave,
    Button { button: u32, pressed: bool },
    Wheel { delta: i32, horizontal: bool },
    Key { key: u32, pressed: bool },
    Modifiers { depressed: u32 },
    Focus { focused: bool },
    Cancel(Cancel),
    Text(Composition),
}

/// IME composition from the desktop host's IMM code, as in
/// [crate::input::HostInput::Text]: a preedit update, a commit, or a cancel
/// that clears the preedit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Composition {
    pub text: String,
    pub preedit: bool,
    pub cancel: bool,
    pub cursor_begin: i32,
    pub cursor_end: i32,
}

impl Input {
    /// Events that change what the client believes is held or focused.
    /// They are never shed; a full queue sheds droppable input instead.
    pub fn must_deliver(&self) -> bool {
        matches!(
            self,
            Self::Button { pressed: false, .. }
                | Self::Key { pressed: false, .. }
                | Self::Leave
                | Self::Modifiers { .. }
                | Self::Focus { .. }
                | Self::Cancel(_)
                | Self::Text(_)
        )
    }

    /// A preedit update that only the newest of a run needs to reach the client.
    fn is_preedit(&self) -> bool {
        matches!(
            self,
            Self::Text(Composition {
                preedit: true,
                cancel: false,
                ..
            })
        )
    }
}

/// An [Input] with the generation of the presenter that saw it and the
/// toplevel it was showing (0 when nothing was shown yet).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stamped {
    pub generation: u64,
    pub toplevel: u64,
    pub input: Input,
}

/// Input counters, for the embedder and the lab test.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InputStats {
    /// Accepted into the queue.
    pub queued: u64,
    /// Merged into the motion or modifier state queued just before it.
    pub coalesced: u64,
    /// Droppable input shed by a full queue.
    pub dropped: u64,
    /// Times the queue collapsed into [Cancel::Overflow].
    pub overflowed: u64,
    /// Seat events the compositor thread injected.
    pub delivered: u64,
    /// Stamped with another compositor generation.
    pub late: u64,
    /// For a toplevel that is no longer shown, or with nothing shown.
    pub stale: u64,
    /// Keys and buttons the client was last told are down.
    pub held_keys: usize,
    pub held_buttons: usize,
}

/// The queue from the presenter window to the compositor thread, which
/// also hands back its counters and the focused text field.
#[derive(Debug, Default)]
pub struct Pending {
    items: VecDeque<Stamped>,
    stats: InputStats,
    field: TextField,
}

impl Pending {
    pub fn push(&mut self, event: Stamped) {
        if let Some(last) = self.items.back_mut() {
            let same = last.generation == event.generation && last.toplevel == event.toplevel;
            // Only adjacent motion merges, so motion never moves across a
            // button or key; only the newest modifier state and the newest
            // of a run of preedit updates matter.
            let merge = matches!(
                (&last.input, &event.input),
                (Input::Motion { .. }, Input::Motion { .. })
                    | (Input::Modifiers { .. }, Input::Modifiers { .. })
            ) || (last.input.is_preedit() && event.input.is_preedit());
            if same && merge {
                last.input = event.input;
                self.stats.coalesced += 1;
                return;
            }
        }
        if self.items.len() >= QUEUE_LIMIT {
            if !event.input.must_deliver() {
                self.stats.dropped += 1;
                return;
            }
            if let Some(index) = self.items.iter().position(|e| !e.input.must_deliver()) {
                self.items.remove(index);
                self.stats.dropped += 1;
            } else if self.items.len() >= HARD_LIMIT {
                self.items.clear();
                self.stats.overflowed += 1;
                self.items.push_back(Stamped {
                    input: Input::Cancel(Cancel::Overflow),
                    ..event
                });
                return;
            }
        }
        self.items.push_back(event);
        self.stats.queued += 1;
    }

    pub fn take(&mut self) -> Vec<Stamped> {
        self.items.drain(..).collect()
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Add the compositor thread's counters and note what it holds.
    pub fn record(&mut self, delivered: u64, late: u64, stale: u64, held: (usize, usize)) {
        self.stats.delivered += delivered;
        self.stats.late += late;
        self.stats.stale += stale;
        (self.stats.held_keys, self.stats.held_buttons) = held;
    }

    pub fn stats(&self) -> InputStats {
        self.stats
    }

    /// The compositor thread publishes the focused text field. Returns
    /// whether it changed, so the presenter is woken only then.
    pub fn set_field(&mut self, field: TextField) -> bool {
        let changed = self.field != field;
        self.field = field;
        changed
    }

    pub fn field(&self) -> TextField {
        self.field
    }
}

/// The Wayland text-input state of the client with keyboard focus, which the
/// presenter applies to its IME context on the UI thread: whether IME is
/// enabled, and where the candidate window goes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TextField {
    pub enabled: bool,
    /// A password or PIN field: IME stays closed.
    pub hidden: bool,
    /// The text cursor in surface-local logical pixels (x, y, width, height).
    pub cursor: (i32, i32, i32, i32),
    /// Added to the cursor for a client-side decorated toplevel, whose
    /// presented buffer includes its decoration.
    pub origin: (i32, i32),
}

impl TextField {
    /// zwp_text_input_v3 content purposes that hide what is typed.
    const PURPOSE_PASSWORD: u32 = 8;
    const PURPOSE_PIN: u32 = 9;

    pub fn new(
        enabled: bool,
        purpose: u32,
        cursor: (i32, i32, i32, i32),
        origin: (i32, i32),
    ) -> Self {
        Self {
            enabled,
            hidden: matches!(purpose, Self::PURPOSE_PASSWORD | Self::PURPOSE_PIN),
            cursor,
            origin,
        }
    }

    /// What the presenter applies to its own input context: the client's
    /// field while the presenter has Win32 focus, and a disabled field
    /// (IME closed) otherwise.
    pub fn for_window(self, focused: bool) -> Self {
        if focused {
            self
        } else {
            Self::default()
        }
    }
}

/// Which key presses the presenter forwarded to the compositor thread.
///
/// The desktop host's IME code ([crate::ime::route_key] on Windows) says
/// whether an IME took a key. A press it took is not forwarded. A release is
/// forwarded exactly when its press was, whatever the IME says about the
/// release, so the client never holds a key the IME swallowed the release of,
/// and never sees a release without its press.
#[derive(Debug, Default)]
pub struct KeyGate {
    down: BTreeSet<u32>,
}

impl KeyGate {
    /// Whether to forward this key event. Repeats are filtered before.
    pub fn pass(&mut self, key: u32, pressed: bool, ime_took: bool) -> bool {
        if !pressed {
            return self.down.remove(&key);
        }
        if ime_took {
            return false;
        }
        self.down.insert(key);
        true
    }

    /// Focus left the presenter, and the router released everything.
    pub fn clear(&mut self) {
        self.down.clear();
    }
}

/// Compositor-thread seat state for one generation: which toplevel gets
/// input, and every key and button the client was told is down, so each can
/// be released exactly once.
#[derive(Debug, Default)]
pub struct Router {
    generation: u64,
    target: Option<u64>,
    /// The presenter window has keyboard focus.
    focused: bool,
    /// The target was given keyboard focus.
    entered: bool,
    /// The pointer is over the target.
    pointer: bool,
    /// A leave arrived while a button was held; it is sent after the release.
    leave_pending: bool,
    keys: BTreeSet<u32>,
    buttons: BTreeSet<u32>,
    mods: u32,
    late: u64,
    stale: u64,
}

impl Router {
    pub fn new(generation: u64) -> Self {
        Self {
            generation,
            ..Self::default()
        }
    }

    /// Late and stale counts since the last call.
    pub fn take_counts(&mut self) -> (u64, u64) {
        (
            std::mem::take(&mut self.late),
            std::mem::take(&mut self.stale),
        )
    }

    pub fn held(&self) -> (usize, usize) {
        (self.keys.len(), self.buttons.len())
    }

    /// Follow the toplevel the presenter shows. Everything held on the old
    /// one is released first; a focused presenter focuses the new one.
    pub fn show(&mut self, shown: Option<u64>) -> Vec<HostInput> {
        if shown == self.target {
            return Vec::new();
        }
        let mut out = self.release_all();
        self.target = shown;
        self.enter(&mut out);
        out
    }

    fn enter(&mut self, out: &mut Vec<HostInput>) {
        if let (true, false, Some(surface)) = (self.focused, self.entered, self.target) {
            out.push(HostInput::Focus {
                surface,
                focused: true,
            });
            self.entered = true;
        }
    }

    /// What the seat sees for one event from the presenter window.
    pub fn route(&mut self, event: Stamped) -> Vec<HostInput> {
        let mut out = Vec::new();
        if event.generation != self.generation {
            self.late += 1;
            return out;
        }
        match event.input {
            Input::Focus { focused: true } => {
                self.focused = true;
                self.enter(&mut out);
            }
            Input::Focus { focused: false } | Input::Cancel(Cancel::Hidden) => {
                self.focused = false;
                out = self.release_all();
            }
            Input::Cancel(Cancel::Capture) => out = self.release_buttons(),
            Input::Cancel(Cancel::Overflow) => {
                out = self.release_all();
                self.enter(&mut out);
            }
            input => {
                let Some(surface) = self.target else {
                    self.stale += 1;
                    return out;
                };
                let shown = event.toplevel == surface;
                match input {
                    Input::Motion { x, y } if shown => {
                        self.pointer = true;
                        self.leave_pending = false;
                        out.push(HostInput::Motion { surface, x, y });
                    }
                    Input::Leave if self.pointer && !self.buttons.is_empty() => {
                        self.leave_pending = true;
                    }
                    Input::Leave if self.pointer => {
                        self.pointer = false;
                        out.push(HostInput::Leave { surface });
                    }
                    Input::Button {
                        button,
                        pressed: true,
                    } if shown && self.pointer && self.buttons.insert(button) => {
                        out.push(HostInput::Button {
                            surface,
                            button,
                            pressed: true,
                        });
                    }
                    Input::Button {
                        button,
                        pressed: false,
                    } if self.buttons.remove(&button) => {
                        out.push(HostInput::Button {
                            surface,
                            button,
                            pressed: false,
                        });
                        if self.buttons.is_empty() && self.leave_pending {
                            self.leave_pending = false;
                            self.pointer = false;
                            out.push(HostInput::Leave { surface });
                        }
                    }
                    Input::Wheel { delta, horizontal } if shown && self.pointer => {
                        out.push(HostInput::Wheel {
                            surface,
                            delta,
                            horizontal,
                        });
                    }
                    Input::Key { key, pressed: true }
                        if shown && self.focused && self.keys.insert(key) =>
                    {
                        self.entered = true;
                        out.push(HostInput::Key {
                            surface,
                            key,
                            pressed: true,
                        });
                    }
                    Input::Key {
                        key,
                        pressed: false,
                    } if self.keys.remove(&key) => {
                        out.push(HostInput::Key {
                            surface,
                            key,
                            pressed: false,
                        });
                    }
                    Input::Modifiers { depressed } if self.focused && depressed != self.mods => {
                        self.mods = depressed;
                        out.push(HostInput::Modifiers { surface, depressed });
                    }
                    // A cancel only clears the preedit of the surface that has
                    // keyboard focus, so it goes through even after a switch.
                    // Composed text goes only to the shown, focused toplevel.
                    Input::Text(Composition {
                        text,
                        preedit,
                        cancel,
                        cursor_begin,
                        cursor_end,
                    }) if self.entered && (cancel || shown) => {
                        out.push(HostInput::Text {
                            surface,
                            generation: self.generation,
                            text,
                            preedit,
                            cancel,
                            cursor_begin,
                            cursor_end,
                        });
                    }
                    // A repeat press, a release of something never pressed,
                    // or unchanged modifiers: nothing for the seat.
                    _ if shown => {}
                    _ => self.stale += 1,
                }
            }
        }
        out
    }

    fn release_buttons(&mut self) -> Vec<HostInput> {
        let Some(surface) = self.target else {
            self.buttons.clear();
            return Vec::new();
        };
        let mut out: Vec<HostInput> = std::mem::take(&mut self.buttons)
            .into_iter()
            .map(|button| HostInput::Button {
                surface,
                button,
                pressed: false,
            })
            .collect();
        if self.leave_pending {
            self.leave_pending = false;
            self.pointer = false;
            out.push(HostInput::Leave { surface });
        }
        out
    }

    /// Release every key and button, clear the modifiers, and take keyboard
    /// and pointer focus off the target. Used on focus loss, hide, toplevel
    /// change, overflow, and when the compositor thread stops (close,
    /// restart, retirement, parent destroyed).
    pub fn release_all(&mut self) -> Vec<HostInput> {
        let Some(surface) = self.target else {
            self.keys.clear();
            self.buttons.clear();
            self.mods = 0;
            self.entered = false;
            self.pointer = false;
            self.leave_pending = false;
            return Vec::new();
        };
        let mut out = self.release_buttons();
        out.extend(
            std::mem::take(&mut self.keys)
                .into_iter()
                .map(|key| HostInput::Key {
                    surface,
                    key,
                    pressed: false,
                }),
        );
        if std::mem::take(&mut self.mods) != 0 {
            out.push(HostInput::Modifiers {
                surface,
                depressed: 0,
            });
        }
        if std::mem::take(&mut self.entered) {
            // The seat focus-out also takes the pointer off the surface.
            self.pointer = false;
            out.push(HostInput::Focus {
                surface,
                focused: false,
            });
        } else if std::mem::take(&mut self.pointer) {
            out.push(HostInput::Leave { surface });
        }
        out
    }
}

/// WM_GETDLGCODE bits.
pub const DLGC_WANTARROWS: u32 = 0x0001;
pub const DLGC_WANTTAB: u32 = 0x0002;
pub const DLGC_WANTALLKEYS: u32 = 0x0004;
pub const DLGC_WANTCHARS: u32 = 0x0080;

/// WM_GETDLGCODE policy. The Wayland client gets Tab, Enter, Escape and the
/// arrows, so a host using IsDialogMessage does not steal them, except
/// Ctrl+Tab and Ctrl+Shift+Tab, which stay the host's way to move focus out
/// of the embedded view with the keyboard.
pub fn dialog_code(tab_with_ctrl: bool) -> u32 {
    if tab_with_ctrl {
        DLGC_WANTARROWS | DLGC_WANTCHARS
    } else {
        DLGC_WANTALLKEYS | DLGC_WANTARROWS | DLGC_WANTTAB | DLGC_WANTCHARS
    }
}

/// System keys the host window keeps: Alt+F4 (close) and Alt+Space (window
/// menu) go to DefWindowProc and not to the client. Every other WM_SYSKEY*
/// (Alt chords, F10, Alt alone) goes to the client and is consumed, so the
/// host's menu bar does not open while the client is typed into. Alt+Tab,
/// Win and Ctrl+Alt+Del are the system's and never reach the window.
pub fn host_system_key(vk: u32, alt: bool) -> bool {
    alt && matches!(vk, 0x73 | 0x20)
}

/// Whether a button press moves keyboard focus to the presenter. Only a
/// live, visible presenter in the foreground top-level takes focus, and only
/// on a click; open and place never take it.
pub fn click_focuses(live: bool, visible: bool, has_focus: bool, foreground: bool) -> bool {
    live && visible && foreground && !has_focus
}

#[cfg(test)]
mod tests {
    use super::*;

    const G: u64 = 7;
    const TOP: u64 = 3;

    fn at(input: Input) -> Stamped {
        Stamped {
            generation: G,
            toplevel: TOP,
            input,
        }
    }

    fn focused_router() -> Router {
        let mut router = Router::new(G);
        assert_eq!(router.show(Some(TOP)), []);
        router.route(at(Input::Focus { focused: true }));
        router.route(at(Input::Motion { x: 1, y: 1 }));
        router
    }

    fn key(key: u32, pressed: bool) -> Input {
        Input::Key { key, pressed }
    }

    fn button(button: u32, pressed: bool) -> Input {
        Input::Button { button, pressed }
    }

    fn released_keys(out: &[HostInput]) -> Vec<u32> {
        out.iter()
            .filter_map(|e| match e {
                HostInput::Key {
                    key,
                    pressed: false,
                    ..
                } => Some(*key),
                _ => None,
            })
            .collect()
    }

    fn released_buttons(out: &[HostInput]) -> Vec<u32> {
        out.iter()
            .filter_map(|e| match e {
                HostInput::Button {
                    button,
                    pressed: false,
                    ..
                } => Some(*button),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn input_from_another_generation_is_dropped() {
        let mut router = focused_router();
        let old = Stamped {
            generation: G - 1,
            ..at(key(30, true))
        };
        assert_eq!(router.route(old), []);
        let newer = Stamped {
            generation: G + 1,
            ..at(Input::Motion { x: 5, y: 5 })
        };
        assert_eq!(router.route(newer), []);
        assert_eq!(router.take_counts(), (2, 0));
        assert_eq!(router.held(), (0, 0));
    }

    #[test]
    fn only_the_shown_toplevel_gets_presses_and_motion() {
        let mut router = focused_router();
        let other = |input| Stamped {
            toplevel: TOP + 1,
            ..at(input)
        };
        assert_eq!(router.route(other(Input::Motion { x: 2, y: 2 })), []);
        assert_eq!(router.route(other(button(0x110, true))), []);
        assert_eq!(router.route(other(key(30, true))), []);
        assert_eq!(router.take_counts(), (0, 3));
        let out = router.route(at(Input::Motion { x: 4, y: 6 }));
        assert_eq!(
            out,
            vec![HostInput::Motion {
                surface: TOP,
                x: 4,
                y: 6
            }]
        );
    }

    #[test]
    fn nothing_reaches_the_seat_before_a_toplevel_is_shown() {
        let mut router = Router::new(G);
        assert_eq!(router.route(at(Input::Focus { focused: true })), []);
        assert_eq!(router.route(at(Input::Motion { x: 1, y: 1 })), []);
        assert_eq!(router.route(at(key(30, true))), []);
        // Focus taken before the first frame is given to the first toplevel.
        assert_eq!(
            router.show(Some(TOP)),
            vec![HostInput::Focus {
                surface: TOP,
                focused: true
            }]
        );
    }

    #[test]
    fn a_new_shown_toplevel_gets_releases_on_the_old_one_first() {
        let mut router = focused_router();
        router.route(at(key(42, true)));
        router.route(at(Input::Modifiers { depressed: 1 }));
        router.route(at(button(0x110, true)));
        let out = router.show(Some(TOP + 1));
        assert_eq!(released_buttons(&out), vec![0x110]);
        assert_eq!(released_keys(&out), vec![42]);
        assert!(out
            .iter()
            .all(|e| e.surface() == TOP || e.surface() == TOP + 1));
        let leave = out.iter().position(|e| {
            matches!(
                e,
                HostInput::Focus {
                    surface: TOP,
                    focused: false
                }
            )
        });
        let enter = out.iter().position(|e| {
            matches!(
                e,
                HostInput::Focus {
                    surface,
                    focused: true
                } if *surface == TOP + 1
            )
        });
        assert!(
            leave.is_some() && enter.is_some() && leave < enter,
            "{out:?}"
        );
        assert!(out.contains(&HostInput::Modifiers {
            surface: TOP,
            depressed: 0
        }));
        assert_eq!(router.held(), (0, 0));
    }

    #[test]
    fn focus_loss_releases_every_held_key_and_button_once() {
        let mut router = focused_router();
        for k in [29, 30, 31] {
            router.route(at(key(k, true)));
        }
        router.route(at(button(0x111, true)));
        let out = router.route(at(Input::Focus { focused: false }));
        assert_eq!(released_keys(&out), vec![29, 30, 31]);
        assert_eq!(released_buttons(&out), vec![0x111]);
        assert_eq!(
            out.last(),
            Some(&HostInput::Focus {
                surface: TOP,
                focused: false
            })
        );
        // The real releases arriving later are not sent twice.
        assert_eq!(router.route(at(key(30, false))), []);
        assert_eq!(router.route(at(button(0x111, false))), []);
        // Unfocused, keys do not reach the client.
        assert_eq!(router.route(at(key(30, true))), []);
    }

    #[test]
    fn hide_and_stop_release_everything() {
        for how in [Some(Input::Cancel(Cancel::Hidden)), None] {
            let mut router = focused_router();
            router.route(at(key(57, true)));
            router.route(at(button(0x110, true)));
            let out = match how {
                Some(input) => router.route(at(input)),
                None => router.release_all(),
            };
            assert_eq!(released_keys(&out), vec![57]);
            assert_eq!(released_buttons(&out), vec![0x110]);
            assert_eq!(router.held(), (0, 0));
            assert_eq!(router.release_all(), [], "release_all is idempotent");
        }
    }

    #[test]
    fn capture_loss_releases_buttons_and_keeps_keys() {
        let mut router = focused_router();
        router.route(at(key(30, true)));
        router.route(at(button(0x110, true)));
        router.route(at(button(0x112, true)));
        let out = router.route(at(Input::Cancel(Cancel::Capture)));
        assert_eq!(released_buttons(&out), vec![0x110, 0x112]);
        assert_eq!(released_keys(&out), Vec::<u32>::new());
        assert_eq!(router.held(), (1, 0));
    }

    #[test]
    fn leave_during_a_drag_waits_for_the_release() {
        let mut router = focused_router();
        router.route(at(button(0x110, true)));
        assert_eq!(router.route(at(Input::Leave)), []);
        let out = router.route(at(button(0x110, false)));
        assert_eq!(
            out,
            vec![
                HostInput::Button {
                    surface: TOP,
                    button: 0x110,
                    pressed: false
                },
                HostInput::Leave { surface: TOP }
            ]
        );
        // Without a held button, leave is immediate and once.
        router.route(at(Input::Motion { x: 1, y: 1 }));
        assert_eq!(
            router.route(at(Input::Leave)),
            vec![HostInput::Leave { surface: TOP }]
        );
        assert_eq!(router.route(at(Input::Leave)), []);
    }

    #[test]
    fn presses_and_wheel_need_the_pointer_and_repeats_are_not_presses() {
        let mut router = Router::new(G);
        router.show(Some(TOP));
        router.route(at(Input::Focus { focused: true }));
        assert_eq!(router.route(at(button(0x110, true))), []);
        let wheel = Input::Wheel {
            delta: 120,
            horizontal: false,
        };
        assert_eq!(router.route(at(wheel)), []);
        router.route(at(Input::Motion { x: 0, y: 0 }));
        assert_eq!(router.route(at(button(0x110, true))).len(), 1);
        assert_eq!(router.route(at(button(0x110, true))), []);
        assert_eq!(router.route(at(key(30, true))).len(), 1);
        assert_eq!(router.route(at(key(30, true))), []);
        assert_eq!(
            router.route(at(Input::Wheel {
                delta: -120,
                horizontal: true
            })),
            vec![HostInput::Wheel {
                surface: TOP,
                delta: -120,
                horizontal: true
            }]
        );
    }

    #[test]
    fn releases_reach_the_seat_even_after_the_stamp_went_stale() {
        let mut router = focused_router();
        router.route(at(key(30, true)));
        let stale = Stamped {
            toplevel: 0,
            ..at(key(30, false))
        };
        assert_eq!(released_keys(&router.route(stale)), vec![30]);
    }

    #[test]
    fn modifiers_are_sent_on_change_only() {
        let mut router = focused_router();
        assert_eq!(router.route(at(Input::Modifiers { depressed: 4 })).len(), 1);
        assert_eq!(router.route(at(Input::Modifiers { depressed: 4 })), []);
        assert_eq!(router.route(at(Input::Modifiers { depressed: 0 })).len(), 1);
    }

    #[test]
    fn the_queue_coalesces_adjacent_motion_only() {
        let mut pending = Pending::default();
        for x in 0..10 {
            pending.push(at(Input::Motion { x, y: 0 }));
        }
        pending.push(at(button(0x110, true)));
        pending.push(at(Input::Motion { x: 20, y: 0 }));
        pending.push(at(Input::Motion { x: 21, y: 0 }));
        pending.push(Stamped {
            toplevel: TOP + 1,
            ..at(Input::Motion { x: 22, y: 0 })
        });
        let taken = pending.take();
        let inputs: Vec<Input> = taken.into_iter().map(|e| e.input).collect();
        assert_eq!(
            inputs,
            vec![
                Input::Motion { x: 9, y: 0 },
                button(0x110, true),
                Input::Motion { x: 21, y: 0 },
                Input::Motion { x: 22, y: 0 },
            ]
        );
        assert_eq!(pending.stats().coalesced, 10);
        assert_eq!(pending.len(), 0);
    }

    #[test]
    fn a_full_queue_sheds_presses_and_motion_but_never_releases() {
        let mut pending = Pending::default();
        for k in 0..QUEUE_LIMIT as u32 {
            pending.push(at(key(k, true)));
        }
        assert_eq!(pending.len(), QUEUE_LIMIT);
        pending.push(at(key(999, true)));
        pending.push(at(Input::Wheel {
            delta: 1,
            horizontal: false,
        }));
        assert_eq!(pending.stats().dropped, 2);
        pending.push(at(key(5, false)));
        pending.push(at(button(0x110, false)));
        pending.push(at(Input::Focus { focused: false }));
        assert_eq!(pending.len(), QUEUE_LIMIT, "releases displace presses");
        let taken = pending.take();
        assert_eq!(taken[taken.len() - 3].input, key(5, false));
        assert_eq!(taken[taken.len() - 2].input, button(0x110, false));
        assert_eq!(
            taken[taken.len() - 1].input,
            Input::Focus { focused: false }
        );
    }

    #[test]
    fn a_stalled_queue_collapses_into_one_release_everything() {
        let mut pending = Pending::default();
        for k in 0..HARD_LIMIT as u32 {
            pending.push(at(key(k, false)));
        }
        assert_eq!(pending.len(), HARD_LIMIT);
        pending.push(at(key(5000, false)));
        let taken = pending.take();
        assert_eq!(taken, vec![at(Input::Cancel(Cancel::Overflow))]);
        assert_eq!(pending.stats().overflowed, 1);
        // The router turns the overflow into releases and keeps focus.
        let mut router = focused_router();
        router.route(at(key(30, true)));
        let out = router.route(taken[0].clone());
        assert_eq!(released_keys(&out), vec![30]);
        assert_eq!(
            out.last(),
            Some(&HostInput::Focus {
                surface: TOP,
                focused: true
            })
        );
    }

    #[test]
    fn keyboard_and_focus_policy() {
        assert_eq!(dialog_code(false) & DLGC_WANTTAB, DLGC_WANTTAB);
        assert_eq!(dialog_code(false) & DLGC_WANTALLKEYS, DLGC_WANTALLKEYS);
        assert_eq!(dialog_code(true) & (DLGC_WANTTAB | DLGC_WANTALLKEYS), 0);
        assert!(host_system_key(0x73, true));
        assert!(host_system_key(0x20, true));
        assert!(!host_system_key(0x73, false));
        assert!(!host_system_key(0x79, false), "F10 goes to the client");
        assert!(!host_system_key(0x12, true), "Alt alone goes to the client");
        assert!(click_focuses(true, true, false, true));
        assert!(!click_focuses(true, true, true, true));
        assert!(!click_focuses(false, true, false, true));
        assert!(!click_focuses(true, false, false, true));
        assert!(!click_focuses(true, true, false, false));
    }

    fn text(text: &str, preedit: bool, cancel: bool) -> Input {
        Input::Text(Composition {
            text: text.into(),
            preedit,
            cancel,
            cursor_begin: 0,
            cursor_end: 0,
        })
    }

    fn texts(out: &[HostInput]) -> Vec<(String, bool, bool)> {
        out.iter()
            .filter_map(|e| match e {
                HostInput::Text {
                    text,
                    preedit,
                    cancel,
                    ..
                } => Some((text.clone(), *preedit, *cancel)),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn composition_reaches_only_the_shown_focused_toplevel() {
        let mut router = Router::new(G);
        router.show(Some(TOP));
        // Not focused yet: nothing composed reaches the client.
        assert_eq!(router.route(at(text("a", false, false))), []);
        router.route(at(Input::Focus { focused: true }));
        let out = router.route(at(text("\u{306b}", true, false)));
        assert_eq!(texts(&out), vec![("\u{306b}".into(), true, false)]);
        let out = router.route(at(text("\u{306b}", false, false)));
        assert_eq!(texts(&out), vec![("\u{306b}".into(), false, false)]);
        assert_eq!(out[0].surface(), TOP);
        // Stamped for a toplevel that is no longer shown: dropped as stale.
        let other = Stamped {
            toplevel: TOP + 1,
            ..at(text("x", false, false))
        };
        assert_eq!(router.route(other), []);
        assert_eq!(router.take_counts(), (0, 1));
    }

    #[test]
    fn a_composition_cancel_goes_to_the_focused_surface_even_when_stale() {
        let mut router = focused_router();
        let stale_cancel = Stamped {
            toplevel: 0,
            ..at(text("", false, true))
        };
        assert_eq!(
            texts(&router.route(stale_cancel.clone())),
            vec![(String::new(), false, true)]
        );
        // Once focus is gone there is no preedit to clear.
        router.route(at(Input::Focus { focused: false }));
        assert_eq!(router.route(stale_cancel), []);
    }

    #[test]
    fn the_queue_keeps_only_the_newest_of_a_preedit_run() {
        let mut pending = Pending::default();
        pending.push(at(text("k", true, false)));
        pending.push(at(text("ka", true, false)));
        pending.push(at(text("\u{304b}", false, false)));
        pending.push(at(text("n", true, false)));
        pending.push(at(text("", false, true)));
        pending.push(at(text("m", true, false)));
        let inputs: Vec<Input> = pending.take().into_iter().map(|e| e.input).collect();
        assert_eq!(
            inputs,
            vec![
                text("ka", true, false),
                text("\u{304b}", false, false),
                text("n", true, false),
                text("", false, true),
                text("m", true, false),
            ]
        );
        assert_eq!(pending.stats().coalesced, 1);
    }

    #[test]
    fn a_full_queue_never_sheds_composed_text() {
        let mut pending = Pending::default();
        for k in 0..QUEUE_LIMIT as u32 {
            pending.push(at(key(k, true)));
        }
        pending.push(at(text("\u{4e16}", false, false)));
        assert_eq!(pending.len(), QUEUE_LIMIT);
        let taken = pending.take();
        assert_eq!(
            taken.last().map(|e| e.input.clone()),
            Some(text("\u{4e16}", false, false))
        );
    }

    #[test]
    fn the_key_gate_releases_exactly_what_it_forwarded() {
        let mut gate = KeyGate::default();
        // No IME: every press and release goes through, as before.
        assert!(gate.pass(30, true, false));
        assert!(gate.pass(30, false, false));
        // A press the IME took is not forwarded, nor is its release.
        assert!(!gate.pass(31, true, true));
        assert!(!gate.pass(31, false, false));
        // A forwarded press is released even when the IME claims the release
        // (VK_PROCESSKEY pairs the next release with its own press).
        assert!(gate.pass(32, true, false));
        assert!(gate.pass(32, false, true));
        assert!(!gate.pass(32, false, false), "released once");
        assert!(gate.pass(33, true, false));
        gate.clear();
        assert!(!gate.pass(33, false, false), "focus loss released it");
    }

    #[test]
    fn password_and_pin_fields_hide_the_ime() {
        assert!(TextField::new(true, 8, (0, 0, 1, 1), (0, 0)).hidden);
        assert!(TextField::new(true, 9, (0, 0, 1, 1), (0, 0)).hidden);
        assert!(!TextField::new(true, 0, (0, 0, 1, 1), (0, 0)).hidden);
        let mut pending = Pending::default();
        let field = TextField::new(true, 0, (4, 5, 2, 18), (0, 0));
        assert!(pending.set_field(field));
        assert!(!pending.set_field(field), "unchanged: no wake");
        assert_eq!(pending.field(), field);
        assert!(pending.set_field(TextField::default()));
        assert_eq!(field.for_window(true), field);
        assert_eq!(field.for_window(false), TextField::default());
    }
}
