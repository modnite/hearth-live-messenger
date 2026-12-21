//! Keeps a part of an MP4 or MOV, with or without its sound, without encoding anything again: the pictures and the sound are copied as they
//! are into a new file, so it takes no time and loses nothing. A copied video can only start on a key frame, so the start moves to one.
//! Only the picture, the sound and what is needed to play them come along; where it was filmed and other tracks stay behind.
use anyhow::{bail, Context, Result};
use std::ops::Range;

type Part = ([u8; 4], Range<usize>);

/// The boxes directly inside `r`: their kind and where their contents are.
fn parts(b: &[u8], r: Range<usize>) -> Result<Vec<Part>> {
    let mut out = vec![];
    let mut p = r.start;
    // QuickTime may close a list with four zero bytes
    while p + 8 <= r.end {
        let kind: [u8; 4] = b[p + 4..p + 8].try_into()?;
        let (head, size) = match u32be(b, p)? as usize {
            0 => (8, r.end - p),
            1 => (16, u64be(b, p + 8)? as usize),
            n => (8, n),
        };
        let end = p.checked_add(size).filter(|e| *e <= r.end && size >= head).context("a broken file")?;
        out.push((kind, p + head..end));
        p = end;
    }
    Ok(out)
}

fn u32be(b: &[u8], at: usize) -> Result<u32> {
    Ok(u32::from_be_bytes(b.get(at..at + 4).context("a broken file")?.try_into()?))
}

fn u64be(b: &[u8], at: usize) -> Result<u64> {
    Ok(u64::from_be_bytes(b.get(at..at + 8).context("a broken file")?.try_into()?))
}

fn find(l: &[Part], kind: &[u8; 4]) -> Option<Range<usize>> {
    l.iter().find(|p| &p.0 == kind).map(|p| p.1.clone())
}

fn need(l: &[Part], kind: &[u8; 4]) -> Result<Range<usize>> {
    find(l, kind).with_context(|| format!("no {}", String::from_utf8_lossy(kind)))
}

/// A table's 32-bit numbers, `wide` in a row, after its version and `skip` more bytes and the count.
fn table(b: &[u8], r: &Range<usize>, wide: usize) -> Result<Vec<u32>> {
    let n = u32be(b, r.start + 4)? as usize * wide;
    let body = b.get(r.start + 8..r.end).filter(|x| x.len() / 4 >= n).context("a broken file")?;
    Ok(body.chunks_exact(4).take(n).map(|c| u32::from_be_bytes([c[0], c[1], c[2], c[3]])).collect())
}

#[derive(Clone, Copy)]
struct Sample {
    at: usize,
    size: u32,
    /// when it is decoded, and how much later it is shown, in the track's time
    time: i64,
    late: i64,
    long: u32,
    key: bool,
}

struct Track {
    tkhd: Range<usize>,
    mdhd: Range<usize>,
    /// what of mdia and minf is copied as it is
    mdia: Vec<Part>,
    minf: Vec<Part>,
    stsd: Range<usize>,
    scale: i64,
    all_keys: bool,
    /// from the track's time to the film's: what its edit list says, in the track's time
    shift: i64,
    samples: Vec<Sample>,
}

struct Film {
    ftyp: Option<Range<usize>>,
    mvhd: Range<usize>,
    scale: i64,
    video: Track,
    sound: Option<Track>,
}

/// Time scale of an mvhd or mdhd, and where its duration is and whether it has 8 bytes.
fn times(b: &[u8], r: &Range<usize>) -> Result<(i64, usize, bool)> {
    let long = *b.get(r.start).context("a broken file")? == 1;
    let at = r.start + if long { 20 } else { 12 };
    Ok(((u32be(b, at)? as i64).max(1), at + 4, long))
}

