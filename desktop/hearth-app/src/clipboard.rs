//! Copy text: Slint's own clipboard through a hidden text input is not reachable from Rust, so
//! use the platform clipboard crate.
/// Text copied from a page or a document, with its bullets, bold and links kept as message formatting; `None` when it has none.
pub fn formatted() -> Option<String> {
    let html = arboard::Clipboard::new().ok()?.get().html().ok()?;
    hearth_core::format::from_html(&html)
}

pub fn set_text(_window: &slint::Window, text: &str) {
    if let Ok(mut c) = arboard::Clipboard::new() {
        let _ = c.set_text(text.to_string());
    }
}
