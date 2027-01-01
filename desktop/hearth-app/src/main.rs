#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
//! Hearth Live Messenger for Windows and Linux: native Rust, Slint UI, native calls.
use hearth_ui::*;

mod alarm;
mod app;
mod attention;
mod backup;
mod blob;
mod calls;
mod clipboard;
mod convo;
mod crash;
mod demo;
mod demo_site;
mod emoji;
mod emoji_font;
mod files;
mod front;
mod group;
mod idle;
mod keep_awake;
mod link_card;
mod mentions;
mod news;
mod notify;
#[cfg(test)]
mod paste_tests;
mod options;
mod out;
mod packs;
mod photo_draw;
mod photo_edit;
mod photo_words;
mod pictures;
mod prefs;
mod ring;
#[cfg(windows)]
mod win_toast;
mod send;
mod shake;
mod sounds;
mod startup;
mod tray;
mod updater;
mod voice;
mod video;
mod video_cut;
mod media;
mod shared;
mod viewer;
mod wallpaper;

use slint::ComponentHandle;

fn main() -> anyhow::Result<()> {
    // `--warmup`: the installer runs the new exe once and waits, so the antivirus scans it during the install's
    // progress instead of at the first real start
    if std::env::args().any(|a| a == "--warmup") {
        return Ok(());
    }
    #[cfg(target_os = "linux")]
    {
        hearth_call::answer_chip_question();
        hearth_call::prepare_session();
    }
    startup::mark("main");
    notify::register();
    // Warnings, plus call timings and devices, go to hearth.log in the data folder (a fresh file
    // each start) so a call problem on someone's PC can be read afterwards.
    let mut logger = env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn,hearth_call=info"));
    let log_file = hearth_core::store::data_dir().join("hearth.log");
    // the last run's log is kept, so opening Hearth again after a crash doesn't wipe what happened
    let _ = std::fs::rename(&log_file, log_file.with_extension("previous.log"));
    if let Ok(f) = std::fs::File::create(&log_file) {
        logger.target(env_logger::Target::Pipe(Box::new(f)));
    }
    logger.format_timestamp_millis().init();
    crash::install(&log_file.with_extension("previous.log"));
    // a panic closes the app without a Windows crash report, so its place goes into hearth.log and a report for the server
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        log::error!("panic: {info}");
        crash::panicked(info);
        default_hook(info);
    }));
    // before the window system is asked for: this one also runs without a screen
    if let Some(kind) = std::env::args().find_map(|a| a.strip_prefix("--demo-crash=").map(str::to_string)) {
        crash::demo(&kind);
    }
    let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(4).enable_all().build()?;
    let _guard = rt.enter();
    select_backend();
    emoji_font::load();
    let args: Vec<String> = std::env::args().collect();
    let has = |a: &str| args.iter().any(|x| x == a);
    if args.iter().any(|a| a.starts_with("--demo-site=")) {
        demo_site::run()?;
    } else if has("--demo-alarm") {
        alarm::show("Enough nudging for one day. Your friend has seen it.");
        slint::run_event_loop()?;
    } else if has("--demo-call") || has("--demo-group-call") {
        let people = args.iter().find_map(|a| a.strip_prefix("--people=")).and_then(|n| n.parse().ok()).unwrap_or(4);
        let w = demo::demo_call(has("--demo-group-call"), people, has("--focus"))?;
        // as in a real call: attached again and again until the window is there
        let mut awake = keep_awake::KeepAwake::new();
        let (t, weak) = (slint::Timer::default(), w.as_weak());
        t.start(slint::TimerMode::Repeated, std::time::Duration::from_secs(1), move || {
            if let Some(w) = weak.upgrade() {
                awake.attach(w.window());
            }
        });
        w.run()?;
    } else if let Some(path) = args.iter().find_map(|a| a.strip_prefix("--demo-viewer=")) {
        let bytes = std::fs::read(path)?;
        viewer::open_bytes(path.rsplit(['/', '\\']).next().unwrap_or("file").to_string(), bytes);
        slint::run_event_loop_until_quit()?;
    } else if args.iter().any(|a| a.starts_with("--demo-send=")) {
        let l: Vec<_> = args.iter().filter_map(|a| a.strip_prefix("--demo-send=")).map(Into::into).collect();
        send::open("demo", "Rosa", send::files(l), false);
        slint::run_event_loop_until_quit()?;
    } else if let Some(page) = args.iter().find_map(|a| a.strip_prefix("--demo-options=")) {
        demo::demo_options(page)?.run()?;
    } else if let Some(show) = args.iter().find_map(|a| a.strip_prefix("--demo-group-details")) {
        group::demo(show.trim_start_matches('='))?.run()?;
    } else if let Some(state) = args.iter().find_map(|a| a.strip_prefix("--demo-encryption=")) {
        demo::demo_encryption(state == "waiting")?.run()?;
    } else if let Some(n) = args.iter().find_map(|a| a.strip_prefix("--demo-speed=")) {
        demo::demo_speed(n.parse()?)?;
    } else if has("--demo-conv") || has("--demo-group") {
        demo::demo_conv(has("--demo-group"))?.run()?;
    } else if has("--demo-list") || has("--demo-signin") {
        let w = MainWindow::new()?;
        if let Some(a) = args.iter().find_map(|a| a.strip_prefix("--accent=")).and_then(|n| n.parse().ok()) {
            let (turn, scale) = app::accent_tint(a, "");
            w.global::<H>().set_hue_turn(turn);
            w.global::<H>().set_sat_scale(scale);
        }
        demo::demo(&w, has("--demo-list"));
        // `--demo-update[=PERCENT]`: the update popup, or its download at PERCENT
        if let Some(a) = args.iter().find(|a| a.starts_with("--demo-update")) {
            let s = w.global::<MainState>();
            s.set_dialog_key("update".into());
            s.set_dialog_title("Hearth 2.1.3 is available".into());
            s.set_dialog_confirm("Update".into());
            s.set_dialog_cancel("Later".into());
            s.set_dialog_body("Updates install from inside the app\nWallpaper dimming is a slider\n\nDownload: 52 MB".into());
            if let Some(p) = a.strip_prefix("--demo-update=").and_then(|p| p.parse::<i32>().ok()) {
                s.set_dialog_progress(p as f32 / 100.0);
                s.set_dialog_body(format!("Downloading {p}%").into());
                s.set_dialog_cancel("Cancel".into());
            }
            s.set_dialog_open(true);
        }
        w.run()?;
    } else if front::claim() {
        blob::clean();
        app::run()?;
    }
    rt.shutdown_timeout(std::time::Duration::from_secs(2));
    Ok(())
}