fn track(b: &[u8], r: Range<usize>, film: i64) -> Result<([u8; 4], Track)> {
    let trak = parts(b, r)?;
    let mdia = parts(b, need(&trak, b"mdia")?)?;
    let hdlr = need(&mdia, b"hdlr")?;
    let kind: [u8; 4] = b.get(hdlr.start + 8..hdlr.start + 12).context("a broken file")?.try_into()?;
    let minf = parts(b, need(&mdia, b"minf")?)?;
    let stbl = parts(b, need(&minf, b"stbl")?)?;
    let mdhd = need(&mdia, b"mdhd")?;
    let (scale, ..) = times(b, &mdhd)?;

    let sizes = need(&stbl, b"stsz")?;
    let (same, count) = (u32be(b, sizes.start + 4)?, u32be(b, sizes.start + 8)? as usize);
    let each: Vec<u32> = if same > 0 { vec![] } else { b.get(sizes.start + 12..sizes.end).context("a broken file")?.chunks_exact(4).map(|c| u32::from_be_bytes([c[0], c[1], c[2], c[3]])).collect() };
    if count > 50_000_000 || (same == 0 && each.len() < count) {
        bail!("a broken file");
    }
    let mut samples = vec![Sample { at: 0, size: same, time: 0, late: 0, long: 0, key: false }; count];
    for (s, n) in samples.iter_mut().zip(each) {
        s.size = n;
    }

    let mut i = 0;
    let mut now = 0i64;
    for t in table(b, &need(&stbl, b"stts")?, 2)?.chunks_exact(2) {
        for s in samples.iter_mut().skip(i).take(t[0] as usize) {
            s.time = now;
            s.long = t[1];
            now += t[1] as i64;
        }
        i = i.saturating_add(t[0] as usize);
    }
    if let Some(r) = find(&stbl, b"ctts") {
        let mut i = 0usize;
        for t in table(b, &r, 2)?.chunks_exact(2) {
            for s in samples.iter_mut().skip(i).take(t[0] as usize) {
                s.late = t[1] as i32 as i64;
            }
            i = i.saturating_add(t[0] as usize);
        }
    }
    let keys = find(&stbl, b"stss");
    match &keys {
        Some(r) => {
            for k in table(b, r, 1)? {
                if let Some(s) = samples.get_mut((k as usize).wrapping_sub(1)) {
                    s.key = true;
                }
            }
        }
        None => samples.iter_mut().for_each(|s| s.key = true),
    }

    let places: Vec<usize> = match find(&stbl, b"stco") {
        Some(r) => table(b, &r, 1)?.into_iter().map(|v| v as usize).collect(),
        None => table(b, &need(&stbl, b"co64")?, 2)?.chunks_exact(2).map(|v| (v[0] as usize) << 32 | v[1] as usize).collect(),
    };
    let runs = table(b, &need(&stbl, b"stsc")?, 3)?;
    let runs: Vec<&[u32]> = runs.chunks_exact(3).collect();
    let mut i = 0;
    for (k, r) in runs.iter().enumerate() {
        let first = (r[0] as usize).max(1) - 1;
        let last = runs.get(k + 1).map_or(places.len(), |n| (n[0] as usize).max(1) - 1).min(places.len());
        for place in places.get(first..last).unwrap_or_default() {
            let mut at = *place;
            for s in samples.iter_mut().skip(i).take(r[1] as usize) {
                s.at = at;
                at = at.checked_add(s.size as usize).filter(|e| *e <= b.len()).context("the file is not complete")?;
            }
            i += r[1] as usize;
        }
    }
    if i < count {
        bail!("a broken file");
    }

    // a pause before the track starts, and where in it the film begins
    let mut shift = 0;
    if let Some(r) = find(&trak, b"edts").and_then(|r| find(&parts(b, r).ok()?, b"elst")) {
        let long = b[r.start] == 1;
        let (step, half) = if long { (20, 8) } else { (12, 4) };
        let mut p = r.start + 8;
        while p + step <= r.end {
            let (len, from) = if long { (u64be(b, p)? as i64, u64be(b, p + half)? as i64) } else { (u32be(b, p)? as i64, u32be(b, p + half)? as i32 as i64) };
            if from >= 0 {
                shift -= from;
                break;
            }
            shift += (len as i128 * scale as i128 / film as i128) as i64;
            p += step;
        }
    }
    let stsd = need(&stbl, b"stsd")?;
    let t = Track { tkhd: need(&trak, b"tkhd")?, mdhd, mdia, minf, stsd, scale, all_keys: keys.is_none(), shift, samples };
    Ok((kind, t))
}

