fn main() {
    slint_build::compile_with_config(
        "ui/app.slint",
        slint_build::CompilerConfiguration::new().with_style("fluent".into()),
    )
    .unwrap();
    // the Hearth icon inside the exe: Explorer, shortcuts and the taskbar use it
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("ui/icons/hearth.ico");
        res.set("ProductName", "Hearth Live Messenger");
        res.set("FileDescription", "Hearth Live Messenger");
        res.compile().expect("windows resources");
    }
}