/// winit with the Hearth icon on every window (the taskbar's big icon on Windows) and, on Linux, the app id that
/// matches the installed app entry so the dock shows the Hearth icon.
fn select_backend() {
    let icon = tray::winit_icon();
    // The software renderer starts several times faster than OpenGL (no GPU driver to load: about 0.1 s instead of
    // 0.5-0.9 s on che's PC) and uses a third of the memory. SLINT_BACKEND still overrides it.
    let mut sel = slint::BackendSelector::new().backend_name("winit".into());
    if std::env::var_os("SLINT_BACKEND").is_none() {
        sel = sel.renderer_name("software".into());
    }
    let sel = sel.with_winit_window_attributes_hook(move |a| {
        let a = a.with_window_icon(icon.clone());
        #[cfg(windows)]
        let a = {
            use slint::winit_030::winit::platform::windows::WindowAttributesExtWindows;
            a.with_taskbar_icon(icon.clone())
        };
        a
    });
    #[cfg(target_os = "linux")]
    let sel = {
        clipboard::wayland::listen_first();
        sel.with_winit_custom_application_handler(clipboard::wayland::Watch)
    };
    #[cfg(windows)]
    let sel = sel.with_winit_custom_application_handler(files::Drops);
    if let Err(e) = sel.select() {
        log::warn!("backend: {e}");
    }
    // for every window, also when it opens again: on Wayland closing one ends it, and the hook above is not asked twice
    #[cfg(target_os = "linux")]
    let _ = slint::set_xdg_app_id(tray::APP_ID);
}
