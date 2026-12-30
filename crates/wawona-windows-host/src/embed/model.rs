//! Portable model of an embedded presenter: geometry, session, lifecycle,
//! retirement and late-event filtering. Nothing here calls Win32, so the
//! rules the Windows presenter follows are unit tested on every host.

use std::collections::{BTreeMap, VecDeque};
use std::fmt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use crate::runtime::display_basename;

/// Largest side a D3D11 texture (and so a presented frame) can have.
pub const MAX_EXTENT: u32 = 16_384;

/// Where the presenter sits: physical pixels in the parent's client area.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Area {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

impl Area {
    /// An empty area is allowed: the presenter stays alive and hidden.
    pub fn new(x: i32, y: i32, width: u32, height: u32) -> Result<Self, Unavailable> {
        if width > MAX_EXTENT || height > MAX_EXTENT {
            return Err(Unavailable::Area(
                "a side is larger than 16384 physical pixels",
            ));
        }
        let right = i64::from(x) + i64::from(width);
        let bottom = i64::from(y) + i64::from(height);
        if right > i64::from(i32::MAX) || bottom > i64::from(i32::MAX) {
            return Err(Unavailable::Area(
                "the area overflows the parent's coordinates",
            ));
        }
        Ok(Self {
            x,
            y,
            width,
            height,
        })
    }

    pub fn is_empty(&self) -> bool {
        self.width == 0 || self.height == 0
    }

    /// The logical size the Wayland toplevel is asked to take. Never zero,
    /// because a zero configure means "client chooses" in xdg-shell.
    pub fn logical(&self, scale: Scale) -> (u32, u32) {
        let side = |physical: u32| ((physical as f32) / scale.factor()).round().max(1.0) as u32;
        (side(self.width), side(self.height))
    }
}

/// Monitor scale derived from the parent's DPI (96 is 1.0).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scale(f32);

impl Scale {
    pub fn from_dpi(dpi: u32) -> Result<Self, Unavailable> {
        if !(48..=768).contains(&dpi) {
            return Err(Unavailable::Session("dpi must be between 48 and 768"));
        }
        Ok(Self(dpi as f32 / 96.0))
    }

    pub fn factor(self) -> f32 {
        self.0
    }
}

/// Which existing present path draws the frames.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Present {
    /// D3D11 hardware, then WARP, then GDI, as the desktop host does.
    Auto,
    /// D3D11 or refuse: an embedder that needs the GPU path gets an explicit reason.
    Gpu,
    /// GDI StretchDIBits of the SHM frame.
    Cpu,
}

/// The compositor session the presenter shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Session {
    /// Wayland socket name, a single path basename such as "wayland-1".
    pub display: String,
    /// Absolute directory that holds the socket (XDG_RUNTIME_DIR for the core).
    pub runtime: PathBuf,
    pub present: Present,
    /// DPI of the monitor the parent is on.
    pub dpi: u32,
}

/// What changing one session into another needs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    None,
    /// Same compositor; the output scale changes.
    Scale,
    /// Same compositor; the present path changes.
    Presenter,
    /// Another socket or runtime: a new compositor generation.
    Restart,
}

impl Session {
    pub fn check(&self) -> Result<Scale, Unavailable> {
        if !display_basename(&self.display) {
            return Err(Unavailable::Session(
                "display must be a single path basename",
            ));
        }
        if !self.runtime.is_absolute() {
            return Err(Unavailable::Session(
                "runtime must be an absolute directory",
            ));
        }
        Scale::from_dpi(self.dpi)
    }

    pub fn change(&self, next: &Self) -> Change {
        if self.display != next.display || self.runtime != next.runtime {
            Change::Restart
        } else if self.present != next.present {
            Change::Presenter
        } else if self.dpi != next.dpi {
            Change::Scale
        } else {
            Change::None
        }
    }
}

/// Why a presenter stopped. The first reason wins.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Retirement {
    /// The embedder closed or dropped it.
    Closed,
    /// The parent window was destroyed first; the child went with it.
    ParentDestroyed,
    /// The compositor thread ended on its own (error or panic).
    CoreStopped(String),
}

