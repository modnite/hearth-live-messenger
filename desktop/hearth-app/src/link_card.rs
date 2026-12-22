//! Link previews in message bubbles (Android's LinkCard): the message's first link, never in an encrypted chat.
//!
//! The server reads the page; this app only loads the card's picture, as Android does. A card is asked for once its
//! message is in view, kept while the app runs, and shown complete (its picture included), so it changes the transcript once.
use crate::app::{ui, App};
use crate::*;
use hearth_core::models::LinkPreview;
use hearth_core::stickers::StickerService;
use slint::{ComponentHandle, Image, Model, Rgba8Pixel, SharedPixelBuffer};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

/// The picture's place on the card.
pub const WIDTH: f32 = 260.0;
pub const HEIGHT: f32 = 110.0;
const ROUND: f32 = 10.0;
/// Cards kept that no open chat shows.
const KEEP: usize = 200;
const RETRY: Duration = Duration::from_secs(60);
const PICTURE_WAIT: Duration = Duration::from_secs(8);
static ASKING: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(3);
static DECODING: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(1);

enum Card {
    Asked,
    /// the page has nothing to show
    Nothing,
    /// the server did not answer; asked again after a while
    Failed(Instant),
    Ready(LinkInfo),
}

thread_local! {
    static CARDS: RefCell<HashMap<String, Card>> = RefCell::default();
}

/// Android's pattern: https?://[^\s<>"']+[^\s<>"'.,;:!?)]
fn first_url(text: &str) -> Option<&str> {
    let mut from = 0;
    while let Some(at) = text[from..].find("http").map(|i| i + from) {
        let rest = &text[at..];
        let head = if rest.starts_with("https://") { 8 } else if rest.starts_with("http://") { 7 } else { 0 };
        if head > 0 {
            let body = &rest[head..];
            let end = body.find(|c: char| c.is_whitespace() || "<>\"'".contains(c)).unwrap_or(body.len());
            let link = body[..end].trim_end_matches(['.', ',', ';', ':', '!', '?', ')']);
            if link.chars().count() >= 2 {
                return Some(&rest[..head + link.len()]);
            }
        }
        from = at + 4;
    }
    None
}

/// What a message shows for its first link. `raw` is the body as it was sent.
pub fn of(encrypted_room: bool, raw: Option<&str>, text: &str) -> LinkInfo {
    // what was said in secret stays off the server
    if encrypted_room || hearth_core::session::SessionE2ee::is_encrypted(raw) {
        return LinkInfo::default();
    }
    let Some(url) = first_url(text) else { return LinkInfo::default() };
    CARDS.with(|c| match c.borrow().get(url) {
        Some(Card::Ready(l)) => l.clone(),
        Some(Card::Nothing) => LinkInfo::default(),
        Some(Card::Failed(at)) if at.elapsed() < RETRY => LinkInfo::default(),
        _ => LinkInfo { url: url.into(), ..Default::default() },
    })
}

/// A message with this link is in view and has no card yet.
pub fn near(app: &App, url: &str) {
    let Some(s) = app.session() else { return };
    let wait = CARDS.with(|c| match c.borrow().get(url) {
        None => false,
        Some(Card::Failed(at)) => at.elapsed() < RETRY,
        Some(_) => true,
    });
    if wait || url.is_empty() {
        return;
    }
    CARDS.with(|c| c.borrow_mut().insert(url.to_string(), Card::Asked));
    let scale = app.convs.borrow().values().map(|c| c.win.window().scale_factor()).fold(1.0f32, f32::max);
    let url = url.to_string();
    tokio::spawn(async move {
        let _turn = ASKING.acquire().await.ok();
        let answer = s.api().link_preview(&url).await;
        let found = match answer {
            Err(_) => Err(()),
            Ok(p) => Ok(p.filter(shows)),
        };
        let picture = match found.as_ref().ok().and_then(|p| p.as_ref()).and_then(|p| p.image.clone()) {
            Some(i) => tokio::time::timeout(PICTURE_WAIT, picture(&i, scale)).await.ok().flatten(),
            None => None,
        };
        ui(move |app| {
            let card = match found {
                Err(()) => Card::Failed(Instant::now()),
                Ok(None) => Card::Nothing,
                Ok(Some(p)) => Card::Ready(info(&url, &p, picture.map(Image::from_rgba8))),
            };
            arrived(app, &url, card);
        });
    });
}

fn shows(p: &LinkPreview) -> bool {
    p.title.is_some() || p.description.is_some()
}

