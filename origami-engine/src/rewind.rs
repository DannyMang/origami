use crate::{
    export::{LIVE, tether},
    memo::{backs, key},
    preview::{ask, asking, probe, soft, told},
};
use origami_lang::{Clip, Watch, ffmpeg, start, status, watch};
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
    fn statvfs(path: *const c_char, out: *mut [u64; 8]) -> i32;
}

pub type Via = (PathBuf, f64, f64, Vec<String>, Option<Arc<File>>);
type Kept = (PathBuf, Option<Arc<File>>);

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
    let (at, mut disk) = (CString::new(dir.as_os_str().as_bytes()).unwrap_or_default(), [0u64; 8]);
    match unsafe { statvfs(at.as_ptr(), &mut disk) } {
        0 => (disk[3] as u32 as u64).saturating_mul(disk[1]),
        _ => 0,
    }
}

fn old(at: SystemTime, secs: u64) -> bool {
    at.elapsed().is_ok_and(|d| d > Duration::from_secs(secs))
}

fn fits(dir: &Path, part: &Path, size: u64, most: u64) -> bool {
    let aged = |p: PathBuf| {
        let (m, busy) = (p.metadata().ok()?, p.file_name()?.to_str()?.starts_with('.'));
        let left = busy && old(m.modified().ok()?, 86400);
        if left {
            let _ = fs::remove_file(&p);
        }
        Some((m.accessed().ok()?, m.len(), p, busy)).filter(|_| !left)
    };
    let mut all: Vec<_> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| aged(e.path()))
        .collect();
    all.sort();
    let held: u64 = all.iter().map(|f| f.1).sum();
    let room = most.min(free(dir).saturating_add(held) / 4);
    let mut rest: u64 = all.iter().filter(|f| f.2 != part).map(|f| f.1).sum();
    for (at, len, p, _) in all.into_iter().filter(|f| !f.3) {
        let idle = old(at, if p.extension().is_some_and(|x| x == "nut") { 60 } else { 3600 });
        if rest + size > room
            && size <= room
            && idle
            && let Ok(f) = File::open(&p)
            && f.try_lock().is_ok()
        {
            let _ = fs::remove_file(p);
            rest -= len;
        }
    }
    rest + size <= room
}

fn touch(f: &File) -> io::Result<()> {
    f.set_times(FileTimes::new().set_accessed(SystemTime::now()))
}

fn hold(file: &Path) -> io::Result<Option<Arc<File>>> {
    let f = File::open(file)?;
    f.lock_shared()?;
    touch(&f)?;
    match file.is_file() {
        true => Ok(Some(f.into())),
        false => Err(io::ErrorKind::NotFound.into()),
    }
}

fn kept(key: Option<String>, kind: &str, make: impl FnOnce(&Path) -> io::Result<()>) -> io::Result<Kept> {
    let mut h = DefaultHasher::new();
    key.ok_or(io::ErrorKind::NotFound)?.hash(&mut h);
    let (dir, name) = (backs(), format!("{:016x}", h.finish()));
    let out = dir.join(format!("{name}.{kind}"));
    let turn = TURNS.lock().unwrap().entry(out.clone()).or_default().clone();
    let _turn = turn.lock().unwrap();
    if let Ok(f) = hold(&out) {
        return Ok((out, f));
    }
    DirBuilder::new().recursive(true).mode(0o700).create(&dir)?;
    let part = dir.join(format!(".{name}.{}.{kind}", process::id()));
    let made = make(&part)
        .and_then(|_| hold(&part))
        .and_then(|f| fs::rename(&part, &out).map(|_| f));
    let _ = fs::remove_file(&part);
    Ok((out, made?))
}

fn run(cmd: &mut Command) -> io::Result<()> {
    match status(cmd)?.success() {
        true => Ok(()),
        false => Err(io::Error::other("ffmpeg could not read it")),
    }
}

pub fn reversed(src: &str, args: &[String]) -> io::Result<Kept> {
    let mut cmd = ffmpeg();
    cmd.args(["-v", "error", "-nostdin"]).args(args);
    kept(key(&cmd, src), "pcm", |part| {
        let plain = part.with_extension("plain");
        let made = run(cmd.args(["-f", "f32le", "-y"]).arg(&plain)).and_then(|_| {
            fits(&backs(), part, plain.metadata()?.len(), ROOM);
            flip(&plain, part)
        });
        let _ = fs::remove_file(&plain);
        made
    })
}

