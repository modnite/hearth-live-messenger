//! The Windows notification of an incoming call: Answer and Decline, on screen until the ring is over. (The crate that
//! shows the other toasts can't take one back.) Silent, because Hearth plays its own ringtone.
use parking_lot::Mutex;
use std::collections::HashMap;
use windows::core::{IInspectable, Interface, HSTRING};
use windows::Data::Xml::Dom::XmlDocument;
use windows::Foundation::TypedEventHandler;
use windows::UI::Notifications::{ToastActivatedEventArgs, ToastNotification, ToastNotificationManager, ToastNotifier};

static UP: Mutex<Option<HashMap<String, ToastNotification>>> = Mutex::new(None);

fn escape(s: &str) -> String {
    s.chars().filter(|c| !c.is_control()).collect::<String>().replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn notifier() -> windows::core::Result<ToastNotifier> {
    ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(crate::notify::AUMID))
}

/// False when Windows won't show it.
pub fn show(room_id: &str, who: &str) -> bool {
    let r = try_show(room_id, who);
    if let Err(e) = &r {
        log::warn!("call notification: {e}");
    }
    r.is_ok()
}

fn try_show(room_id: &str, who: &str) -> windows::core::Result<()> {
    let icon = crate::notify::icon_file()
        .map(|p| format!(r#"<image placement="appLogoOverride" src="file:///{}"/>"#, escape(&p.to_string_lossy())))
        .unwrap_or_default();
    let xml = XmlDocument::new()?;
    xml.LoadXml(&HSTRING::from(format!(
        r#"<toast scenario="incomingCall" launch="open" useButtonStyle="true"><visual><binding template="ToastGeneric">{icon}<text>{}</text><text>is calling you</text></binding></visual><actions><action content="Answer" arguments="answer" hint-buttonStyle="Success"/><action content="Decline" arguments="decline" hint-buttonStyle="Critical"/></actions><audio silent="true"/></toast>"#,
        escape(who)
    )))?;
    let toast = ToastNotification::CreateToastNotification(&xml)?;
    let room = room_id.to_string();
    toast.Activated(&TypedEventHandler::<ToastNotification, IInspectable>::new(move |_, args| {
        let what = args.as_ref().and_then(|a| a.cast::<ToastActivatedEventArgs>().ok()).and_then(|a| a.Arguments().ok()).map(|a| a.to_string()).unwrap_or_default();
        let room = room.clone();
        crate::app::ui(move |app| match what.as_str() {
            "answer" => crate::calls::answer_ring(app, &room),
            "decline" => crate::calls::decline_ring(app, &room),
            _ => {
                app.open_room(&room);
            }
        });
        Ok(())
    }))?;
    notifier()?.Show(&toast)?;
    UP.lock().get_or_insert_with(HashMap::new).insert(room_id.to_string(), toast);
    Ok(())
}

pub fn hide(room_id: &str) {
    let toast = UP.lock().as_mut().and_then(|m| m.remove(room_id));
    if let Some(t) = toast {
        let _ = notifier().and_then(|n| n.Hide(&t));
    }
}
