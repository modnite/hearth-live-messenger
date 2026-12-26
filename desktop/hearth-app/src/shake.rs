//! The nudge: a short shake of the chat window.
use crate::ConversationWindow;
use slint::winit_030::WinitWindowAccessor;
use slint::{ComponentHandle, PhysicalPosition, Timer, TimerMode, Weak};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

const OFFSETS: [(i32, i32); 8] = [(-8, 0), (8, 3), (-6, -3), (6, 2), (-4, 0), (4, -2), (-2, 1), (0, 0)];
const STEP: Duration = Duration::from_millis(35);
/// In a flood a new shake starts at most this often.
const EVERY: Duration = Duration::from_millis(1000);
/// Nudges closer together than this are a flood (an autoclicker), not someone clicking.
const FLOOD: Duration = Duration::from_millis(45);

/// Tells a flood of nudges from someone clicking fast.
#[derive(Default)]
pub struct Pace(Cell<Option<Instant>>);

impl Pace {
    pub const fn new() -> Pace {
        Pace(Cell::new(None))
    }

    /// Notes a nudge that stands for `count` of them; true if it is part of a flood.
    pub fn flood(&self, now: Instant, count: u32) -> bool {
        let last = self.0.replace(Some(now));
        count > 1 || last.is_some_and(|at| now.saturating_duration_since(at) < FLOOD)
    }
}

/// A shake going on.
struct Shaking {
    win: Weak<ConversationWindow>,
    step: Cell<usize>,
    /// Steps to wait before the first one.
    wait: Cell<u32>,
    /// Where the window belongs. None where a window can't be moved.
    home: Cell<Option<PhysicalPosition>>,
    started: Cell<bool>,
    timer: Timer,
}

thread_local! {
    static NOW: RefCell<Option<Rc<Shaking>>> = const { RefCell::new(None) };
    static LAST: Cell<Option<Instant>> = const { Cell::new(None) };
    static PACE: Pace = const { Pace::new() };
}

/// Every nudge shakes the window at once: one that comes during a shake starts it over from the window's own place, so it can't creep across the
/// screen. A flood shakes it once a second, and in between it sits still and can be used.
pub fn shake(w: &ConversationWindow, count: u32) {
    let now = Instant::now();
    if PACE.with(|p| p.flood(now, count)) && LAST.get().is_some_and(|at| now - at < EVERY) {
        return;
    }
    LAST.set(Some(now));
    if let Some(s) = NOW.with(|n| n.borrow().clone()).filter(|s| s.timer.running()) {
        if s.win.upgrade().is_some_and(|x| std::ptr::eq(x.window(), w.window())) {
            if s.wait.get() == 0 {
                s.step.set(0);
                s.timer.restart();
                s.tick();
            }
            return;
        }
        // another chat was shaking: put it back first
        s.step.set(OFFSETS.len() - 1);
        s.wait.set(0);
        s.tick();
        s.timer.stop();
    }
    // a chat the nudge just opened has no place on the screen yet: give the desktop a moment to put it there
    let wait = if w.window().is_visible() && w.window().position() != PhysicalPosition::default() { 0 } else { 6 };
    let s = Rc::new(Shaking { win: w.as_weak(), step: Cell::new(0), wait: Cell::new(wait), home: Cell::new(None), started: Cell::new(false), timer: Timer::default() });
    let weak = Rc::downgrade(&s);
    s.timer.start(TimerMode::Repeated, STEP, move || {
        if let Some(s) = weak.upgrade() {
            s.tick();
        }
    });
    NOW.with(|n| *n.borrow_mut() = Some(s.clone()));
    s.tick();
}

impl Shaking {
    fn tick(&self) {
        if self.wait.get() > 0 {
            self.wait.set(self.wait.get() - 1);
            return;
        }
        let i = self.step.replace(self.step.get() + 1);
        let (Some(w), Some((dx, dy))) = (self.win.upgrade(), OFFSETS.get(i).copied()) else {
            self.timer.stop();
            return;
        };
        if !self.started.replace(true) {
            // Wayland never tells a window where it is, nor lets it move
            let can_move = w.window().with_winit_window(|x| x.outer_position().is_ok()).unwrap_or(true);
            self.home.set(can_move.then(|| w.window().position()));
        }
        match self.home.get() {
            Some(home) => {
                let p = home_now(home, w.window().position());
                self.home.set(Some(p));
                w.window().set_position(PhysicalPosition::new(p.x + dx, p.y + dy));
            }
            None => {
                w.set_shake_x(dx as f32);
                w.set_shake_y(dy as f32);
            }
        }
    }
}

/// Further away than a shake can take it (the desktop may be a step behind), the window was dragged: it belongs there now.
fn home_now(home: PhysicalPosition, at: PhysicalPosition) -> PhysicalPosition {
    if (at.x - home.x).abs() > 20 || (at.y - home.y).abs() > 20 {
        at
    } else {
        home
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fast_clicking_is_not_a_flood() {
        let (p, t) = (Pace::new(), Instant::now());
        let at = |ms| t + Duration::from_millis(ms);
        assert!(!p.flood(at(0), 1));
        assert!(!p.flood(at(80), 1));
        assert!(!p.flood(at(160), 1));
        assert!(p.flood(at(170), 1));
        assert!(p.flood(at(400), 3));
    }

    #[test]
    fn a_shake_never_moves_home_but_a_drag_does() {
        let home = PhysicalPosition::new(100, 100);
        for (dx, dy) in OFFSETS {
            assert_eq!(home_now(home, PhysicalPosition::new(100 + dx, 100 + dy)), home);
        }
        assert_eq!(home_now(home, PhysicalPosition::new(180, 100)).x, 180);
    }
}
