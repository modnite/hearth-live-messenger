fn main() {
    // the Hearth icon inside the exe: Explorer, shortcuts and the taskbar use it
    #[cfg(windows)]
    {
        println!("cargo:rerun-if-changed=ui/icons/hearth.ico");
        let mut res = winresource::WindowsResource::new();
        res.set_icon("ui/icons/hearth.ico");
        res.set("ProductName", "Hearth Live Messenger");
        res.set("FileDescription", "Hearth Live Messenger");
        res.compile().expect("windows resources");
    }
    #[cfg(not(windows))]
    println!("cargo:rerun-if-changed=build.rs");
}
