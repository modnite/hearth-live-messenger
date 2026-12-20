//! Desktop notifications for messages that arrive while their chat window is closed.
pub fn message(who: &str, body: &str) {
    let who = who.to_string();
    let body: String = body.chars().take(160).collect();
    std::thread::spawn(move || {
        let _ = notify_rust::Notification::new().appname("Hearth Live Messenger").summary(&who).body(&body).show();
    });
}

pub fn call(who: &str) {
    message(who, "is calling you");
}
