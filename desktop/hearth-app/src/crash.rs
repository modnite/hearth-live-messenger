//! Crash reports, as on Android: what went wrong is written to a file while the app goes down, and the next start that is
//! signed in sends the files to the person's own Hearth server (the Crashes page of its admin panel) and deletes them.
//!
//! Two kinds are caught. A panic (a bug noticed by the program itself) comes through Rust's panic hook. A native crash (a bad
//! memory access, for example in a camera driver or the call library) comes through the system: the unhandled exception filter
//! on Windows, signals on Linux. A native crash may have broken the heap, so its handler writes plain text from a fixed buffer
//! without allocating, and the next start turns that into a report.
use hearth_core::api::ApiClient;
use hearth_core::error::Error;
use serde_json::{json, Value};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::OnceLock;

/// Reports kept while the server cannot be reached.
const KEEP: usize = 10;
/// Panics written per run: one in a task that keeps coming back must not fill the folder.
const PER_RUN: u32 = 5;
/// The call steps sent along. The server drops a context over 4000 characters.
const STEPS: usize = 2500;

static DIR: OnceLock<PathBuf> = OnceLock::new();
static WRITTEN: AtomicU32 = AtomicU32::new(0);

/// Call once at the start, after the last run's log was set aside as `previous_log`.
pub fn install(previous_log: &Path) {
    let dir = hearth_core::store::data_dir().join("crash-reports");
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    let native = dir.join("native.txt");
    if let Some(report) = std::fs::read_to_string(&native).ok().and_then(|t| native_report(&t, &call_steps(previous_log))) {
        save(&dir, &report);
    }
    let _ = std::fs::remove_file(&native);
    native::install(&native);
    let _ = DIR.set(dir);
}

/// From the panic hook.
pub fn panicked(info: &std::panic::PanicHookInfo) {
    let Some(dir) = DIR.get() else { return };
    if WRITTEN.fetch_add(1, Ordering::Relaxed) >= PER_RUN {
        return;
    }
    let what = info.payload().downcast_ref::<&str>().map(|s| s.to_string()).or_else(|| info.payload().downcast_ref::<String>().cloned()).unwrap_or_default();
    let place = info.location().map(|l| format!("{}:{}:{}", l.file().replace('\\', "/"), l.line(), l.column())).unwrap_or_default();
    let mut stack = format!("\tat {place}\n");
    let mut frames = [std::ptr::null_mut(); 48];
    let n = native::frames(&mut frames);
    for (i, f) in frames[..n].iter().enumerate() {
        let _ = write!(stack, "\t#{i} ");
        native::describe(*f as usize, &mut stack);
        stack.push('\n');
    }
    let thread = std::thread::current().name().unwrap_or("unnamed").to_string();
    save(dir, &report(&format!("panic: {}", without_quotes(&what)), &stack, now_ms(), json!({ "thread": thread, "steps": call_steps(&log_path()) })));
}

fn log_path() -> PathBuf {
    hearth_core::store::data_dir().join("hearth.log")
}

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

/// `--demo-crash=panic` or `--demo-crash=native`: goes down for real, to see that the report is written.
pub fn demo(kind: &str) {
    if kind == "native" {
        unsafe { std::ptr::null_mut::<u32>().write_volatile(1) }
    }
    panic!("a demo crash about `somebody`");
}

/// The report as the server wants it (`POST /api/crash-reports`).
fn report(message: &str, stack: &str, at: u64, context: Value) -> Value {
    json!({
        "source": "desktop",
        "kind": "crash",
        "appVersion": env!("CARGO_PKG_VERSION"),
        "platform": platform(),
        "message": message,
        "stack": stack,
        "at": at,
        "context": context,
    })
}

