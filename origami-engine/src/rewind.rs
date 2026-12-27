use crate::{
    export::{LIVE, tether},
    memo::{backs, key},
    preview::{ask, asking, probe, told},
};
use origami_lang::{Clip, ffmpeg, start, status};
use std::{
    collections::HashMap,
    ffi::{CString, c_char},
    fs::{self, DirBuilder, File, FileTimes},
    hash::{DefaultHasher, Hash, Hasher},
    io::{self, BufRead, BufReader, BufWriter, Write},
    os::unix::{
        ffi::OsStrExt,
        fs::{DirBuilderExt, FileExt},
    },
    path::{Path, PathBuf},
    process::{self, Command, Stdio},
    sync::{
        Arc, LazyLock, Mutex,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
    thread,
    time::{Duration, SystemTime},
};

unsafe extern "C" {
    fn statfs(path: *const c_char, out: *mut [u64; 271]) -> i32;
}

pub type Via = (PathBuf, f64, f64, Vec<String>);

const ROOM: u64 = 16 << 30;
const FAR: u64 = 224;
const PIX: [&str; 12] = [
    "yuv420p",
    "yuv422p",
    "yuv444p",
    "yuv420p10le",
    "yuv422p10le",
    "yuv444p10le",
    "yuv420p12le",
    "yuv422p12le",
    "yuv444p12le",
    "yuva420p",
    "yuva422p",
    "yuva444p",
];
static BUSY: AtomicBool = AtomicBool::new(false);
static COPIES: LazyLock<Mutex<HashMap<String, Option<Via>>>> = LazyLock::new(Mutex::default);
static TURNS: LazyLock<Mutex<HashMap<PathBuf, Arc<Mutex<()>>>>> = LazyLock::new(Mutex::default);

fn flip(plain: &Path, part: &Path) -> io::Result<()> {
    let (from, mut to) = (File::open(plain)?, BufWriter::new(File::create(part)?));
    let (mut left, mut buf) = (from.metadata()?.len() / 8 * 8, vec![0; 1 << 20]);
    while left > 0 {
        let n = (left as usize).min(buf.len());
        left -= n as u64;
        from.read_exact_at(&mut buf[..n], left)?;
        buf[..n].rchunks_exact(8).try_for_each(|frame| to.write_all(frame))?;
    }
    to.flush()
}

fn free(dir: &Path) -> u64 {
    let (at, mut disk) = (CString::new(dir.as_os_str().as_bytes()).unwrap_or_default(), [0u64; 271]);
    match unsafe { statfs(at.as_ptr(), &mut disk) } {
        0 => (disk[0] as u32 as u64).saturating_mul(disk[3]),
        _ => 0,
    }
}

fn evict(dir: &Path, kept: &Path) {
    let day = Duration::from_secs(86400);
    let aged = |p: PathBuf| {
        let m = p.metadata().ok()?;
        let left = p.file_name()?.to_str()?.starts_with('.') && m.modified().ok()?.elapsed().ok()? > day;
        if left {
            let _ = fs::remove_file(&p);
        }
        Some((m.accessed().ok()?, m.len(), p)).filter(|_| !left)
    };
    let mut all: Vec<_> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| aged(e.path()))
        .collect();
    let mut held: u64 = all.iter().map(|f| f.1).sum();
    all.sort();
    let room = ROOM.min(free(dir).saturating_add(held) / 4);
    let idle = |at: &SystemTime| at.elapsed().is_ok_and(|d| d > Duration::from_secs(3600));
    for (_, len, p) in all.into_iter().filter(|f| f.2 != kept && idle(&f.0)) {
        if held > room {
            let _ = fs::remove_file(p);
            held -= len;
        }
    }
}

fn kept(key: Option<String>, kind: &str, make: impl FnOnce(&Path) -> io::Result<()>) -> io::Result<PathBuf> {
    let mut h = DefaultHasher::new();
    key.ok_or(io::ErrorKind::NotFound)?.hash(&mut h);
    let (dir, name) = (backs(), format!("{:016x}", h.finish()));
    let out = dir.join(format!("{name}.{kind}"));
    let turn = TURNS.lock().unwrap().entry(out.clone()).or_default().clone();
    let _turn = turn.lock().unwrap();
    if let Ok(f) = File::open(&out) {
        let _ = f.set_times(FileTimes::new().set_accessed(SystemTime::now()));
        return Ok(out);
    }
    DirBuilder::new().recursive(true).mode(0o700).create(&dir)?;
    let part = dir.join(format!(".{name}.{}.{kind}", process::id()));
    let made = make(&part).and_then(|_| fs::rename(&part, &out));
    let _ = fs::remove_file(&part);
    made?;
    evict(&dir, &out);
    Ok(out)
}

