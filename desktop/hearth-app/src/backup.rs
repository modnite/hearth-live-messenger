//! Keeping this account's backup in step with its other devices (see `hearth_core::backup_sync`): put back at a password sign-in, saved
//! again once a day, by "Back up now" and when the password changes.
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use hearth_core::backup_sync::{BackupSync, SignInRestore};
use hearth_core::Account;
use serde_json::{Map, Value};
use slint::{ComponentHandle, SharedString};

use crate::app::{friendly, ui, App};
use crate::prefs::Prefs;
use crate::MainState;

/// The popup that asks for the password the account had when its backup was made.
pub const KEY: &str = "backup-restore";
/// What belongs to this computer and not to the account.
const LOCAL: [&str; 6] = ["mic", "speaker", "camera", "list_w", "list_h", "update_notified"];
const CHECK_EVERY: Duration = Duration::from_secs(3600);
const DAY_MS: i64 = 20 * 3600 * 1000;

/// Nobody had signed in on this computer when Hearth started, so a backup may set how it looks.
static NEW_INSTALL: AtomicBool = AtomicBool::new(false);

pub fn note_install() {
    NEW_INSTALL.store(!hearth_core::store::sign_in_file().exists(), Ordering::Relaxed);
}

fn new_install() -> bool {
    NEW_INSTALL.load(Ordering::Relaxed)
}

#[derive(Default)]
pub struct Backup {
    sync: RefCell<Option<BackupSync>>,
    task: RefCell<Option<tokio::task::JoinHandle<()>>>,
    /// The password just typed, while the popup asks for the earlier one.
    password: RefCell<Option<String>>,
}

impl Backup {
    pub fn sync(&self) -> Option<BackupSync> {
        self.sync.borrow().clone()
    }

    pub fn stop(&self) {
        if let Some(t) = self.task.borrow_mut().take() {
            t.abort();
        }
        *self.sync.borrow_mut() = None;
        *self.password.borrow_mut() = None;
    }
}

fn dump() -> Option<Map<String, Value>> {
    let Ok(Value::Object(mut all)) = serde_json::to_value(Prefs::load()) else { return None };
    all.retain(|k, _| !LOCAL.contains(&k.as_str()));
    Some(all)
}

/// `now` with a backup's settings put over it.
fn merged(now: &Prefs, from: Map<String, Value>) -> Prefs {
    let Ok(Value::Object(mut all)) = serde_json::to_value(now) else { return now.clone() };
    for (k, v) in from {
        if !LOCAL.contains(&k.as_str()) && all.contains_key(&k) {
            all.insert(k, v);
        }
    }
    let mut p: Prefs = serde_json::from_value(Value::Object(all)).unwrap_or_else(|_| now.clone());
    // The photo itself stays on the computer it was chosen on.
    if p.wallpaper == crate::wallpaper::PHOTO && !crate::wallpaper::photo_path().exists() {
        p.wallpaper = Prefs::default().wallpaper;
    }
    p
}

fn put_back(settings: Map<String, Value>) {
    ui(move |app| {
        let p = merged(&app.prefs.borrow(), settings);
        p.save();
        crate::sounds::set_prefs(p.chat_sounds, p.sounds);
        *app.prefs.borrow_mut() = p;
        app.apply_look();
    });
}