/// Why the presenter cannot be opened or used. Every refusal names its cause;
/// there is no silent or placeholder state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unavailable {
    /// The parent is not a live window of this process.
    Parent,
    /// The parent belongs to another thread. The presenter must live on the
    /// thread whose message loop already services the parent.
    ForeignThread,
    Area(&'static str),
    Session(&'static str),
    /// Another embedded compositor is live in this process. The core's
    /// dispatch lock, xkb root and runtime environment are process wide.
    Busy,
    /// XDG_RUNTIME_DIR already names another directory in this process.
    RuntimeConflict,
    /// The runtime directory could not be created.
    Runtime(String),
    /// No xkeyboard-config database beside the host or in third_party/xkb.
    Xkb,
    /// The compositor core did not start.
    Core(String),
    /// The child window could not be created.
    Window(String),
    /// Present::Gpu was asked for and D3D11 is not available.
    Gpu(String),
    /// The presenter has already retired.
    Retired(Retirement),
}

impl fmt::Display for Retirement {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Closed => f.write_str("closed"),
            Self::ParentDestroyed => f.write_str("the parent window was destroyed"),
            Self::CoreStopped(why) => write!(f, "the compositor stopped: {why}"),
        }
    }
}

impl fmt::Display for Unavailable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Parent => f.write_str("the parent is not a live window of this process"),
            Self::ForeignThread => {
                f.write_str("the parent window belongs to another thread; open the presenter on the parent's UI thread")
            }
            Self::Area(why) | Self::Session(why) => f.write_str(why),
            Self::Busy => f.write_str("another embedded Wawona compositor is live in this process"),
            Self::RuntimeConflict => {
                f.write_str("XDG_RUNTIME_DIR already names another directory in this process")
            }
            Self::Runtime(why) => write!(f, "runtime directory: {why}"),
            Self::Xkb => f.write_str("xkb data not found beside the host or in third_party/xkb"),
            Self::Core(why) => write!(f, "compositor: {why}"),
            Self::Window(why) => write!(f, "presenter window: {why}"),
            Self::Gpu(why) => write!(f, "D3D11 present: {why}"),
            Self::Retired(why) => write!(f, "the presenter has retired: {why}"),
        }
    }
}

impl std::error::Error for Unavailable {}

static GENERATION: AtomicU64 = AtomicU64::new(1);

/// A process-unique compositor generation. Each open and each restart gets
/// a new one, so frames from an older core can never reach a newer presenter.
pub fn next_generation() -> u64 {
    GENERATION.fetch_add(1, Ordering::Relaxed)
}

/// UI-thread view of one presenter: live at a generation, or retired.
#[derive(Debug)]
pub struct Lifecycle {
    generation: u64,
    retired: Option<Retirement>,
}

impl Lifecycle {
    pub fn new(generation: u64) -> Self {
        Self {
            generation,
            retired: None,
        }
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn retirement(&self) -> Option<&Retirement> {
        self.retired.as_ref()
    }

    pub fn check(&self) -> Result<(), Unavailable> {
        match &self.retired {
            Some(why) => Err(Unavailable::Retired(why.clone())),
            None => Ok(()),
        }
    }

    /// Retire once. Returns false when it had already retired, so close is
    /// idempotent and a later reason never overwrites the first.
    pub fn retire(&mut self, why: Retirement) -> bool {
        if self.retired.is_some() {
            return false;
        }
        self.retired = Some(why);
        true
    }

    /// Move a live presenter to a new compositor generation.
    pub fn restart(&mut self, generation: u64) -> Result<(), Unavailable> {
        self.check()?;
        self.generation = generation;
        Ok(())
    }

    /// Whether a delivery from the core may touch the presenter.
    pub fn accepts(&self, generation: u64) -> bool {
        self.retired.is_none() && generation == self.generation
    }
}

/// One message from a compositor thread, stamped with its generation.
#[derive(Clone, Debug, PartialEq)]
pub struct Delivery<T> {
    pub generation: u64,
    pub message: Message<T>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Message<T> {
    Frame(T),
    Stopped(String),
}

/// What the UI thread does with one drained batch.
#[derive(Debug, PartialEq)]
pub struct Batch<T> {
    /// Only the newest accepted frame is presented; older ones are superseded.
    pub frame: Option<T>,
    pub superseded: u64,
    /// Deliveries from another generation or after retirement.
    pub late: u64,
    pub stopped: Option<String>,
}

/// Sort a drained batch. Late deliveries are counted and dropped; a stop from
/// the current generation is reported once and ends the batch.
pub fn sort<T>(life: &Lifecycle, deliveries: impl IntoIterator<Item = Delivery<T>>) -> Batch<T> {
    let mut batch = Batch {
        frame: None,
        superseded: 0,
        late: 0,
        stopped: None,
    };
    for delivery in deliveries {
        if !life.accepts(delivery.generation) || batch.stopped.is_some() {
            batch.late += 1;
            continue;
        }
        match delivery.message {
            Message::Frame(frame) => {
                if batch.frame.replace(frame).is_some() {
                    batch.superseded += 1;
                }
            }
            Message::Stopped(why) => batch.stopped = Some(why),
        }
    }
    batch
}

/// Toplevels of one compositor, oldest first. The embedded area shows the
/// oldest live toplevel; when it closes the next one takes the area.
#[derive(Debug, Default)]
pub struct Toplevels {
    order: VecDeque<u64>,
    requested: BTreeMap<u64, (u32, u32)>,
}

impl Toplevels {
    pub fn created(&mut self, id: u64) {
        if !self.order.contains(&id) {
            self.order.push_back(id);
        }
    }

