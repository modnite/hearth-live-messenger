//! Copy text: Slint's own clipboard through a hidden text input is not reachable from Rust, so
//! use the platform clipboard crate.
/// Text copied from a page or a document, with its bullets, bold and links kept as message formatting; `None` when it has none.
pub fn formatted() -> Option<String> {
    let html = arboard::Clipboard::new().ok()?.get().html().ok()?;
    hearth_core::format::from_html(&html)
}

/// A copied picture as PNG, when there is one and no text with it (a page or a document often copies both).
pub fn picture() -> Option<Vec<u8>> {
    let mut c = arboard::Clipboard::new().ok()?;
    if c.get_text().is_ok_and(|t| !t.trim().is_empty()) {
        return None;
    }
    let p = c.get_image().ok()?;
    let mut out = vec![];
    use image::ImageEncoder;
    image::codecs::png::PngEncoder::new(&mut out).write_image(&p.bytes, p.width as u32, p.height as u32, image::ExtendedColorType::Rgba8).ok()?;
    Some(out)
}

pub fn set_text(_window: &slint::Window, text: &str) {
    if let Ok(mut c) = arboard::Clipboard::new() {
        let _ = c.set_text(text.to_string());
    }
}