/// Someone signed in; `password` when they typed it (not when this computer was remembered).
pub fn start(app: &Rc<App>, account: &Arc<Account>, server_url: &str, password: Option<String>) {
    app.backup.stop();
    let sync = BackupSync::new(
        account.session().clone(),
        server_url,
        BackupSync::default_path(),
        Some(account.protector().clone()),
        Arc::new(dump),
        Arc::new(put_back),
    );
    *app.backup.sync.borrow_mut() = Some(sync.clone());
    let task = tokio::spawn(async move {
        if let Some(password) = password {
            for wait in [0u64, 15, 60] {
                tokio::time::sleep(Duration::from_secs(wait)).await;
                match sync.signed_in(&password, new_install()).await {
                    Ok(SignInRestore::NeedsEarlierPassword) => {
                        ui(move |app| {
                            *app.backup.password.borrow_mut() = Some(password);
                            ask(&app);
                        });
                        break;
                    }
                    Ok(SignInRestore::Restored) => {
                        ui(|app| show_restored(&app));
                        break;
                    }
                    Ok(_) => break,
                    Err(e) => log::warn!("backup at sign-in: {e}"),
                }
            }
        }
        loop {
            if chrono::Utc::now().timestamp_millis() - sync.last_at() > DAY_MS {
                if let Err(e) = sync.save().await {
                    log::warn!("backup: {e}");
                }
            }
            tokio::time::sleep(CHECK_EVERY).await;
        }
    });
    *app.backup.task.borrow_mut() = Some(task);
}

/// The keys are here: chats and files that could not be read now can.
fn show_restored(app: &Rc<App>) {
    app.reload_everything();
    let open: Vec<_> = app.convs.borrow().values().cloned().collect();
    for c in open {
        c.reload(app);
    }
}

fn ask(app: &Rc<App>) {
    app.prompt(KEY, "Restore your backup", "", "The password you had before", "", "Restore");
    let s = app.main.global::<MainState>();
    s.set_dialog_secret(true);
    s.set_dialog_cancel("Start fresh".into());
}

/// "Restore" or "Start fresh" in the popup.
pub fn answered(app: &Rc<App>, restore: bool) {
    let s = app.main.global::<MainState>();
    let (Some(sync), Some(password)) = (app.backup.sync(), app.backup.password.borrow().clone()) else {
        s.set_dialog_open(false);
        return;
    };
    let earlier = s.get_dialog_text().to_string();
    if restore && earlier.is_empty() {
        return;
    }
    s.set_dialog_busy(true);
    s.set_dialog_error(SharedString::new());
    tokio::spawn(async move {
        let r = if restore {
            sync.restore_with(&earlier, &password, new_install()).await
        } else {
            sync.start_fresh(&password).await.map(|_| SignInRestore::Fresh)
        };
        ui(move |app| {
            let s = app.main.global::<MainState>();
            s.set_dialog_busy(false);
            match r {
                Ok(SignInRestore::NeedsEarlierPassword) => s.set_dialog_error("That is not the password this backup was made under.".into()),
                Ok(done) => {
                    s.set_dialog_open(false);
                    *app.backup.password.borrow_mut() = None;
                    if done == SignInRestore::Restored {
                        show_restored(&app);
                    }
                }
                Err(e) => s.set_dialog_error(friendly(&e).into()),
            }
        });
    });
}

/// "Last backup: today at 3:02 AM", for Options.
pub fn last_line(at: i64) -> String {
    use chrono::TimeZone;
    let Some(when) = (at > 0).then(|| chrono::Local.timestamp_millis_opt(at).single()).flatten() else {
        return "Last backup: none yet".into();
    };
    let days = (chrono::Local::now().date_naive() - when.date_naive()).num_days();
    let day = match days {
        0 => "today".to_string(),
        1 => "yesterday".to_string(),
        _ => when.format("%-d %b").to_string(),
    };
    format!("Last backup: {day} at {}", when.format("%-I:%M %p"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_backup_sets_the_look_but_not_what_belongs_to_this_computer() {
        let now = Prefs { mic: Some("Desk mic".into()), list_w: 400.0, ..Prefs::default() };
        let there = Prefs { theme: 1, accent: 3, mic: Some("Headset".into()), wallpaper: "accent".into(), ..Prefs::default() };
        let Ok(Value::Object(from)) = serde_json::to_value(&there) else { panic!() };
        let p = merged(&now, from);
        assert_eq!((p.theme, p.accent, p.wallpaper.as_str()), (1, 3, "accent"));
        assert_eq!((p.mic.as_deref(), p.list_w), (Some("Desk mic"), 400.0));
    }
}
