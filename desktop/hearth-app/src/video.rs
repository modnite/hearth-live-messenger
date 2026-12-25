//! Plays videos inside the app, without a browser engine. Everything that has to do with formats sits in hearthmedia, a small library
//! next to the app (desktop/media): it opens the file, decodes it and draws a picture at the size the window shows it at, turned upright and
//! with HDR brought down to an ordinary screen. The sound is the clock.
use slint::{Rgba8Pixel, SharedPixelBuffer};
use std::io::{Cursor, Read, Seek, SeekFrom};

use crate::blob::Blob;
use std::os::raw::{c_int, c_void};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

// ------------------------------------------------------------------ the library

type ReadFn = unsafe extern "C" fn(*mut c_void, *mut u8, c_int) -> c_int;
type SeekFn = unsafe extern "C" fn(*mut c_void, i64) -> i64;

/// What hearthmedia.h offers.
struct Lib {
    open: unsafe extern "C" fn(*mut c_void, ReadFn, SeekFn, i64, c_int, c_int) -> *mut c_void,
    close: unsafe extern "C" fn(*mut c_void),
    length: unsafe extern "C" fn(*const c_void) -> f64,
    next: unsafe extern "C" fn(*mut c_void, *mut f64) -> *mut c_void,
    hurry: unsafe extern "C" fn(*mut c_void, c_int),
    sound: unsafe extern "C" fn(*mut c_void, *mut i16, c_int) -> c_int,
    seek: unsafe extern "C" fn(*mut c_void, f64) -> c_int,
    free_picture: unsafe extern "C" fn(*mut c_void),
    draw: unsafe extern "C" fn(*mut c_void, *const c_void, *mut u8, *mut c_int, *mut c_int) -> c_int,
    shrink: unsafe extern "C" fn(*mut c_void, *mut c_void, *const HmShrink, *mut c_void, WriteFn, SeekFn, StepFn, *mut c_void) -> c_int,
}

type WriteFn = unsafe extern "C" fn(*mut c_void, *const u8, c_int) -> c_int;
type StepFn = unsafe extern "C" fn(*mut c_void, f64) -> c_int;

#[repr(C)]
struct HmShrink {
    side: c_int,
    bits: c_int,
    sound_bits: c_int,
    threads: c_int,
    from: f64,
    to: f64,
}

fn load() -> anyhow::Result<Lib> {
    let name = if cfg!(windows) { "hearthmedia.dll" } else { "libhearthmedia.so" };
    let exe = std::env::current_exe()?;
    let dir = exe.parent().unwrap_or(std::path::Path::new("."));
    // beside the app (Windows), where the Linux packages put it, and where it is kept when running from the source
    let places = [dir.join(name), dir.join("../lib/hearth-live-messenger").join(name)];
    let source = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../media/prebuilt").join(std::env::consts::OS).join(name);
    let at = places.into_iter().chain(cfg!(debug_assertions).then_some(source)).find(|p| p.is_file()).ok_or_else(|| anyhow::anyhow!("{name} is missing"))?;
    unsafe {
        let l = libloading::Library::new(&at)?;
        let lib = Lib {
            open: *l.get(b"hm_open")?,
            close: *l.get(b"hm_close")?,
            length: *l.get(b"hm_length")?,
            next: *l.get(b"hm_next")?,
            hurry: *l.get(b"hm_hurry")?,
            sound: *l.get(b"hm_sound")?,
            seek: *l.get(b"hm_seek")?,
            free_picture: *l.get(b"hm_free_picture")?,
            draw: *l.get(b"hm_draw")?,
            shrink: *l.get(b"hm_shrink")?,
        };
        std::mem::forget(l); // stays for as long as the app runs
        Ok(lib)
    }
}

/// Loaded when the first video needs it.
fn lib() -> anyhow::Result<&'static Lib> {
    static LIB: OnceLock<Option<Lib>> = OnceLock::new();
    LIB.get_or_init(|| load().map_err(|e| log::error!("video library: {e:#}")).ok()).as_ref().ok_or_else(|| anyhow::anyhow!("no video library"))
}

trait Io: Read + Seek + Send {}
impl<T: Read + Seek + Send> Io for T {}

