use crate::*;
use slint::{ComponentHandle, ModelRc, VecModel};
use std::rc::Rc;

fn row(kind: &str, name: &str, message: &str, status: &str, count: &str) -> ListRow {
    ListRow {
        kind: kind.into(), id: name.into(), name: name.into(), message: message.into(), status: status.into(),
        count: count.into(), unread: 0, selected: false, expanded: true, blocked: false,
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
    let mut mira = row("contact", "Mira", "Coffee first", "online", "");
    mira.selected = true;
    let mut grp = row("group", "Weekend plans", "", "online", "4 new");
    grp.expanded = false;
    let rows = vec![
        row("header", "Groups", "", "", "(1)"), grp,
        row("header", "Available", "", "", "(2)"), row("contact", "Jonas", "", "online", ""), mira,
        row("header", "Busy", "", "", "(1)"), row("contact", "Priya", "In a meeting", "busy", ""),
        row("header", "Away", "", "", "(1)"), row("contact", "Sam", "Back in 10", "away", ""),
        row("header", "Offline", "", "", "(2)"), row("contact", "Lee", "Gone fishing", "offline", ""), row("contact", "Noor", "", "offline", ""),
        row("header", "Requests", "", "", "(1 in)"), row("request", "Kai", "", "offline", ""),
    ];
    s.set_rows(ModelRc::from(Rc::new(VecModel::from(rows))));
    s.set_notice("1 contact request is waiting.".into());
    s.set_notice_action("Review".into());
    s.set_footer("Connected · 127.0.0.1".into());
}

fn msg(own: bool, says: &str, body: &str) -> Msg {
    Msg { id: "".into(), kind: "msg".into(), own, says: says.into(), body: body.into(), ..Default::default() }
}

pub fn demo_conv(group: bool) -> anyhow::Result<ConversationWindow> {
    let c = ConversationWindow::new()?;
    c.set_peer_name(if group { "Weekend plans".into() } else { "Mira".into() });
    c.set_is_group(group);
    c.set_peer_status("online".into());
    c.set_peer_status_text("Available".into());
    c.set_peer_message("Coffee first".into());
    c.set_letter(if group { "W".into() } else { "M".into() });
    c.set_fill(slint::Color::from_rgb_u8(0x6C, 0x8B, 0xD8));
    let mut liked = msg(true, "", "Perfect. I will write up the spec while I wait.");
    liked.reactions = ModelRc::new(VecModel::from(vec![Reaction { emoji: "👍".into(), count: 1, mine: false }]));
    let mut replied = msg(false, "Mira says:", "You are the best. Lunch on Friday?");
    replied.reply = "You: Perfect. I will write up the spec".into();
    let msgs = vec![
        Msg { kind: "day".into(), body: "Today".into(), ..Default::default() },
        msg(false, "Mira says:", "Did you get the photos from Saturday? I think I left half of them on my phone."),
        msg(true, "You say:", "Not yet. Can you send them?"),
        msg(false, "Mira says:", "Sure, uploading it now. Give me five minutes."),
        msg(true, "You say:", "Perfect. I will write up the spec while I wait."), liked,
        replied,
        msg(true, "You say:", "Friday works. The usual place?"),
    ];
    c.set_messages(ModelRc::new(VecModel::from(msgs)));
    if group {
        let m = |n: &str, st: &str| Member { id: n.into(), name: n.into(), status: st.into(), letter: n[..1].into(), fill: slint::Color::from_rgb_u8(0x4F, 0xB2, 0x86), role: "".into(), ..Default::default() };
        c.set_members(ModelRc::new(VecModel::from(vec![m("Mira", "online"), m("Jonas", "online"), m("Priya", "busy"), m("Sam", "away")])));
    }
    c.set_typing_line("Mira is typing...".into());
    c.set_status_line("Seen 18:42".into());
    let emoji: Vec<PickItem> = "😀 😃 😄 😁 😆 😅 😂 🙂 😉 😊 😇 😍 😘 😋 😎 🤔 😐 😴 😢 😭 😡 👍 👎 👏 🙏 ❤️ 🔥 🎉".split(' ')
        .map(|e| PickItem { key: e.into(), label: e.into(), ..Default::default() }).collect();
    c.global::<ConvState>().set_emoji(ModelRc::new(VecModel::from(emoji)));
    Ok(c)
}

pub fn demo_call() -> anyhow::Result<CallWindow> {
    let c = CallWindow::new()?;
    c.set_call_title("Mira".into());
    c.set_connected(true);
    c.set_state_line("2 connected · 3:12".into());
    let t = |n: &str, local: bool, mic: bool, sp: bool| CallTile { id: n.into(), name: n.into(), letter: n[..1].to_uppercase().into(),
        fill: slint::Color::from_rgb_u8(0x5D, 0xA9, 0xD6), mic_on: mic, speaking: sp, is_local: local, ..Default::default() };
    c.set_tiles(ModelRc::new(VecModel::from(vec![t("Mira", false, true, true), t("b", true, false, false)])));
    c.set_mic_on(false);
    Ok(c)
}