fn read(b: &[u8]) -> Result<Film> {
    let top = parts(b, 0..b.len())?;
    if find(&top, b"moof").is_some() {
        bail!("a video in fragments");
    }
    let moov = parts(b, need(&top, b"moov")?)?;
    let mvhd = need(&moov, b"mvhd")?;
    let (scale, ..) = times(b, &mvhd)?;
    let (mut video, mut sound) = (None, None);
    for (_, r) in moov.iter().filter(|p| &p.0 == b"trak") {
        // timecodes and other extras may be made in ways not known here
        let Ok((kind, t)) = track(b, r.clone(), scale) else { continue };
        match &kind {
            b"vide" if video.is_none() && !t.samples.is_empty() => video = Some(t),
            b"soun" if sound.is_none() && !t.samples.is_empty() => sound = Some(t),
            _ => {}
        }
    }
    Ok(Film { ftyp: find(&top, b"ftyp"), mvhd, scale, video: video.context("no pictures")?, sound })
}

impl Track {
    fn shown(&self, i: usize) -> i64 {
        self.samples[i].time + self.samples[i].late
    }
}

/// What a cut can go by, in seconds: the pictures it can start on, the video's length, and whether there is sound.
pub struct Look {
    pub keys: Vec<f64>,
    pub length: f64,
    pub sound: bool,
}

/// An error when this file can't be cut.
pub fn look(b: &[u8]) -> Result<Look> {
    let f = read(b)?;
    let v = &f.video;
    let secs = |t: i64| t as f64 / v.scale as f64;
    let mut keys: Vec<f64> = (0..v.samples.len()).filter(|i| v.samples[*i].key).map(|i| secs(v.shown(i))).collect();
    keys.sort_by(f64::total_cmp);
    let length = (0..v.samples.len()).map(|i| v.shown(i) + v.samples[i].long as i64).max().map_or(0.0, secs);
    if keys.is_empty() || length <= 0.0 {
        bail!("nothing to start on");
    }
    Ok(Look { keys, length, sound: f.sound.is_some() })
}

fn put(out: &mut Vec<u8>, kind: &[u8; 4], body: impl FnOnce(&mut Vec<u8>)) {
    let at = out.len();
    out.extend([0; 4]);
    out.extend(kind);
    body(out);
    let n = (out.len() - at) as u32;
    out[at..at + 4].copy_from_slice(&n.to_be_bytes());
}

fn number(out: &mut Vec<u8>, n: u32) {
    out.extend(n.to_be_bytes());
}

/// Equal numbers in a row, counted.
fn rows(it: impl Iterator<Item = u32>) -> Vec<(u32, u32)> {
    let mut out: Vec<(u32, u32)> = vec![];
    for v in it {
        match out.last_mut() {
            Some((n, x)) if *x == v => *n += 1,
            _ => out.push((1, v)),
        }
    }
    out
}

/// A track of the new file: which samples it keeps and where showing starts and ends, in the track's own time.
struct Kept<'a> {
    t: &'a Track,
    range: Range<usize>,
    from: i64,
    to: i64,
    /// the first sample and the place in the file of each chunk
    chunks: Vec<(usize, usize)>,
}

