//! `--demo-site=OUT --pics=DIR`: draws the windows for the website's screenshots with made-up people and saves
//! them as PNGs in OUT, then quits. DIR holds the pictures tools/site-shots/render.js makes.
//! `--looks` draws the list and a chat in every theme and accent; otherwise the Look around set.

use crate::demo::{msg, row, voice};
use crate::*;
use slint::{ComponentHandle, Global, Image, ModelRc, VecModel};
use std::path::PathBuf;
use std::time::Duration;

const MODES: [&str; 3] = ["light", "dark", "black"];
const ACCENTS: [&str; 11] = ["blue", "royal", "teal", "green", "amber", "red", "pink", "violet", "graphite", "", "orange"];

fn arg(name: &str) -> PathBuf {
    std::env::args().find_map(|a| a.strip_prefix(name).map(PathBuf::from)).unwrap_or_default()
}

fn pic(name: &str) -> Image {
    Image::load_from_path(&arg("--pics=").join(format!("{name}.png"))).unwrap_or_default()
}

fn list<T: Clone + 'static>(v: Vec<T>) -> ModelRc<T> {
    ModelRc::new(VecModel::from(v))
}

fn look(h: &H, mode: usize, accent: usize) {
    let (turn, scale) = app::accent_tint(accent as i32, "");
    h.set_mode(mode as i32);
    h.set_hue_turn(turn);
    h.set_sat_scale(scale);
}

/// Shows the window, waits for it to settle, and saves what it drew.
async fn save<W: ComponentHandle + 'static>(w: &W, size: (f32, f32), name: &str) -> anyhow::Result<()> {
    w.window().set_size(slint::LogicalSize::new(size.0, size.1));
    w.show()?;
    slint_wait(500).await;
    let shot = w.window().take_snapshot()?;
    let out = arg("--demo-site=").join(format!("{name}.png"));
    image::save_buffer(&out, shot.as_bytes(), shot.width(), shot.height(), image::ExtendedColorType::Rgba8)?;
    println!("{}", out.display());
    Ok(())
}

async fn slint_wait(ms: u64) {
    let (tx, rx) = tokio::sync::oneshot::channel();
    slint::Timer::single_shot(Duration::from_millis(ms), move || {
        let _ = tx.send(());
    });
    let _ = rx.await;
}

fn main_window(contacts: bool) -> anyhow::Result<MainWindow> {
    let w = MainWindow::new()?;
    let s = w.global::<MainState>();
    s.set_signed_in(true);
    s.set_me(Me {
        name: "robin".into(), status: "online".into(), status_text: "Available".into(), message: "Kettle's on".into(),
        letter: "r".into(), picture: pic("me"), has_picture: true, ..Default::default()
    });
    s.set_tab(contacts as i32);
    let chat = |name: &str, preview: &str, kind: &str, time: &str, unread: i32, status: &str, picture: &str, muted: bool, is_group: bool| ListRow {
        kind: "chat".into(), id: name.into(), name: name.into(), preview: preview.into(), preview_kind: kind.into(), time: time.into(),
        unread, status: status.into(), picture: pic(picture), has_picture: true, muted, is_group, ..Default::default()
    };
    s.set_rows(list(if contacts {
        vec![
            row("header", "Available", "", "", "(2)"), row("contact", "Jonas", "Trail shoes finally arrived", "online", ""), row("contact", "Mira", "Coffee first", "online", ""),
            row("header", "Busy", "", "", "(1)"), row("contact", "Priya", "In a call", "busy", ""),
            row("header", "Away", "", "", "(1)"), row("contact", "Sam", "Back in 10", "away", ""),
            row("header", "Offline", "", "", "(2)"), row("contact", "Lee", "", "offline", ""), row("contact", "Noor", "Gone fishing", "offline", ""),
            row("header", "Requests", "", "", "(1 in)"), row("request", "Kai", "", "offline", ""),
        ]
    } else {
        vec![
            chat("Weekend plans", "Priya: I'll bring the stove", "text", "14:02", 3, "online", "weekend", false, true),
            chat("Mira", "typing…", "typing", "13:58", 0, "online", "mira", false, false),
            chat("Priya", "In a call", "call", "13:40", 0, "busy", "priya", false, false),
            chat("Jonas", "You: See you at the station", "text", "Yesterday", 0, "online", "jonas", false, false),
            chat("Sam", "Photo", "text", "Tuesday", 1, "away", "sam", false, false),
            chat("Book club", "Noor: Chapter nine by Thursday", "text", "Monday", 0, "online", "bookclub", false, true),
            chat("Lee", "Voice message", "text", "12 Dec", 0, "offline", "lee", true, false),
            ListRow { kind: "archived".into(), name: "Archived (2) ›".into(), ..Default::default() },
        ]
    }));
    s.set_footer("Connected · hearth.example".into());
    Ok(w)
}