fn platform() -> String {
    #[cfg(windows)]
    let name = {
        let key = winreg::RegKey::predef(winreg::enums::HKEY_LOCAL_MACHINE).open_subkey(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion");
        let build = key.and_then(|k| k.get_value::<String, _>("CurrentBuildNumber")).unwrap_or_default();
        // Windows 11 still calls itself 10 there; its builds start at 22000
        let name = if build.parse::<u32>().unwrap_or(0) >= 22000 { "Windows 11" } else { "Windows 10" };
        format!("{name} (build {build})")
    };
    #[cfg(not(windows))]
    let name = {
        let os = std::fs::read_to_string("/etc/os-release").unwrap_or_default();
        os.lines().find_map(|l| l.strip_prefix("PRETTY_NAME=")).map(|v| v.trim_matches('"').to_string()).unwrap_or_else(|| "Linux".into())
    };
    format!("{name} {}", std::env::consts::ARCH)
}

/// A panic's text can carry what the program was working on: cutting a text in the wrong place quotes the text itself, which
/// may be a message. Everything between quotation marks goes, apart from the names Rust itself puts there.
fn without_quotes(s: &str) -> String {
    const OWN: [&str; 7] = ["`Result::unwrap()`", "`Result::unwrap_err()`", "`Option::unwrap()`", "`Err`", "`Ok`", "`None`", "`Some`"];
    let mut s = s.to_string();
    for (i, own) in OWN.iter().enumerate() {
        s = s.replace(own, &format!("\u{1}{i}\u{1}"));
    }
    // from the first mark to the last: the quoted text may hold marks of its own
    if let (Some(a), Some(b)) = (s.find(['`', '"']), s.rfind(['`', '"'])) {
        s = if a == b { format!("{}…", &s[..a]) } else { format!("{}…{}", &s[..a], &s[b + 1..]) };
    }
    for (i, own) in OWN.iter().enumerate() {
        s = s.replace(&format!("\u{1}{i}\u{1}"), own);
    }
    s
}

/// The last steps of joining a call (`calls::step`). Only those lines: the rest of the log can name people.
fn call_steps(log: &Path) -> String {
    let text = std::fs::read(log).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
    let mut steps: Vec<&str> = text.lines().rev().filter(|l| l.contains("hearth_call] step: ")).take(20).collect();
    steps.reverse();
    let mut out = steps.join("\n");
    while out.len() > STEPS {
        out = out.split_once('\n').map(|(_, rest)| rest.to_string()).unwrap_or_default();
    }
    out
}

/// What the native handler wrote, as a report: `at <ms>`, `message <text>`, then the stack.
fn native_report(text: &str, steps: &str) -> Option<Value> {
    let mut lines = text.lines();
    let at = lines.next()?.strip_prefix("at ")?.parse().ok()?;
    let message = lines.next()?.strip_prefix("message ")?;
    let stack: String = lines.map(|l| format!("{l}\n")).collect();
    Some(report(message, &stack, at, json!({ "steps": steps })))
}

fn save(dir: &Path, report: &Value) {
    static N: AtomicU32 = AtomicU32::new(0);
    let name = format!("{:015}-{}.json", now_ms(), N.fetch_add(1, Ordering::Relaxed));
    let _ = std::fs::write(dir.join(name), report.to_string());
    let all = waiting(dir);
    for f in &all[..all.len().saturating_sub(KEEP)] {
        let _ = std::fs::remove_file(f);
    }
}

/// Oldest first.
fn waiting(dir: &Path) -> Vec<PathBuf> {
    let mut l: Vec<PathBuf> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "json")).collect();
    l.sort();
    l
}

/// Sends what is waiting. Files stay if the server cannot be reached; they go if it will never take them, or if the person
/// switched crash reports off.
pub async fn send_waiting(api: ApiClient, wanted: bool) {
    static BUSY: AtomicBool = AtomicBool::new(false);
    let Some(dir) = DIR.get() else { return };
    if BUSY.swap(true, Ordering::AcqRel) {
        return;
    }
    send_from(dir, &api, wanted).await;
    BUSY.store(false, Ordering::Release);
}

async fn send_from(dir: &Path, api: &ApiClient, wanted: bool) {
    for f in waiting(dir) {
        let body = std::fs::read(&f).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok());
        if let (true, Some(body)) = (wanted, body) {
            match api.send_crash_report(&body).await {
                Ok(()) => log::info!("crash report sent"),
                // 400 and 403: this server will never take it. Anything else (no connection, busy): at the next start.
                Err(Error::Api(e)) if e.status == 400 || e.status == 403 => {}
                Err(e) => {
                    log::warn!("crash report not sent: {e}");
                    return;
                }
            }
        }
        let _ = std::fs::remove_file(&f);
    }
}

/// Text in a fixed place, for a handler that must not allocate. What does not fit is left out.
struct Fixed {
    buf: [u8; 6000],
    len: usize,
}

impl std::fmt::Write for Fixed {
    fn write_str(&mut self, s: &str) -> std::fmt::Result {
        let n = s.len().min(self.buf.len() - self.len);
        self.buf[self.len..self.len + n].copy_from_slice(&s.as_bytes()[..n]);
        self.len += n;
        Ok(())
    }
}

