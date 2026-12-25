//! The nudge: a short shake of the chat window.
use crate::ConversationWindow;
use slint::winit_030::WinitWindowAccessor;
use slint::{ComponentHandle, PhysicalPosition, Timer, TimerMode};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

const OFFSETS: [(i32, i32); 8] = [(-8, 0), (8, 3), (-6, -3), (6, 2), (-4, 0), (4, -2), (-2, 1), (0, 0)];
/// A new shake starts at most this often.
const EVERY: Duration = Duration::from_millis(1000);

thread_local! {
    /// The shake going on now, if any; a nudge in the middle of one doesn't start a second.
    static RUNNING: RefCell<Option<Timer>> = const { RefCell::new(None) };
    static LAST: Cell<Option<Instant>> = const { Cell::new(None) };
}

pub fn shake(w: &ConversationWindow) {
    if RUNNING.with(|r| r.borrow().as_ref().map(|t| t.running()).unwrap_or(false)) {
        return;
    }
    // Nudges one after another shake it once a second. In between the window sits where it belongs, so it can't creep across the screen and can still
    // be moved and used.
    if LAST.get().is_some_and(|at| at.elapsed() < EVERY) {
        return;
    }
    LAST.set(Some(Instant::now()));
    let weak = w.as_weak();
    // a chat the nudge just opened has no place on the screen yet: give the desktop a moment to put it there
    let wait = Cell::new(if w.window().is_visible() && w.window().position() != PhysicalPosition::default() { 0 } else { 6 });
    let step = Cell::new(0);
    let start: Rc<Cell<Option<PhysicalPosition>>> = Rc::new(Cell::new(None));
    let timer = Timer::default();
    timer.start(TimerMode::Repeated, Duration::from_millis(35), move || {
        if wait.get() > 0 {
            wait.set(wait.get() - 1);
            return;
        }
        let i = step.replace(step.get() + 1);
        let w = weak.upgrade();
        let (Some(w), Some((dx, dy))) = (w, OFFSETS.get(i).copied()) else {
            RUNNING.with(|r| {
                if let Some(t) = r.borrow().as_ref() {
                    t.stop();
                }
            });
            return;
        };
        if i == 0 {
            // Wayland never tells a window where it is, nor lets it move
            let can_move = w.window().with_winit_window(|x| x.outer_position().is_ok()).unwrap_or(true);
            start.set(can_move.then(|| w.window().position()));
        }
        match start.get() {
            Some(p) => w.window().set_position(PhysicalPosition::new(p.x + dx, p.y + dy)),
            None => {
                w.set_shake_x(dx as f32);
                w.set_shake_y(dy as f32);
            }
        }
    });
    RUNNING.with(|r| *r.borrow_mut() = Some(timer));
}
