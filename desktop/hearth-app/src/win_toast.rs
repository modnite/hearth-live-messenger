//! Windows notifications that Hearth can take back (the crate that shows the update notice can't). An incoming call: Answer and
//! Decline, on screen until the ring is over. A message: one for each chat, gone from the screen and from the notification centre once
//! the chat is read. Both silent, because Hearth plays its own sounds.
use parking_lot::Mutex;
use std::collections::HashMap;
use windows::core::{IInspectable, Interface, HSTRING};
use windows::Data::Xml::Dom::XmlDocument;
use windows::Foundation::TypedEventHandler;
use windows::UI::Notifications::{ToastActivatedEventArgs, ToastNotification, ToastNotificationManager, ToastNotifier};

/// The calls, and the last message of each chat: a click is only heard while its notification is kept.
static UP: Mutex<Option<HashMap<String, ToastNotification>>> = Mutex::new(None);
static CHATS: Mutex<Option<HashMap<String, ToastNotification>>> = Mutex::new(None);
const CHAT_GROUP: &str = "chat";

fn escape(s: &str) -> String {
    s.chars().filter(|c| !c.is_control()).collect::<String>().replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn icon() -> String {
    crate::notify::icon_file()
        .map(|p| format!(r#"<image placement="appLogoOverride" src="file:///{}"/>"#, escape(&p.to_string_lossy())))
        .unwrap_or_default()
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
    let icon = icon();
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

/// A chat's message, in place of the one before it. False when Windows won't show it.
pub fn message(room_id: &str, who: &str, body: &str) -> bool {
    let r = try_message(room_id, who, body);
    if let Err(e) = &r {
        log::warn!("message notification: {e}");
    }
    r.is_ok()
}

fn try_message(room_id: &str, who: &str, body: &str) -> windows::core::Result<()> {
    let xml = XmlDocument::new()?;
    xml.LoadXml(&HSTRING::from(format!(
        r#"<toast launch="open"><visual><binding template="ToastGeneric">{}<text>{}</text><text>{}</text></binding></visual><actions><action content="Mark as read" arguments="read"/></actions><audio silent="true"/></toast>"#,
        icon(),
        escape(who),
        escape(body)
    )))?;
    let toast = ToastNotification::CreateToastNotification(&xml)?;
    toast.SetTag(&HSTRING::from(room_id))?;
    toast.SetGroup(&HSTRING::from(CHAT_GROUP))?;
    let room = room_id.to_string();
    toast.Activated(&TypedEventHandler::<ToastNotification, IInspectable>::new(move |_, args| {
        let what = args.as_ref().and_then(|a| a.cast::<ToastActivatedEventArgs>().ok()).and_then(|a| a.Arguments().ok()).map(|s| s.to_string());
        let click = if what.as_deref() == Some("read") { crate::notify::Click::Read } else { crate::notify::Click::Open };
        crate::notify::act(room.clone(), click, None);
        Ok(())
    }))?;
    notifier()?.Show(&toast)?;
    CHATS.lock().get_or_insert_with(HashMap::new).insert(room_id.to_string(), toast);
    Ok(())
}

pub fn clear(room_id: &str) {
    let up = CHATS.lock().as_mut().and_then(|m| m.remove(room_id));
    if up.is_some() {
        let app = HSTRING::from(crate::notify::AUMID);
        let _ = ToastNotificationManager::History()
            .and_then(|h| h.RemoveGroupedTagWithId(&HSTRING::from(room_id), &HSTRING::from(CHAT_GROUP), &app));
    }
}

pub fn clear_all() {
    let up = CHATS.lock().take();
    if up.is_some() {
        let _ = ToastNotificationManager::History().and_then(|h| h.ClearWithId(&HSTRING::from(crate::notify::AUMID)));
    }
}