impl Kept<'_> {
    fn write(&self, out: &mut Vec<u8>, b: &[u8], film: i64, base: usize) {
        let t = self.t;
        let s = &t.samples[self.range.clone()];
        let first = s[0].time;
        // showing before decoding is written as decoding earlier
        let back = s.iter().map(|x| x.late).min().unwrap_or(0).min(0);
        let long: i64 = s.iter().map(|x| x.long as i64).sum();
        let shown = ((self.to - self.from) as i128 * film as i128 / t.scale as i128) as u32;
        let raw = |out: &mut Vec<u8>, kind: &[u8; 4], r: &Range<usize>| put(out, kind, |o| o.extend(&b[r.clone()]));
        put(out, b"trak", |out| {
            put(out, b"tkhd", |out| {
                let at = out.len();
                out.extend(&b[t.tkhd.clone()]);
                duration(out, at + if b[t.tkhd.start] == 1 { 28 } else { 20 }, b[t.tkhd.start] == 1, shown as u64);
            });
            put(out, b"edts", |out| {
                put(out, b"elst", |out| {
                    for n in [0, 1, shown, (self.from - first - back) as u32, 0x10000] {
                        number(out, n);
                    }
                })
            });
            put(out, b"mdia", |out| {
                for (kind, r) in &t.mdia {
                    match kind {
                        b"mdhd" => put(out, kind, |out| {
                            let (_, at, wide) = times(b, &t.mdhd).expect("read before");
                            let to = out.len() + at - t.mdhd.start;
                            out.extend(&b[r.clone()]);
                            duration(out, to, wide, long as u64);
                        }),
                        b"minf" => put(out, kind, |out| {
                            for (kind, r) in &t.minf {
                                if kind != b"stbl" {
                                    raw(out, kind, r);
                                }
                            }
                            put(out, b"stbl", |out| self.tables(out, b, s, back, base));
                        }),
                        _ => raw(out, kind, r),
                    }
                }
            });
        });
    }

    fn tables(&self, out: &mut Vec<u8>, b: &[u8], s: &[Sample], back: i64, base: usize) {
        put(out, b"stsd", |o| o.extend(&b[self.t.stsd.clone()]));
        let pairs = |out: &mut Vec<u8>, l: Vec<(u32, u32)>| {
            number(out, 0);
            number(out, l.len() as u32);
            for (n, v) in l {
                number(out, n);
                number(out, v);
            }
        };
        put(out, b"stts", |o| pairs(o, rows(s.iter().map(|x| x.long))));
        if s.iter().any(|x| x.late != back) {
            put(out, b"ctts", |o| pairs(o, rows(s.iter().map(|x| (x.late - back) as u32))));
        }
        if !self.t.all_keys {
            let k: Vec<u32> = (1..).zip(s).filter(|(_, x)| x.key).map(|(i, _)| i).collect();
            put(out, b"stss", |out| {
                number(out, 0);
                number(out, k.len() as u32);
                k.into_iter().for_each(|i| number(out, i));
            });
        }
        put(out, b"stsz", |out| {
            let same = s.iter().all(|x| x.size == s[0].size);
            for n in [0, if same { s[0].size } else { 0 }, s.len() as u32] {
                number(out, n);
            }
            if !same {
                s.iter().for_each(|x| number(out, x.size));
            }
        });
        put(out, b"stsc", |out| {
            let ends = self.chunks.iter().skip(1).map(|c| c.0).chain([self.range.end]);
            let mut l: Vec<(u32, u32)> = vec![];
            for (i, (c, end)) in (1..).zip(self.chunks.iter().zip(ends)) {
                let n = (end - c.0) as u32;
                if l.last().is_none_or(|x| x.1 != n) {
                    l.push((i, n));
                }
            }
            number(out, 0);
            number(out, l.len() as u32);
            for (i, n) in l {
                number(out, i);
                number(out, n);
                number(out, 1);
            }
        });
        put(out, b"stco", |out| {
            number(out, 0);
            number(out, self.chunks.len() as u32);
            self.chunks.iter().for_each(|c| number(out, (base + c.1) as u32));
        });
    }
}

fn duration(out: &mut [u8], at: usize, wide: bool, v: u64) {
    if wide {
        out[at..at + 8].copy_from_slice(&v.to_be_bytes());
    } else {
        out[at..at + 4].copy_from_slice(&(v.min(u32::MAX as u64) as u32).to_be_bytes());
    }
}

