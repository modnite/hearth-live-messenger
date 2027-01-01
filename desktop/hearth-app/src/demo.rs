use crate::*;
use slint::{ComponentHandle, Model, ModelRc, VecModel};
use std::rc::Rc;

pub(crate) fn row(kind: &str, name: &str, message: &str, status: &str, count: &str) -> ListRow {
    ListRow {
        kind: kind.into(), id: name.into(), name: name.into(), message: message.into(), status: status.into(),
        count: count.into(), expanded: true, ..Default::default()
    }
}

pub fn demo(w: &MainWindow, signed_in: bool) {
    let s = w.global::<MainState>();
    s.set_signed_in(signed_in);
    s.set_me(Me {
        name: "b".into(), status: "online".into(), status_text: "Available".into(),
        message: "Writing the new skin spec".into(), letter: "b".into(),
        fill: slint::Color::from_rgb_u8(0xE3, 0x8E, 0x4D), picture: Default::default(), has_picture: false,
    });
    let chat = |name: &str, preview: &str, kind: &str, time: &str, unread: i32, status: &str, rgb: (u8, u8, u8), muted: bool, group: bool| ListRow {
        kind: "chat".into(), id: name.into(), name: name.into(), preview: preview.into(), preview_kind: kind.into(), time: time.into(),
        unread, status: status.into(), letter: name[..1].into(), fill: slint::Color::from_rgb_u8(rgb.0, rgb.1, rgb.2), muted, is_group: group,
        ..Default::default()
    };
    let contacts = std::env::args().any(|a| a == "--contacts");
    s.set_tab(if contacts { 1 } else { 0 });
    let rows = if contacts { vec![
        row("header", "Available", "", "", "(2)"), row("contact", "Jonas", "", "online", ""), row("contact", "Mira", "Coffee first", "online", ""),
        row("header", "Busy", "", "", "(1)"), row("contact", "Priya", "In a meeting", "busy", ""),
        row("header", "Away", "", "", "(1)"), row("contact", "Sam", "Back in 10", "away", ""),
        ListRow { expanded: false, ..row("header", "Offline", "", "", "(2)") },
        row("header", "Requests", "", "", "(1 in)"), row("request", "Kai", "", "offline", ""),
    ] } else { vec![
        chat("Weekend plans", "Priya: Who's bringing snacks?", "text", "14:02", 3, "online", (0x7D, 0x8F, 0xA3), false, true),
        chat("Mira", "typing…", "typing", "13:58", 0, "online", (0x45, 0xC6, 0x9A), false, false),
        chat("Priya", "In a call", "call", "13:40", 0, "busy", (0x8A, 0x6B, 0xD1), false, false),
        chat("Jonas", "You: See you then", "text", "Yesterday", 0, "online", (0xD1, 0x8B, 0x3A), false, false),
        chat("Sam", "Photo", "text", "Tuesday", 1, "away", (0x3A, 0x8B, 0xD1), false, false),
        chat("Lee", "Voice message", "text", "12 Dec", 0, "offline", (0x7D, 0x8F, 0xA3), true, false),
        ListRow { kind: "archived".into(), name: "Archived (2) ›".into(), ..Default::default() },
    ] };
    s.set_rows(ModelRc::from(Rc::new(VecModel::from(rows))));
    s.set_footer("Connected · 127.0.0.1".into());
}

const FORMATTED: &str = "Here's the refreshed list.\n\n**Merged**\n- Android and DeX: custom accent colour picker ([PR 54](https://github.com/modnite/hearth-live-messenger/pull/54)).\n- Windows and Linux: Show friend code displays just the code.\n\n**Built, in testing**\n- All clients: backups run daily by default and restore when you sign in, so chats open on any client.\n\n**Just started**\n- Windows and Linux: \"Set up\" starts a **real** setup.";

pub(crate) fn msg(own: bool, says: &str, body: &str) -> Msg {
    Msg { id: "".into(), kind: "msg".into(), own, says: says.into(), body: body.into(), ..Default::default() }
}