    pub fn destroyed(&mut self, id: u64) {
        self.order.retain(|known| *known != id);
        self.requested.remove(&id);
    }

    pub fn current(&self) -> Option<u64> {
        self.order.front().copied()
    }

    /// Returns the window to configure when the shown toplevel has not been
    /// asked for this size yet.
    pub fn resize(&mut self, size: (u32, u32)) -> Option<u64> {
        let id = self.current()?;
        if self.requested.get(&id) == Some(&size) {
            return None;
        }
        self.requested.insert(id, size);
        Some(id)
    }
}

/// Frame pacing between a compositor thread and its presenter.
///
/// The thread composites only when something changed and the presenter has
/// taken every frame sent so far, and it answers frame callbacks only when it
/// composites. A client that draws as fast as its frame callbacks come back
/// is then paced by the presenter's swap chain. Without this the thread
/// composited every turn, and each frame's posted wake reached the UI thread
/// while it was still presenting the last one, so its queue never emptied:
/// posted messages are dispatched ahead of input and paint, and the
/// embedder's loop starved. A presenter that stops taking frames (hidden, or
/// a lost wake) is sent one again every `fallback`.
#[derive(Debug)]
pub struct Pacer {
    fallback: Duration,
    dirty: bool,
    sent: u64,
    last_sent: Option<Instant>,
}

impl Pacer {
    /// How often a frame is sent to a presenter that is not taking them.
    pub const FALLBACK: Duration = Duration::from_millis(100);

    pub const fn new(fallback: Duration) -> Self {
        Self {
            fallback,
            dirty: false,
            sent: 0,
            last_sent: None,
        }
    }

    /// Something that is presented changed: a commit, damage, a new toplevel,
    /// or a new size or scale.
    pub fn damage(&mut self) {
        self.dirty = true;
    }

    /// Whether to composite now. taken: how many frames the presenter has
    /// taken from the queue so far.
    pub fn due(&self, taken: u64, now: Instant) -> bool {
        self.dirty
            && (taken >= self.sent
                || self
                    .last_sent
                    .is_none_or(|last| now.saturating_duration_since(last) >= self.fallback))
    }

    /// Whether the presenter has not taken every frame sent: the next one
    /// may be drawn in place of one it never saw.
    pub fn behind(&self, taken: u64) -> bool {
        taken < self.sent
    }

    /// A frame was composited and sent.
    pub fn sent(&mut self, now: Instant) {
        self.sent = self.sent.saturating_add(1);
        self.dirty = false;
        self.last_sent = Some(now);
    }

    /// Compositing produced nothing to send; wait for the next change.
    pub fn idle(&mut self) {
        self.dirty = false;
    }
}

/// One embedded compositor per process. The guard frees the slot when the
/// compositor thread that holds it ends.
#[derive(Debug, Default)]
pub struct Slot(AtomicBool);

#[derive(Debug)]
pub struct SlotGuard<'a>(&'a Slot);

impl Slot {
    pub const fn new() -> Self {
        Self(AtomicBool::new(false))
    }

    pub fn claim(&self) -> Result<SlotGuard<'_>, Unavailable> {
        self.0
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .map(|_| SlotGuard(self))
            .map_err(|_| Unavailable::Busy)
    }

    pub fn is_claimed(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }
}

