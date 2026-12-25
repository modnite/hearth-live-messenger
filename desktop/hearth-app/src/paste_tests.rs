//! Whatever is pasted, the app stays up: odd text through everything that reads a message, and very long text drawn in a real chat window.
use crate::{convo, link_card, mentions, ConversationWindow, Msg};
use slint::platform::software_renderer::{MinimalSoftwareWindow, PremultipliedRgbaColor, RepaintBufferType};
use slint::ComponentHandle;
use std::rc::Rc;

const PIECES: &[&str] = &[
    "\u{a0}", "é", "’", "“", "😀", "👨‍👩‍👧", "\u{200d}", "\u{feff}", "\u{2028}", "\u{0}", "\u{7}", "\u{202e}", "e\u{301}", "漢", "ﷺ", "\n", "\r\n", "\r", "\t", " ", "  ",
    "*", "**", "_", "__", "~~", "`", "```", "```\n", "# ", "> ", "- ", "1. ", "999999999999999999999. ", "---", "\\", "[", "](", ")", "[a](https://é.example/)", "<", ">", "&", "&#8288;", "&nbsp;", "|",
    "https://", "http://", "www.", "http", "https://é", "www.ü.example/(a)", "@", "@Zoë", "@zoe ", "@Ann Lee", "a", "word", "İ", "ß", "ǅ",
];

fn people() -> Vec<mentions::Person> {
    [("1", "Zoë", "zoe"), ("2", "Ann Lee", "ann"), ("3", "İpek 😀", "ipek"), ("4", "", "")]
        .map(|(id, l, u)| mentions::Person { id: id.into(), label: l.into(), username: u.into() })
        .to_vec()
}

#[test]
fn odd_text_never_stops_the_app() {
    // code blocks ask for the fixed-width font, which needs a platform
    let _ = slint::platform::set_platform(Box::new(Screen(MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer))));
    let people = people();
    let mut seed = 0x9e37_79b9_7f4a_7c15u64;
    let mut next = |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % n as u64) as usize
    };
    for _ in 0..40_000 {
        let text: String = (0..1 + next(12)).map(|_| PIECES[next(PIECES.len())]).collect();
        for (a, b) in convo::find_links(&text) {
            let _ = &text[a..b];
        }
        let _ = convo::blocks_of(&text, &people);
        let _ = convo::blocks_of(&text, &[]);
        let _ = link_card::of(false, Some(&text), &text);
        let caret = next(text.len() + 3);
        if let Some(t) = mentions::trigger(&text, caret) {
            let _ = mentions::matches(&people, &t.query, "9", 8);
            let (new, at) = mentions::insert(&text, &t, caret, &people[next(3)]);
            assert!(new.is_char_boundary(at), "{text:?}");
        }
    }
}

struct Screen(Rc<MinimalSoftwareWindow>);
impl slint::platform::Platform for Screen {
    fn create_window_adapter(&self) -> Result<Rc<dyn slint::platform::WindowAdapter>, slint::PlatformError> {
        Ok(self.0.clone())
    }
}

/// The longest text that can be pasted or arrive: it is laid out, scrolled to both ends and drawn at the usual screen scales.
#[test]
fn very_long_text_is_drawn() {
    let screen = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    slint::platform::set_platform(Box::new(Screen(screen.clone()))).unwrap();
    let c = ConversationWindow::new().unwrap();
    c.show().unwrap();
    let (w, h) = (900u32, 700u32);
    let mut buffer = vec![PremultipliedRgbaColor::default(); (w * h) as usize];
    let mut draw = || {
        for _ in 0..3 {
            slint::platform::update_timers_and_animations();
            screen.request_redraw();
            screen.draw_if_needed(|r| {
                r.render(&mut buffer, w as usize);
            });
        }
    };
    let only = std::env::var("PASTE_CASE").ok();
    for scale in [1.0f32, 1.5, 2.5] {
        screen.dispatch_event(slint::platform::WindowEvent::ScaleFactorChanged { scale_factor: scale });
        screen.set_size(slint::PhysicalSize::new(w, h));
        for (name, text) in [
            ("lines", "a line of text\n".repeat(20_000)),
            ("huge", "0123456789 a longer line of text that was copied from a log file\n".repeat(50_000)),
            ("empty lines", "\n".repeat(16_000)),
            ("one line", "word ".repeat(40_000)),
            ("no spaces", "é".repeat(60_000)),
            ("accents", "déjà vu — “naïve”\u{a0}😀\r\n".repeat(5_000)),
        ] {
            if only.as_deref().is_some_and(|o| o != name) { continue; }
            let t = std::time::Instant::now();
            c.set_draft(text.as_str().into());
            for at in [0, text.len() as i32] {
                c.invoke_set_caret(at);
                draw();
            }
            c.set_draft("".into());
            let body: String = text.chars().take(16_000).collect();
            for blocks in [vec![], convo::blocks_of(&format!("**b** {body}"), &[])] {
                let m = Msg { kind: "msg".into(), says: "Mira says:".into(), body: body.as_str().into(), blocks: slint::ModelRc::new(slint::VecModel::from(blocks)), ..Default::default() };
                c.set_messages(slint::ModelRc::new(slint::VecModel::from(vec![m])));
                draw();
            }
            c.set_messages(Default::default());
            draw();
            println!("{scale} {name}: {:?}", t.elapsed());
        }
    }
}

/// Pasting a whole web page is read in one go: twice the page may take about twice as long, not forever.
#[test]
fn a_very_large_page_is_read_quickly() {
    let _ = slint::platform::set_platform(Box::new(Screen(MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer))));
    use hearth_core::format;
    for (name, piece) in [
        ("rows", "<p>déjà <b>vu</b>&nbsp;“x” <a href=\"https://a.example/\">link</a></p>\n"),
        ("breaks", "line<br>"),
        ("open", "<b><i>*a _b"),
        ("ticks", "` ``` "),
        ("brackets", "[a]( ["),
        ("stars", "**a *b "),
    ] {
        let t = std::time::Instant::now();
        let html = piece.repeat(300_000 / piece.len());
        let text = format::from_html(&html).unwrap_or_default();
        let read = t.elapsed();
        let body: String = piece.repeat(16_000 / piece.len());
        let t = std::time::Instant::now();
        let _ = convo::blocks_of(&body, &[]);
        let shown = t.elapsed();
        println!("{name}: read {read:?} ({} bytes), shown {shown:?}", text.len());
        assert!(read.as_secs() < 5 && shown.as_secs() < 5, "{name}: read {read:?}, shown {shown:?}");
    }
}