fn sound(own: bool, says: &str, name: &str, playing: bool, fraction: f32, detail: &str) -> Msg {
    let m = voice(own, says, playing, fraction, detail);
    if let Some(mut a) = m.attachments.row_data(0) {
        a.kind = "audio".into();
        a.name = name.into();
        m.attachments.set_row_data(0, a);
    }
    m
}

pub(crate) fn voice(own: bool, says: &str, playing: bool, fraction: f32, detail: &str) -> Msg {
    let a = crate::Attachment { kind: "voice".into(), name: "voice.aac".into(), detail: detail.into(), playing, fraction, speed: "1×".into(), key: "v".into(), progress: -1.0, ..Default::default() };
    Msg { kind: "msg".into(), own, says: says.into(), attachments: ModelRc::new(VecModel::from(vec![a])), ..msg(own, says, "") }
}

pub fn demo_conv(group: bool) -> anyhow::Result<ConversationWindow> {
    let c = ConversationWindow::new()?;
    c.set_peer_name(if group { "Weekend plans".into() } else { "Mira".into() });
    c.set_is_group(group);
    // HEARTH_DEMO_DARK=1: the dark look; HEARTH_DEMO_DRAWER=4: a drawer open (4 = attach)
    {
        use slint::ComponentHandle;
        if std::env::var_os("HEARTH_DEMO_DARK").is_some() { c.global::<crate::H>().set_mode(1); }
    }
    if let Some(d) = std::env::var("HEARTH_DEMO_DRAWER").ok().and_then(|d| d.parse().ok()) { c.set_drawer(d); }
    // the default wallpaper with doodles, as a fresh install shows it (HEARTH_DEMO_WALL=accent shows the accent wash)
    {
        use slint::ComponentHandle;
        let accent = c.global::<crate::H>().get_accent();
        let t = std::time::Instant::now();
        let tile = crate::wallpaper::render_tile((accent.red(), accent.green(), accent.blue()), false, c.window().scale_factor());
        eprintln!("doodle tile {:?}", t.elapsed());
        c.set_wall_doodles(slint::Image::from_rgba8(tile));
        c.set_wall_show_doodles(true);
        c.set_wall_accent(crate::wallpaper::accent_wash(accent, 0));
        if std::env::var("HEARTH_DEMO_WALL").as_deref() == Ok("accent") {
            c.set_wall_kind(1);
        }
    }
    c.set_peer_status("online".into());
    c.set_peer_status_text("Available".into());
    c.set_peer_message("Coffee first".into());
    c.set_letter(if group { "W".into() } else { "M".into() });
    c.set_fill(slint::Color::from_rgb_u8(0x6C, 0x8B, 0xD8));
    let mine = |says: &str, body: &str, time: &str, ticks: &str| Msg { time: time.into(), ticks: ticks.into(), ..msg(true, says, body) };
    let mut edited = mine("", "I'll book a table", "13:51", "✓✓");
    edited.edited = true;
    let mut replied = msg(false, "Mira says:", "Perfect, thank you 🙂");
    replied.reply = "You: I'll book a table".into();
    let mut deleted = msg(false, "", "This message was deleted.");
    deleted.deleted = true;
    let mut liked = mine("You say:", "Sending the menu now", "13:58", "✓✓");
    liked.reactions = ModelRc::new(VecModel::from(vec![Reaction { emoji: "👍".into(), count: 1, mine: false }]));
    let msgs = vec![
        Msg { kind: "day".into(), body: "Yesterday".into(), ..Default::default() },
        msg(false, "Mira says:", "Are we still on for Friday?"),
        deleted,
        Msg { kind: "day".into(), body: "Today".into(), ..Default::default() },
        mine("You say:", "Yes! The usual place?", "13:50", "✓✓"),
        edited,
        replied,
        liked,
        voice(false, "Mira says:", false, 0.0, "0:14"),
        sound(false, "Mira says:", "Midnight Train (live).flac", false, 0.0, "31.2 MB"),
        sound(true, "You say:", "demo mix 4.wav", true, 0.36, "1:22 / 3:48"),
    ];
    let msgs = if std::env::args().any(|a| a == "--formatted") {
        let show = |mut m: Msg| {
            let b = crate::convo::blocks_of(&m.body, &[]);
            m.formatted = !b.is_empty();
            m.blocks = ModelRc::new(VecModel::from(b));
            m
        };
        vec![
            show(msg(false, "Mira says:", "what's in the next one?")),
            show(mine("You say:", FORMATTED, "21:41", "✓✓")),
            show(msg(false, "Mira says:", "~friday~ *saturday* then? run `hearth --version` after, half**word**bold *(ok)* 😀 *😀*\n1. one\n2. two\n  - deep https://hearth.example/a_b\n> a quote\n```\nlet a = 1;\n  indented 😀\n```\n---\n# Big\n## Middle")),
            show(mine("You say:", "yes, _finally_", "21:43", "✓")),
        ]
    } else {
        msgs
    };
    // --links: link cards; --sticker: a sticker with its menu open. Pictures from HEARTH_DEMO_PICTURES=DIR (cafe, trail, sticker .png)
    let arg = |n: &str| std::env::args().any(|a| a == n);
    let msgs = if arg("--links") || arg("--sticker") {
        let dir = std::path::PathBuf::from(std::env::var("HEARTH_DEMO_PICTURES").unwrap_or_default());
        let scale = c.window().scale_factor();
        let card = |mut m: Msg, url: &str, pic: &str, site: &str, title: &str, text: &str| {
            let some = |s: &str| Some(s.to_string());
            let p = hearth_core::models::LinkPreview { url: some(url), title: some(title), description: some(text), site_name: some(site), image: None };
            let picture = std::fs::read(dir.join(pic)).ok().and_then(|b| crate::link_card::fit(&b, scale)).map(slint::Image::from_rgba8);
            m.link = crate::link_card::info(url, &p, picture);
            let b = crate::convo::blocks_of(&m.body, &[]);
            m.formatted = true;
            m.blocks = ModelRc::new(VecModel::from(b));
            m
        };
        if arg("--links") {
            vec![
                card(msg(false, "Mira says:", "Here? https://caferosa.example/menu"), "https://caferosa.example/menu", "cafe.png", "Cafe Rosa", "Menu and opening hours", "Fresh pasta, wood-fired pizza and coffee, every day until 10pm."),
                card(mine("You say:", "This one https://trails.example/ridge-loop", "13:58", "✓✓"), "https://trails.example/ridge-loop", "trail.png", "Trails", "Ridge loop from the station", "A 9 km loop with two climbs and a picnic spot at the top."),
            ]
        } else {
            let still = slint::Image::load_from_path(&dir.join("sticker.png")).unwrap_or_default();
            let a = crate::Attachment { kind: "sticker".into(), has_picture: true, picture: still, aspect: 1.0, progress: -1.0, ..Default::default() };
            c.set_menu_sticker("Add to favourites".into());
            c.set_menu_index(1);
            c.set_menu_at(slint::LogicalPosition::new(126.0, 226.0));
            vec![mine("You say:", "Lift is sorted for Saturday", "13:52", "✓✓"), Msg { attachments: ModelRc::new(VecModel::from(vec![a])), ..msg(false, "Mira says:", "") }]
        }
    } else {
        msgs
    };
    crate::convo::wire_paste(&c, "demo");
    let w = c.as_weak();
    c.on_message_action(move |i, action| {
        if let (Some(w), "copy") = (w.upgrade(), action.as_str()) {
            use slint::Model;
            let body = w.get_messages().row_data(i as usize).map(|m| m.body).unwrap_or_default();
            crate::clipboard::set_text(w.window(), &body);
        }
    });
    if !arg("--links") && !arg("--sticker") {
        c.set_pinned_text("The usual place, 7pm".into());
    }
    let (grid, w) = (std::cell::RefCell::new(crate::emoji::Grid::default()), c.as_weak());
    c.on_grid_moved(move |width, top, height| {
        if let Some(c) = w.upgrade() {
            crate::emoji::demo(&c, &mut grid.borrow_mut(), width, top, height);
        }
    });
    if let Some(d) = std::env::args().find_map(|a| a.strip_prefix("--drawer=").and_then(|n| n.parse::<i32>().ok())) {
        c.set_drawer(d);
    }
    if std::env::args().any(|a| a == "--picked") {
        c.set_picked_count(1);
        c.set_picked_own(true);
        c.set_menu_index(9);
        c.set_menu_at(slint::LogicalPosition::new(250.0, 300.0));
    }
    if std::env::args().any(|a| a == "--recording") {
        c.set_recording(true);
        c.set_rec_time("0:07".into());
        let lv: Vec<f32> = (0..90).map(|i| ((i as f32 * 0.7).sin().abs() * 0.8 + (i % 5) as f32 * 0.04).min(1.0)).collect();
        c.set_rec_levels(ModelRc::new(VecModel::from(lv)));
    }
    c.set_messages(ModelRc::new(VecModel::from(msgs)));
    if group {
        let m = |n: &str, st: &str| Member { id: n.into(), name: n.into(), status: st.into(), letter: n[..1].into(), fill: slint::Color::from_rgb_u8(0x4F, 0xB2, 0x86), role: "".into(), ..Default::default() };
        c.set_members(ModelRc::new(VecModel::from(vec![m("Mira", "online"), m("Jonas", "online"), m("Priya", "busy"), m("Sam", "away"), m("Lee", "offline"), m("Ana", "offline")])));
        c.set_first_offline(4);
    }
    if !arg("--links") && !arg("--sticker") {
        c.set_typing_line("Mira is typing...".into());
    }
    Ok(c)
}

