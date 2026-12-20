//! Packs the app exe named by HEARTH_PAYLOAD (deflate-compressed) into the installer. Without it the installer
//! builds with an empty payload, for trying the screens.
use std::path::PathBuf;

fn main() {
    slint_build::compile_with_config("ui/setup.slint", slint_build::CompilerConfiguration::new().with_style("fluent".into())).unwrap();
    println!("cargo:rerun-if-env-changed=HEARTH_PAYLOAD");
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("payload.bin");
    let data = match std::env::var("HEARTH_PAYLOAD") {
        Ok(p) if !p.is_empty() => {
            println!("cargo:rerun-if-changed={p}");
            std::fs::read(&p).expect("HEARTH_PAYLOAD")
        }
        _ => vec![],
    };
    let packed = if data.is_empty() { vec![] } else { miniz_oxide::deflate::compress_to_vec(&data, 9) };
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
