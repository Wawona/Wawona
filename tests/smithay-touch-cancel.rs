use smithay::input::{Seat, SeatHandler, SeatState};
use smithay::input::touch::{DownEvent, UpEvent, MotionEvent, ShapeEvent, OrientationEvent, TouchHandle, TouchTarget};
use smithay::utils::{IsAlive, Serial};
use wayland_server::protocol::wl_surface::WlSurface;

#[derive(Clone, Debug, PartialEq)]
struct Target(u32);

impl IsAlive for Target {
    fn alive(&self) -> bool { true }
}

struct State {
    seat_state: SeatState<Self>,
    log: Vec<(u32, &'static str)>,
}

impl SeatHandler for State {
    type KeyboardFocus = WlSurface;
    type PointerFocus = WlSurface;
    type TouchFocus = Target;
    fn seat_state(&mut self) -> &mut SeatState<Self> { &mut self.seat_state }
}

impl TouchTarget<State> for Target {
    fn down(&self, _: &Seat<State>, s: &mut State, _: &DownEvent, _: Serial) { s.log.push((self.0, "down")); }
    fn up(&self, _: &Seat<State>, s: &mut State, _: &UpEvent, _: Serial) { s.log.push((self.0, "up")); }
    fn motion(&self, _: &Seat<State>, s: &mut State, _: &MotionEvent, _: Serial) { s.log.push((self.0, "motion")); }
    fn frame(&self, _: &Seat<State>, s: &mut State, _: Serial) { s.log.push((self.0, "frame")); }
    fn cancel(&self, _: &Seat<State>, s: &mut State, _: Serial) { s.log.push((self.0, "cancel")); }
    fn shape(&self, _: &Seat<State>, _: &mut State, _: &ShapeEvent, _: Serial) {}
    fn orientation(&self, _: &Seat<State>, _: &mut State, _: &OrientationEvent, _: Serial) {}
}

fn setup() -> (State, TouchHandle<State>) {
    let mut s = State { seat_state: SeatState::new(), log: Vec::new() };
    let mut seat = s.seat_state.new_seat("touch-cancel-regression");
    let touch = seat.add_touch();
    (s, touch)
}
fn down(t: &TouchHandle<State>, s: &mut State, slot: u32, target: u32) {
    t.down(s, Some((Target(target), (0.0, 0.0).into())), &DownEvent {
        slot: Some(slot).into(), location: (12.0, 34.0).into(), serial: 1u32.into(), time: 1,
    });
}
fn up(t: &TouchHandle<State>, s: &mut State, slot: u32) {
    t.up(s, &UpEvent { slot: Some(slot).into(), serial: 2u32.into(), time: 2 });
}

#[test]
fn framed_and_unframed_cancellation_repeated_and_reused_slot() {
    let (mut s,t) = setup();
    down(&t,&mut s,0,1);
    t.frame(&mut s);
    t.cancel(&mut s);
    t.cancel(&mut s);
    up(&t,&mut s,0);
    t.frame(&mut s);
    assert_eq!(s.log, [(1,"down"),(1,"frame"),(1,"cancel")]);
    down(&t,&mut s,0,2);
    t.cancel(&mut s);
    t.frame(&mut s);
    assert_eq!(&s.log[3..], [(2,"down"),(2,"cancel")]);
    down(&t,&mut s,0,3);
    t.frame(&mut s);
    up(&t,&mut s,0);
    t.frame(&mut s);
    t.cancel(&mut s);
    assert_eq!(&s.log[5..], [(3,"down"),(3,"frame"),(3,"up"),(3,"frame")]);
}

#[test]
fn multi_contact_cancel_notifies_each_active_target_once() {
    let (mut s,t) = setup();
    down(&t,&mut s,0,1);
    down(&t,&mut s,1,1);
    t.frame(&mut s);
    down(&t,&mut s,2,2);
    down(&t,&mut s,3,3);
    up(&t,&mut s,3);
    s.log.clear();
    t.cancel(&mut s);
    t.cancel(&mut s);
    t.frame(&mut s);
    s.log.sort_unstable();
    // The default grab deliberately retains the first target for the sequence.
    assert_eq!(s.log, [(1,"cancel")]);
    down(&t,&mut s,2,2);
    t.frame(&mut s);
    t.cancel(&mut s);
    assert_eq!(&s.log[1..], [(2,"down"),(2,"frame"),(2,"cancel")]);
}