/// `--demo-encryption=setup|waiting`: a chat this computer cannot read yet, with the card in place of the message box.
pub fn demo_encryption(waiting: bool) -> anyhow::Result<ConversationWindow> {
    let c = demo_conv(false)?;
    c.set_e2ee(true);
    c.set_gate(if waiting { 2 } else { 1 });
    c.set_pinned_text("".into());
    c.set_typing_line("".into());
    c.set_messages(ModelRc::new(VecModel::from(if waiting { vec![msg(false, "Mira says:", "🔒"), msg(false, "", "🔒")] } else { vec![] })));
    Ok(c)
}

pub fn demo_call(group: bool, people: usize, focus: bool) -> anyhow::Result<CallWindow> {
    let c = CallWindow::new()?;
    c.set_call_title(if group { "Weekend crew" } else { "Mira" }.into());
    c.set_connected(true);
    let names = |v: &[&str]| ModelRc::new(VecModel::from(v.iter().map(|n| slint::SharedString::from(*n)).collect::<Vec<_>>()));
    c.set_mics(names(&["System default", "Headset", "HD Webcam"]));
    c.set_speakers(names(&["System default", "Headset"]));
    c.set_cameras(names(&["HD Webcam"]));
    c.set_qualities(names(&["Gaming", "Everyday", "Sharp"]));
    c.set_colours(crate::calls::colours());
    // --settings, or --settings=2 with the background removed
    if let Some(a) = std::env::args().find(|a| a.starts_with("--settings")) {
        c.set_backdrop(a.strip_prefix("--settings=").and_then(|n| n.parse().ok()).unwrap_or(0));
        c.invoke_open_settings();
        c.set_can_stay_on_top(!crate::front::wayland());
    }
    c.set_on_top(std::env::args().any(|a| a == "--on-top"));
    crate::front::keep_call_on_top(&c);
    c.set_state_line(if group { format!("{people} connected · 12:40") } else { "2 connected · 3:12".into() }.into());
    let t = |n: &str, local: bool, mic: bool, sp: bool| CallTile { id: n.into(), name: n.into(), letter: n[..1].to_uppercase().into(),
        fill: crate::pictures::name_colour(n, None), mic_on: mic, speaking: sp, is_local: local, ..Default::default() };
    let tiles = if group {
        let names = ["Mira", "Jonas", "Priya", "Tomas", "Ana", "Kofi", "Lena", "Ravi", "Sofia", "Marcus", "Yuki", "Dev"];
        let mut v: Vec<CallTile> = (0..people.saturating_sub(1)).map(|i| t(names[i % names.len()], false, i % 3 != 2, i == 0)).collect();
        v.push(t("You", true, true, false));
        // --muted: the button that silences someone for me, shown on the first and pressed on the second
        if std::env::args().any(|a| a == "--muted") {
            c.set_show_mute(true);
            if let Some(p) = v.get_mut(1).filter(|p| !p.is_local) { p.muted_for_me = true; }
        }
        v
    } else {
        vec![t("Mira", false, true, true), t("b", true, false, false)]
    };
    c.set_tiles(ModelRc::new(VecModel::from(tiles)));
    c.set_focus_layout(focus);
    c.set_mic_on(false);
    Ok(c)
}