fn run(cmd: &mut Command) -> io::Result<()> {
    match status(cmd)?.success() {
        true => Ok(()),
        false => Err(io::Error::other("ffmpeg could not read it")),
    }
}

pub fn reversed(src: &str, args: &[String]) -> io::Result<PathBuf> {
    let mut cmd = ffmpeg();
    cmd.args(["-v", "error", "-nostdin"]).args(args);
    kept(key(&cmd, src), "pcm", |part| {
        let plain = part.with_extension("plain");
        let made = run(cmd.args(["-f", "f32le", "-y"]).arg(&plain)).and_then(|_| flip(&plain, part));
        let _ = fs::remove_file(&plain);
        made
    })
}

fn copied(cmd: &mut Command, part: &Path, mut seen: impl FnMut(&str) -> bool) -> io::Result<()> {
    let mut child = start(cmd.arg(part).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()))?;
    let (pid, name) = (child.id(), part.to_string_lossy().into_owned());
    LIVE.lock().unwrap().push((pid, name.clone(), PathBuf::new()));
    let tie = tether(pid, &name, Path::new(""));
    let told = child.stdout.take().into_iter().flat_map(|out| BufReader::new(out).lines());
    let whole = told.map_while(Result::ok).all(|line| seen(&line));
    if !whole {
        let _ = child.kill();
    }
    let done = child.wait();
    LIVE.lock().unwrap().retain(|l| l.0 != pid);
    if let Some(mut t) = tie {
        let _ = (t.kill(), t.wait());
    }
    match whole && done?.success() {
        true => Ok(()),
        false => Err(io::Error::other("ffmpeg could not copy it")),
    }
}

fn made(c: &Clip, mut seen: impl FnMut(f64) -> bool) -> Option<Via> {
    let (lead, down, n, d, dur, tb, _, start, (stamps, _), _, track) = probe(&c.src);
    let stream = format!("v:{track}");
    let show =
        "stream=width,height,pix_fmt,color_range,color_space,chroma_location:stream_side_data=rotation:format=format_name,start_time";
    let text = ask(&c.src, &stream, show);
    let (kind, zero) = text.lines().last()?.rsplit_once(',')?;
    let zero: f64 = zero.parse().ok()?;
    let mut cols = text.lines().next()?.split(',');
    let area = cols.next()?.parse::<u64>().ok()? * cols.next()?.parse::<u64>().ok()?;
    let (pix, range, space, spot) = (cols.next()?, cols.next()?, cols.next()?, cols.next()?);
    let (pix, range) = (pix.replace("yuvj", "yuv"), if pix.starts_with("yuvj") { "pc" } else { range });
    let side = pix.contains("422") && cols.next().is_some_and(|turn| !turn.is_empty());
    let close = stamps.windows(2).any(|w| w[1].0 - w[0].0 < tb * 1e-3);
    if !PIX.contains(&pix.as_str()) || n <= 0. || zero < 0. || close || side || matches!(kind, "flv" | "mpegts" | "mpeg") {
        return None;
    }
    let (first, last) = (c.src_in + start, c.src_in + start + (c.end - c.start) * c.speed);
    let (a, b) = ((first - 92. * d / n - 1.).floor().max(0.), (last + 2. * d / n + 2.).ceil());
    let len = if dur > 0. { b.min(start + dur) } else { b } - a;
    let mut keys = asking(&c.src, &stream, "packet=flags");
    keys.args(["-read_intervals", &format!("{}%{}", zero + a, zero + b)]);
    let gap = |(top, run): (u64, u64), l: &str| match l.starts_with('K') {
        true => (top, 0),
        false => (top.max(run + 1), run + 1),
    };
    if told(keys, &c.src).lines().fold((0, 0), gap).0 <= FAR.min((14 << 26) / area.max(1)) {
        return None;
    }
    let tags = [("-color_range", range), ("-colorspace", space), ("-chroma_sample_location", spot)];
    let tags = tags.iter().filter(|t| !["unknown", "unspecified"].contains(&t.1));
    let tags: Vec<String> = tags.flat_map(|t| [t.0.to_string(), t.1.to_string()]).collect();
    let pre = if down.starts_with("hwdownload") { down } else { "" };
    let (from, span) = (a.to_string(), (b - a).to_string());
    let (map, chain) = (format!("0:{stream}"), format!("{pre}format={pix}"));
    let read = ["-ss", &from, "-t", &span, "-i", &c.src, "-map", &map, "-vf", &chain];
    let read = if a > 0. { &read[..] } else { &read[2..] };
    let write = "-c:v ffv1 -g 1 -slices 16 -slicecrc 0 -enc_time_base demux -fps_mode passthrough -progress pipe:1 -f nut -y";
    let mut cmd = ffmpeg();
    cmd.args(["-v", "error", "-nostats", "-xerror", "-copyts"]).args(lead).args(read);
    cmd.args(write.split(' ')).args(&tags);
    let file = kept(key(&cmd, &c.src), "nut", |part| {
        let room = ROOM.min(free(part.parent().unwrap_or(part)) / 4) as f64;
        copied(&mut cmd, part, |line| {
            let Some(count) = line.strip_prefix("frame=") else { return true };
            let done = count.parse::<f64>().map_or(0., |count| count * d / n / len).clamp(0., 1.);
            let size = part.metadata().map_or(0, |m| m.len());
            seen(done) && size as f64 <= room * done.max(0.05)
        })
    });
    Some((file.ok()?, zero, a, tags))
}