impl Drop for SlotGuard<'_> {
    fn drop(&mut self) {
        self.0 .0.store(false, Ordering::Release);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pacer_sends_only_after_a_change() {
        let now = Instant::now();
        let mut pacer = Pacer::new(Pacer::FALLBACK);
        assert!(!pacer.due(0, now), "nothing changed");
        pacer.damage();
        assert!(pacer.due(0, now));
        pacer.sent(now);
        assert!(!pacer.due(1, now), "a sent frame clears the change");
        pacer.damage();
        pacer.idle();
        assert!(!pacer.due(1, now), "an empty composite clears the change");
    }

    #[test]
    fn pacer_waits_for_the_presenter_to_take_the_last_frame() {
        let start = Instant::now();
        let mut pacer = Pacer::new(Duration::from_millis(100));
        pacer.damage();
        pacer.sent(start);
        pacer.damage();
        let soon = start + Duration::from_millis(5);
        assert!(!pacer.due(0, soon), "the last frame is still queued");
        assert!(pacer.behind(0));
        assert!(!pacer.behind(1));
        assert!(pacer.due(1, soon), "the presenter took it");
        assert!(pacer.due(2, soon), "superseded frames count as taken");
    }

    #[test]
    fn pacer_resends_to_a_presenter_that_stopped_taking() {
        let start = Instant::now();
        let mut pacer = Pacer::new(Duration::from_millis(100));
        pacer.damage();
        pacer.sent(start);
        pacer.damage();
        assert!(!pacer.due(0, start + Duration::from_millis(99)));
        assert!(pacer.due(0, start + Duration::from_millis(100)));
        pacer.sent(start + Duration::from_millis(100));
        pacer.damage();
        assert!(
            !pacer.due(1, start + Duration::from_millis(150)),
            "two sent, one taken"
        );
        assert!(pacer.due(2, start + Duration::from_millis(150)));
    }

    fn session() -> Session {
        Session {
            display: "wayland-embed".into(),
            runtime: std::env::temp_dir().join("wawona-embed"),
            present: Present::Auto,
            dpi: 96,
        }
    }

    #[test]
    fn areas_refuse_oversize_and_overflow_and_allow_empty() {
        assert!(Area::new(0, 0, 0, 0).is_ok_and(|a| a.is_empty()));
        assert!(matches!(
            Area::new(0, 0, MAX_EXTENT + 1, 1),
            Err(Unavailable::Area(_))
        ));
        assert!(matches!(
            Area::new(i32::MAX - 10, 0, 11, 1),
            Err(Unavailable::Area(_))
        ));
        assert!(Area::new(i32::MAX - 10, 0, 10, 1).is_ok());
        assert!(Area::new(-20, -20, 40, 40).is_ok());
    }

    #[test]
    fn logical_size_follows_scale_and_is_never_zero() {
        let area = Area::new(0, 0, 300, 150).unwrap_or_else(|e| panic!("{e}"));
        let one = Scale::from_dpi(96).unwrap_or_else(|e| panic!("{e}"));
        let two = Scale::from_dpi(192).unwrap_or_else(|e| panic!("{e}"));
        let odd = Scale::from_dpi(144).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(area.logical(one), (300, 150));
        assert_eq!(area.logical(two), (150, 75));
        assert_eq!(area.logical(odd), (200, 100));
        let tiny = Area::new(0, 0, 1, 0).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(tiny.logical(two), (1, 1));
        assert!(Scale::from_dpi(0).is_err());
        assert!(Scale::from_dpi(10_000).is_err());
    }

    #[test]
    fn sessions_are_checked_and_classify_changes() {
        let base = session();
        assert!(base.check().is_ok());
        for bad in ["", ".", "..", "a/b", r"a\b", "x y"] {
            let s = Session {
                display: bad.into(),
                ..session()
            };
            assert!(matches!(s.check(), Err(Unavailable::Session(_))), "{bad:?}");
        }
        let relative = Session {
            runtime: PathBuf::from("relative"),
            ..session()
        };
        assert!(matches!(relative.check(), Err(Unavailable::Session(_))));
        assert_eq!(base.change(&session()), Change::None);
        assert_eq!(
            base.change(&Session {
                dpi: 120,
                ..session()
            }),
            Change::Scale
        );
        assert_eq!(
            base.change(&Session {
                present: Present::Cpu,
                ..session()
            }),
            Change::Presenter
        );
        assert_eq!(
            base.change(&Session {
                display: "wayland-2".into(),
                dpi: 120,
                ..session()
            }),
            Change::Restart
        );
    }

    #[test]
    fn retirement_is_first_reason_wins_and_idempotent() {
        let mut life = Lifecycle::new(next_generation());
        assert!(life.check().is_ok());
        assert!(life.retire(Retirement::ParentDestroyed));
        assert!(!life.retire(Retirement::Closed));
        assert!(!life.retire(Retirement::CoreStopped("late".into())));
        assert_eq!(life.retirement(), Some(&Retirement::ParentDestroyed));
        assert_eq!(
            life.check(),
            Err(Unavailable::Retired(Retirement::ParentDestroyed))
        );
        assert!(life.restart(next_generation()).is_err());
    }

    #[test]
    fn late_and_foreign_deliveries_never_reach_the_presenter() {
        let old = next_generation();
        let new = next_generation();
        let mut life = Lifecycle::new(old);
        assert!(life.restart(new).is_ok());
        let batch = sort(
            &life,
            vec![
                Delivery {
                    generation: old,
                    message: Message::Frame(1),
                },
                Delivery {
                    generation: new,
                    message: Message::Frame(2),
                },
                Delivery {
                    generation: new,
                    message: Message::Frame(3),
                },
                Delivery {
                    generation: old,
                    message: Message::Stopped("old core".into()),
                },
            ],
        );
        assert_eq!(batch.frame, Some(3));
        assert_eq!(batch.superseded, 1);
        assert_eq!(batch.late, 2);
        assert_eq!(batch.stopped, None);

        assert!(life.retire(Retirement::Closed));
        let after = sort(
            &life,
            vec![Delivery {
                generation: new,
                message: Message::Frame(4),
            }],
        );
        assert_eq!(after.frame, None);
        assert_eq!(after.late, 1);
    }

    #[test]
    fn a_stop_ends_the_batch() {
        let generation = next_generation();
        let life = Lifecycle::new(generation);
        let batch = sort(
            &life,
            vec![
                Delivery {
                    generation,
                    message: Message::Frame(1),
                },
                Delivery {
                    generation,
                    message: Message::Stopped("panic".into()),
                },
                Delivery {
                    generation,
                    message: Message::Frame(2),
                },
            ],
        );
        assert_eq!(batch.frame, Some(1));
        assert_eq!(batch.stopped.as_deref(), Some("panic"));
        assert_eq!(batch.late, 1);
    }

    #[test]
    fn generations_are_unique() {
        let a = next_generation();
        let b = next_generation();
        assert_ne!(a, b);
    }

    #[test]
    fn the_oldest_live_toplevel_takes_the_area_and_is_configured_once_per_size() {
        let mut tops = Toplevels::default();
        assert_eq!(tops.resize((10, 10)), None);
        tops.created(7);
        tops.created(9);
        tops.created(7);
        assert_eq!(tops.current(), Some(7));
        assert_eq!(tops.resize((10, 10)), Some(7));
        assert_eq!(tops.resize((10, 10)), None);
        assert_eq!(tops.resize((20, 10)), Some(7));
        tops.destroyed(7);
        assert_eq!(tops.current(), Some(9));
        assert_eq!(tops.resize((20, 10)), Some(9));
        tops.destroyed(9);
        assert_eq!(tops.current(), None);
    }

    #[test]
    fn one_compositor_slot_per_process() {
        let slot = Slot::new();
        let guard = slot.claim();
        assert!(guard.is_ok());
        assert!(matches!(slot.claim(), Err(Unavailable::Busy)));
        drop(guard);
        assert!(!slot.is_claimed());
        assert!(slot.claim().is_ok());
    }

    #[test]
    fn every_refusal_has_a_reason() {
        let all = [
            Unavailable::Parent,
            Unavailable::ForeignThread,
            Unavailable::Area("a"),
            Unavailable::Session("s"),
            Unavailable::Busy,
            Unavailable::RuntimeConflict,
            Unavailable::Runtime("r".into()),
            Unavailable::Xkb,
            Unavailable::Core("c".into()),
            Unavailable::Window("w".into()),
            Unavailable::Gpu("g".into()),
            Unavailable::Retired(Retirement::CoreStopped("x".into())),
        ];
        for reason in all {
            assert_ne!(reason.to_string(), "");
        }
    }
}