/// `--demo-options=appearance|about`: the Options window with the dimming slider / the Updates rows.
pub fn demo_options(page: &str) -> anyhow::Result<OptionsWindow> {
    let w = OptionsWindow::new()?;
    let it = |kind: &str, key: &str, label: &str| SettingItem { kind: kind.into(), key: key.into(), label: label.into(), selected: -1, progress: -1.0, ..Default::default() };
    let items = if page == "packs" {
        // --demo-options=packs: the first three packs in HEARTH_DEMO_PACKS=DIR (folders with pack.json) are mine
        w.set_page(4);
        let mut rows = vec![];
        let mut dirs: Vec<_> = std::fs::read_dir(std::env::var("HEARTH_DEMO_PACKS").unwrap_or_default()).into_iter().flatten().flatten().map(|e| e.path()).collect();
        dirs.sort();
        for d in dirs {
            let Some(j) = std::fs::read(d.join("pack.json")).ok().and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok()) else { continue };
            let text = |k: &str| j[k].as_str().map(String::from);
            let mut files: Vec<_> = std::fs::read_dir(&d).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x != "json")).collect();
            files.sort();
            let p = hearth_core::stickers::StickerPack { id: text("title"), title: text("title"), author: text("author"), count: files.len() as i32, ..Default::default() };
            let cover = files.first().and_then(|f| std::fs::read(f).ok()).and_then(|b| crate::packs::shrink(&b, 80)).map(slint::Image::from_rgba8);
            rows.push(crate::packs::row_of(&p, cover));
        }
        let more = rows.split_off(rows.len().min(3));
        w.global::<PackState>().set_mine(ModelRc::new(VecModel::from(rows)));
        w.global::<PackState>().set_more(ModelRc::new(VecModel::from(more)));
        vec![]
    } else if page == "about" {
        w.set_page(crate::options::ABOUT);
        vec![
            SettingItem { value: "Hearth Live Messenger 2.1.2".into(), ..it("value", "", "Software") },
            SettingItem { value: "https://cdsrv.example".into(), ..it("value", "", "Address") },
            SettingItem { value: "Native (LiveKit)".into(), ..it("value", "", "Calls") },
            it("title", "", "Updates"),
            SettingItem { value: "Install 2.1.3".into(), ..it("action", "update", "Update available") },
            SettingItem { on: true, ..it("switch", "update-notify", "Tell me about updates") },
            it("title", "", "Problems"),
            SettingItem { on: true, ..it("switch", "crash-reports", "Send crash reports to your Hearth server") },
        ]
    } else if page.starts_with("accent") {
        // --demo-options=accent (picker open) / accent-row (just the swatches)
        w.set_page(crate::options::APPEARANCE);
        let rgb = crate::app::picker_colour(20, 80);
        let code = format!("#{rgb:06X}");
        let (turn, scale) = crate::app::accent_tint(9, &code);
        w.global::<crate::H>().set_hue_turn(turn);
        w.global::<crate::H>().set_sat_scale(scale);
        let c = slint::Color::from_rgb_u8((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8);
        w.set_custom_accent(c);
        let full = crate::app::picker_colour(20, 100);
        w.set_picker_full(slint::Color::from_rgb_u8((full >> 16) as u8, (full >> 8) as u8, full as u8));
        w.set_picker_hue(20);
        w.set_picker_strength(80);
        w.set_picker_code(code.into());
        w.set_picker_open(page == "accent");
        let sw: Vec<slint::SharedString> = ["blue", "royal", "teal", "green", "amber", "red", "pink", "violet", "graphite", "custom"].iter().map(|s| (*s).into()).collect();
        vec![
            SettingItem { options: slint::ModelRc::new(slint::VecModel::from(sw)), selected: 9, ..it("swatches", "accent", "Accent colour") },
            SettingItem { on: true, ..it("switch", "doodles", "Doodles") },
        ]
    } else {
        w.set_page(crate::options::APPEARANCE);
        vec![
            SettingItem { on: true, ..it("switch", "doodles", "Doodles") },
            SettingItem {
                options: slint::ModelRc::new(slint::VecModel::from(crate::options::SWATCHES.iter().map(|s| slint::SharedString::from(*s)).collect::<Vec<_>>())),
                selected: 5,
                ..it("swatches", "accent", "Accent colour")
            },
            SettingItem { selected: 30, progress: 70.0, ..it("slider", "wallpaper-dim", "Dimming") },
            SettingItem { on: true, ..it("switch", "footer", "Connection line under the list") },
        ]
    };
    w.set_items(slint::ModelRc::new(slint::VecModel::from(items)));
    Ok(w)
}