fn copied(cmd: &mut Command, part: &Path, hard: bool, mut seen: impl FnMut(&str) -> bool) -> io::Result<()> {
    let mut child = start(cmd.arg(part).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()))?;
    let (pid, name) = (child.id(), part.to_string_lossy().into_owned());
    LIVE.lock().unwrap().push((pid, name.clone(), PathBuf::new()));
    let (tie, still, mut last) = (tether(pid, &name, Path::new("")), hard.then(|| watch(pid)), String::new());
    let told = child.stdout.take().into_iter().flat_map(|out| BufReader::new(out).lines());
    let whole = told.map_while(Result::ok).all(|line| {
        if line.starts_with("frame=") && line != last {
            still.iter().for_each(Watch::beat);
            last.clone_from(&line);
        }
        seen(&line)
    });
    if !whole {
        let _ = child.kill();
    }
    let done = child.wait();
    let stuck = still.is_some_and(|w| w.stopped());
    LIVE.lock().unwrap().retain(|l| l.0 != pid);
    if let Some(mut t) = tie {
        let _ = (t.kill(), t.wait());
    }
    match (whole, done?.code()) {
        (true, Some(0)) => Ok(()),
        (true, code) if code.is_some() || stuck => Err(io::Error::other("ffmpeg could not copy it")),
        _ => Err(io::ErrorKind::Interrupted.into()),
    }
}

fn made(c: &Clip, easy: bool, seen: &mut dyn FnMut(f64) -> bool) -> Option<Via> {
    let (lead, down, n, d, dur, tb, _, start, (stamps, _), _, track) = probe(&c.src);
    let (lead, down) = if easy { (&[][..], "") } else { (lead, down) };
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
    let made = kept(key(&cmd, &c.src), "nut", |part| {
        copied(&mut cmd, part, !lead.is_empty(), |line| {
            let Some(count) = line.strip_prefix("frame=") else { return true };
            let done = count.parse::<f64>().map_or(0., |count| count * d / n / len).clamp(0., 1.);
            let size = part.metadata().map_or(0, |m| m.len());
            seen(done) && fits(&backs(), part, (size as f64 / done.max(0.05)) as u64, ROOM)
        })
    });
    if made.as_ref().is_err_and(|e| e.kind() == io::ErrorKind::Other) && !lead.is_empty() {
        soft(&c.src);
        return self::made(c, true, seen);
    }
    let (file, held) = made.ok()?;
    Some((file, zero, a, tags, held))
}

fn name(c: &Clip) -> Option<String> {
    let last = c.src_in + (c.end - c.start) * c.speed;
    key(ffmpeg().args([c.src_in.to_string(), last.to_string()]), &c.src)
}

pub fn make(c: &Clip, mut seen: impl FnMut(f64) -> bool) -> Option<Via> {
    let (name, mut on) = (name(c)?, true);
    let via = made(c, false, &mut |done| {
        on = seen(done);
        on
    });
    if on {
        let known = via.clone().map(|v| (v.0, v.1, v.2, v.3, None));
        COPIES.lock().unwrap().insert(name, known);
    }
    via
}

