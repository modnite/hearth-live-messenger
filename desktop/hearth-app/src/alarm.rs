//! The alarm window (ui/alarm.slint): what the server says after a long run of nudges sent from here, with a siren.
use crate::AlarmWindow;
use slint::{ComponentHandle, Timer, TimerMode};
use std::cell::RefCell;
use std::time::Duration;

/// How long Close waits.
const HOLD: Duration = Duration::from_secs(5);
/// The siren stops by itself, also with nobody at the computer.
const SIREN: Duration = Duration::from_secs(20);

thread_local! {
    static OPEN: RefCell<Option<(AlarmWindow, Timer, Timer)>> = const { RefCell::new(None) };
}

pub fn show(text: &str) {
    if OPEN.with(|o| o.borrow().is_some()) {
        return;
    }
    let w = match AlarmWindow::new() {
        Ok(w) => w,
        Err(e) => {
            log::error!("alarm window: {e}");
            return;
        }
    };
    w.global::<crate::H>().set_mode(crate::tray::dark() as i32);
    w.set_text(text.into());
    w.on_close(close);
    let weak = w.as_weak();
    w.window().on_close_requested(move || {
        if weak.upgrade().is_some_and(|w| w.get_held()) {
            return slint::CloseRequestResponse::KeepWindowShown;
        }
        close();
        slint::CloseRequestResponse::HideWindow
    });
    let hold = Timer::default();
    let weak = w.as_weak();
    hold.start(TimerMode::SingleShot, HOLD, move || {
        if let Some(w) = weak.upgrade() {
            w.set_held(false);
        }
    });
    let siren = Timer::default();
    siren.start(TimerMode::SingleShot, SIREN, || crate::sounds::alarm(false));
    if let Err(e) = w.show() {
        log::error!("alarm window: {e}");
        return;
    }
    crate::sounds::alarm(true);
    crate::front::call_attention(&w);
    OPEN.with(|o| *o.borrow_mut() = Some((w, hold, siren)));
}

fn close() {
    crate::sounds::alarm(false);
    // Not dropped here: this runs inside the window's own callback.
    Timer::single_shot(Duration::ZERO, || {
        if let Some((w, ..)) = OPEN.with(|o| o.borrow_mut().take()) {
            let _ = w.hide();
        }
    });
}