fn wall(c: &ConversationWindow, mode: usize) {
    let accent = c.global::<H>().get_accent();
    // the window has no scale of its own until it is shown
    let scale = std::env::var("SLINT_SCALE_FACTOR").ok().and_then(|s| s.parse().ok()).unwrap_or(1.0);
    let rgb = (accent.red(), accent.green(), accent.blue());
    c.set_wall_doodles(Image::from_rgba8(wallpaper::render_tile(rgb, mode > 0, scale)));
    c.set_wall_show_doodles(true);
    c.set_wall_accent(wallpaper::accent_wash(accent, mode as i32));
}

fn conversation(group: bool) -> anyhow::Result<ConversationWindow> {
    let c = ConversationWindow::new()?;
    c.set_is_group(group);
    c.set_peer_status("online".into());
    c.set_peer_status_text("Available".into());
    c.set_has_picture(true);
    let mine = |says: &str, body: &str, time: &str, ticks: &str| Msg { time: time.into(), ticks: ticks.into(), ..msg(true, says, body) };
    let react = |emoji: &str, count: i32| list(vec![Reaction { emoji: emoji.into(), count, mine: false }]);
    let photo = || list(vec![Attachment { kind: "image".into(), name: "lake.jpg".into(), picture: pic("lake"), has_picture: true, aspect: 1.5, progress: -1.0, key: "p".into(), ..Default::default() }]);
    if group {
        c.set_peer_name("Weekend plans".into());
        c.set_picture(pic("weekend"));
        c.set_pinned_text("Train leaves 8:10 from platform 4".into());
        let m = |n: &str, st: &str, p: &str| Member { id: n.into(), name: n.into(), status: st.into(), letter: n[..1].into(), picture: pic(p), has_picture: true, ..Default::default() };
        c.set_members(list(vec![m("Mira", "online", "mira"), m("Jonas", "online", "jonas"), m("Priya", "busy", "priya"), m("Sam", "away", "sam"), m("Lee", "offline", "lee")]));
        c.set_first_offline(4);
        let link = LinkInfo {
            url: "https://weather.example/lakeside".into(), ready: true, site: "weather.example".into(), title: "Lakeside this weekend".into(),
            text: "Dry until Sunday night, 14 degrees".into(), picture: pic("lake"), has_picture: true, ..Default::default()
        };
        let mut tent = msg(false, "Jonas says:", "I've got the big tent, fits four");
        tent.reactions = react("🏕️", 3);
        let mut stove = msg(false, "Priya says:", "I'll bring the stove");
        stove.reply = "You: Who has cooking stuff?".into();
        c.set_messages(list(vec![
            Msg { kind: "day".into(), body: "Today".into(), ..Default::default() },
            Msg { link, ..msg(false, "Mira says:", "https://weather.example/lakeside") },
            tent,
            mine("You say:", "Who has cooking stuff?", "13:55", "✓✓"),
            stove,
            voice(false, "Sam says:", false, 0.0, "0:14"),
        ]));
        c.set_typing_line("Jonas is typing...".into());
    } else {
        c.set_peer_name("Mira".into());
        c.set_peer_message("Coffee first".into());
        c.set_picture(pic("mira"));
        let mut asked = mine("You say:", "Same spot on Friday?", "13:51", "✓✓");
        asked.reactions = react("❤️", 1);
        let mut yes = msg(false, "Mira says:", "Yes! Bring the red canoe");
        yes.reply = "You: Same spot on Friday?".into();
        c.set_messages(list(vec![
            Msg { kind: "day".into(), body: "Today".into(), ..Default::default() },
            Msg { attachments: photo(), ..msg(false, "Mira says:", "") },
            asked,
            yes,
        ]));
        c.set_typing_line("Mira is typing...".into());
    }
    Ok(c)
}