unsafe extern "C" fn on_read(io: *mut c_void, to: *mut u8, n: c_int) -> c_int {
    let io = &mut *(io as *mut Box<dyn Io + '_>);
    let to = std::slice::from_raw_parts_mut(to, n.max(0) as usize);
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| io.read(to))) {
        Ok(Ok(n)) => n as c_int,
        _ => -1,
    }
}

unsafe extern "C" fn on_seek(io: *mut c_void, to: i64) -> i64 {
    let io = &mut *(io as *mut Box<dyn Io + '_>);
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| io.seek(SeekFrom::Start(to as u64)))) {
        Ok(Ok(n)) => n as i64,
        _ => -1,
    }
}

const PICTURES: c_int = 1;
const SOUND: c_int = 2;

/// One track of an open video.
struct File<'a> {
    lib: &'static Lib,
    at: *mut c_void,
    // the library holds a pointer to the inner box: it must not move, and goes after the file is closed
    _io: Box<Box<dyn Io + 'a>>,
}

// only ever used by one thread at a time
unsafe impl Send for File<'_> {}

/// A decoded picture, not yet drawn.
struct Picture(&'static Lib, *mut c_void);

impl Drop for Picture {
    fn drop(&mut self) {
        unsafe { (self.0.free_picture)(self.1) }
    }
}

impl<'a> File<'a> {
    fn open(io: impl Read + Seek + Send + 'a, len: u64, what: c_int, threads: usize) -> anyhow::Result<File<'a>> {
        let lib = lib()?;
        let mut io: Box<Box<dyn Io + 'a>> = Box::new(Box::new(io));
        let at = unsafe { (lib.open)(&mut *io as *mut Box<dyn Io + 'a> as *mut c_void, on_read, on_seek, len as i64, what, threads as c_int) };
        if at.is_null() {
            anyhow::bail!(if what == SOUND { "no sound" } else { "no pictures that can be decoded" });
        }
        Ok(File { lib, at, _io: io })
    }
    fn length(&self) -> f64 {
        unsafe { (self.lib.length)(self.at) }
    }
    /// The next picture and its time.
    fn next(&mut self) -> Option<(f64, Picture)> {
        let mut t = 0.0;
        let p = unsafe { (self.lib.next)(self.at, &mut t) };
        (!p.is_null()).then(|| (t, Picture(self.lib, p)))
    }
    /// Leaves out pictures nothing depends on, for a computer that can't keep up.
    fn hurry(&mut self, on: bool) {
        unsafe { (self.lib.hurry)(self.at, on as c_int) }
    }
    /// To the key picture at or before [to]; sound goes to the place itself.
    fn seek(&mut self, to: f64) -> bool {
        unsafe { (self.lib.seek)(self.at, to) == 0 }
    }
    fn draw(&mut self, p: &Picture, size: (u32, u32)) -> Option<SharedPixelBuffer<Rgba8Pixel>> {
        let (mut w, mut h) = (size.0.clamp(1, 8192) as c_int, size.1.clamp(1, 8192) as c_int);
        let mut px = vec![0u8; w as usize * h as usize * 4];
        let ok = unsafe { (self.lib.draw)(self.at, p.1, px.as_mut_ptr(), &mut w, &mut h) } == 0;
        ok.then(|| SharedPixelBuffer::clone_from_slice(&px[..w as usize * h as usize * 4], w as u32, h as u32))
    }
}

impl Drop for File<'_> {
    fn drop(&mut self) {
        unsafe { (self.lib.close)(self.at) }
    }
}

/// The sound of a video as it plays, silent where it has none, so that it can be the clock from start to end. A sound file ends.
pub struct Sound {
    file: File<'static>,
    buf: Vec<i16>,
    at: usize,
    ends: bool,
}

/// A sound file from `at` seconds on, decoded as it plays (an album side would fill the memory), and how long the whole of it is.
pub fn sound(bytes: Blob, at: f64) -> anyhow::Result<(Sound, f64)> {
    let len = bytes.len() as u64;
    let mut file = File::open(Cursor::new(bytes), len, SOUND, 1)?;
    let length = file.length();
    if at > 0.0 {
        file.seek(at);
    }
    Ok((Sound { file, buf: vec![], at: 0, ends: true }, length))
}

impl Iterator for Sound {
    type Item = i16;
    fn next(&mut self) -> Option<i16> {
        if self.at >= self.buf.len() {
            self.buf.resize(2048, 0);
            let n = unsafe { (self.file.lib.sound)(self.file.at, self.buf.as_mut_ptr(), 1024) }.max(0) as usize;
            if self.ends {
                if n == 0 {
                    self.buf.clear();
                    self.at = 0;
                    return None;
                }
                self.buf.truncate(n * 2);
            }
            self.buf[n * 2..].fill(0);
            self.at = 0;
        }
        self.at += 1;
        Some(self.buf[self.at - 1])
    }
}

impl rodio::Source for Sound {
    fn current_frame_len(&self) -> Option<usize> {
        None
    }
    fn channels(&self) -> u16 {
        2
    }
    fn sample_rate(&self) -> u32 {
        48000
    }
    fn total_duration(&self) -> Option<Duration> {
        None
    }
    fn try_seek(&mut self, to: Duration) -> Result<(), rodio::source::SeekError> {
        self.file.seek(to.as_secs_f64());
        self.at = self.buf.len();
        Ok(())
    }
}

// ------------------------------------------------------------------ the player

pub enum Cmd {
    Toggle,
    Seek(f32),
    Size(u32, u32),
    /// Plays only the part between these seconds.
    Range(f64, f64),
    Mute(bool),
    Stop,
}

#[derive(Clone, Default)]
pub struct State {
    pub playing: bool,
    pub position: f32,
    pub length: f32,
    pub error: Option<String>,
}

pub struct Player {
    tx: Sender<Cmd>,
}

impl Player {
    /// Starts playing [bytes]. [show] gets every new picture (or None when only the state changed), on the player's thread.
    /// Not [playing], it waits on its first picture.
    pub fn start(bytes: Blob, size: (u32, u32), playing: bool, show: impl Fn(Option<SharedPixelBuffer<Rgba8Pixel>>, State) + Send + 'static) -> Player {
        let (tx, rx) = channel();
        std::thread::Builder::new()
            .name("video".into())
            .spawn(move || {
                if let Err(e) = run(bytes, size, playing, rx, &show) {
                    log::warn!("video: {e}");
                    show(None, State { error: Some("This video can't be played here.".into()), ..Default::default() });
                }
            })
            .ok();
        Player { tx }
    }

    pub fn send(&self, c: Cmd) {
        let _ = self.tx.send(c);
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        let _ = self.tx.send(Cmd::Stop);
    }
}

/// The first picture of a video, no bigger than [side], and how long the video runs. Reads only the parts it needs.
pub fn still<R: Read + Seek + Send>(from: R, len: u64, side: u32) -> anyhow::Result<(SharedPixelBuffer<Rgba8Pixel>, f64)> {
    let mut f = File::open(from, len, PICTURES, 1)?;
    let (_, p) = f.next().ok_or_else(|| anyhow::anyhow!("no picture"))?;
    let b = f.draw(&p, (side, side)).ok_or_else(|| anyhow::anyhow!("it could not be drawn"))?;
    Ok((b, f.length()))
}

/// Small pictures spread evenly over a video, for its film strip, one after another to [each].
pub fn film(bytes: &[u8], count: usize, side: u32, each: impl Fn(SharedPixelBuffer<Rgba8Pixel>)) -> anyhow::Result<()> {
    let mut f = File::open(Cursor::new(bytes), bytes.len() as u64, PICTURES, 2)?;
    let length = f.length();
    let part = length / count as f64;
    let mut last: Option<(f64, Picture)> = None;
    for i in 0..count {
        let want = (i as f64 + 0.5) * part;
        // the key picture before this place will do if it is near enough; else everything up to the place is decoded
        let from = last.as_ref().map(|l| l.0);
        if f.seek(want) {
            if let Some(key) = f.next() {
                let far = want - key.0 > part / 2.0;
                if far && from.is_some_and(|t| t >= key.0 && t < want) || last.is_none() || key.0 > from.unwrap_or(-1.0) {
                    last = Some(key);
                }
                while far && last.as_ref().is_some_and(|l| l.0 < want) {
                    match f.next() {
                        Some(p) => last = Some(p),
                        None => break,
                    }
                }
            }
        }
        if let Some(b) = last.as_ref().and_then(|(_, p)| f.draw(p, (side * 4, side))) {
            each(b);
        }
    }
    Ok(())
}

/// The clock: the sound's position while there is sound, else the wall clock.
struct Clock {
    sink: Option<rodio::Sink>,
    started: Option<Instant>,
    base: f64,
}

impl Clock {
    fn now(&self) -> f64 {
        match (&self.sink, self.started) {
            (Some(s), _) => s.get_pos().as_secs_f64(),
            (None, Some(t)) => self.base + t.elapsed().as_secs_f64(),
            (None, None) => self.base,
        }
    }
    fn play(&mut self) {
        if let Some(s) = &self.sink {
            s.play();
        } else if self.started.is_none() {
            self.started = Some(Instant::now());
        }
    }
    fn pause(&mut self) {
        if let Some(s) = &self.sink {
            s.pause();
        } else if let Some(t) = self.started.take() {
            self.base += t.elapsed().as_secs_f64();
        }
    }
    fn seek(&mut self, to: f64) {
        if let Some(s) = &self.sink {
            let _ = s.try_seek(Duration::from_secs_f64(to.max(0.0)));
        } else {
            self.base = to;
            if self.started.is_some() {
                self.started = Some(Instant::now());
            }
        }
    }
}

/// How far behind the clock pictures may come before the ones nothing depends on are left out.
const LATE: f64 = 0.25;

fn run(bytes: Blob, size: (u32, u32), start: bool, rx: Receiver<Cmd>, show: &dyn Fn(Option<SharedPixelBuffer<Rgba8Pixel>>, State)) -> anyhow::Result<()> {
    let len = bytes.len() as u64;
    let threads = std::thread::available_parallelism().map_or(2, |n| n.get()).clamp(1, 6);
    let mut file = File::open(Cursor::new(bytes.clone()), len, PICTURES, threads)?;
    let mut length = file.length();
    let mut queue: std::collections::VecDeque<(f64, Picture)> = file.next().into_iter().collect(); // decoded, waiting for their time
    if queue.is_empty() {
        anyhow::bail!("no pictures");
    }
    let sound = File::open(Cursor::new(bytes), len, SOUND, 1).ok();
    // the output stream has to stay alive as long as the sound plays
    let out = sound.as_ref().and_then(|_| rodio::OutputStream::try_default().ok());
    let sink = match (&out, sound) {
        (Some((_, handle)), Some(file)) => rodio::Sink::try_new(handle).ok().map(|s| {
            s.pause();
            s.append(Sound { file, buf: vec![], at: 0, ends: false });
            s
        }),
        _ => None,
    };
    let mut clock = Clock { sink, started: None, base: 0.0 };
    let mut size = size;
    let mut playing = start;
    let mut range = (0.0, f64::MAX); // the part that plays
    let mut last: Option<Picture> = None;
    let mut done = false; // no more pictures to decode
    let mut ended = false;
    let mut find = if start { None } else { Some(0.0) }; // after a seek, pictures before this are decoded but not shown
    if playing {
        clock.play();
    }
    let state = |playing: bool, pos: f64, length: f64| State { playing, position: pos as f32, length: length as f32, error: None };

    loop {
        // commands, waiting a little when there is nothing to do yet
        let wait = if find.is_some() {
            Duration::ZERO
        } else if !playing || ended {
            Duration::from_millis(250)
        } else if let Some((t, _)) = queue.front() {
            Duration::from_secs_f64((t - clock.now()).clamp(0.0, 0.05))
        } else {
            Duration::ZERO
        };
        let cmd = if wait.is_zero() {
            rx.try_recv().map_err(|e| match e {
                std::sync::mpsc::TryRecvError::Empty => RecvTimeoutError::Timeout,
                std::sync::mpsc::TryRecvError::Disconnected => RecvTimeoutError::Disconnected,
            })
        } else {
            rx.recv_timeout(wait)
        };
        let mut go = None;
        match cmd {
            Ok(Cmd::Stop) | Err(RecvTimeoutError::Disconnected) => return Ok(()),
            Ok(Cmd::Toggle) => {
                if playing {
                    playing = false;
                    clock.pause();
                } else {
                    if ended || clock.now() < range.0 - 0.05 || clock.now() >= range.1 {
                        go = Some(range.0);
                    }
                    playing = true;
                }
                if go.is_none() {
                    if playing {
                        clock.play();
                    }
                    show(None, state(playing, clock.now(), length));
                    continue;
                }
            }
            Ok(Cmd::Seek(f)) => go = Some((f as f64 * length).clamp(0.0, length)),
            Ok(Cmd::Size(w, h)) => {
                size = (w.max(1), h.max(1));
                if let Some(b) = last.as_ref().and_then(|p| file.draw(p, size)) {
                    show(Some(b), state(playing, clock.now(), length));
                }
                continue;
            }
            Ok(Cmd::Range(a, b)) => {
                range = (a, b);
                continue;
            }
            Ok(Cmd::Mute(off)) => {
                if let Some(s) = &clock.sink {
                    s.set_volume(if off { 0.0 } else { 1.0 });
                }
                continue;
            }
            Err(RecvTimeoutError::Timeout) => {}
        }
        if let Some(to) = go {
            // the clock stands still until the picture for the new place is there
            clock.pause();
            clock.seek(to);
            queue.clear();
            file.hurry(false);
            file.seek(to);
            (done, ended, find) = (false, false, Some(to));
            continue;
        }
        if ended || (!playing && find.is_none()) {
            continue;
        }
        // keep a few decoded pictures ready
        while !done && queue.len() < 3 {
            match file.next() {
                Some(p) => queue.push_back(p),
                None => done = true,
            }
            if find.is_some() {
                break;
            }
        }
        // after a seek: show the first picture at or after the place at once, even while paused
        if let Some(to) = find {
            let hit = queue.back().is_some_and(|(t, _)| *t + 0.001 >= to);
            if !hit && !done {
                // the newest one stays, in case the video ends before the place
                while queue.len() > 1 {
                    queue.pop_front();
                }
                continue;
            }
            while queue.len() > 1 && queue[0].0 + 0.001 < to {
                queue.pop_front();
            }
            if let Some((_, p)) = queue.pop_front() {
                show(file.draw(&p, size), state(playing, to, length));
                last = Some(p);
            }
            find = None;
            if playing {
                clock.play();
            }
            continue;
        }
        let now = clock.now();
        if now >= range.1 {
            ended = true;
            playing = false;
            clock.pause();
            show(None, state(false, range.1, length));
            continue;
        }
        if queue.front().is_some_and(|(t, _)| *t <= now) {
            // late pictures are dropped rather than shown in a rush
            while queue.len() > 1 && queue[1].0 <= now {
                queue.pop_front();
            }
            if let Some((t, p)) = queue.pop_front() {
                file.hurry(now - t > LATE);
                // some files do not say how long they are
                length = length.max(t);
                show(file.draw(&p, size), state(true, t, length));
                last = Some(p);
            }
        } else if queue.is_empty() && done && (now >= length || clock.sink.is_none()) {
            ended = true;
            playing = false;
            clock.pause();
            show(None, state(false, length, length));
        } else if queue.is_empty() && done {
            // the sound runs on after the last picture
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

// ------------------------------------------------------------------ smaller, to send

/// The numbers of Android's MediaPlan: the shortest side of a video at most, and the bits a second for its pictures.
fn plan(hd: bool) -> (c_int, c_int) {
    if hd {
        (1080, 6_000_000)
    } else {
        (720, 2_000_000)
    }
}
const SOUND_BITS: c_int = 160_000;

/// Whether a video is big enough for its length that making it smaller helps. One that is already below what would be made comes out no smaller.
pub fn shrinks(bytes: &[u8], hd: bool) -> anyhow::Result<bool> {
    let secs = File::open(Cursor::new(bytes), bytes.len() as u64, PICTURES, 1)?.length();
    Ok(secs <= 0.0 || bytes.len() as f64 * 8.0 / secs > (plan(hd).1 + SOUND_BITS) as f64)
}

struct Going<'a> {
    file: std::fs::File,
    done: &'a dyn Fn(f64),
}

unsafe extern "C" fn on_write(io: *mut c_void, from: *const u8, n: c_int) -> c_int {
    let g = &mut *(io as *mut Going);
    match std::io::Write::write_all(&mut g.file, std::slice::from_raw_parts(from, n.max(0) as usize)) {
        Ok(()) => 0,
        Err(_) => -1,
    }
}

unsafe extern "C" fn on_out_seek(io: *mut c_void, to: i64) -> i64 {
    let g = &mut *(io as *mut Going);
    g.file.seek(SeekFrom::Start(to as u64)).map_or(-1, |n| n as i64)
}

unsafe extern "C" fn on_step(io: *mut c_void, done: f64) -> c_int {
    let g = &*(io as *const Going);
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| (g.done)(done))).is_err() as c_int
}

/// Writes a smaller MP4 of a video to [to]: 720p, or 1080p in HD, never enlarged. [part] is the stretch that is wanted, in seconds.
pub fn shrink(bytes: &[u8], hd: bool, part: Option<(f64, f64)>, mute: bool, to: &std::path::Path, done: &dyn Fn(f64)) -> anyhow::Result<()> {
    let len = bytes.len() as u64;
    let threads = std::thread::available_parallelism().map_or(2, |n| n.get().min(8));
    let video = File::open(Cursor::new(bytes), len, PICTURES, threads)?;
    let sound = if mute { None } else { File::open(Cursor::new(bytes), len, SOUND, 1).ok() };
    let (side, bits) = plan(hd);
    let (from, end) = part.unwrap_or((0.0, 0.0));
    let how = HmShrink { side, bits, sound_bits: SOUND_BITS, threads: threads as c_int, from, to: end };
    let mut going = Going { file: std::fs::File::create(to)?, done };
    let io = &mut going as *mut Going as *mut c_void;
    let sound = sound.as_ref().map_or(std::ptr::null_mut(), |s| s.at);
    match unsafe { (video.lib.shrink)(video.at, sound, &how, io, on_write, on_out_seek, on_step, io) } {
        0 => Ok(()),
        e => anyhow::bail!("could not be made smaller ({e})"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every video in the folder HEARTH_VIDEOS made smaller, in both qualities and cut. The results land in HEARTH_VIDEOS/small, to look at
    /// and to measure.
    #[test]
    fn smaller() {
        let Ok(dir) = std::env::var("HEARTH_VIDEOS") else { return };
        let out = std::path::Path::new(&dir).join("small");
        std::fs::create_dir_all(&out).unwrap();
        let mut files: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().map(|f| f.path()).filter(|p| p.is_file()).collect();
        files.sort();
        for p in files {
            let name = p.file_name().unwrap().to_string_lossy().to_string();
            let b = std::fs::read(&p).unwrap();
            let secs = File::open(Cursor::new(&b[..]), b.len() as u64, PICTURES, 1).unwrap().length();
            for (kind, hd, part, mute) in [("sd", false, None, false), ("hd", true, None, false), ("cut", false, Some((secs * 0.3, secs * 0.7)), false), ("mute", false, None, true)] {
                let to = out.join(format!("{name}.{kind}.mp4"));
                let (start, last) = (Instant::now(), std::cell::Cell::new(-1.0));
                shrink(&b, hd, part, mute, &to, &|d| {
                    assert!((last.get()..=1.0).contains(&d), "progress {} then {d}", last.get());
                    last.set(d);
                })
                .unwrap_or_else(|e| panic!("{name} {kind}: {e:#}"));
                let s = std::fs::read(&to).unwrap();
                let v = File::open(Cursor::new(&s[..]), s.len() as u64, PICTURES, 1).unwrap();
                let want = part.map_or(secs, |p: (f64, f64)| p.1 - p.0);
                println!("{name} {kind}: {} -> {} KB, {secs:.2} s -> {:.2} s in {:.1} s, worth it: {}", b.len() / 1000, s.len() / 1000, v.length(), start.elapsed().as_secs_f64(), shrinks(&b, hd).unwrap());
                assert!((v.length() - want).abs() < 0.15, "{name} {kind}: {want} s wanted, {} came", v.length());
                assert_eq!(File::open(Cursor::new(&s[..]), s.len() as u64, SOUND, 1).is_ok(), !mute && File::open(Cursor::new(&b[..]), b.len() as u64, SOUND, 1).is_ok());
            }
        }
    }

    /// Every video in the folder HEARTH_VIDEOS: a thumbnail, a film strip, a place in the middle, its sound and playing it. The pictures land in
    /// HEARTH_VIDEOS/out.
    #[test]
    fn every_kind() {
        let Ok(dir) = std::env::var("HEARTH_VIDEOS") else { return };
        let out = std::path::Path::new(&dir).join("out");
        std::fs::create_dir_all(&out).unwrap();
        let mut files: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().map(|f| f.path()).filter(|p| p.is_file() && p.extension().is_some_and(|e| e != "png")).collect();
        files.sort();
        let mut bad = vec![];
        for p in files {
            let name = p.file_name().unwrap().to_string_lossy().to_string();
            let mut check = || -> anyhow::Result<String> {
                let bytes = std::fs::read(&p)?;
                let len = bytes.len() as u64;
                let (b, secs) = still(std::io::BufReader::new(std::fs::File::open(&p)?), len, 480)?;
                image::save_buffer(out.join(format!("{name}.png")), b.as_bytes(), b.width(), b.height(), image::ColorType::Rgba8)?;
                let shots = std::cell::Cell::new(0);
                film(&bytes, 8, 46, |_| shots.set(shots.get() + 1))?;
                anyhow::ensure!(shots.get() == 8, "{} film pictures", shots.get());
                let mut f = File::open(Cursor::new(&bytes[..]), len, PICTURES, 4)?;
                anyhow::ensure!(f.seek(secs / 2.0), "no seeking");
                let at = f.next().map(|p| p.0).unwrap_or(-1.0);
                anyhow::ensure!(at >= 0.0 && at <= secs / 2.0 + 0.1, "seeking went to {at}");
                f.seek(0.0);
                let start = Instant::now();
                let mut n = 0;
                let mut before = -1.0;
                while let Some((t, p)) = f.next() {
                    anyhow::ensure!(t > before, "time went back: {before} {t}");
                    before = t;
                    f.draw(&p, (1280, 720)).unwrap();
                    n += 1;
                }
                let fps = n as f64 / start.elapsed().as_secs_f64();
                drop(f);
                let sound = File::open(Cursor::new(&bytes[..]), len, SOUND, 1).ok().map(|mut f| {
                    let mut b = vec![0i16; 96000];
                    let mut total = 0;
                    let mut loud = 0;
                    loop {
                        let n = unsafe { (f.lib.sound)(f.at, b.as_mut_ptr(), 48000) } as usize;
                        loud = loud.max(b[..n * 2].iter().map(|s| s.unsigned_abs()).max().unwrap_or(0));
                        total += n;
                        if n == 0 {
                            break;
                        }
                    }
                    f.seek(secs / 2.0);
                    (total as f64 / 48000.0, loud)
                });
                // and through the player: it has to come to its end by itself
                let (tx, rx) = channel();
                let _p = Player::start(bytes.clone().into(), (640, 360), true, move |f, st| drop(tx.send((f.is_some(), st))));
                let (mut shown, start) = (0, Instant::now());
                loop {
                    let (f, st) = rx.recv_timeout(Duration::from_secs(5))?;
                    if let Some(e) = st.error {
                        anyhow::bail!(e);
                    }
                    shown += f as usize;
                    if !st.playing {
                        break;
                    }
                }
                Ok(format!("{}x{} {secs:.2} s, {n} pictures, {fps:.0}/s, sound {sound:?}, played {shown} in {:.1} s", b.width(), b.height(), start.elapsed().as_secs_f64()))
            };
            match check() {
                Ok(s) => println!("ok   {name}: {s}"),
                Err(e) => {
                    println!("FAIL {name}: {e:#}");
                    bad.push(name);
                }
            }
        }
        assert!(bad.is_empty(), "{bad:?}");
    }
}