struct Handler(std::cell::UnsafeCell<Fixed>);
// Only the first thread that crashes gets in, see `write_native`.
unsafe impl Sync for Handler {}
static TEXT: Handler = Handler(std::cell::UnsafeCell::new(Fixed { buf: [0; 6000], len: 0 }));
static CRASHING: AtomicBool = AtomicBool::new(false);

/// In the crashed thread: the text of `native_report`, handed to `write`.
fn write_native(message: std::fmt::Arguments, place: usize, write: impl FnOnce(&[u8])) {
    if CRASHING.swap(true, Ordering::AcqRel) {
        return;
    }
    let out = unsafe { &mut *TEXT.0.get() };
    let _ = write!(out, "at {}\nmessage {message}\n\tat ", now_ms());
    native::describe(place, out);
    let _ = out.write_str("\n");
    let mut frames = [std::ptr::null_mut(); 48];
    let n = native::frames(&mut frames);
    // the handler's own frames come first; the crash is where the stack reaches the place itself
    let from = frames[..n].iter().position(|f| *f as usize == place).unwrap_or(0);
    for (i, f) in frames[from..n].iter().enumerate() {
        let _ = write!(out, "\t#{i} ");
        native::describe(*f as usize, out);
        let _ = out.write_str("\n");
    }
    write(&out.buf[..out.len]);
}

#[cfg(windows)]
mod native {
    use std::fmt::Write;
    use std::os::windows::ffi::OsStrExt;
    use std::sync::OnceLock;
    use windows_sys::Win32::Foundation::{CloseHandle, GENERIC_WRITE, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::FileSystem::{CreateFileW, WriteFile, CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL};
    use windows_sys::Win32::System::Diagnostics::Debug::{RtlCaptureStackBackTrace, SetUnhandledExceptionFilter, EXCEPTION_POINTERS, LPTOP_LEVEL_EXCEPTION_FILTER};
    use windows_sys::Win32::System::LibraryLoader::{GetModuleFileNameW, GetModuleHandleExW, GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT};

    static FILE: OnceLock<Vec<u16>> = OnceLock::new();
    static PREVIOUS: OnceLock<LPTOP_LEVEL_EXCEPTION_FILTER> = OnceLock::new();

    pub fn install(file: &std::path::Path) {
        let _ = FILE.set(file.as_os_str().encode_wide().chain([0]).collect());
        let _ = PREVIOUS.set(unsafe { SetUnhandledExceptionFilter(Some(filter)) });
    }

    pub fn frames(out: &mut [*mut core::ffi::c_void]) -> usize {
        unsafe { RtlCaptureStackBackTrace(0, out.len() as u32, out.as_mut_ptr(), std::ptr::null_mut()) as usize }
    }

    /// "module.dll+0x1234"
    pub fn describe(address: usize, out: &mut impl Write) {
        let mut module = std::ptr::null_mut();
        let mut name = [0u16; 260];
        let flags = GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT;
        let n = unsafe {
            if GetModuleHandleExW(flags, address as *const u16, &mut module) == 0 { 0 } else { GetModuleFileNameW(module, name.as_mut_ptr(), name.len() as u32) as usize }
        };
        if n == 0 {
            let _ = write!(out, "0x{address:x}");
            return;
        }
        let from = name[..n].iter().rposition(|c| *c == b'\\' as u16).map_or(0, |i| i + 1);
        for c in char::decode_utf16(name[from..n].iter().copied()) {
            let _ = out.write_char(c.unwrap_or('?'));
        }
        let _ = write!(out, "+0x{:x}", address - module as usize);
    }

    unsafe extern "system" fn filter(p: *const EXCEPTION_POINTERS) -> i32 {
        if let Some(r) = p.as_ref().and_then(|p| p.ExceptionRecord.as_ref()) {
            let code = r.ExceptionCode as u32;
            super::write_native(format_args!("native crash: exception 0x{code:08X}"), r.ExceptionAddress as usize, |text| {
                let Some(file) = FILE.get() else { return };
                let h = CreateFileW(file.as_ptr(), GENERIC_WRITE, 0, std::ptr::null(), CREATE_ALWAYS, FILE_ATTRIBUTE_NORMAL, std::ptr::null_mut());
                if h != INVALID_HANDLE_VALUE {
                    let mut done = 0;
                    WriteFile(h, text.as_ptr(), text.len() as u32, &mut done, std::ptr::null_mut());
                    CloseHandle(h);
                }
            });
        }
        // on to whoever was there before, and to Windows' own crash handling (EXCEPTION_CONTINUE_SEARCH)
        PREVIOUS.get().copied().flatten().map_or(0, |f| f(p))
    }
}

#[cfg(target_os = "linux")]
mod native {
    use std::fmt::Write;
    use std::os::unix::ffi::OsStrExt;
    use std::sync::OnceLock;