/// The ring window of an incoming call.
fn ringing() -> anyhow::Result<RingWindow> {
    let w = RingWindow::new()?;
    w.set_heading("Mira".into());
    w.set_line("Mira is calling".into());
    w.set_picture(pic("mira"));
    w.set_has_picture(true);
    Ok(w)
}

fn call() -> anyhow::Result<CallWindow> {
    let c = CallWindow::new()?;
    c.set_call_title("Weekend plans".into());
    c.set_connected(true);
    c.set_state_line("4 connected · 12:40".into());
    let t = |n: &str, cam: &str, mic: bool, speaking: bool, is_local: bool| CallTile {
        id: n.into(), name: n.into(), letter: n[..1].into(), video: pic(cam), has_video: true, mic_on: mic, speaking, is_local, ..Default::default()
    };
    c.set_tiles(list(vec![
        t("Mira", "cam-mira", true, true, false), t("Jonas", "cam-jonas", true, false, false),
        t("Priya", "cam-priya", false, false, false), t("You", "cam-me", true, false, true),
    ]));
    c.set_mic_on(true);
    c.set_camera_on(true);
    let names = |v: &[&str]| list(v.iter().map(|n| slint::SharedString::from(*n)).collect::<Vec<_>>());
    c.set_mics(names(&["System default"]));
    c.set_speakers(names(&["System default"]));
    c.set_cameras(names(&["HD Webcam"]));
    c.set_qualities(names(&["Gaming", "Everyday", "Sharp"]));
    c.set_colours(calls::colours());
    c.set_backdrop(1);
    Ok(c)
}

pub fn run() -> anyhow::Result<()> {
    slint::spawn_local(async {
        if let Err(e) = shoot().await {
            eprintln!("site shots: {e:#}");
        }
        let _ = slint::quit_event_loop();
    })?;
    slint::run_event_loop_until_quit()?;
    Ok(())
}

async fn shoot() -> anyhow::Result<()> {
    const LIST: (f32, f32) = (310.0, 700.0);
    const CHAT: (f32, f32) = (560.0, 700.0);
    let (w, c) = (main_window(false)?, conversation(false)?);
    if std::env::args().any(|a| a == "--looks") {
        for (m, mode) in MODES.iter().enumerate() {
            for (a, accent) in ACCENTS.iter().enumerate().filter(|(_, n)| !n.is_empty()) {
                look(&w.global::<H>(), m, a);
                look(&c.global::<H>(), m, a);
                wall(&c, m);
                save(&w, LIST, &format!("list-{mode}-{accent}")).await?;
                save(&c, CHAT, &format!("chat-{mode}-{accent}")).await?;
            }
        }
        return Ok(());
    }
    wall(&c, 0);
    save(&w, LIST, "list").await?;
    save(&c, CHAT, "chat").await?;
    save(&main_window(true)?, LIST, "contacts").await?;
    let si = main_window(false)?;
    si.global::<MainState>().set_signed_in(false);
    si.global::<MainState>().set_me(Me { has_picture: false, ..Default::default() });
    save(&si, LIST, "signin").await?;
    let g = conversation(true)?;
    wall(&g, 0);
    save(&g, (700.0, 800.0), "group").await?;
    let e = conversation(false)?;
    wall(&e, 0);
    let (grid, weak) = (std::cell::RefCell::new(emoji::Grid::default()), e.as_weak());
    e.on_grid_moved(move |width, top, height| {
        if let Some(e) = weak.upgrade() {
            emoji::demo(&e, &mut grid.borrow_mut(), width, top, height);
        }
    });
    e.set_drawer(1);
    save(&e, CHAT, "emoji").await?;
    let v = call()?;
    save(&v, (870.0, 640.0), "call").await?;
    v.invoke_open_settings();
    save(&v, (870.0, 640.0), "call-settings").await?;
    save(&ringing()?, (320.0, 380.0), "ring").await?;
    Ok(())
}
