//! Copy text: Slint's own clipboard through a hidden text input is not reachable from Rust, so
//! use the platform clipboard crate.
pub fn set_text(_window: &slint::Window, text: &str) {
    if let Ok(mut c) = arboard::Clipboard::new() {
        let _ = c.set_text(text.to_string());
    }
}