fn name(c: &Clip) -> Option<String> {
    let last = c.src_in + (c.end - c.start) * c.speed;
    key(ffmpeg().args([c.src_in.to_string(), last.to_string()]), &c.src)
}

pub fn make(c: &Clip, mut seen: impl FnMut(f64) -> bool) -> Option<Via> {
    let (name, mut on) = (name(c)?, true);
    let via = made(c, |done| {
        on = seen(done);
        on
    });
    if on {
        COPIES.lock().unwrap().insert(name, via.clone());
    }
    via
}

pub fn copy(c: &Clip, begin: bool) -> Option<Via> {
    let known = COPIES.lock().unwrap().get(&name(c)?).cloned();
    if let Some(via) = known.filter(|via| via.as_ref().is_none_or(|v| v.0.is_file())) {
        return via;
    }
    if begin && !BUSY.swap(true, Relaxed) {
        let c = c.clone();
        thread::spawn(move || {
            make(&c, |_| true);
            BUSY.store(false, Relaxed);
        });
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        memo::{forget, remembered},
        tests::{TIDY, film, scratch},
    };
    use origami_lang::output;

    // four seconds of sound, more than one chunk, come back sample for sample in the opposite order with left
    // and right kept in place; asking again returns the same file without making it anew, a changed range
    // makes another, and clearing the media cache removes them
    #[test]
    fn sound_is_turned_round_once() {
        let _tidy = TIDY.write();
        let dir = scratch("rewind");
        let src = dir.join("s.wav").to_string_lossy().to_string();
        film(Path::new(&src), "aevalsrc='sin(t*t*900)|t/8':s=48000:d=4", &[]);
        let args = |from: &str| ["-ss", from, "-i", &src, "-ar", "48000", "-ac", "2"].map(String::from);
        let plain = output(ffmpeg().args(["-v", "error"]).args(args("0")).args(["-f", "f32le", "-"]))
            .unwrap()
            .stdout;
        let file = reversed(&src, &args("0")).unwrap();
        let (back, made) = (fs::read(&file).unwrap(), file.metadata().unwrap().modified().unwrap());
        assert_eq!(plain.len(), 4 * 48000 * 8);
        assert!(back.chunks(8).eq(plain.rchunks(8)));
        assert_eq!(reversed(&src, &args("0")).unwrap(), file);
        assert_eq!(file.metadata().unwrap().modified().unwrap(), made);
        let part = reversed(&src, &args("1")).unwrap();
        assert!(part != file && part.metadata().unwrap().len() == 3 * 48000 * 8);
        let whole = |e: fs::DirEntry| !e.file_name().to_string_lossy().starts_with('.');
        assert!(fs::read_dir(backs()).unwrap().flatten().all(whole));
        assert!(remembered() >= 7 * 48000 * 8);
        forget();
        assert!(!file.exists() && !part.exists());
    }
}
