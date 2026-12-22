//! Packs the app exe named by HEARTH_PAYLOAD (xz-compressed) into the installer. Without it the installer
//! builds with an empty payload, for trying the screens.
use std::path::PathBuf;

fn main() {
    slint_build::compile_with_config("ui/setup.slint", slint_build::CompilerConfiguration::new().with_style("fluent".into())).unwrap();
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("payload.bin");
    // HEARTH_PAYLOAD: the app (installed as hearth-app.exe); HEARTH_LAUNCHER: the splash launcher, which is what
    // the shortcuts open (installed as "Hearth Live Messenger.exe")
    let mut data = vec![];
    // HEARTH_MEDIA: the video library next to the app (desktop/media), and its licences
    for (var, name) in [("HEARTH_PAYLOAD", "hearth-app.exe"), ("HEARTH_LAUNCHER", "Hearth Live Messenger.exe"), ("HEARTH_MEDIA", "hearthmedia.dll"), ("HEARTH_MEDIA_LICENSES", "hearthmedia-licenses.txt")] {
        println!("cargo:rerun-if-env-changed={var}");
        if let Ok(p) = std::env::var(var) {
            if p.is_empty() {
                continue;
            }
            println!("cargo:rerun-if-changed={p}");
            let bytes = std::fs::read(&p).expect(var);
            data.extend_from_slice(&(name.len() as u32).to_le_bytes());
            data.extend_from_slice(name.as_bytes());
            data.extend_from_slice(&(bytes.len() as u64).to_le_bytes());
            data.extend_from_slice(&bytes);
        }
    }
    // xz (LZMA2, preset 9, plus the filter for x86 code): about a quarter smaller than deflate for the app. The filter
    // makes it a little smaller than "9 extreme" alone, in less time.
    let packed = if data.is_empty() {
        vec![]
    } else {
        use std::io::Write;
        use xz2::stream::{Check, Filters, LzmaOptions, Stream};
        let mut filters = Filters::new();
        filters.x86().lzma2(&LzmaOptions::new_preset(9).unwrap());
        let mut e = xz2::write::XzEncoder::new_stream(vec![], Stream::new_stream_encoder(&filters, Check::Crc64).unwrap());
        e.write_all(&data).unwrap();
        e.finish().unwrap()
    };
    std::fs::write(&out, packed).unwrap();
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("ui/hearth.ico");
        res.set("ProductName", "Hearth Live Messenger");
        res.set("FileDescription", "Hearth Live Messenger Setup");
        // asInvoker: a per-user install, and stops Windows guessing "setup" means it needs admin
        res.set_manifest(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3"><security><requestedPrivileges>
    <requestedExecutionLevel level="asInvoker" uiAccess="false"/>
  </requestedPrivileges></security></trustInfo>
  <application xmlns="urn:schemas-microsoft-com:asm.v3"><windowsSettings>
    <dpiAware xmlns="http://schemas.microsoft.com/SMI/2005/WindowsSettings">true/pm</dpiAware>
    <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
  </windowsSettings></application>
</assembly>"#);
        res.compile().expect("windows resources");
    }
}