/// The part between two times (seconds, as [look] gives them), starting at the last key frame that is not after `from`.
pub fn cut(b: &[u8], from: f64, to: f64, mute: bool) -> Result<Vec<u8>> {
    let f = read(b)?;
    let v = &f.video;
    let n = v.samples.len();
    let (from, to) = ((from * v.scale as f64).round() as i64, (to * v.scale as f64).round().min(i64::MAX as f64 / 4.0) as i64);
    let near = v.scale / 200;
    let first = (0..n).filter(|i| v.samples[*i].key && v.shown(*i) <= from + near).max_by_key(|i| v.shown(*i)).or_else(|| (0..n).find(|i| v.samples[*i].key)).context("nothing to start on")?;
    let begin = v.shown(first);
    let last = (first..n).filter(|i| v.shown(*i) < to - near).max().unwrap_or(first);
    let end = (first..=last).map(|i| v.shown(i) + v.samples[i].long as i64).max().unwrap_or(begin).min(to.max(begin + 1));
    let mut kept = vec![Kept { t: v, range: first..last + 1, from: begin, to: end, chunks: vec![] }];

    if let Some(s) = f.sound.as_ref().filter(|_| !mute) {
        // the same moments of the film, in the sound's time
        let there = |t: i64| ((t + v.shift) as i128 * s.scale as i128 / v.scale as i128) as i64 - s.shift;
        let (begin, end) = (there(begin), there(end));
        let a = s.samples.partition_point(|x| x.time + x.long as i64 <= begin);
        let z = s.samples.partition_point(|x| x.time < end);
        // a sound that starts later than the picture is left out only when nothing of it is in the part
        if a < z && s.samples[a].time <= begin {
            kept.push(Kept { t: s, range: a..z, from: begin, to: end.min(s.samples[z - 1].time + s.samples[z - 1].long as i64), chunks: vec![] });
        } else if a < z {
            kept.push(Kept { t: s, range: a..z, from: s.samples[a].time, to: end, chunks: vec![] });
        }
    }

    // Half a second of each in turn, so a player can start before it has the whole file.
    let mut data: Vec<u8> = vec![];
    let mut next: Vec<usize> = kept.iter().map(|k| k.range.start).collect();
    let mut turn = 1;
    while kept.iter().zip(&next).any(|(k, i)| *i < k.range.end) {
        for (k, i) in kept.iter_mut().zip(next.iter_mut()) {
            let (s, begin) = (&k.t.samples, k.t.samples[k.range.start].time);
            if *i < k.range.end {
                let start = *i;
                let place = data.len();
                while *i < k.range.end && (s[*i].time - begin) * 2 < turn * k.t.scale {
                    data.extend(&b[s[*i].at..s[*i].at + s[*i].size as usize]);
                    *i += 1;
                }
                if *i > start {
                    k.chunks.push((start, place));
                }
            }
        }
        turn += 1;
    }

    let length = kept.iter().map(|k| (k.to - k.from) as i128 * f.scale as i128 / k.t.scale as i128).max().unwrap_or(0) as u64;
    let head = |base: usize| {
        let mut out = vec![];
        if let Some(r) = &f.ftyp {
            put(&mut out, b"ftyp", |o| o.extend(&b[r.clone()]));
        }
        put(&mut out, b"moov", |out| {
            put(out, b"mvhd", |out| {
                let (_, at, wide) = times(b, &f.mvhd).expect("read before");
                let to = out.len() + at - f.mvhd.start;
                out.extend(&b[f.mvhd.clone()]);
                duration(out, to, wide, length);
            });
            kept.iter().for_each(|k| k.write(out, b, f.scale, base));
        });
        number(&mut out, data.len() as u32 + 8);
        out.extend(b"mdat");
        out
    };
    let size = head(0).len();
    if size + data.len() + 8 > u32::MAX as usize {
        bail!("too big");
    }
    let mut out = head(size);
    out.append(&mut data);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    fn run(name: &str, args: &[&str]) -> Option<String> {
        let o = Command::new(name).args(args).output().ok()?;
        assert!(o.status.success(), "{name}: {}", String::from_utf8_lossy(&o.stderr));
        Some(String::from_utf8_lossy(&o.stdout).trim().to_string() + String::from_utf8_lossy(&o.stderr).trim())
    }

    /// Cuts real files and has ffmpeg play every part of the result. Skipped where there is no ffmpeg.
    #[test]
    fn cuts_without_losing_anything() {
        let dir = std::env::temp_dir().join(format!("hearth-cut-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for (name, args) in [
            ("b.mp4", "-c:v libx264 -bf 3 -g 30 -c:a aac"),
            ("plain.mov", "-c:v libx264 -bf 0 -g 30 -c:a aac -metadata:s:v rotate=90 -metadata location=+51.5-0.1/"),
            ("h265.mp4", "-c:v libx265 -x265-params log-level=none:keyint=30:open-gop=0 -tag:v hvc1 -c:a aac"),
        ] {
            let path = dir.join(name);
            let p = path.to_str().unwrap();
            let all = format!("-v error -y -f lavfi -i testsrc=s=320x240:r=30:d=5 -f lavfi -i sine=440:r=44100:d=5 {args} {p}");
            if run("ffmpeg", &all.split(' ').collect::<Vec<_>>()).is_none() {
                eprintln!("no ffmpeg here");
                return;
            }
            let b = std::fs::read(&path).unwrap();
            let Look { keys: k, sound, .. } = look(&b).unwrap();
            assert!(sound && k.len() == 5, "{name} {k:?}");
            for (from, to, mute, want) in [(2.2, 4.0, false, 2.0), (0.0, 99.0, true, 5.0), (k[1], k[1] + 0.5, true, 0.5), (0.0, 1.5, false, 1.5)] {
                let out = cut(&b, from, to, mute).unwrap();
                let o = dir.join("out.mp4");
                std::fs::write(&o, &out).unwrap();
                let o = o.to_str().unwrap();
                let seen = run("ffprobe", &["-v", "error", "-show_entries", "stream=codec_type,duration", "-of", "csv=p=0", o]).unwrap();
                let lines: Vec<&str> = seen.lines().collect();
                assert_eq!(lines.len(), if mute { 1 } else { 2 }, "{name} {seen}");
                for l in &lines {
                    let d: f64 = l.split(',').nth(1).unwrap().parse().unwrap();
                    assert!((d - want).abs() < 0.12, "{name} {from}-{to}: {seen}");
                }
                assert_eq!(run("ffmpeg", &["-v", "error", "-xerror", "-i", o, "-f", "null", "-"]).unwrap(), "", "{name}");
                assert!(!out.windows(4).any(|w| w == b"udta"));
                // the very same pictures as in the original
                let pictures = |file: &str, at: f64| {
                    run("ffmpeg", &["-v", "error", "-ss", &format!("{at}"), "-i", file, "-frames:v", "5", "-an", "-f", "framemd5", "-"])
                        .unwrap()
                        .lines()
                        .filter(|l| !l.starts_with('#'))
                        .filter_map(|l| l.rsplit(',').next().map(str::to_string))
                        .collect::<Vec<_>>()
                };
                let start = k.iter().filter(|x| **x <= from + 0.005).last().unwrap_or(&k[0]) - k[0];
                assert_eq!(pictures(o, 0.0), pictures(p, start), "{name} {from}");
            }
        }
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn leaves_strange_files_alone() {
        assert!(look(b"").is_err());
        assert!(look(b"not a video at all, just some words").is_err());
        assert!(cut(&[0, 0, 0, 1, b'm', b'o', b'o', b'v', 255, 255, 255, 255, 255, 255, 255, 255], 0.0, 1.0, false).is_err());
    }
}