/// Puts the card on every message that waits for it, and nothing else is drawn anew.
fn arrived(app: &App, url: &str, card: Card) {
    let link = match &card {
        Card::Ready(l) => LinkInfo { late: true, ..l.clone() },
        _ => LinkInfo::default(),
    };
    let mut shown: HashSet<String> = HashSet::new();
    for c in app.convs.borrow().values() {
        let rows = c.win.get_messages();
        for i in 0..rows.row_count() {
            let Some(mut m) = rows.row_data(i) else { continue };
            if m.link.url == url && !m.link.ready {
                m.link = link.clone();
                rows.set_row_data(i, m);
            } else if m.link.ready {
                shown.insert(m.link.url.to_string());
            }
        }
    }
    CARDS.with(|c| {
        let mut c = c.borrow_mut();
        if c.len() >= KEEP {
            c.retain(|u, k| matches!(k, Card::Asked) || shown.contains(u));
        }
        c.insert(url.to_string(), card);
    });
}

pub fn info(url: &str, p: &LinkPreview, picture: Option<Image>) -> LinkInfo {
    let line = |t: &Option<String>| -> slint::SharedString {
        t.as_deref().unwrap_or_default().split_whitespace().collect::<Vec<_>>().join(" ").chars().take(400).collect::<String>().into()
    };
    LinkInfo {
        url: url.into(),
        ready: true,
        late: false,
        site: line(&p.site_name),
        title: line(&p.title),
        text: line(&p.description),
        has_picture: picture.is_some(),
        picture: picture.unwrap_or_default(),
    }
}

async fn picture(url: &str, scale: f32) -> Option<SharedPixelBuffer<Rgba8Pixel>> {
    let bytes = StickerService::web_picture(url).await.ok()?;
    let _turn = DECODING.acquire().await.ok();
    tokio::task::spawn_blocking(move || fit(&bytes, scale)).await.ok().flatten()
}

/// The picture cropped to its place at the screen's scale, its top corners round like the card's.
pub fn fit(bytes: &[u8], scale: f32) -> Option<SharedPixelBuffer<Rgba8Pixel>> {
    let mut r = image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format().ok()?;
    // anyone can post a link: a picture that needs a huge canvas is left out
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(8000);
    limits.max_image_height = Some(8000);
    limits.max_alloc = Some(96 << 20);
    r.limits(limits);
    let img = r.decode().ok()?;
    let scale = scale.clamp(1.0, 3.0);
    let (w, h) = ((WIDTH * scale).round() as u32, (HEIGHT * scale).round() as u32);
    // cut to the card's shape first, so only that part is kept and scaled
    let (iw, ih) = (img.width().max(1), img.height().max(1));
    let (cw, ch) = if iw as u64 * h as u64 > ih as u64 * w as u64 {
        (((ih as u64 * w as u64 / h as u64) as u32).max(1), ih)
    } else {
        (iw, ((iw as u64 * h as u64 / w as u64) as u32).max(1))
    };
    let cut = img.crop_imm((iw - cw) / 2, (ih - ch) / 2, cw, ch);
    drop(img);
    let mut out = cut.resize_exact(w, h, image::imageops::FilterType::Triangle).to_rgba8();
    let r = ROUND * scale;
    for y in 0..(r.ceil() as u32).min(h) {
        for x in 0..(r.ceil() as u32).min(w) {
            let (dx, dy) = (r - x as f32 - 0.5, r - y as f32 - 0.5);
            if dx <= 0.0 || dy <= 0.0 {
                continue;
            }
            let cover = (r + 0.5 - (dx * dx + dy * dy).sqrt()).clamp(0.0, 1.0);
            for px in [x, w - 1 - x] {
                let p = out.get_pixel_mut(px, y);
                p.0[3] = (p.0[3] as f32 * cover) as u8;
            }
        }
    }
    Some(SharedPixelBuffer::clone_from_slice(out.as_raw(), w, h))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_the_first_link_as_android_does() {
        assert_eq!(first_url("see (https://a.example/x_(y)). and https://b.example"), Some("https://a.example/x_(y"));
        assert_eq!(first_url("[PR 54](https://github.com/a/b/pull/54)."), Some("https://github.com/a/b/pull/54"));
        assert_eq!(first_url("http https:// http://é.example/ä, ok"), Some("http://é.example/ä"));
        assert_eq!(first_url("www.example.com ftp://x"), None);
    }

    #[test]
    fn no_card_in_secret_chats() {
        assert!(of(true, Some("https://a.example"), "https://a.example").url.is_empty());
        assert_eq!(of(false, Some("https://a.example"), "https://a.example").url, "https://a.example");
    }

    #[test]
    fn fits_any_shape() {
        for (w, h) in [(1, 1), (3000, 10), (10, 3000), (640, 360)] {
            let mut png = vec![];
            image::DynamicImage::new_rgb8(w, h).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
            let b = fit(&png, 1.25).unwrap();
            assert_eq!((b.width(), b.height()), (325, 138));
        }
        assert!(fit(b"<svg/>", 1.0).is_none());
    }
}