pub fn copy(c: &Clip, begin: bool) -> Option<Via> {
    let known = COPIES.lock().unwrap().get(&name(c)?).cloned();
    let there = |v: &Via| match v.0.metadata().and_then(|m| m.accessed()) {
        Ok(at) => !old(at, 30) || File::open(&v.0).and_then(|f| touch(&f)).is_ok(),
        Err(_) => false,
    };
    if let Some(via) = known.filter(|via| via.as_ref().is_none_or(there)) {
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
        export::{Opts, render, tests::BARE},
        memo::{forget, remembered},
        preview::Preview,
        tests::{TIDY, film, grays, scratch, script},
    };
    use origami_lang::output;

    // four seconds of sound, more than one chunk, come back sample for sample in the opposite order with left
    // and right kept in place; asking again returns the same file without making it anew, a changed range
    // makes another, and clearing the media cache removes them but not a file that is still being made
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
        let file = reversed(&src, &args("0")).unwrap().0;
        let (back, made) = (fs::read(&file).unwrap(), file.metadata().unwrap().modified().unwrap());
        assert_eq!(plain.len(), 4 * 48000 * 8);
        assert!(back.chunks(8).eq(plain.rchunks(8)));
        assert_eq!(reversed(&src, &args("0")).unwrap().0, file);
        assert_eq!(file.metadata().unwrap().modified().unwrap(), made);
        let part = reversed(&src, &args("1")).unwrap().0;
        assert!(part != file && part.metadata().unwrap().len() == 3 * 48000 * 8);
        let whole = |e: fs::DirEntry| !e.file_name().to_string_lossy().starts_with('.');
        assert!(fs::read_dir(backs()).unwrap().flatten().all(whole));
        assert!(remembered() >= 7 * 48000 * 8);
        let half = backs().join(".half.1.nut");
        fs::write(&half, "").unwrap();
        forget();
        assert!(!file.exists() && !part.exists() && half.exists());
        fs::remove_file(half).unwrap();
    }

    // the folder of reversed copies holds no more than its limit however fast copies are made: room for a new one
    // comes from the files nobody reads, oldest first, and one that is being read or still being made stays, even
    // when it was last opened hours ago; without enough such files the new copy does not fit, and one
    // too big for the whole folder removes nothing
    #[test]
    fn copies_stay_within_their_limit() {
        let dir = scratch("room");
        let put = |name: &str, hours: u64| {
            let (file, at) = (dir.join(name), SystemTime::now() - Duration::from_secs(hours * 3600));
            fs::write(&file, [0; 100]).unwrap();
            File::open(&file)
                .unwrap()
                .set_times(FileTimes::new().set_accessed(at).set_modified(at))
                .unwrap();
            file
        };
        let part = put(".new.1.nut", 0);
        let [read, old, new, other] = [put("a.nut", 5), put("b.nut", 4), put("c.nut", 3), put(".d.2.nut", 2)];
        let held = File::open(&read).unwrap();
        held.lock_shared().unwrap();
        let there = || [&read, &old, &new, &other, &part].map(|f| f.exists());
        assert!(fits(&dir, &part, 100, 500) && there() == [true; 5]);
        assert!(!fits(&dir, &part, 501, 500) && there() == [true; 5]);
        assert!(fits(&dir, &part, 101, 500) && there() == [true, false, true, true, true]);
        assert!(!fits(&dir, &part, 301, 500) && there() == [true, false, false, true, true]);
        held.unlock().unwrap();
        assert!(fits(&dir, &part, 301, 500) && there() == [false, false, false, true, true]);
        assert!(!fits(&dir, &part, free(&dir), u64::MAX) && free(&dir) > 1 << 20);
        put("just.nut", 0);
        assert!(!fits(&dir, &part, 350, 500) && fits(&dir, &part, 300, 500));
    }

    // clips cut from one video show the right frames in the preview whichever of them have a copy, and in the export:
    // each frame carries its number, reversed clips of the same part and of another part follow one another, and
    // forward clips come first and last; no clip goes black where the copy of the clip before it ends
    #[test]
    fn clips_with_and_without_copies_mix() {
        let _tidy = TIDY.read();
        let dir = scratch("mix");
        let far = "-c:v mpeg4 -q:v 2 -g 600 -sc_threshold 1000000000".split(' ').collect::<Vec<_>>();
        let count = "color=gray:s=64x36:r=60:d=12,geq=lum='30+20*mod(floor(N/if(lt(X,21),100,if(lt(X,42),10,1))),10)':cb=128:cr=128";
        film(&dir.join("far.mkv"), count, &far);
        let parts = [(0, 2), (0, 3), (6, 9), (0, 5), (0, 2)];
        let cuts = parts.map(|(a, b)| format!("v.trim({a}, {b}).reverse(), ")).concat();
        let text = format!("settings({{ size: [64, 36], fps: 20 }})\nconst v = video('far.mkv')\ncat(v.trim(0, 4), {cuts}v.trim(0, 9))");
        let tl = script(&dir, &text);
        let turned = parts.iter().flat_map(|(a, b)| (a * 20..b * 20).rev());
        let want: Vec<usize> = (0..80).chain(turned).chain(0..180).map(|k| k * 3).collect();
        let read = |inks: Vec<[f64; 3]>| {
            let ends = |f: fn(f64, f64) -> f64, from| inks.iter().map(|p| p[2]).fold(from, f);
            let (low, high) = (ends(f64::min, 255.), ends(f64::max, 0.));
            let step = |v: f64| ((v - low) / (high - low) * 9.).round() as usize;
            inks.iter()
                .map(|p| step(p[0]) * 100 + step(p[1]) * 10 + step(p[2]))
                .collect::<Vec<_>>()
        };
        let spots = [10, 31, 53].map(|x| 18 * 64 + x);
        for with in [1, 2, 13, 18, 31] {
            for (i, c) in tl.clips.iter().filter(|c| c.reverse).enumerate() {
                match with >> i & 1 {
                    1 => assert!(make(c, |_| true).is_some()),
                    _ => drop(COPIES.lock().unwrap().insert(name(c).unwrap(), None)),
                }
            }
            let mut pv = Preview::default();
            pv.wait = true;
            let mut shown = |k: usize| pv.frame(&tl, k as f64 / 20., (64, 36));
            let got = read(
                (0..want.len())
                    .map(|k| shown(k))
                    .map(|px| spots.map(|i| px[i * 4] as f64))
                    .collect(),
            );
            assert!(got == want, "{with:05b} {got:?}");
        }
        let out = dir.join("out.mp4").to_string_lossy().to_string();
        render(&tl, &out, &Opts::default(), |_| {}).unwrap();
        let made = grays(&out);
        assert_eq!(read(made.chunks(64 * 36).map(|px| spots.map(|i| px[i] as f64)).collect()), want);
    }

    // a dissolve between a reversed and a forward clip of one video shows the same pictures when the reversed clip is
    // read from a copy as when the video needs none, every frame being a keyframe, in the export and in the preview
    #[test]
    fn copies_dissolve_into_their_own_video() {
        let _tidy = TIDY.read();
        let dir = scratch("mix-dissolve");
        let far = "-c:v mpeg4 -q:v 2 -g 600 -sc_threshold 1000000000".split(' ').collect::<Vec<_>>();
        film(&dir.join("far.mkv"), "testsrc2=s=64x36:r=60:d=12", &far);
        let near = ["-v", "error", "-i", "far.mkv", "-c:v", "ffv1", "-g", "1", "near.mkv"];
        assert!(output(ffmpeg().current_dir(&dir).args(near)).unwrap().status.success());
        let cuts = "cat(v.trim(1, 3), dissolve(0.5), v.trim(2, 5).reverse(), dissolve(0.5), v.trim(2, 4), dissolve(0.5), v.trim(6, 9).reverse(), dissolve(0.5), v.trim(5, 7))";
        BARE.set(true);
        let [seen, want] = ["far.mkv", "near.mkv"].map(|file| {
            let text = format!("settings({{ size: [64, 36], fps: 20 }})\nconst v = video('{file}')\n{cuts}");
            let tl = script(&dir, &text);
            let out = dir.join("out.mov").to_string_lossy().to_string();
            render(&tl, &out, &Opts::default(), |_| {}).unwrap();
            let copied = tl.clips.iter().filter(|c| c.reverse && copy(c, false).is_some()).count();
            assert_eq!(copied, if file == "far.mkv" { 2 } else { 0 });
            let mut pv = Preview::default();
            pv.wait = true;
            let shown: Vec<_> = (0..240).map(|k| pv.frame(&tl, k as f64 / 20., (64, 36))).collect();
            (grays(&out), shown)
        });
        BARE.set(false);
        let differ = |a: &[u8], b: &[u8]| a.chunks(64 * 36).zip(b.chunks(64 * 36)).position(|(a, b)| a != b);
        assert_eq!((seen.0.len(), differ(&seen.0, &want.0)), (240 * 64 * 36, None));
        assert_eq!(seen.1.iter().zip(&want.1).position(|(a, b)| a != b), None);
    }

    // an export keeps the copy it made for as long as it holds on to it, also when it last opened it hours ago;
    // once the export is over the copy stays while a preview shows it, and an hour later another window's copy
    // may take its place, after which the preview goes on from the video itself with the same pictures; until then
    // the preview may read on and make the copy new again, so it is aged until it goes
    #[test]
    fn only_exports_hold_on_to_copies() {
        let _tidy = TIDY.write();
        let dir = scratch("hold");
        let far = "-c:v mpeg4 -q:v 2 -g 288".split(' ').collect::<Vec<_>>();
        film(&dir.join("far.mkv"), "testsrc2=s=64x36:r=24:d=12", &far);
        let clip = |turn: &str| {
            let text = format!("settings({{ size: [64, 36], fps: 24 }})\nvideo('far.mkv').trim(7, 9){turn}");
            script(&dir, &text)
        };
        let (plain, back) = (clip(""), clip(".reverse()"));
        let c = &back.clips[0];
        let held = make(c, |_| true).unwrap();
        let file = held.0.clone();
        let age = || {
            let at = SystemTime::now() - Duration::from_secs(5 * 3600);
            let times = FileTimes::new().set_accessed(at);
            File::open(&file).unwrap().set_times(times).unwrap();
        };
        let tidied = || {
            fits(&backs(), Path::new(""), 0, 0);
            !file.exists()
        };
        age();
        assert!(!tidied());
        drop(held);
        assert!(copy(c, false).is_some() && !tidied());
        let show = |tl, k: usize, pv: &mut Preview| pv.frame(tl, k as f64 / 24., (64, 36));
        let (mut fore, mut pv) = (Preview::default(), Preview::default());
        (fore.wait, pv.wait) = (true, true);
        let want: Vec<_> = (0..48).map(|k| show(&plain, k, &mut fore)).collect();
        for k in 0..48 {
            if k == 20 {
                let gone = (0..100).any(|_| {
                    age();
                    tidied()
                });
                assert!(gone && copy(c, false).is_none());
            }
            assert!(show(&back, k, &mut pv) == want[47 - k], "{k}");
        }
    }
}
