//! The nudge: a short shake of the window.
use slint::{ComponentHandle, PhysicalPosition, Timer, TimerMode};
use std::cell::Cell;
use std::rc::Rc;

pub fn shake<C: ComponentHandle + 'static>(c: &C) {
    let start = c.window().position();
    let weak = c.as_weak();
    let step = Rc::new(Cell::new(0));
    let timer = Rc::new(Timer::default());
    let t2 = Rc::downgrade(&timer);
    let offsets = [(-8, 0), (8, 3), (-6, -3), (6, 2), (-4, 0), (4, -2), (-2, 1), (0, 0)];
    timer.start(TimerMode::Repeated, std::time::Duration::from_millis(35), move || {
        let i = step.get();
        let Some(c) = weak.upgrade() else { return };
        if i >= offsets.len() {
            c.window().set_position(start);
            if let Some(t) = t2.upgrade() {
                t.stop();
            }
            return;
        }
        let (dx, dy) = offsets[i];
        c.window().set_position(PhysicalPosition::new(start.x + dx, start.y + dy));
        step.set(i + 1);
    });
    // keep the timer alive until it stops itself
    let keep = timer.clone();
    Timer::single_shot(std::time::Duration::from_millis(400), move || drop(keep));
    drop(timer);
}