    const SIGNALS: [libc::c_int; 5] = [libc::SIGSEGV, libc::SIGBUS, libc::SIGILL, libc::SIGFPE, libc::SIGABRT];
    static FILE: OnceLock<std::ffi::CString> = OnceLock::new();
    static PREVIOUS: OnceLock<Vec<libc::sigaction>> = OnceLock::new();

    pub fn install(file: &std::path::Path) {
        let Ok(file) = std::ffi::CString::new(file.as_os_str().as_bytes()) else { return };
        let _ = FILE.set(file);
        // the first use loads the unwinder, which must not happen inside the handler
        frames(&mut [std::ptr::null_mut(); 4]);
        let previous = SIGNALS.map(|s| unsafe {
            let mut old: libc::sigaction = std::mem::zeroed();
            libc::sigaction(s, std::ptr::null(), &mut old);
            old
        });
        let _ = PREVIOUS.set(previous.to_vec());
        for s in SIGNALS {
            unsafe {
                let mut new: libc::sigaction = std::mem::zeroed();
                new.sa_sigaction = handler as extern "C" fn(libc::c_int, *mut libc::siginfo_t, *mut libc::c_void) as usize;
                new.sa_flags = libc::SA_SIGINFO | libc::SA_ONSTACK;
                libc::sigemptyset(&mut new.sa_mask);
                libc::sigaction(s, &new, std::ptr::null_mut());
            }
        }
    }

    pub fn frames(out: &mut [*mut core::ffi::c_void]) -> usize {
        unsafe { libc::backtrace(out.as_mut_ptr(), out.len() as libc::c_int).max(0) as usize }
    }

    /// "library.so+0x1234"
    pub fn describe(address: usize, out: &mut impl Write) {
        let mut info: libc::Dl_info = unsafe { std::mem::zeroed() };
        if unsafe { libc::dladdr(address as *const libc::c_void, &mut info) } == 0 || info.dli_fname.is_null() {
            let _ = write!(out, "0x{address:x}");
            return;
        }
        let path = unsafe { std::ffi::CStr::from_ptr(info.dli_fname) }.to_bytes();
        let name = path.rsplit(|c| *c == b'/').next().unwrap_or(path);
        let _ = write!(out, "{}+0x{:x}", std::str::from_utf8(name).unwrap_or("?"), address - info.dli_fbase as usize);
    }