/// `--demo-speed=N`: how long a new message takes to get on screen in a chat that holds N of them.
pub fn demo_speed(n: usize) -> anyhow::Result<()> {
    use std::time::{Duration, Instant};
    const WORDS: &str = "so I was thinking we could take the early train and have breakfast there, unless you would rather sleep in and meet us at the lake after lunch ";
    let one = |i: usize| {
        let len = [12, 35, 90, 140, 20, 60][i % 6];
        let body = if i % 9 == 0 { format!("*Plan {i}*: {}", &WORDS[..len]) } else { format!("{i} {}", &WORDS[..len]) };
        let blocks = crate::convo::blocks_of(&body, &[]);
        let mut m = msg(i % 3 == 0, if i % 4 == 0 { "Mira says:" } else { "" }, &body);
        m.time = "13:50".into();
        m.formatted = !blocks.is_empty();
        m.blocks = ModelRc::new(VecModel::from(blocks));
        if i % 7 == 0 { m.reactions = ModelRc::new(VecModel::from(vec![Reaction { emoji: "👍".into(), count: 1, mine: false }])); }
        m
    };
    let c = demo_conv(false)?;
    let rows = Rc::new(VecModel::from((0..n).map(one).collect::<Vec<_>>()));
    c.set_messages(ModelRc::from(rows.clone()));
    c.window().set_size(slint::LogicalSize::new(560.0, 640.0));
    let t = Instant::now();
    c.show()?;
    slint::spawn_local(async move {
        let wait = |ms| async move {
            let (tx, rx) = tokio::sync::oneshot::channel();
            slint::Timer::single_shot(Duration::from_millis(ms), move || { let _ = tx.send(()); });
            let _ = rx.await;
        };
        wait(0).await;
        let _ = c.window().take_snapshot();
        println!("{n} messages: first picture {:?}", t.elapsed());
        wait(500).await;
        let time = |what: &str, f: &dyn Fn()| {
            let t = Instant::now();
            f();
            let set = t.elapsed();
            let _ = c.window().take_snapshot();
            println!("{n} messages: {what}: set {set:?}, then drawn after {:?}", t.elapsed());
        };
        for i in 0..3 {
            time("nothing new", &|| {});
            wait(200).await;
            time("new message", &|| rows.push(one(n + i)));
            wait(200).await;
            time("one older message changed", &|| rows.set_row_data(rows.row_count() / 2, one(i + 1)));
            wait(200).await;
        }
        let _ = slint::quit_event_loop();
    })?;
    slint::run_event_loop_until_quit()?;
    Ok(())
}