    extern "C" fn handler(signal: libc::c_int, info: *mut libc::siginfo_t, context: *mut libc::c_void) {
        let context = unsafe { &*(context as *const libc::ucontext_t) };
        #[cfg(target_arch = "x86_64")]
        let place = context.uc_mcontext.gregs[libc::REG_RIP as usize] as usize;
        #[cfg(target_arch = "aarch64")]
        let place = context.uc_mcontext.pc as usize;
        let name = match signal {
            libc::SIGSEGV => "SIGSEGV",
            libc::SIGBUS => "SIGBUS",
            libc::SIGILL => "SIGILL",
            libc::SIGFPE => "SIGFPE",
            _ => "SIGABRT",
        };
        super::write_native(format_args!("native crash: {name}"), place, |text| unsafe {
            let Some(file) = FILE.get() else { return };
            let fd = libc::open(file.as_ptr(), libc::O_WRONLY | libc::O_CREAT | libc::O_TRUNC, 0o600);
            if fd >= 0 {
                libc::write(fd, text.as_ptr().cast(), text.len());
                libc::close(fd);
            }
        });
        // Back to what was there before, which ends the app the usual way: a bad instruction runs again on return, a signal
        // somebody sent is sent again.
        unsafe {
            if let Some(old) = SIGNALS.iter().position(|s| *s == signal).and_then(|i| PREVIOUS.get()?.get(i)) {
                libc::sigaction(signal, old, std::ptr::null_mut());
            }
            if (*info).si_code <= 0 {
                libc::raise(signal);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write as _};

    fn folder(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("hlm-crash-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn message_text_stays_out_of_a_panic() {
        // how older Rust versions put it; newer ones leave the text out
        let kept = without_quotes("byte index 2 is not a char boundary; it is inside 'é' (bytes 1..3) of `sécret `note` for Rosa`");
        assert!(!kept.contains("Rosa") && !kept.contains("note") && !kept.contains("cret"), "{kept}");
        assert_eq!(without_quotes("called `Option::unwrap()` on a `None` value"), "called `Option::unwrap()` on a `None` value");
        assert_eq!(without_quotes("called `Result::unwrap()` on an `Err` value: Bad(\"my text\")"), "called `Result::unwrap()` on an `Err` value: Bad(…)");
        assert_eq!(without_quotes("couldn't open it: `half a quo"), "couldn't open it: …");
    }

    #[test]
    fn a_native_crash_becomes_a_report() {
        let r = native_report("at 1700000000000\nmessage native crash: exception 0xC0000005\n\tat cam.dll+0x12\n\t#0 cam.dll+0x12\n", "step: listing devices").unwrap();
        assert_eq!(r["source"], "desktop");
        assert_eq!(r["at"], 1700000000000u64);
        assert_eq!(r["message"], "native crash: exception 0xC0000005");
        assert!(r["stack"].as_str().unwrap().starts_with("\tat cam.dll+0x12\n"));
        assert_eq!(r["context"]["steps"], "step: listing devices");
        assert!(native_report("at 17", "").is_none(), "half a file is no report");
    }

    #[test]
    fn only_call_steps_are_taken_from_the_log() {
        let d = folder("steps");
        let mut log = String::from("[2026-12-24T20:00:00.000Z WARN  hearth_app] message from Rosa\n");
        for i in 0..40 {
            log += &format!("[2026-12-24T20:00:01.000Z INFO  hearth_call] step: number {i}\n");
        }
        std::fs::write(d.join("hearth.log"), log).unwrap();
        let s = call_steps(&d.join("hearth.log"));
        assert!(!s.contains("Rosa") && s.ends_with("number 39") && s.lines().count() == 20 && s.len() <= STEPS);
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn only_the_newest_are_kept() {
        let d = folder("keep");
        for i in 0..KEEP + 3 {
            save(&d, &json!({ "n": i }));
        }
        let left = waiting(&d);
        assert_eq!(left.len(), KEEP);
        let _ = std::fs::remove_dir_all(d);
    }

    /// Answers every request with `status` and hands back what was sent.
    fn server(status: &'static str, requests: usize) -> (String, std::thread::JoinHandle<Vec<String>>) {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", l.local_addr().unwrap());
        let h = std::thread::spawn(move || {
            (0..requests)
                .map(|_| {
                    let (mut s, _) = l.accept().unwrap();
                    let mut got = vec![];
                    let mut b = [0u8; 4096];
                    loop {
                        let n = s.read(&mut b).unwrap();
                        got.extend_from_slice(&b[..n]);
                        let t = String::from_utf8_lossy(&got).to_string();
                        let Some((head, body)) = t.split_once("\r\n\r\n") else { continue };
                        let want = head.lines().find_map(|l| l.to_lowercase().strip_prefix("content-length: ").and_then(|v| v.parse::<usize>().ok())).unwrap_or(0);
                        if body.len() >= want {
                            let _ = write!(s, "HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: 2\r\nconnection: close\r\n\r\n{{}}");
                            break t;
                        }
                    }
                })
                .collect()
        });
        (url, h)
    }

    #[tokio::test]
    async fn waiting_reports_are_sent_once_and_kept_when_the_server_is_busy() {
        let d = folder("send");
        save(&d, &report("panic: one", "\tat a.rs:1:1\n", 1, json!({})));
        let (url, h) = server("503 Service Unavailable", 1);
        send_from(&d, &ApiClient::new(&url).unwrap(), true).await;
        h.join().unwrap();
        assert_eq!(waiting(&d).len(), 1, "busy: kept");
        let (url, h) = server("200 OK", 1);
        send_from(&d, &ApiClient::new(&url).unwrap(), true).await;
        let sent = h.join().unwrap().remove(0);
        assert!(sent.starts_with("POST /api/crash-reports ") && sent.contains("panic: one"), "{sent}");
        assert!(waiting(&d).is_empty(), "sent: gone");
        save(&d, &json!({ "message": "two" }));
        send_from(&d, &ApiClient::new("http://127.0.0.1:9").unwrap(), false).await;
        assert!(waiting(&d).is_empty(), "switched off: thrown away without sending");
        let _ = std::fs::remove_dir_all(d);
    }
}
