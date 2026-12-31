use crate::{
    cast::{Depth, Mips, Sheet, Shot, cast, halve, unread},
    export::{FILL, synced},
    fx, grade,
    lut::{self, Stamp, bands, spread},
    memo::{films, key, memo},
    model::{Film, SIDE, deep, lights, lit, look, shade, view},
    pixels::{
        KEPT, Level, Small, blit, crop, halvings, join, keyed, lift, meet, nudge, rolled, shown, shows, solid, spin, straight, under,
        unrolled, wider, wipe,
    },
    place::{
        alpha, drifts, frozen, grown, held, inky, leaps, level, live, mixes, nth, part, passed, place, plain, seat, sees, stays, steady,
        tame, unmoved, unseen, values, within,
    },
    rewind::{Via, copy},
    shade::{Lamp, Lens, Map, Sheds, Up, inked, up},
    shape,
    space::{Eye, Flat, Look, ahead, eye, flip, framed, frustum, inverse, mul, pasted, plane, pose, sharp, travel, window},
    text::{self, Glyph, rgba},
    timing::{index, lattice, seam, stamp, turned, us},
};
use lru::LruCache;
use origami_lang::{Clip, Fx, Kind, Timeline, Val, ffmpeg, ffprobe, literal, output, picture, start, watch};
use std::{
    array,
    collections::{BTreeMap, HashMap, HashSet},
    ffi::{c_char, c_void},
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    io::{BufReader, Read},
    num::NonZeroUsize,
    os::{
        fd::{AsRawFd, OwnedFd},
        unix::net::UnixStream,
    },
    path::{Path, PathBuf},
    process::{Child, Command, Output, Stdio},
    ptr,
    sync::{
        Arc, LazyLock, Mutex, Weak,
        atomic::AtomicBool,
        mpsc::{self, Receiver, Sender, TryRecvError},
    },
    thread::{self, JoinHandle},
    time::SystemTime,
};

type Key = (String, usize, usize, [usize; 4]);
type Px = Arc<Vec<u8>>;
type Shrunk = HashMap<usize, (Weak<Vec<u8>>, Vec<Level>, [f64; 2])>;
type Copied = ((u64, (usize, usize), u64, bool), Vec<(usize, u32)>, (Px, [usize; 4]), Trail);
type Layer = (Px, (usize, usize), (i64, i64), [usize; 4]);
type Laid = Arc<(Vec<Glyph>, usize, usize)>;
type Held = (
    Vec<Clip>,
    Option<(Px, [usize; 4])>,
    (String, Px, [usize; 4]),
    Trail,
    (bool, Vec<Pose>),
);
type Backdrop = (Vec<Clip>, (usize, usize, u64), Vec<u8>, Trail, Vec<Pose>);
type Pose = (Vec<u64>, Vec<Fx>);
type Rest<'a> = (Vec<&'a Clip>, Vec<Pose>, bool);
type Spot = (u32, (usize, usize), u64, Option<(u64, bool, bool, u32)>);
type Trail = (Vec<[Option<Stamp>; 4]>, bool, HashSet<String>, HashSet<Spot>);
type Flat3<'a> = (&'a Clip, f64, f64, bool, Arc<Mips>, (f64, f64, f64), (f64, f64), Option<Arc<Depth>>);
type Mask<'a> = (Vec<&'a Clip>, Vec<u8>, [usize; 4]);
type Set<'a> = (u32, &'a [(u32, bool)], &'a [&'a Clip]);
type Side = (Vec<u8>, [usize; 4], f64, bool);
type Cut = (Px, [usize; 4], (bool, bool), Option<Arc<Mips>>);

type Info = (
    &'static [&'static str],
    &'static str,
    f64,
    f64,
    f64,
    f64,
    i64,
    f64,
    (Arc<[(f64, bool)]>, Option<(f64, f64)>),
    bool,
    usize,
);

const ROOM: usize = 1 << 27;
const AGAIN: u32 = 300;
static PIPE: i32 = 4 << 20;
static KNOWN: LazyLock<Mutex<HashMap<String, (Info, u32)>>> = LazyLock::new(Mutex::default);
static LANDS: LazyLock<Mutex<HashMap<(String, u64), (f64, u32)>>> = LazyLock::new(Mutex::default);
static TURNS: LazyLock<Mutex<HashMap<String, Arc<Mutex<()>>>>> = LazyLock::new(Mutex::default);
static KEYS: LazyLock<Mutex<HashMap<String, Option<(Arc<[i64]>, i64)>>>> = LazyLock::new(Mutex::default);
static SCANS: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(Mutex::default);
unsafe extern "C" {
    fn sysctlbyname(name: *const c_char, old: *mut c_void, size: *mut usize, new: *const c_void, len: usize) -> i32;
    fn setsockopt(socket: i32, level: i32, name: i32, value: *const c_void, len: u32) -> i32;
}

#[link(name = "VideoToolbox", kind = "framework")]
unsafe extern "C" {
    fn VTIsHardwareDecodeSupported(codec: u32) -> u8;
}

static AV1: LazyLock<bool> = LazyLock::new(|| unsafe { VTIsHardwareDecodeSupported(u32::from_be_bytes(*b"av01")) } != 0);

const CHUNKS: [(i64, u64, u64); 3] = [(i64::MAX, 139, 33), (2, 53, 13), (1, 41, 9)];

static RAM: LazyLock<u64> = LazyLock::new(|| {
    let (mut ram, mut size) = (u64::MAX, size_of::<u64>());
    unsafe { sysctlbyname(c"hw.memsize".as_ptr(), (&raw mut ram).cast(), &mut size, ptr::null(), 0) };
    ram
});

pub fn pressure() -> u32 {
    let (mut level, mut size) = (1u32, size_of::<u32>());
    let name = c"kern.memorystatus_vm_pressure_level".as_ptr();
    unsafe { sysctlbyname(name, (&raw mut level).cast(), &mut size, ptr::null(), 0) };
    level.clamp(1, 4)
}

fn fit(ram: u64) -> (usize, usize) {
    ((ram / 8).clamp(1 << 28, 1 << 30) as usize, if ram > 8 << 30 { 6 } else { 4 })
}

fn lean(path: &str) -> &'static [&'static str] {
    match path.ends_with(".LRF") {
        true => &["-probesize", "32768", "-analyzeduration", "0"],
        false => &[],
    }
}

fn far(src: &str) -> bool {
    src.ends_with(".mkv") && Path::new(src).starts_with(films())
}

fn seen(c: &Clip, (pw, ph): (usize, usize), k: f64) -> (usize, usize, [usize; 4]) {
    let (tw, th, x, y) = place(c, (pw as f64, ph as f64), k);
    (tw as usize, th as usize, part(c, (tw, th, x, y), (pw, ph)))
}

fn blend(out: &mut [u8], w: usize, parts: &[Option<Side>; 2]) -> [usize; 4] {
    let [gone, come] = parts.each_ref().map(Option::as_ref);
    let [x0, y0, x1, y1] = join(gone.map_or([0; 4], |p| p.1), come.map_or([0; 4], |p| p.1));
    let paint = |from: usize, rows: &mut [u8]| {
        for (y, line) in (y0 + from / (w * 4)..).zip(rows.chunks_exact_mut(w * 4)) {
            let row = (y * w + x0) * 4..(y * w + x1) * 4;
            let sides = [gone, come].map(|p| p.filter(|p| p.1[1] <= y && y < p.1[3]).map(|p| (&p.0[row.clone()], p.2, p.3)));
            for (n, d) in line[x0 * 4..x1 * 4].chunks_exact_mut(4).enumerate() {
                let at = |part: usize, whole: bool| {
                    let side = sides[part].filter(|l| l.2 == whole);
                    side.map_or(([0.; 4], 0.), |(px, k, _)| (array::from_fn(|i| px[n * 4 + i] as f64), k))
                };
                let (was, (f, left), (t, risen)): ([f64; 4], _, _) = (array::from_fn(|i| d[i] as f64), at(0, false), at(1, false));
                let left = left.min(1. - risen * t[3] / 255.);
                let under = 1. - (f[3] * left + t[3] * risen) / 255.;
                let mut now: [f64; 4] = array::from_fn(|i| f[i] * left + t[i] * risen + was[i] * under);
                for (px, k) in [at(0, true), at(1, true)] {
                    (0..4).for_each(|i| now[i] += k * (px[i] - was[i]));
                }
                (0..4).for_each(|i| d[i] = (now[i] + 0.5).clamp(0., 255.) as u8);
            }
        }
    };
    match (x1 - x0) * (y1 - y0) < 1 << 16 {
        true => paint(0, &mut out[y0 * w * 4..y1 * w * 4]),
        false => spread(&mut out[y0 * w * 4..y1 * w * 4], w * 4, paint),
    }
    [x0, y0, x1, y1]
}

fn bytes(key: &Key) -> usize {
    key.3[2] * key.3[3] * if far(&key.0) { 2 } else { 4 }
}

fn turn(key: String) -> Arc<Mutex<()>> {
    TURNS.lock().unwrap().entry(key).or_default().clone()
}

fn once<K: Clone + Hash + Eq, V: Clone>(
    all: &Mutex<HashMap<K, (V, u32)>>,
    key: K,
    gate: impl Fn() -> String,
    make: impl Fn() -> (V, u32),
) -> V {
    let known = || {
        all.lock().unwrap().get_mut(&key).and_then(|(found, left)| {
            *left = left.checked_sub(1)?;
            Some(found.clone())
        })
    };
    known().unwrap_or_else(|| {
        let turn = turn(gate());
        let _held = turn.lock();
        known().unwrap_or_else(|| {
            let made = make();
            all.lock().unwrap().insert(key.clone(), made.clone());
            made.0
        })
    })
}

pub fn asking(path: &str, stream: &str, show: &str) -> Command {
    let args = ["-v", "error", "-select_streams", stream, "-show_entries", show, "-of", "csv=p=0"];
    let mut cmd = ffprobe();
    cmd.args(lean(path)).args(args).args(literal(path)).arg(path);
    cmd
}

pub fn ask(path: &str, stream: &str, show: &str) -> String {
    told(asking(path, stream, show), path)
}

const STREAMS: &str = "stream=codec_name,codec_type,has_b_frames,pix_fmt,r_frame_rate,avg_frame_rate,time_base,start_time,duration:stream_disposition=default:stream_side_data=rotation:format=format_name,start_time";

fn main<'a>(text: &'a str, kind: &str) -> (usize, Vec<&'a str>) {
    let mark = if kind == "video" { 9 } else { 7 };
    let all = text.lines().map(|l| l.split(',').collect::<Vec<_>>());
    let mut all: Vec<_> = all
        .filter(|s| s.get(1) == Some(&kind) && s.get(mark).is_some_and(|m| !m.is_empty()))
        .collect();
    let track = all.iter().position(|s| s[mark] == "1").unwrap_or(0);
    (track, if all.is_empty() { vec![] } else { all.swap_remove(track) })
}

pub fn voice(src: &str) -> String {
    let told = if Path::new(src).is_file() {
        ask(src, "", STREAMS)
    } else {
        String::new()
    };
    format!("a:{}", main(&told, "audio").0)
}

pub fn track(src: &str) -> String {
    format!("v:{}", if Path::new(src).is_file() { probe(src).10 } else { 0 })
}

pub fn told(mut cmd: Command, path: &str) -> String {
    memo(key(&cmd, path), || {
        let (text, ok) = output(&mut cmd).map_or_else(|_| (vec![], false), |o| (o.stdout, o.status.success()));
        (String::from_utf8_lossy(&text).into(), ok && !text.is_empty())
    })
}

fn flags(codec: &str, pix: &str, av1: bool) -> (&'static [&'static str], &'static str) {
    match (codec, pix) {
        ("h264", _) => (&[], ""),
        ("mpeg4" | "mpeg2video", _) if cfg!(test) && option_env!("GITHUB_ACTIONS").is_some() => (&[], ""),
        ("hevc", "yuv420p10le") if cfg!(target_arch = "aarch64") => (
            &[
                "-hwaccel",
                "videotoolbox",
                "-hwaccel_output_format",
                "videotoolbox_vld",
                "-threads",
                "1",
            ],
            "hwdownload,format=p010le,",
        ),
        ("hevc", _) => (&["-hwaccel", "videotoolbox", "-threads", "1"], ""),
        ("av1", "yuv420p") if av1 => (&["-hwaccel", "videotoolbox", "-c:v", "av1"], "format=yuv420p,"),
        ("av1", "yuv420p10le") if av1 => (&["-hwaccel", "videotoolbox", "-c:v", "av1"], ""),
        ("av1", _) => (&[], ""),
        (_, pix) if pix.starts_with("yuva") => (&["-hwaccel", "videotoolbox"], "premultiply=inplace=1,"),
        _ => (&["-hwaccel", "videotoolbox"], ""),
    }
}

fn upright(signs: &[i64]) -> Option<&'static str> {
    Some(match signs {
        [1, 0, _, 0, 1, ..] => "hwdownload,format=p010le,",
        [-1, 0, _, 0, -1, ..] => "hwdownload,format=p010le,hflip,vflip,",
        [-1, 0, _, 0, 1, ..] => "hwdownload,format=p010le,hflip,",
        [1, 0, _, 0, -1, ..] => "hwdownload,format=p010le,vflip,",
        [0, 1, _, -1, 0, ..] => "hwdownload,format=p010le,transpose=clock,",
        [0, -1, _, 1, 0, ..] => "hwdownload,format=p010le,transpose=cclock,",
        [0, 1, _, 1, 0, ..] => "hwdownload,format=p010le,transpose=cclock_flip,",
        [0, -1, _, -1, 0, ..] => "hwdownload,format=p010le,transpose=clock_flip,",
        _ => return None,
    })
}

pub fn exact(src: &str, w: usize, h: usize) -> &'static str {
    let told = ask(src, &track(src), SHAPE);
    let (told, _) = told.trim().rsplit_once(',').unwrap_or_default();
    let (size, pix) = told.rsplit_once(',').unwrap_or_default();
    let halved = pix.starts_with("yuv") && !pix.starts_with("yuva") && !pix.contains("444");
    if halved && size != format!("{w},{h}") {
        ",format=yuv444p"
    } else {
        ""
    }
}

fn sized(src: &str, down: &str, w: usize, h: usize) -> String {
    let straight = if down.starts_with("premultiply") {
        ",unpremultiply=inplace=1"
    } else {
        ""
    };
    let read = match recolour(src) {
        REC709 => REC709,
        _ => "",
    };
    format!("{down}scale={w}:{h}{read}{}{straight}", exact(src, w, h))
}

pub fn known(src: &str) -> bool {
    KNOWN.lock().unwrap().contains_key(src)
}

pub fn hard(lead: &[&str]) -> bool {
    lead.contains(&"av1") || lead.contains(&"videotoolbox_vld")
}

pub fn soft(path: &str) -> bool {
    KNOWN.lock().unwrap().get_mut(path).is_some_and(|(info, _)| {
        let hard = hard(info.0);
        if hard {
            (info.0, info.1) = (&[], "");
        }
        hard
    })
}

fn scan(path: &str, stream: &str, span: &str) -> Vec<(f64, bool)> {
    let mut cmd = asking(path, stream, "packet=pts,flags");
    cmd.args(["-read_intervals", span]);
    let told = told(cmd, path);
    let told = told.lines().filter_map(|l| l.split_once(','));
    told.map(|(pts, flags)| (pts.parse().unwrap_or(f64::NAN), flags.starts_with('K')))
        .collect()
}

fn packet(line: &str) -> Option<(f64, bool)> {
    let (pts, flags) = line.split_once(',')?;
    Some((pts.parse().ok().filter(|p: &f64| p.is_finite())?, flags.starts_with('K')))
}

fn open(packets: &[(f64, bool)]) -> bool {
    let mut top = f64::MIN;
    packets.iter().any(|&(pts, key)| {
        top = if key { pts } else { top };
        pts < top
    })
}

pub fn sealed(src: &str, from: f64, to: f64) -> bool {
    let ((_, _, n, d, _, tb, ..), zero) = (probe(src), zero(src).trim().parse().unwrap_or(0.));
    let mut packets = scan(src, &track(src), &format!("{}%{}", zero + from.max(0.), zero + to));
    let closed = !open(&packets);
    packets.sort_by(|a, b| a.0.total_cmp(&b.0));
    closed && packets.len() > 1 && packets.windows(2).all(|w| (w[1].0 - w[0].0 - tb * d / n).abs() <= 1.)
}

pub fn probe(path: &str) -> Info {
    let make = || {
        let text = ask(path, "", STREAMS);
        let (track, cols) = main(&text, "video");
        let mut cols = cols.into_iter();
        let mut col = || cols.next().unwrap_or_default();
        let (codec, _, late, pix, real, rate) = (col(), col(), col(), col(), col(), col());
        let (tb, first, dur) = (col().strip_prefix("1/"), col(), col());
        let turned = cols.skip(1).any(|c| !c.is_empty());
        let (format, zero) = text.lines().last().unwrap_or_default().rsplit_once(',').unwrap_or_default();
        let (n, d) = rate.split_once('/').unwrap_or_default();
        let num = |s: &str| s.parse::<f64>().ok().filter(|n| n.is_finite()).unwrap_or(0.);
        let (n, d, tb, zero) = (num(n), num(d), tb.map_or(0., num), num(zero));
        let odd = [1., 1.001].iter().all(|ntsc| (n / d * ntsc - (n / d * ntsc).round()).abs() > 1e-3);
        let stream = format!("v:{track}");
        let steady = || {
            let mut head = scan(path, &stream, "%+#512");
            head.sort_by(|a, b| a.0.total_cmp(&b.0));
            let on = |(i, p): (usize, &(f64, bool))| (p.0 - head[0].0 - i as f64 * tb * d / n).abs() <= 1.;
            head.len() == 512 && head[..496].iter().enumerate().all(on)
        };
        let (ts, flv) = (matches!(format, "mpegts" | "mpeg"), format == "flv");
        let vfr = tb > 0. && n > 0. && (real != rate || odd && (ts || flv || !steady()));
        let packets: Vec<Option<(f64, bool)>> = match ts || vfr || flv {
            true => ask(path, &stream, "packet=pts,flags")
                .lines()
                .map(|l| packet(l).map(|(pts, key)| (pts - (zero * tb).round(), key)))
                .collect(),
            false => vec![],
        };
        let mut stamps: Vec<(f64, bool)> = packets.iter().copied().collect::<Option<_>>().unwrap_or_default();
        stamps.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut keys: Vec<f64> = packets.iter().flatten().filter(|s| s.1).map(|s| s.0).collect();
        keys.extend(packets.iter().flatten().map(|s| s.0).reduce(f64::max));
        let gap = keys.windows(2).map(|w| w[1] - w[0]).fold(0., f64::max) / tb * n / d;
        let late = match (ts, late != "0") {
            (true, _) => gap.ceil() as i64 + 16,
            (false, true) => 16,
            _ => 0,
        };
        let clean = stamps.is_sorted_by(|a, b| a.0 < b.0);
        let early = ts || codec == "hevc" && late > 0 && clean && open(&scan(path, &stream, "%+#512"));
        let mut lost = text.is_empty();
        let (lead, down) = match flags(codec, pix, codec == "av1" && *AV1) {
            (lead, down) if turned && down.starts_with("hwdownload") => {
                let told = ask(path, &stream, "stream_side_data=displaymatrix");
                lost = told.is_empty();
                let signs: Vec<i64> = told.split_whitespace().filter_map(|n| n.parse().map(i64::signum).ok()).collect();
                upright(&signs).map_or(flags(codec, "", false), |down| (lead, down))
            }
            plain => plain,
        };
        let start = first.parse().ok().filter(|f: &f64| f.is_finite()).map_or(0., |f| f - zero);
        let stamps = if ts || !vfr { vec![] } else { stamps };
        let ends = |pick: fn(f64, f64) -> f64| packets.iter().flatten().map(|s| s.0).reduce(pick);
        let dur = match (flv, ends(f64::min), ends(f64::max)) {
            (true, Some(a), Some(b)) if tb > 0. && n > 0. => (b - a) / tb + d / n,
            _ => num(dur),
        };
        let fit = lattice(&stamps, tb);
        let info = (lead, down, n, d, dur, tb, late, start, (stamps.into(), fit), early, track);
        (info, if lost { AGAIN } else { u32::MAX })
    };
    once(&KNOWN, path.into(), || path.into(), make)
}

fn lands(src: &str, at: f64, start: f64) -> f64 {
    let make = || {
        let ((seek, cut), mut cmd) = (seek(src, at), ffmpeg());
        cmd.arg("-hide_banner")
            .args(seek)
            .args(["-i", src, "-map", &format!("0:{}", track(src)), "-frames:v", "1"]);
        cmd.args(["-vf", &format!("{cut}showinfo"), "-f", "null", "-"]);
        let finite = |pts: &str| pts.parse::<f64>().ok().filter(|p| p.is_finite());
        let pts = memo(key(&cmd, src), || {
            let (text, ok) = output(&mut cmd).map_or_else(|_| (vec![], false), |o| (o.stderr, o.status.success()));
            let text = String::from_utf8_lossy(&text);
            let pts = text.split("pts_time:").nth(1).and_then(|s| s.split_whitespace().next());
            (pts.unwrap_or_default().into(), ok && pts.is_some_and(|p| finite(p).is_some()))
        });
        let pts = finite(&pts);
        (pts.map_or(at.max(start), |p| at + p), if pts.is_none() { AGAIN } else { u32::MAX })
    };
    once(&LANDS, (src.into(), at.to_bits()), || format!("{src}|{at}"), make)
}

pub fn recheck(tl: &Timeline) {
    let used = |src: &String| tl.clips.iter().any(|c| c.src == *src);
    KNOWN.lock().unwrap().retain(|src, (_, left)| *left > AGAIN || !used(src));
    LANDS.lock().unwrap().retain(|(src, _), (_, left)| *left > AGAIN || !used(src));
}

pub fn learn(tl: &Timeline, from: f64) {
    let used = tl
        .clips
        .iter()
        .filter(|c| c.end > from && matches!(c.kind, Kind::Video | Kind::Sound));
    study(used.map(|c| c.src.clone()).collect());
}

pub fn warm(tl: &Timeline, from: f64) {
    learn(tl, from);
    aim(tl.clips.iter().filter(|c| c.end > from));
}

fn opens(c: &Clip) -> f64 {
    c.src_in + if c.reverse { c.handles.1 } else { c.handles.0 } * c.speed
}

fn aim<'a>(clips: impl Iterator<Item = &'a Clip>) {
    let mut seeks: Vec<(String, f64, f64)> = clips
        .filter(|c| c.kind == Kind::Video && Path::new(&c.src).is_file())
        .filter_map(|c| match probe(&c.src) {
            (.., late, start, _, false, _) if late > 0 => Some((c.src.clone(), opens(c) + shift(&c.src), start)),
            _ => None,
        })
        .filter(|(src, at, _)| !LANDS.lock().unwrap().contains_key(&(src.clone(), at.to_bits())))
        .collect();
    seeks.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
    seeks.dedup();
    if !seeks.is_empty() {
        spread(&mut seeks, 1, |_, part| {
            for (src, at, start) in part.iter() {
                lands(src, *at, *start);
            }
        });
    }
}

pub fn near(tl: &Timeline, t: f64) {
    let soon = |c: &&Clip| c.kind == Kind::Video && t < c.start && c.start < t + 1.;
    let next = tl.clips.iter().filter(soon).map(|c| c.start).fold(f64::MAX, f64::min);
    let used = |c: &&Clip| c.kind == Kind::Video && (c.video && live(c, t) || soon(c) && c.start == next);
    study(tl.clips.iter().filter(used).map(|c| c.src.clone()).collect());
    aim(tl.clips.iter().filter(used));
}

fn study(mut new: Vec<String>) {
    new.retain(|f| !KNOWN.lock().unwrap().contains_key(f) && Path::new(f).is_file());
    new.sort();
    new.dedup();
    if new.len() > 1 {
        spread(&mut new, 1, |_, part| part.iter().for_each(|f| drop(probe(f))));
    }
}

pub fn head(src: &str) -> f64 {
    match Path::new(src).is_file() && ask(src, "v:0", "format=format_name").trim() == "flv" {
        true => probe(src).7 + 0.14,
        false => 0.,
    }
}

pub fn shift(src: &str) -> f64 {
    match Path::new(src).is_file().then(|| probe(src)) {
        Some((.., start, _, _, _)) if start > 0.025 => start,
        _ => 0.,
    }
}

fn seek(src: &str, at: f64) -> (Vec<String>, String) {
    match at < head(src) {
        true => (vec![], format!("trim=start={at},setpts=PTS-{at}/TB,")),
        false => (vec!["-ss".into(), at.to_string()], String::new()),
    }
}

pub fn flat(src: &str) -> String {
    let told = if Path::new(src).is_file() {
        ask(src, &track(src), "stream=codec_name,pix_fmt")
    } else {
        String::new()
    };
    match told.lines().next().unwrap_or_default().trim_end_matches(',').split_once(',') {
        Some(("hevc", pix)) if !pix.is_empty() => format!("format={pix},"),
        _ => String::new(),
    }
}

const SHAPE: &str = "stream=width,height,pix_fmt,color_space";
const REC709: &str = ":in_color_matrix=bt709:out_color_matrix=bt709";

pub fn recolour(src: &str) -> &'static str {
    let told = if Path::new(src).is_file() {
        ask(src, &track(src), SHAPE)
    } else {
        String::new()
    };
    let said: Vec<&str> = told.lines().next().unwrap_or_default().split(',').collect();
    let [wide, high, pix, space, ..] = said[..] else {
        return "";
    };
    let over = |n: &str, most: u32| n.parse::<u32>().is_ok_and(|n| n > most);
    let large = space == "unknown" && (over(wide, 1279) || over(high, 576));
    match (pix.starts_with("yuv") && space != "bt709", large) {
        (true, true) => REC709,
        (true, false) => ":flags=bicubic+accurate_rnd+full_chroma_int",
        _ => "",
    }
}

pub fn zero(src: &str) -> String {
    ask(src, "v:0", "format=start_time")
}

pub fn last(src: &str) -> Option<(f64, f64)> {
    match Path::new(src).is_file().then(|| probe(src)) {
        Some((_, _, n, d, dur, _, _, start, ..)) if n > 0. && d > 0. && dur > 0. => {
            Some((start - shift(src) + ((dur * n / d + 1e-3).round().max(1.) - 1.) * d / n, d / n))
        }
        _ => None,
    }
}

pub fn mark(src: &str) -> Option<String> {
    key(&asking(src, "v", "packet=pts_time"), src).map(|k| k + "\ntorn")
}

pub fn torn(src: &str, was: &str, read: impl Fn(&mut Command) -> Option<Output>) -> Option<(f64, f64)> {
    let same = || mark(src).as_deref() == Some(was);
    if !same() {
        return None;
    }
    let told = memo(Some(was.into()), || {
        let told = torn_at(src, read).filter(|_| same());
        (told.clone().unwrap_or_default(), told.is_some())
    });
    let (stop, whole) = told.split_once(' ')?;
    Some((stop.parse().ok()?, whole.parse().ok()?))
}

fn torn_at(src: &str, read: impl Fn(&mut Command) -> Option<Output>) -> Option<String> {
    let track = track(src);
    let told = read(&mut asking(src, &track, "stream=start_time,duration:format=duration"))?;
    let told = String::from_utf8_lossy(&told.stdout).into_owned();
    let mut nums = told.trim().split(['\n', ',']).map(|n| n.trim().parse::<f64>().ok());
    let (first, long, whole) = (nums.next()?.unwrap_or(0.), nums.next()?, nums.next_back()?);
    let Some(whole) = long.or(whole).filter(|w| *w > 1.) else {
        return Some(String::new());
    };
    let seen = |span: Option<String>| {
        let mut cmd = asking(src, &track, "packet=pts_time,dts_time,duration_time");
        let read = read(cmd.args(span.iter().flat_map(|s| ["-read_intervals", s])))?;
        let ends = String::from_utf8_lossy(&read.stdout).lines().fold(0., |top: f64, l| {
            let mut n = l.split(',').map(|n| n.parse::<f64>().ok());
            let (pts, dts, long) = (n.next().flatten(), n.next().flatten(), n.next().flatten());
            top.max(pts.or(dts).unwrap_or(0.) + long.unwrap_or(0.) - first)
        });
        Some((ends, !read.stderr.is_empty()))
    };
    let tail = seen(Some(format!("{}%", first + whole - 1.)))?;
    let (stop, broke) = if tail.0 > whole - 1. { (tail.0, false) } else { seen(None)? };
    let short = broke && stop < whole - 1.;
    (stop > 0.).then(|| if short { format!("{stop} {whole}") } else { String::new() })
}

pub fn lead(src: &str) -> f64 {
    match Path::new(src).is_file().then(|| probe(src)) {
        Some((_, _, n, d, .., late, _, _, true, _)) if n > 0. => late as f64 * d / n,
        _ => 0.,
    }
}

fn raw(args: &[&str], len: usize) -> Option<Vec<u8>> {
    let tail = ["-frames:v", "1", "-f", "rawvideo", "-pix_fmt", "bgra", "-"];
    let out = output(ffmpeg().args(["-v", "error"]).args(args).args(tail)).ok()?;
    (out.stdout.len() == len).then_some(out.stdout)
}

fn still(path: &str, w: usize, h: usize, native: bool) -> Option<Vec<u8>> {
    let (scale, size) = (format!("scale={w}:{h}"), format!("{w}x{h}"));
    let read = native.then(|| picture(path, w, h)).flatten();
    let told: &[&str] = match path.to_ascii_lowercase().ends_with(".png") {
        true => &["-video_size", &size, "-pixel_format", "rgba"],
        false => &[],
    };
    let get = |told: &[&str]| raw(&[literal(path), told, &["-i", path, "-vf", &scale]].concat(), w * h * 4);
    read.or_else(|| Some(told).filter(|t| !t.is_empty()).and_then(get))
        .or_else(|| get(&[]))
}

fn png(path: &str) -> bool {
    let mut sig = [0; 8];
    fs::File::open(path).and_then(|mut f| f.read_exact(&mut sig)).is_ok() && sig == *b"\x89PNG\r\n\x1a\n"
}

pub fn thumb(path: &str, t: f64, w: usize, h: usize, native: bool) -> Option<Vec<u8>> {
    let from = |path: &str| {
        if t == 0. && png(path) {
            return still(path, w, h, false);
        }
        let ((lead, down, ..), (seek, cut), stream) = (probe(path), seek(path, t + shift(path)), format!("0:{}", track(path)));
        let (vf, seek): (_, Vec<&str>) = (cut + &sized(path, down, w, h), seek.iter().map(String::as_str).collect());
        let grab = |seek: &[&str]| {
            raw(
                &[lead, seek, literal(path), &["-i", path, "-map", &stream, "-vf", &vf]].concat(),
                w * h * 4,
            )
        };
        match t > 0. {
            true => grab(&[&["-skip_frame", "nokey"], &seek[..]].concat()).or_else(|| grab(&seek)),
            false => grab(&[]),
        }
    };
    let from = |path: &str| from(path).or_else(|| soft(path).then(|| from(path)).flatten());
    let lrf = Path::new(path).with_extension("LRF");
    let side = Some(lrf.to_string_lossy()).filter(|l| l != path && lrf.is_file());
    let read = native.then(|| picture(path, w, h)).flatten();
    read.or_else(|| side.and_then(|l| from(&l))).or_else(|| from(path))
}

const DAY: &str = if cfg!(test) { "60" } else { "86400" };

pub fn peaks(path: &str) -> Vec<f32> {
    let from = shift(path).to_string();
    let skip: &[&str] = if from == "0" { &[] } else { &["-ss", &from] };
    let args = [
        "-i",
        path,
        "-map",
        &format!("0:{}", voice(path)),
        "-t",
        DAY,
        "-af",
        &format!(
            "{},aresample=4000,aformat=sample_fmts=u8:channel_layouts=mono,aresample={FILL}",
            synced(0., 1.)
        ),
        "-ac",
        "1",
        "-ar",
        "4000",
        "-f",
        "u8",
        "-",
    ];
    let made = start(
        ffmpeg()
            .args(["-v", "error"])
            .args(skip)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null()),
    );
    let Ok(mut ff) = made else { return vec![] };
    let (seen, mut pcm, mut chunk, mut peaks) = (watch(ff.id()), BufReader::new(ff.stdout.take().unwrap()), vec![], vec![]);
    while let Ok(1..) = pcm.by_ref().take(200).read_to_end(&mut chunk) {
        seen.beat();
        peaks.push(chunk.drain(..).map(|s| (s as f32 - 128.).abs()).fold(0., f32::max));
    }
    drop((seen, pcm));
    let _ = ff.wait();
    let top = peaks.iter().fold(1., |m: f32, &p| m.max(p));
    peaks.into_iter().map(|p| p / top).collect()
}

fn reach(src: &str) -> i64 {
    if src.ends_with(".LRF") { 20 } else { 30 }
}

fn begin(src: &str, from: i64) -> i64 {
    let (.., late, _, _, ts, _) = probe(src);
    let open = (late > 0 && !ts).then(|| keys(src)).flatten();
    let open = open.and_then(|(keys, _)| keys.iter().filter(|&&j| j + 2 <= from).max().map(|j| j + 2));
    (from - late).max(open.unwrap_or(0))
}

fn keys(src: &str) -> Option<(Arc<[i64]>, i64)> {
    let mut known = KEYS.lock().unwrap();
    if let Some(keys) = known.get(src) {
        return keys.clone();
    }
    if !SCANS.lock().unwrap().insert(src.into()) {
        return None;
    }
    known.insert(src.into(), None);
    let src = src.to_string();
    let stamp = |src: &str| key(&asking(src, "v", "packet=pts,flags"), src).map(|k| k + "\nkeys");
    let asked = stamp(&src);
    thread::spawn(move || {
        let (_, _, n, d, _, tb, late, ..) = probe(&src);
        let track = track(&src);
        let sized = ask(&src, &track, "stream=width,height,pix_fmt");
        let mut sides = sized.split(',').map(|s| s.parse::<i64>().unwrap_or(0));
        let area = sides.next().unwrap_or(0) * sides.next().unwrap_or(0);
        let mut fresh = true;
        let told = memo(asked.clone(), || {
            let (told, whole) = output(&mut asking(&src, &track, "packet=pts,flags"))
                .map_or_else(|_| (vec![], false), |o| (o.stdout, o.status.success() && o.stderr.is_empty()));
            let packets: Vec<(f64, bool)> = String::from_utf8_lossy(&told).lines().filter_map(packet).collect();
            let first = packets.iter().map(|p| p.0).reduce(f64::min).unwrap_or(0.);
            let keys: Vec<i64> = packets
                .iter()
                .filter(|p| p.1)
                .map(|p| ((p.0 - first) / tb * n / d).round() as i64)
                .collect();
            let every = late == 0 && keys.iter().copied().eq(0..packets.len() as i64);
            let kept: Vec<String> = if every { vec![] } else { keys.iter().map(i64::to_string).collect() };
            fresh = stamp(&src) == asked;
            (kept.join(" "), whole && fresh && tb > 0. && n > 0. && d > 0. && !keys.is_empty())
        });
        let keys: Arc<[i64]> = told.split(' ').filter_map(|k| k.parse().ok()).collect();
        let mut known = KEYS.lock().unwrap();
        if !fresh {
            known.remove(&src);
        } else if tb > 0. && n > 0. && d > 0. && area > 0 && !keys.is_empty() {
            known.insert(src.clone(), Some((keys, area)));
        }
        SCANS.lock().unwrap().remove(&src);
    });
    None
}

fn reuse(spare: &mut Vec<Vec<u8>>, len: usize) -> Vec<u8> {
    match spare.iter().position(|v| v.len() == len) {
        Some(i) => spare.swap_remove(i),
        None => vec![0; len],
    }
}

fn recycle(spare: &mut Vec<Vec<u8>>, give: &Sender<Vec<u8>>, len: usize) {
    if let Some(i) = spare.iter().position(|v| v.len() == len) {
        let _ = give.send(spare.swap_remove(i));
    }
}

fn kept<K: Hash + Eq, V: Clone>(now: &mut HashMap<K, V>, was: &mut HashMap<K, V>, key: K, make: impl FnOnce() -> V) -> V {
    now.entry(key).or_insert_with_key(|k| was.remove(k).unwrap_or_else(make)).clone()
}

fn shrunk<'a>([now, was]: &'a mut [Shrunk; 2], px: &'a Px, size: (usize, usize), k: f64) -> Option<Small<'a>> {
    if !(k > 0. && k < 0.6) {
        return None;
    }
    let (_, levels, [most, _]) = now.entry(Arc::as_ptr(px) as usize).or_insert_with_key(|at| {
        let Some((px, mut levels, [most, before])) = was.remove(at) else {
            return (Arc::downgrade(px), vec![], [0.; 2]);
        };
        let larger = halvings(most).0.saturating_sub(1 + (most != before) as usize).min(KEPT - 1);
        levels.iter_mut().take(larger).for_each(|l| *l = Level::default());
        (px, levels, [0., most])
    });
    *most = most.max(k);
    Small::new(px, size, levels, k)
}

fn inside(tl: &Timeline, id: u32, t: f64) -> Vec<&Clip> {
    let mut ids = vec![id];
    loop {
        let all: Vec<&Clip> = tl.clips.iter().filter(|m| ids.contains(&m.into) && m.video && live(m, t)).collect();
        let more = all
            .iter()
            .flat_map(|m| [(m.kind == Kind::Group).then_some(m.id), m.matte.as_ref().map(|m| m.0)]);
        let more: Vec<u32> = more.flatten().filter(|n| !ids.contains(n)).collect();
        if more.is_empty() {
            return all;
        }
        ids.extend(more);
    }
}

fn same(a: &Clip, b: &Clip) -> bool {
    let id = |m: u32| b.matte.as_ref().map_or(m, |b| b.0);
    Clip {
        id: b.id,
        into: b.into,
        z: b.z,
        matte: a.matte.as_ref().map(|m| (id(m.0), m.1.clone())),
        ..a.clone()
    } == *b
}

struct Kin {
    cast: BTreeMap<u32, Vec<usize>>,
    marks: HashMap<u32, u64>,
    like: HashMap<u64, Vec<(usize, u32)>>,
}

fn kin(tl: &Timeline, t: f64) -> Kin {
    let on = || tl.clips.iter().enumerate().filter(|(_, c)| c.video && live(c, t));
    let (mut cast, mut marks, mut like) = (BTreeMap::<u32, Vec<usize>>::new(), HashMap::new(), HashMap::<u64, Vec<_>>::new());
    for (n, c) in on().filter(|(_, c)| c.into > 0) {
        cast.entry(c.into).or_default().push(n);
    }
    for (id, all) in cast.iter().rev() {
        let mut h = DefaultHasher::new();
        for c in all.iter().map(|n| &tl.clips[*n]) {
            let i = nth(c, t, tl.fps as f64) as usize;
            let within = [Some(c.id), c.matte.as_ref().map(|m| m.0)].map(|id| id.and_then(|id| marks.get(&id)));
            (std::mem::discriminant(&c.kind), c.line, c.w, c.h, &c.src, &c.color, within).hash(&mut h);
            let ends = [c.start, c.end, c.src_in, c.speed, c.size, c.radius].into_iter().chain(c.ends);
            let points = c.points.iter().flat_map(|p| [&p.0, &p.1]);
            let vals = c.vals().map(|v| v.1).chain(points).map(|v| v.at(i));
            ends.chain(vals).for_each(|v| v.to_bits().hash(&mut h));
        }
        marks.insert(*id, h.finish());
    }
    for (n, c) in on().filter(|(_, c)| c.kind == Kind::Group && c.scale.max() > 0.) {
        if let Some(mark) = marks.get(&c.id) {
            like.entry(*mark).or_default().push((n, c.id));
        }
    }
    Kin { cast, marks, like }
}

fn alike(tl: &Timeline, cast: &BTreeMap<u32, Vec<usize>>, a: u32, b: u32) -> bool {
    let [a, b] = [a, b].map(|id| cast.get(&id).map_or(&[][..], |all| all));
    a.len() == b.len()
        && a.iter().zip(b).all(|(a, b)| {
            let (a, b) = (&tl.clips[*a], &tl.clips[*b]);
            let cut = |(m, n): (&(u32, String), &(u32, String))| alike(tl, cast, m.0, n.0);
            same(a, b) && (a.kind != Kind::Group || alike(tl, cast, a.id, b.id)) && a.matte.as_ref().zip(b.matte.as_ref()).is_none_or(cut)
        })
}

fn rests(tl: &Timeline, c: &Clip, t: f64) -> Option<Pose> {
    let (fps, cast) = (tl.fps as f64, || {
        tl.clips.iter().filter(|m| m.into == c.id && m.video && live(m, t))
    });
    if frozen(c) {
        return Some(Pose::default());
    }
    let group = c.kind == Kind::Group && tame(c) && c.matte.is_none() && cast().all(frozen);
    ((group || stays(c)) && stance(c, t, fps) == stance(c, t + 1. / fps, fps)).then(|| stance(c, t, fps))
}

fn stance(c: &Clip, t: f64, fps: f64) -> Pose {
    (values(c, t, fps), fx::now(&c.fx, nth(c, held(c, t), fps) as usize))
}

fn settled<'a>(tl: &'a Timeline, cast: &BTreeMap<u32, Vec<usize>>, id: u32, t: f64, had: bool) -> Option<Rest<'a>> {
    let (fps, mut ids, mut all, mut lasts) = (tl.fps as f64, vec![id], vec![], true);
    let holds = |m: &Clip| {
        let (a, b) = (held(m, t), held(m, t + 1. / fps));
        let [i, j] = [a, b].map(|t| nth(m, t, fps) as usize);
        alpha(m, a) == alpha(m, b) && (i == j || unmoved(m, i, j))
    };
    let mut n = 0;
    while n < ids.len() {
        for m in cast.get(&ids[n]).into_iter().flatten().map(|m| &tl.clips[*m]) {
            lasts = lasts && holds(m);
            if !tame(m) || !lasts && !had {
                return None;
            }
            let more = [(m.kind == Kind::Group).then_some(m.id), m.matte.as_ref().map(|m| m.0)];
            ids.extend(more.into_iter().flatten().filter(|id| !ids.contains(id)).collect::<Vec<_>>());
            all.push(m);
        }
        n += 1;
    }
    let poses = all.iter().map(|m| stance(m, t, fps)).collect();
    Some((all, poses, lasts))
}

fn dated(c: &Clip) -> [Option<Stamp>; 4] {
    let [cube, look] = c.grade.as_ref().map_or([None; 2], grade::files);
    match c.kind {
        Kind::Video | Kind::Image => [
            lut::stamp(&c.src),
            lut::stamp(&Path::new(&c.src).with_extension("LRF").to_string_lossy()),
            cube,
            look,
        ],
        _ => [None, None, cube, look],
    }
}

fn bare(c: &Clip) -> Clip {
    Clip {
        id: 0,
        into: 0,
        z: 0,
        line: 0,
        label: String::new(),
        pos: (None, None),
        rotate: Val::Fixed(0.),
        opacity: Val::Fixed(1.),
        blend: String::new(),
        matte: None,
        ..c.clone()
    }
}

fn chunk(tl: &Timeline, t: f64, px: u64, room: u64) -> i64 {
    let models = tl.clips.iter().filter(|c| c.kind == Kind::Model && c.video && live(c, t));
    let (films, sides) = models.fold((0, 0), |(f, s), c| (f + 1, s + lights(tl, c).filter(|l| l.1).count() as u64));
    let need = |c: &&(i64, u64, u64)| films * px * c.1 + sides * (SIDE * SIDE) as u64 * c.2;
    CHUNKS.iter().find(|c| need(c) <= room).map_or(1, |c| c.0)
}

fn showing(tl: &Timeline, t: f64) -> usize {
    let films = |c: &Clip| match c.kind {
        Kind::Video => 1,
        Kind::Model => 2 + lights(tl, c).filter(|l| l.1).count(),
        _ => 0,
    };
    tl.clips.iter().filter(|c| c.video && live(c, t)).map(films).sum::<usize>() + 1
}

pub fn rate(src: &str, fps: f64) -> (f64, f64, f64) {
    match Path::new(src).is_file().then(|| probe(src)) {
        Some((_, _, n, d, _, tb, ..)) if n > 0. && d > 0. => (n, d, tb),
        _ => (fps, 1., 0.),
    }
}

struct Decoder {
    child: Option<Child>,
    out: Option<UnixStream>,
    next: i64,
    end: i64,
    copy: Option<PathBuf>,
    feed: Option<(Receiver<Vec<u8>>, Sender<Vec<u8>>, bool)>,
}

impl Decoder {
    fn feed(&mut self, len: usize, n: i64, back: bool) {
        let Some((pid, mut out)) = self.child.as_ref().map(Child::id).zip(self.out.take()) else {
            return;
        };
        let ((send, feed), (give, take)) = (mpsc::sync_channel(if back { 2 } else { 0 }), mpsc::channel());
        thread::spawn(move || {
            (0..n).try_for_each(|_| {
                let mut px = take.try_recv().unwrap_or_else(|_| vec![0; len]);
                let seen = watch(pid);
                out.read_exact(&mut px).ok()?;
                drop(seen);
                send.send(px).ok()
            })
        });
        self.feed = Some((feed, give, back));
    }
}

impl Drop for Decoder {
    fn drop(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            thread::spawn(move || child.wait());
        }
    }
}

fn trace(out: &mut [u8], (w, h): (usize, usize), mut line: Vec<(f64, f64)>, ink: [u8; 3]) {
    line.extend((line.len() > 2).then(|| line[0]));
    let (stroke, mut cover) = (shape::stroke(&line, 0.6, 1., None, false), vec![0f32; w * h]);
    spread(&mut cover, w, |top, rows| {
        stroke([0, top / w, w, rows.len() / w], &mut |n, v| rows[n] = rows[n].max(v))
    });
    for (d, v) in out.chunks_exact_mut(4).zip(cover).filter(|x| x.1 > 0.) {
        for i in 0..3 {
            d[i] = (d[i] as f32 + (ink[i] as f32 - d[i] as f32) * v) as u8;
        }
    }
}

pub struct Preview {
    decoders: Vec<(Key, Decoder)>,
    frames: LruCache<(Key, i64), Px>,
    held: usize,
    stills: HashMap<String, Option<Px>>,
    soon: HashMap<String, JoinHandle<Option<Px>>>,
    texts: HashMap<String, Laid>,
    copies: Vec<Copied>,
    kin: HashMap<u64, Kin>,
    most_held: usize,
    was: (HashMap<String, Option<Px>>, HashMap<String, Laid>),
    mips: [HashMap<usize, Arc<Mips>>; 2],
    small: [Shrunk; 2],
    groups: [HashMap<Spot, Held>; 2],
    lately: [HashMap<u32, (u8, bool)>; 2],
    twins: Vec<(Clip, String, Px)>,
    open: Option<(String, Px)>,
    filmed: Vec<String>,
    carved: [HashMap<u64, (Arc<Mips>, Arc<Mips>)>; 2],
    depths: [HashMap<(usize, u64), Arc<Depth>>; 2],
    ups: [HashMap<usize, (Px, Arc<Up>)>; 2],
    spare: Vec<Vec<u8>>,
    skip: Vec<(usize, usize)>,
    own: Vec<(usize, usize)>,
    blank: Vec<Vec<u8>>,
    stamps: HashMap<String, (Option<(u64, SystemTime)>, Option<bool>)>,
    at: f64,
    back: bool,
    fore: bool,
    primed: (Vec<u32>, (usize, usize)),
    pub room: usize,
    most: usize,
    shown: usize,
    chunk: i64,
    pub fast: bool,
    pub live: bool,
    pub rough: bool,
    pub wait: bool,
    pub once: bool,
    pub look: Option<Look>,
    seen: Option<((usize, usize), Eye)>,
    pinhole: bool,
    backdrop: Option<Backdrop>,
    pub halt: Arc<AtomicBool>,
}

impl Default for Preview {
    fn default() -> Self {
        let (room, most) = fit(*RAM);
        Self {
            decoders: vec![],
            frames: LruCache::new(NonZeroUsize::new(600).unwrap()),
            held: 0,
            stills: HashMap::new(),
            soon: HashMap::new(),
            texts: HashMap::new(),
            copies: vec![],
            kin: HashMap::new(),
            most_held: 0,
            was: Default::default(),
            mips: Default::default(),
            small: Default::default(),
            groups: Default::default(),
            lately: Default::default(),
            twins: vec![],
            open: None,
            filmed: vec![],
            depths: Default::default(),
            carved: Default::default(),
            ups: Default::default(),
            spare: vec![],
            skip: vec![],
            own: vec![],
            blank: vec![],
            stamps: HashMap::new(),
            at: -1.,
            back: false,
            fore: false,
            primed: Default::default(),
            room,
            most,
            shown: 0,
            chunk: i64::MAX,
            fast: false,
            live: false,
            rough: false,
            wait: false,
            once: false,
            look: None,
            seen: None,
            pinhole: false,
            backdrop: None,
            halt: Arc::default(),
        }
    }
}

impl Preview {
    pub fn size(tl: &Timeline, wide: f64, still: bool) -> (usize, usize) {
        let (w, h) = (tl.size.0 as f64, tl.size.1 as f64);
        let n = match tl.preview.as_str() {
            "full" => 8.,
            "half" => 4.,
            "quarter" => 2.,
            _ => (8. * wide.min(if still { w } else { 1920. }) / w).ceil().clamp(1., 8.),
        }
        .min((8. * 8192. / w.max(h)).floor());
        (((w * n / 8.) as usize).max(1), ((h * n / 8.) as usize).max(1))
    }

    fn cell(c: &Clip, t: f64, fps: u32, (tw, th, cut): (usize, usize, [usize; 4]), fast: bool) -> (Key, i64, (f64, f64)) {
        let (lrf, fps) = (Path::new(&c.src).with_extension("LRF"), fps as f64);
        let (c, t) = turned(c, t, fps);
        let src = if fast && lrf.is_file() {
            lrf.to_string_lossy().into()
        } else {
            c.src.clone()
        };
        let ((n, d, tb), (.., late, start, (stamps, fit), ts, _)) = (rate(&src, fps), probe(&src));
        let (off, from) = (shift(&src), opens(&c));
        let src_in = match (late > 0 && !ts, stamps.is_empty()) {
            (true, true) => ((lands(&src, from + off, start) - start) * n / d).round() * d / n,
            (true, false) => lands(&src, from + off, start) - start,
            _ if start == off => from,
            _ => (us(from) - start * 1e6).round().max(0.) / 1e6,
        };
        let from = |src_in| Clip {
            start: c.start + c.handles.0,
            src_in,
            ..Clip::clone(&c)
        };
        let i = match stamps.is_empty() {
            true if src_in == c.src_in && c.handles.0 == 0. => index(&c, t, fps, (n, d, tb), probe(&c.src).4),
            true => index(&from(src_in), t, fps, (n, d, tb), probe(&c.src).4),
            false => stamp(&from(src_in + off), t, fps, (n, d, tb), &stamps, fit),
        };
        ((src, tw, th, cut), i, (n, d))
    }

    pub(crate) fn repeats(tl: &Timeline, into: u32, (a, b): (f64, f64), last: &mut HashMap<u32, usize>) -> bool {
        let (open, fps) = ((tl.shutter / 720.).ceil() as usize, tl.fps as f64);
        let from = last.get(&into).copied().unwrap_or(0);
        let mut changes = |i: &usize| {
            let c = &tl.clips[*i];
            let rig = matches!(c.kind, Kind::Camera | Kind::Light);
            if !(c.video && c.into == into || rig) || !live(c, a) && !live(c, b) {
                return false;
            }
            let (at, to) = if rig { (a, b) } else { (held(c, a), held(c, b)) };
            let [i, j] = [at, to].map(|t| nth(c, t, fps) as usize);
            let cell = |t: f64| Self::cell(c, t, tl.fps, (0, 0, [0; 4]), false);
            live(c, a) != live(c, b)
                || level(c, at, false) != level(c, to, false)
                || i != j && !unmoved(c, i.saturating_sub(open), j + open)
                || c.matte.as_ref().is_some_and(|m| !Self::repeats(tl, m.0, (a, b), last))
                || match c.kind {
                    Kind::Group => !Self::repeats(tl, c.id, (at, to), last),
                    Kind::Video => cell(at) != cell(to),
                    Kind::Model => at != to,
                    _ => false,
                }
        };
        let found = (a != b).then(|| (from..tl.clips.len()).chain(0..from).find(&mut changes)).flatten();
        found.map(|i| last.insert(into, i)).is_none()
    }

    pub fn seam(c: &Clip, t: f64, fps: u32, seq: bool) -> Option<(f64, f64, f64, f64)> {
        seam(c, t, fps as f64, rate(&c.src, fps as f64), probe(&c.src).4, seq)
    }

    fn renew(&mut self, src: &str) {
        let now = fs::metadata(src).and_then(|m| Ok((m.len(), m.modified()?))).ok();
        let read = KNOWN.lock().unwrap().get(src).map(|(_, left)| *left > AGAIN);
        let Some((was, seen)) = self.stamps.insert(src.into(), (now, read)) else {
            return;
        };
        if was != now {
            KNOWN.lock().unwrap().remove(src);
            KEYS.lock().unwrap().remove(src);
            LANDS.lock().unwrap().retain(|k, _| k.0 != src);
            for stills in [&mut self.stills, &mut self.was.0] {
                stills.retain(|k, _| !k.contains(src));
            }
        } else if (seen, read) != (Some(false), Some(true)) {
            return;
        }
        self.decoders.retain(|(k, _)| k.0 != src);
        let old: Vec<_> = self.frames.iter().map(|(k, _)| k.clone()).filter(|k| k.0.0 == src).collect();
        for k in old {
            self.held -= self.frames.pop(&k).map_or(0, |px| px.len());
        }
    }

    fn near(&self, key: &Key, k: i64, via: Option<&Via>) -> Option<usize> {
        let same = |d: &Decoder| d.copy.is_none() || d.copy.as_ref() == via.map(|v| &v.0);
        self.decoders
            .iter()
            .position(|(o, d)| o == key && same(d) && d.next <= k && k <= d.next + reach(&key.0) && k < d.end)
    }

    fn onward(&self, key: &Key, k: i64) -> Option<usize> {
        let reach = reach(&key.0);
        let (i, next) = self
            .decoders
            .iter()
            .enumerate()
            .filter(|(_, (o, d))| o == key && d.copy.is_none() && d.next <= k)
            .map(|(i, (_, d))| (i, d.next))
            .max_by_key(|&(_, next)| next)
            .filter(|&(_, next)| k > next + reach && self.shown <= 2)?;
        let (keys, area) = keys(&key.0)?;
        let from = k - probe(&key.0).6;
        let last = keys.iter().filter(|&&j| j <= from).max()?;
        let shown = (key.1 * key.2) as i64;
        ((k - next) * (area + 2 * shown) <= (reach + k - last) * area).then_some(i)
    }

    fn gather<'a>(&mut self, tl: &'a Timeline, t: f64, (pw, ph): (usize, usize)) {
        let k = pw as f64 / tl.size.0 as f64;
        let key = |src: &str, tw: usize, th: usize| format!("{src}|{tw}x{th}");
        let sized = |c: &'a Clip| {
            let (tw, th, ..) = place(c, (pw as f64, ph as f64), k);
            (c.src.as_str(), tw as usize, th as usize, c.native)
        };
        let over = |c: &'a Clip| {
            let (_, tw, th, _) = sized(c);
            c.depth.is_some() && (tw > pw.max(c.w as usize) || th > ph.max(c.h as usize))
        };
        let drawn = |c: &&'a Clip| c.kind == Kind::Image && c.into == 0 && c.video && c.scale.max() > 0. && !over(c);
        let mut new: Vec<_> = tl.clips.iter().filter(drawn).filter(|c| live(c, t)).map(sized).collect();
        new.sort();
        new.dedup();
        let mut names: Vec<&String> = self.stills.keys().collect();
        names.sort_unstable();
        new.retain(|(src, tw, th, _)| {
            let key = key(src, *tw, *th);
            !names.get(names.partition_point(|n| **n < key)).is_some_and(|n| n.starts_with(&key))
        });
        let mut new: Vec<_> = new
            .into_iter()
            .map(|(src, tw, th, native)| (src, tw, th, native, self.soon.remove(&key(src, tw, th)), None))
            .collect();
        if !new.is_empty() {
            spread(&mut new, 1, |_, part| {
                for (src, tw, th, native, soon, px) in part {
                    *px = match soon.take() {
                        Some(read) => read.join().ok().flatten(),
                        None => still(src, *tw, *th, *native).map(Arc::new),
                    };
                }
            });
            self.stills
                .extend(new.into_iter().map(|(src, tw, th, .., px)| (key(src, tw, th), px)));
        }
        let (mut next, mut room) = (vec![], self.room / 16);
        if self.live && self.at < t && t < self.at + 0.25 {
            next = tl
                .clips
                .iter()
                .filter(drawn)
                .filter(|c| t < c.start && c.start < t + 0.5 && !live(c, t))
                .collect();
            next.sort_by(|a, b| a.start.total_cmp(&b.start));
        }
        let next: Vec<_> = next
            .into_iter()
            .map(sized)
            .take_while(|(_, tw, th, _)| {
                room = room.saturating_sub(tw * th * 4);
                room > 0
            })
            .collect();
        self.soon
            .retain(|k, read| !read.is_finished() || next.iter().any(|(src, tw, th, _)| *k == key(src, *tw, *th)));
        for (src, tw, th, native) in next {
            let (key, file) = (key(src, tw, th), src.to_string());
            let busy = self.soon.values().filter(|read| !read.is_finished()).count();
            if busy < self.most && !self.soon.contains_key(&key) && !self.stills.keys().any(|k| k.starts_with(&key)) {
                self.renew(src);
                self.soon
                    .insert(key, thread::spawn(move || still(&file, tw, th, native).map(Arc::new)));
            }
        }
    }

    fn via(&self, c: &Clip, key: &Key, begin: bool) -> Option<Via> {
        (c.reverse && !self.once && key.0 == c.src).then(|| copy(c, begin)).flatten()
    }

    pub fn ready(&mut self, tl: &Timeline, t: f64, (pw, ph): (usize, usize)) -> bool {
        let (k, shown) = (pw as f64 / tl.size.0 as f64, |c: &&Clip| {
            c.kind == Kind::Video && c.video && live(c, t)
        });
        let lrf = |c: &Clip| Path::new(&c.src).with_extension("LRF").to_string_lossy().into_owned();
        study(tl.clips.iter().filter(shown).flat_map(|c| [c.src.clone(), lrf(c)]).collect());
        near(tl, t);
        self.shown = showing(tl, t);
        let mut all = true;
        for c in tl.clips.iter().filter(shown) {
            let (key, i, rate) = Self::cell(c, t, tl.fps, seen(c, (pw, ph), k), false);
            let via = self.via(c, &key, false);
            if !self.frames.contains(&(key.clone(), i)) && self.near(&key, i, via.as_ref()).is_none() {
                all = false;
                if (t != self.at || self.decoders.iter().all(|(o, _)| o.0 != key.0))
                    && self.lap(&key, i) == 0
                    && self.onward(&key, i).is_none()
                {
                    self.decoder(&key, i, i, rate, via.as_ref());
                }
            }
        }
        all
    }

    pub fn idle(&mut self) {
        self.decoders.clear();
    }

    pub fn limit(&mut self, room: usize) {
        self.room = room;
        self.evict(0);
    }

    pub fn close(&mut self, tl: &Timeline, t: f64) {
        let used = |src: &str, after: f64| tl.clips.iter().any(|c| c.kind == Kind::Video && c.src == src && c.end > after);
        self.decoders
            .retain(|(k, d)| d.feed.as_ref().is_some_and(|f| f.2) || !used(&k.0, f64::MIN) || used(&k.0, t));
    }

    pub fn prime(&mut self, tl: &Timeline, t: f64, size: (usize, usize)) {
        let old: Vec<u32> = self.decoders.iter().flat_map(|(_, d)| d.child.as_ref().map(Child::id)).collect();
        self.at = f64::NAN;
        self.ready(tl, t, size);
        let ids = self.decoders.iter().flat_map(|(_, d)| d.child.as_ref().map(Child::id));
        self.primed = (ids.filter(|n| !old.contains(n)).collect(), size);
    }

    fn block(&self, key: &Key) -> i64 {
        let slots = self.frames.cap().get() / 4 / self.shown.max(1);
        (self.room / 4 / bytes(key).max(1)).min(45).min(slots).max(1) as i64
    }

    fn lap(&self, key: &Key, k: i64) -> i64 {
        let back = self.decoders.iter().any(|(o, d)| o == key && k < d.next && d.next <= k + 60);
        if back && !self.once { self.block(key) } else { 0 }
    }

    fn decoder(&mut self, key: &Key, k: i64, from: i64, (n, d): (f64, f64), via: Option<&Via>) -> Option<()> {
        let found = match self.near(key, k, via) {
            Some(i) => self.decoders.remove(i),
            None => {
                let (lead, down, .., tb, _, start, (stamps, _), _, track) = probe(&key.0);
                let timed = |via: &&Via| stamps.is_empty() || stamps.get(from as usize).is_some_and(|s| s.0 / tb > via.2 + 1e-3);
                let via = via.filter(timed);
                let (at, pick) = match stamps.is_empty() {
                    false => {
                        let k = stamps.iter().take(from as usize + 1).rposition(|s| s.1 || via.is_some());
                        let k = k.unwrap_or(0);
                        ((stamps[k].0 / tb - 5e-4).max(0.), format!("trim=start_frame={}", from - k as i64))
                    }
                    true => {
                        let seek = begin(&key.0, from);
                        let fill = format!("fps={n}/{d}:start_time={}", (from - seek) as f64 * d / n);
                        (seek as f64 * d / n + start, fill)
                    }
                };
                let (ours, theirs) = UnixStream::pair().ok()?;
                for (end, side) in [(&ours, 0x1002), (&theirs, 0x1001)] {
                    unsafe { setsockopt(end.as_raw_fd(), 0xffff, side, (&raw const PIPE).cast(), 4) };
                }
                let via = via.filter(|via| at >= via.2);
                let (file, lead, down, track, (seek, cut)) = match via {
                    Some((file, zero, _, tags, _)) => {
                        let at = if tb > 0. { ((at + zero) * tb).round() / tb } else { at + zero };
                        let (at, down) = (at.to_string(), if down.starts_with("hwdownload") { "" } else { down });
                        let seek = ["-seek_timestamp", "1", "-ss", &at].map(String::from).into_iter();
                        let seek = seek.chain(tags.iter().cloned()).collect();
                        (file.to_string_lossy().into_owned(), &[][..], down, 0, (seek, String::new()))
                    }
                    None => (key.0.clone(), lead, down, track, seek(&key.0, at)),
                };
                let cores = thread::available_parallelism().map_or(1, usize::from);
                let share = (self.shown > 2 && from == k).then(|| (cores / (self.shown - 1)).max(1).to_string());
                let film = Path::new(&key.0).starts_with(films());
                let end = match (self.once, film) {
                    (true, _) => k + 1,
                    (false, true) => from.saturating_add(self.chunk),
                    (false, false) => i64::MAX,
                };
                let stop = (end < i64::MAX).then(|| (end - from).to_string());
                let to = (film && end < i64::MAX).then(|| ((end as f64 - 0.5) * d / n + start).to_string());
                let (grid, pix) = match far(&key.0) {
                    true => (format!("scale={}:{}:flags=neighbor", key.1, key.2), "gray16le"),
                    false => match key.3 == [0, 0, key.1, key.2] {
                        true => (sized(&key.0, down, key.1, key.2), "bgra"),
                        false => {
                            let [x, y, w, h] = key.3;
                            (format!("{},crop={w}:{h}:{x}:{y}", sized(&key.0, down, key.1, key.2)), "bgra")
                        }
                    },
                };
                let out = [
                    "-vf",
                    &format!("{cut}{pick},{grid}"),
                    "-thread_queue_size",
                    "1",
                    "-fps_mode",
                    "passthrough",
                    "-f",
                    "rawvideo",
                    "-pix_fmt",
                    pix,
                    "-",
                ];
                let child = origami_lang::start(
                    ffmpeg()
                        .args(["-v", "error"])
                        .args(share.iter().flat_map(|n| ["-threads", n.as_str()]))
                        .args(hard(lead).then_some("-xerror"))
                        .args(lead)
                        .args(lean(&file))
                        .args(seek)
                        .args(to.iter().flat_map(|t| ["-to", t.as_str()]))
                        .args(["-i", &file, "-map", &format!("0:v:{track}")])
                        .args(stop.iter().flat_map(|n| ["-frames:v", n.as_str()]))
                        .args(out)
                        .stdin(Stdio::null())
                        .stdout(OwnedFd::from(theirs))
                        .stderr(Stdio::null()),
                )
                .ok()?;
                self.decoders.retain(|(o, d)| o != key || d.next < d.end);
                let back = |d: &Decoder| d.feed.as_ref().is_some_and(|f| f.2);
                let idle = self.decoders.iter().filter(|(_, d)| !back(d)).count();
                let mut over = idle.saturating_sub(self.most.max(self.shown) - 1);
                self.decoders.retain(|(_, d)| {
                    let keep = back(d) || over == 0;
                    over -= !keep as usize;
                    keep
                });
                (
                    key.clone(),
                    Decoder {
                        child: Some(child),
                        out: Some(ours),
                        next: from,
                        end,
                        copy: via.map(|via| via.0.clone()),
                        feed: None,
                    },
                )
            }
        };
        self.decoders.push(found);
        Some(())
    }

    fn evict(&mut self, len: usize) {
        let feeds = self.decoders.iter().filter(|(_, d)| d.feed.as_ref().is_some_and(|f| f.2));
        let flight: usize = feeds.map(|(k, _)| 3 * bytes(k)).sum();
        while self.held + flight + len > self.room
            && let Some(old) = self.frames.pop_lru()
        {
            self.held -= old.1.len();
            self.spare.extend(Arc::try_unwrap(old.1));
        }
    }

    fn keep(&mut self, at: (Key, i64), px: Vec<u8>) {
        self.evict(px.len());
        self.held += px.len();
        self.held -= self.frames.push(at, Arc::new(px)).map_or(0, |f| f.1.len());
    }

    fn drain(&mut self) {
        for i in (0..self.decoders.len()).rev() {
            while let Some((feed, _, true)) = &self.decoders[i].1.feed {
                match feed.try_recv() {
                    Ok(px) => {
                        let len = px.len();
                        self.keep((self.decoders[i].0.clone(), self.decoders[i].1.next), px);
                        if let Some((_, give, _)) = &self.decoders[i].1.feed {
                            recycle(&mut self.spare, give, len);
                        }
                        self.decoders[i].1.next += 1;
                    }
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        self.decoders.remove(i);
                        break;
                    }
                }
            }
        }
    }

    fn ahead(&mut self, key: &Key, k: i64, rate: (f64, f64), back: bool, via: Option<&Via>) {
        let (block, len, mut low) = (self.block(key), bytes(key), k);
        while low > 0 && k - low < block && self.frames.contains(&(key.clone(), low - 1)) {
            low -= 1;
        }
        if low == 0 || self.frames.contains(&(key.clone(), low - 1)) || self.near(key, low - 1, via).is_some() {
            return;
        }
        let from = (low - reach(&key.0).min(block)).max(0);
        if self.decoder(key, low - 1, from, rate, via).is_some()
            && back
            && let Some((_, d)) = self.decoders.last_mut()
        {
            d.feed(len, low - from, true);
        }
    }

    fn video(&mut self, key: Key, k: i64, rate: (f64, f64), back: bool, via: Option<&Via>) -> Option<Px> {
        self.drain();
        let (hit, lap) = (self.frames.get(&(key.clone(), k)).cloned(), self.lap(&key, k));
        let missed = hit.is_none();
        let px = hit.or_else(|| self.read(&key, k, lap, rate, via));
        if back || missed && lap > 0 {
            self.ahead(&key, k, rate, back, via);
        }
        px
    }

    fn read(&mut self, key: &Key, k: i64, lap: i64, rate: (f64, f64), via: Option<&Via>) -> Option<Px> {
        let len = bytes(key);
        let skip = match self.onward(key, k).filter(|_| via.is_none()) {
            Some(i) => {
                let found = self.decoders.remove(i);
                self.decoders.push(found);
                k
            }
            None => {
                self.decoder(key, k, (k - lap).max(0), rate, via)?;
                0
            }
        };
        let (_, mut d) = self.decoders.pop()?;
        let mut again = true;
        while d.next <= k {
            if d.feed.is_none() {
                d.feed(len, i64::MAX, false);
            }
            self.evict(len);
            if let Some((_, give, _)) = &d.feed {
                recycle(&mut self.spare, give, len);
            }
            let Some(px) = d.feed.as_ref().and_then(|f| f.0.recv().ok()) else {
                let ended = d.feed.as_ref().is_some_and(|f| f.2) || d.next == d.end;
                let over = if ended { None } else { d.child.take() }.and_then(|mut c| c.wait().ok());
                let died = over.is_some_and(|s| !s.success());
                let broke = over.and_then(|s| s.code()).is_some_and(|c| c != 0);
                if broke && soft(&key.0) {
                    self.decoders.retain(|(o, _)| o.0 != key.0);
                }
                if (ended || (died || via.is_some()) && again) && self.decoder(key, k, d.next, rate, None).is_some() {
                    (again, d) = (again && ended, self.decoders.pop()?.1);
                    continue;
                }
                break;
            };
            match d.next < skip {
                true => self.spare.push(px),
                false => self.keep((key.clone(), d.next), px),
            }
            d.next += 1;
        }
        let on = (!self.once && d.next == d.end).then_some(d.end);
        self.decoders.push((key.clone(), d));
        if let Some(from) = on {
            self.decoder(key, from, from, rate, None);
        }
        self.frames.get(&(key.clone(), k)).cloned()
    }

    fn layer(
        &mut self,
        c: &Clip,
        t: f64,
        tl: &Timeline,
        frame: (f64, f64),
        k: f64,
        q: f64,
        some: Option<([usize; 4], [usize; 4])>,
    ) -> Option<Layer> {
        let ((tw, th, x, y), size) = (place(c, frame, k), (frame.0 as usize, frame.1 as usize));
        let over = text::spill(c, k) as f64;
        let (tw, th, x, y) = (tw + 2. * over, th + 2. * over, x - over, y - over);
        let (cut, hole) = some.unwrap_or_else(|| (part(c, (tw, th, x, y), size), [0; 4]));
        let (tw, th, fps) = (tw as usize, th as usize, tl.fps);
        let len = cut[2] * cut[3] * 4;
        let i = nth(c, t, fps as f64) as usize;
        if c.depth.is_none() && inky(c) && unseen(c, frame, (tw as f64, th as f64), over, i as f64) {
            return None;
        }
        if c.kind == Kind::Group {
            let cast = || tl.clips.iter().filter(|m| m.into == c.id && m.video && live(m, t));
            let flat = cast().all(frozen);
            let rest = (!flat && c.step == 0.).then(|| {
                let had = self.groups.iter().any(|g| g.contains_key(&(c.id, size, k.to_bits(), None)));
                let kin = self.kin.entry(t.to_bits()).or_insert_with(|| kin(tl, t));
                settled(tl, &kin.cast, c.id, t, had)
            });
            let (rest, lasts) = rest
                .flatten()
                .map_or((None, false), |(all, poses, lasts)| (Some((all, poses)), lasts));
            let (cast, rest) = match (flat, c.step > 0., rest) {
                (true, ..) => (cast().collect(), vec![]),
                (_, _, Some(rest)) => rest,
                (false, true, _) => (inside(tl, c.id, t), vec![]),
                (false, false, _) => (vec![], vec![]),
            };
            let deep = c.depth.is_some() || cast.iter().any(|m| m.depth.is_some() || m.kind == Kind::Model);
            let step = (c.step > 0. && !flat && !deep).then_some((t.to_bits(), self.live, self.fast, fps));
            let (key, now, at) = ((c.id, size, k.to_bits(), step), fx::now(&c.fx, i), (x as i64, y as i64));
            let mark = format!("{:?}{:?}{now:?}", c.grade, c.grade.as_ref().map(grade::files));
            let [held, was] = &mut self.groups;
            let (still, whole) = (
                self.look.is_none() && (flat || !rest.is_empty() || step.is_some()),
                [0, 0, size.0, size.1],
            );
            let rest = (!rest.is_empty() && self.live, rest);
            let files: Vec<_> = cast.iter().filter(|_| still).map(|m| dated(m)).collect();
            let old = held
                .remove(&key)
                .or_else(|| was.remove(&key))
                .filter(|o| still && o.0.iter().eq(cast.iter().copied()) && o.3.0 == files && o.4 == rest);
            if let Some(o) = old.as_ref().filter(|_| !flat) {
                self.carry(&o.3);
            }
            let most = |w: usize, h: usize| c.depth.is_some() && w * h * 2 > size.0 * size.1;
            let raw = match old {
                Some(old) if old.2.0 == mark => {
                    let (px, cut) = (old.2.1.clone(), old.2.2);
                    self.rough |= old.3.1;
                    self.groups[0].insert(key, old);
                    return Some((px, size, at, cut));
                }
                old => old.and_then(|o| Some((o.1?, o.3))),
            };
            let spot = (t.to_bits(), size, k.to_bits(), self.pinhole);
            let raw = raw.or_else(|| self.copied(tl, c.id, spot, &files));
            let (fresh, held) = (raw.is_none(), self.copies.len());
            let (raw, trail) = raw.unwrap_or_else(|| {
                let (mut px, calm) = (reuse(&mut self.blank, size.0 * size.1 * 4), std::mem::take(&mut self.rough));
                let names = |pv: &Self| pv.stills.keys().chain(pv.texts.keys()).cloned().collect::<HashSet<_>>();
                let (had, spots) = (names(self), self.groups[0].keys().copied().collect::<HashSet<_>>());
                let drawn = match meet(self.draw(&mut px, tl, t, size, k, (c.id, &[], &[])), whole) {
                    [x0, y0, x1, y1] if most(x1.saturating_sub(x0), y1.saturating_sub(y0)) => whole,
                    part => part,
                };
                let rough = std::mem::replace(&mut self.rough, calm);
                let spots = self.groups[0].keys().copied().filter(|s| !spots.contains(s)).collect();
                let px = match drawn == whole {
                    true => px,
                    false => {
                        let part = lift(&px, whole, drawn);
                        wipe(&mut px, size.0, drawn);
                        self.blank.push(px);
                        part
                    }
                };
                ((Arc::new(straight(px)), drawn), (files, rough, &names(self) - &had, spots))
            });
            let uses = if fresh { self.uses(tl, c.id, t) } else { vec![] };
            if !uses.is_empty() {
                self.copies.truncate(held);
                self.hold((spot, uses, raw.clone(), trail.clone()));
            }
            self.rough |= trail.1;
            let ([x0, y0, x1, y1], (pw, ph)) = (raw.1, (size.0 as f64, size.1 as f64));
            let edge =
                fx::reach(&now, k).filter(|m| (c.depth.is_none() || *m == 0.) && c.grade.as_ref().is_none_or(|g| g.vignette.is_none()));
            let area = match edge {
                Some(m) if x0 < x1 => [
                    (x0 as f64 - m - 1.).max(0.),
                    (y0 as f64 - m - 1.).max(0.),
                    (x1 as f64 + m + 1.).min(pw),
                    (y1 as f64 + m + 1.).min(ph),
                ]
                .map(|v| v as usize),
                Some(_) => [0; 4],
                None => whole,
            };
            let step = match c.depth.is_some() || matches!(c.scale, Val::Fixed(_)) {
                true => 1,
                false => 1 << (KEPT + 1),
            };
            let area = [area[0] / step * step, area[1] / step * step, area[2], area[3]];
            let (w, h) = (area[2] - area[0], area[3] - area[1]);
            let px = if area == raw.1 {
                raw.0.clone()
            } else {
                Arc::new(lift(&raw.0, raw.1, area))
            };
            let px = c
                .grade
                .as_ref()
                .map_or(px.clone(), |g| grade::paint(g, px, (w, h), [0, 0, w, h], vec![]));
            let px = fx::paint(&now, px, (w, h), k);
            let window = Some((px.clone(), size, at, [area[0], area[1], w, h]));
            if !still || !rest.1.is_empty() && !lasts {
                return window;
            }
            let (px, [x, y, w, h]) = match (rest.1.is_empty() && (now == c.fx || c.depth.is_some())).then(|| crop(px.clone(), (w, h), step))
            {
                Some(part) if !most(part.1[2], part.1[3]) => part,
                _ => (px, [0, 0, w, h]),
            };
            let cut = [area[0] + x, area[1] + y, w, h];
            let raw = (now != c.fx).then_some(raw);
            let room = |g: &Held| g.2.1.len() + g.1.as_ref().map_or(0, |r| r.0.len());
            if self.groups[0].values().map(room).sum::<usize>() + px.len() + raw.as_ref().map_or(0, |r| r.0.len()) > 1 << 27 {
                return window;
            }
            self.groups[0].insert(
                key,
                (cast.into_iter().cloned().collect(), raw, (mark, px.clone(), cut), trail, rest),
            );
            return Some((px, size, at, cut));
        }
        let now = fx::now(&c.fx, i);
        let (fixed, done) = (!now.is_empty() && now == c.fx && c.kind != Kind::Video, |base: &str| {
            format!("{base}|{:?}{:?}|{k}|{now:?}", c.grade, c.grade.as_ref().map(grade::files))
        });
        let tone = c
            .grade
            .as_ref()
            .filter(|g| g.vignette.is_none() && matches!(c.kind, Kind::Rect | Kind::Line | Kind::Path | Kind::Star));
        let (px, base) = match c.kind {
            Kind::Video => {
                let tries = [self.fast, false];
                let ((key, i), px) = tries[..1 + self.fast as usize].iter().find_map(|fast| {
                    let (key, i, rate) = Self::cell(c, t, fps, (tw, th, cut), *fast);
                    self.renew(&key.0);
                    let back = if c.reverse { self.fore } else { self.back };
                    let via = self.via(c, &key, back || self.live);
                    Some(((key.clone(), i), self.video(key, i, rate, back, via.as_ref())?))
                })?;
                let base = format!("{key:?}|{i}");
                let lean = if key.0 == c.src {
                    (0., 0.)
                } else {
                    (tw as f64 / c.w as f64, th as f64 / c.h as f64)
                };
                self.rough |= lean.0 > 0.;
                (if lean.0 > 0. { Arc::new(nudge(&px, cut[2], lean)) } else { px }, base)
            }
            _ => {
                let ink = || {
                    let [r, g, b, a] = rgba(&c.color);
                    tone.and_then(grade::lut).map_or([r, g, b, a], |l| {
                        let [r, g, b] = l.sample([r, g, b].map(|v| v as f64 / 255.)).map(|v| (v as f32 * 255.) as u8);
                        [r, g, b, a]
                    })
                };
                let base = match c.kind {
                    Kind::Image => {
                        self.renew(&c.src);
                        format!("{}|{tw}x{th}", c.src)
                    }
                    _ => format!(
                        "{}|{}|{:?}|{}|{}|{}|{}|{}|{}|{:?}|{}|{:x}|{:?}{:?}|{tw}x{th}|{cut:?}{hole:?}",
                        c.src,
                        c.color,
                        tone.map(|g| (g, grade::files(g))),
                        c.font,
                        c.face,
                        c.background,
                        c.align,
                        c.wrap,
                        c.radius,
                        c.ends,
                        c.curve,
                        c.points
                            .iter()
                            .fold(DefaultHasher::new(), |mut h, (x, y)| {
                                h.write_u64(x.at(i).to_bits());
                                h.write_u64(y.at(i).to_bits());
                                h
                            })
                            .finish(),
                        (
                            c.size,
                            &c.outline,
                            c.outline_width,
                            c.closed,
                            c.shown.at(i),
                            c.dash.iter().map(|v| v.at(i)).collect::<Vec<_>>()
                        ),
                        (&c.kind, c.w, c.scale.max() * k, (c.kind == Kind::Path).then(|| shape::bounds(c)))
                    ),
                };
                if fixed && [&self.stills, &self.was.0].iter().any(|m| m.contains_key(&done(&base))) {
                    let px = kept(&mut self.stills, &mut self.was.0, done(&base), || None)?;
                    return (px.len() >= len).then_some((px, (tw, th), (x as i64, y as i64), cut));
                }
                let make = || match c.kind {
                    Kind::Image => still(&c.src, tw, th, c.native).map(Arc::new),
                    Kind::Text | Kind::Color => Some(Arc::new(shape::image(c, frame, k, i).0)),
                    _ if hole != [0; 4] => Some(Arc::new(shape::rim(c, frame, k, hole, ink()))),
                    _ => (len > 0).then(|| Arc::new(shape::cut(c, frame, k, i, cut, ink()))),
                };
                let thin = c.kind != Kind::Image && c.depth.is_none() && now.is_empty() && matches!(c.scale, Val::Fixed(_));
                let px = match thin && len > 1 << 20 {
                    true => self.thin(&base, len, make),
                    false => kept(&mut self.stills, &mut self.was.0, base.clone(), make),
                };
                (px?, base)
            }
        };
        let graded = c
            .grade
            .as_ref()
            .filter(|_| tone.is_none())
            .map(|g| (g, format!("{base}|{g:?}{:?}", grade::files(g))));
        let px = match &graded {
            Some((g, key)) => kept(&mut self.stills, &mut self.was.0, key.clone(), || {
                Some(grade::paint(g, px, (tw, th), cut, reuse(&mut self.spare, len)))
            })?,
            None => px,
        };
        let blur = now
            .iter()
            .map(|f| if let Fx::Blur(r) = f { r.at(0) * k } else { 0. })
            .fold(0., f64::max);
        let n = match px.len() >= len {
            true => (1. / q)
                .log2()
                .min((blur / 2.).log2())
                .floor()
                .clamp(0., (tw.min(th) as f64).log2().floor().max(0.)) as usize,
            false => 0,
        };
        let shrink = |px: Px| (0..n).fold(px, |px, l| Arc::new(halve(&px, (tw.div_ceil(1 << l), th.div_ceil(1 << l)))));
        let (k, tw, th, len, cut) = match n {
            0 => (k, tw, th, len, cut),
            _ => {
                let (w, h) = (tw.div_ceil(1 << n), th.div_ceil(1 << n));
                (k / (1 << n) as f64, w, h, w * h * 4, [0, 0, w, h])
            }
        };
        self.rough |= n > 0;
        let key = || if n > 0 { format!("{}|{n}", done(&base)) } else { done(&base) };
        let px = match (now.is_empty() || px.len() < len, c.kind != Kind::Video || c.step > 0.) {
            (true, _) => px,
            (false, true) => {
                let px = kept(&mut self.stills, &mut self.was.0, key(), || {
                    Some(fx::paint(&now, shrink(px), (tw, th), k))
                })?;
                if fixed {
                    self.stills.remove(&base);
                    if let Some((_, key)) = &graded {
                        self.stills.remove(key);
                    }
                }
                px
            }
            (false, false) => {
                let (me, key) = (bare(c), key());
                match self.twins.iter().find(|o| o.0 == me && o.1 == key) {
                    Some(o) => o.2.clone(),
                    None => {
                        let px = fx::paint(&now, shrink(px), (tw, th), k);
                        let twin = |m: &Clip| m.video && !ptr::eq(m, c) && m.src == c.src && live(m, t) && bare(m) == me;
                        if tl.clips.iter().any(twin) {
                            self.twins.push((me, key, px.clone()));
                        }
                        px
                    }
                }
            }
        };
        (px.len() >= len).then_some((px, (tw, th), (x as i64, y as i64), cut))
    }

    fn thin(&mut self, base: &str, len: usize, make: impl FnOnce() -> Option<Px>) -> Option<Px> {
        let ([now, was], name) = ([&mut self.stills, &mut self.was.0], format!("{base}|runs"));
        let room = now.values().flatten().map(|px| px.len()).sum::<usize>() + len <= ROOM;
        if [&*now, &*was].iter().any(|m| m.contains_key(base)) {
            return kept(now, was, base.into(), || None);
        }
        if let Some(open) = self.open.as_ref().filter(|o| o.0 == base) {
            return Some(open.1.clone());
        }
        let runs = now.get(&name).cloned().or_else(|| was.remove(&name)).flatten();
        let px = match &runs {
            Some(runs) => {
                let old = self.open.take().and_then(|o| Arc::try_unwrap(o.1).ok());
                let mut px = old.unwrap_or_default();
                px.resize(len, 0);
                Arc::new(unrolled(runs, px))
            }
            None => make()?,
        };
        let small = match room || px.len() != len {
            true => None,
            false => runs.or_else(|| rolled(&px).map(Arc::new)),
        };
        match small {
            Some(runs) => {
                now.insert(name, Some(runs));
                self.open = Some((base.into(), px.clone()));
            }
            None => drop(now.insert(base.into(), Some(px.clone()))),
        }
        Some(px)
    }

    fn copied(
        &mut self,
        tl: &Timeline,
        id: u32,
        spot: (u64, (usize, usize), u64, bool),
        files: &[[Option<Stamp>; 4]],
    ) -> Option<((Px, [usize; 4]), Trail)> {
        let kin = self.kin.entry(spot.0).or_insert_with(|| kin(tl, f64::from_bits(spot.0)));
        if let Some(like) = kin.marks.get(&id).and_then(|m| kin.like.get_mut(m)) {
            like.retain(|g| g.1 != id);
        }
        let mut found = None;
        self.copies.retain_mut(|(at, uses, raw, trail)| {
            if let Some(n) = uses.iter().position(|g| g.1 == id) {
                uses.remove(n);
                if *at == spot {
                    found = Some((raw.clone(), (files.to_vec(), trail.1, trail.2.clone(), trail.3.clone())));
                }
            }
            !uses.is_empty()
        });
        found
    }

    fn uses(&self, tl: &Timeline, id: u32, t: f64) -> Vec<(usize, u32)> {
        let Some(kin) = self.kin.get(&t.to_bits()) else {
            return vec![];
        };
        let like = kin.marks.get(&id).and_then(|m| kin.like.get(m));
        let near = like.into_iter().flatten().take(8);
        near.filter(|g| alike(tl, &kin.cast, id, g.1)).copied().collect()
    }

    fn hold(&mut self, copy: Copied) {
        self.copies.push(copy);
        while self.copies.iter().map(|c| c.2.0.len()).sum::<usize>() > self.most_held {
            let last = (0..self.copies.len()).max_by_key(|n| self.copies[*n].1[0].0);
            last.map(|n| self.copies.remove(n));
        }
    }

    fn carry(&mut self, (_, _, names, spots): &Trail) {
        for n in names {
            if let Some(px) = self.was.0.remove(n) {
                self.stills.insert(n.clone(), px);
            }
            if let Some(text) = self.was.1.remove(n) {
                self.texts.insert(n.clone(), text);
            }
        }
        for s in spots {
            if let Some(g) = self.groups[1].remove(s) {
                self.groups[0].insert(*s, g);
            }
        }
    }

    fn cover(&mut self, c: &Clip, tl: &Timeline, t: f64, (pw, ph): (usize, usize), k: f64, room: &mut usize) -> Vec<(usize, usize)> {
        let (t, w, h) = (held(c, t), pw as f64, ph as f64);
        let (i, large) = (nth(c, t, tl.fps as f64) as usize, |(tw, th, ..): (f64, f64, f64, f64)| {
            tw * th * 16. >= w * h
        });
        let bare = c.fx.is_empty() && c.grade.is_none() && c.matte.is_none() && c.depth.is_none() && c.blend != "multiply";
        let flat = matches!(c.kind, Kind::Rect | Kind::Star | Kind::Path) && bare && rgba(&c.color)[3] == 255;
        let still = || c.rotate.at(i) == 0. && grown(c, i as f64) == 1. && !drifts(c) && !plain(c);
        if !(*room > 0 && flat && alpha(c, t) * c.opacity.at(i) >= 1. && still() && large(place(c, (w, h), k))) {
            return vec![];
        }
        let Some((px, (sw, sh), _, cut)) = self.layer(c, t, tl, (w, h), k, 1., None) else {
            return vec![];
        };
        *room = room.saturating_sub(px.len());
        solid(&px, (sw, sh), seat(c, (w, h), (sw as f64, sh as f64), i as f64), cut, (pw, ph))
    }

    fn moved(
        &mut self,
        out: &mut [u8],
        c: &Clip,
        t: f64,
        tl: &Timeline,
        (pw, ph): (usize, usize),
        k: f64,
        i: usize,
        a: f64,
        snap: bool,
    ) -> [usize; 4] {
        let ((w, h), q, turn) = ((pw as f64, ph as f64), grown(c, i as f64), c.rotate.at(i));
        let (mul, sized) = (c.blend == "multiply", !matches!(c.scale, Val::Fixed(_)));
        let (skip, own) = (std::mem::take(&mut self.skip), std::mem::take(&mut self.own));
        let over = text::spill(c, k);
        let mid = |tw: usize, th: usize| {
            let (tw, th) = ((tw - 2 * over) as f64, (th - 2 * over) as f64);
            match snap {
                true => {
                    let (.., x, y) = place(c, (w, h), k);
                    (x + tw / 2., y + th / 2.)
                }
                false => seat(c, (w, h), (tw, th), i as f64),
            }
        };
        let key = || {
            format!(
                "{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{:?}{:?}",
                c.src,
                c.color,
                c.outline,
                text::half(c, k),
                c.font,
                c.face,
                c.background,
                c.align,
                c.wrap,
                c.size * c.scale.max() * k,
                c.grade,
                c.grade.as_ref().map(grade::files)
            )
        };
        if c.kind != Kind::Text || c.parts.is_empty() && c.shown == Val::Fixed(1.) {
            let small = self.live && c.kind != Kind::Group && c.fx.iter().any(|f| matches!(f, Fx::Blur(_)));
            let Some((px, (sw, sh), _, cut)) = self.layer(c, t, tl, (w, h), k, if small { q } else { 1. }, None) else {
                return [0; 4];
            };
            let (tw, th) = match small {
                true => {
                    let (tw, th, ..) = place(c, (w, h), k);
                    (tw as usize + 2 * over, th as usize + 2 * over)
                }
                false => (sw, sh),
            };
            let at = mid(tw, th);
            if drifts(c) {
                let key = format!("{}|fine", key());
                if let Some(text) = self.was.1.remove(&key) {
                    self.texts.insert(key.clone(), text);
                }
                let split = |v: f64| {
                    let v = (v * 256.).round() / 256.;
                    (v.floor(), v - v.floor())
                };
                let ((x, mx), (y, my)) = (split(at.0 - tw as f64 / 2.), split(at.1 - th as f64 / 2.));
                if mx + my > 0. {
                    let fine = kept(&mut self.texts, &mut self.was.1, key.clone(), || Arc::new(text::fine(c, k)));
                    if !fine.0.is_empty() {
                        let shows = |v: f64, n: f64, size: f64| {
                            let from = (-v).clamp(0., n);
                            (from as usize, ((size - v).clamp(from, n) - from) as usize)
                        };
                        let (sw, sh) = (tw + 1, th + 1);
                        let ((left, wide), (top, high)) = (shows(x, sw as f64, w), shows(y, sh as f64, h));
                        if wide * high == 0 {
                            return [0; 4];
                        }
                        let cut = [left, top, wide, high];
                        let spare = &mut self.spare;
                        let make = || Some(Arc::new(text::shifted(c, &fine, cut, [mx, my], reuse(spare, wide * high * 4))));
                        let name = format!("{key}|{mx}|{my}|{cut:?}");
                        let Some(px) = kept(&mut self.stills, &mut self.was.0, name, make) else {
                            return [0; 4];
                        };
                        let at = (x + sw as f64 / 2., y + sh as f64 / 2.);
                        return blit(out, (pw, ph), &px, (sw, sh), 1., 0., at, a, mul, cut);
                    }
                }
            }
            let q = q * tw as f64 / sw as f64;
            let small = shrunk(&mut self.small, &px, (cut[2], cut[3]), if sized { q } else { 1. });
            return under(out, (pw, ph), &px, (sw, sh), q, turn, at, a, mul, cut, &skip, &own, small);
        }
        if !c.fx.is_empty() {
            let mut own = vec![0; out.len()];
            let bare = Clip {
                fx: vec![],
                blend: String::new(),
                ..c.clone()
            };
            self.moved(&mut own, &bare, t, tl, (pw, ph), k, i, 1., false);
            let px = fx::paint(&fx::now(&c.fx, i), Arc::new(straight(own)), (pw, ph), k);
            return blit(out, (pw, ph), &px, (pw, ph), 1., 0., (w / 2., h / 2.), a, mul, [0, 0, pw, ph]);
        }
        let tint = |mut g: Glyph| {
            g.px = c
                .grade
                .as_ref()
                .map_or(g.px.clone(), |x| grade::paint(x, g.px, (g.w, g.h), [0, 0, g.w, g.h], vec![]));
            g
        };
        let laid = || {
            let (glyphs, tw, th) = text::letters(c, k);
            Arc::new((glyphs.into_iter().map(tint).collect(), tw, th))
        };
        let text = kept(&mut self.texts, &mut self.was.1, key(), laid);
        let (glyphs, tw, th) = &*text;
        let (mid, n) = (mid(*tw, *th), (c.shown.at(i) * c.src.chars().count() as f64).round() as usize);
        let mut held: Vec<_> = c
            .parts
            .iter()
            .enumerate()
            .flat_map(|(j, p)| (p.from..p.to).map(move |ch| (ch, p.to - p.from, j)))
            .collect();
        held.sort_unstable();
        let of = |ch: usize| {
            held[held.partition_point(|h| h.0 < ch)..]
                .iter()
                .take_while(move |h| h.0 == ch)
                .map(|h| h.2)
        };
        let mut boxes = vec![(usize::MAX, usize::MAX, 0, 0); c.parts.len()];
        for g in glyphs.iter().filter(|g| g.w > 0) {
            for j in of(g.i) {
                let b = boxes[j];
                boxes[j] = (b.0.min(g.x), b.1.min(g.y), b.2.max(g.x + g.w), b.3.max(g.y + g.h));
            }
        }
        let mut used = [0; 4];
        if !c.background.is_empty() {
            let (tw, th) = (tw - 2 * over, th - 2 * over);
            let flat = || {
                let plate = Arc::new(text::flat(&c.background, tw * th));
                Some(match &c.grade {
                    Some(g) => grade::paint(g, plate, (tw, th), [0, 0, tw, th], vec![]),
                    None => plate,
                })
            };
            let plate = kept(&mut self.stills, &mut self.was.0, format!("{}|plate", key()), flat).unwrap_or_default();
            let (cut, small) = (
                [0, 0, tw, th],
                shrunk(&mut self.small, &plate, (tw, th), if sized { q } else { 1. }),
            );
            used = under(out, (pw, ph), &plate, (tw, th), q, turn, mid, a, mul, cut, &[], &[], small);
        }
        let (rims, fills) = glyphs.split_at(if over > 0 { glyphs.len() / 2 } else { 0 });
        let (ink, seen) = (rgba(&c.outline)[3] as f64 / 255., |g: &&Glyph| g.i < n && g.w > 0);
        let fade = |g: &Glyph| (a * of(g.i).map(|j| c.parts[j].opacity.at(i)).product::<f64>()).min(1.);
        let same = rims.iter().find(seen).map(fade).filter(|v| v * ink < 1.);
        let same = same.filter(|v| rims.iter().filter(seen).all(|g| fade(g) == *v));
        let (mut sheet, mut drawn) = (vec![0; if same.is_some() { out.len() } else { 0 }], [0; 4]);
        for (low, half) in [(true, rims), (false, fills)] {
            for (nth, g) in half.iter().enumerate().filter(|(_, g)| seen(g)) {
                let mut at = (g.x as f64 + g.w as f64 / 2., g.y as f64 + g.h as f64 / 2.);
                let (mut ps, mut pr, mut dx, mut dy, mut grows) = (1., 0., 0., 0., sized);
                for j in of(g.i) {
                    let (p, b) = (&c.parts[j], boxes[j]);
                    let pc = ((b.0 + b.2) as f64 / 2., (b.1 + b.3) as f64 / 2.);
                    let v = spin((at.0 - pc.0, at.1 - pc.1), p.scale.at(i), p.rotate.at(i));
                    at = (pc.0 + v.0, pc.1 + v.1);
                    (ps, pr) = (ps * p.scale.at(i), pr + p.rotate.at(i));
                    (dx, dy) = (dx + p.x.at(i) * w, dy + p.y.at(i) * h);
                    grows |= !matches!(p.scale, Val::Fixed(_));
                }
                let u = spin((at.0 - *tw as f64 / 2., at.1 - *th as f64 / 2.), q, turn);
                let a = fade(g);
                let px = match low && a < 1. && same.is_none() {
                    true => Arc::new(text::behind(g, &fills[nth], a)),
                    false => g.px.clone(),
                };
                let (to, a, mul) = match same {
                    Some(_) => (&mut sheet[..], 1., false),
                    None => (&mut *out, if low { a * ink } else { a }, mul),
                };
                let small = shrunk(&mut self.small, &px, (g.w, g.h), if grows { q * ps } else { 1. });
                let spot = under(
                    to,
                    (pw, ph),
                    &px,
                    (g.w, g.h),
                    q * ps,
                    turn + pr,
                    (mid.0 + u.0 + dx, mid.1 + u.1 + dy),
                    a,
                    mul,
                    [0, 0, g.w, g.h],
                    &[],
                    &[],
                    small,
                );
                drawn = join(drawn, spot);
            }
            if low && same.is_some() && ink < 1. {
                let rows = &mut sheet[drawn[1] * pw * 4..drawn[3] * pw * 4];
                rows.iter_mut().for_each(|v| *v = (*v as f64 * ink).round() as u8);
            }
        }
        let [x0, y0, x1, y1] = drawn;
        if let Some(a) = same.filter(|_| x0 < x1 && y0 < y1) {
            let (px, part) = (straight(lift(&sheet, [0, 0, pw, ph], drawn)), [x0, y0, x1 - x0, y1 - y0]);
            blit(out, (pw, ph), &px, (pw, ph), 1., 0., (w / 2., h / 2.), a, mul, part);
        }
        join(used, drawn)
    }

    fn chart(&mut self, tl: &Timeline, (pw, ph): (usize, usize)) -> Option<Eye> {
        let look = self.look?;
        let e = match self.seen {
            Some((size, e)) if size == (pw, ph) => e,
            _ => eye(tl, &[], 0., 0., (pw as f64, ph as f64), Some(look)),
        };
        self.seen = Some(((pw, ph), e));
        Some(e)
    }

    fn scene(&mut self, out: &mut [u8], run: &[&Clip], tl: &Timeline, t: f64, (pw, ph): (usize, usize), k: f64) -> [usize; 4] {
        let (size, fps, mut flats, mut ghosts, mut shades) = ((pw as f64, ph as f64), tl.fps as f64, vec![], vec![], vec![]);
        let by = run.iter().map(|c| &c.dissolves[..]).find(|d| !d.is_empty()).unwrap_or_default();
        let (seen, pinhole) = (self.chart(tl, (pw, ph)), self.pinhole);
        let open = if pinhole { 0. } else { tl.shutter / 360. };
        let see = |ahead: f64| {
            seen.unwrap_or_else(|| match eye(tl, by, t, ahead, size, None) {
                e if pinhole => Eye { iris: 0., ..e },
                e => e,
            })
        };
        let later = |n: f64| seen.unwrap_or_else(|| eye(tl, by, t + n / fps, 0., size, None));
        let (front, ends) = (see(0.), [-open / 2., open / 2.].map(see));
        let (gap, least, most) = match (self.live, pw < tl.size.0 as usize) {
            (true, _) => (3., 2., 8.),
            (false, true) => (1.5, 4., 16.),
            (false, false) => (1.5, 4., 32.),
        };
        let times = || -> Vec<(f64, Eye)> {
            let drift: Vec<f64> = (0..5).map(|q| (q as f64 / 4. - 0.5) * open).collect();
            let mut shut: Vec<f64> = (least as usize..=most as usize)
                .flat_map(|n| (0..n).map(move |j| ((j as f64 + 0.5) / n as f64 - 0.5) * open))
                .filter(|s| !drift.contains(s))
                .collect();
            shut.sort_by(f64::total_cmp);
            shut.dedup();
            match open > 0. {
                true => drift.into_iter().chain(shut).map(|s| (s, see(s))).collect(),
                false => vec![(0., front)],
            }
        };
        let (mut eyes, mut stirred, mut late): (Option<Vec<(f64, Eye)>>, bool, Vec<_>) = (None, false, vec![]);
        for c in run {
            let at = held(c, t);
            let f = nth(c, at, fps);
            let i = f as usize;
            let a = (alpha(c, at) * c.opacity.at(i)).clamp(0., 1.);
            let baked = c.kind == Kind::Text && !(c.parts.is_empty() && c.shown == Val::Fixed(1.));
            if c.kind == Kind::Model {
                match self.film(c, at, tl, (pw, ph), k) {
                    Some((px, far, maps)) if a > 0. => {
                        let ([now, was], [deep, deeper], [ups, upper]) = (&mut self.mips, &mut self.depths, &mut self.ups);
                        let soft = front.iris > 0.;
                        let mips = kept(now, was, Arc::as_ptr(&px) as usize + soft as usize, || {
                            Arc::new(Mips::new(px, (pw, ph), [0, 0, pw, ph], [0; 4], soft))
                        });
                        let zoom = eye(tl, &c.dissolves, c.start, 0., size, None).zoom;
                        let keep = |f: &Fx| !matches!(f, Fx::Noise(..) | Fx::Fractal { .. } | Fx::Roughen { .. });
                        let grows: Vec<Fx> = fx::now(&c.fx, i).into_iter().filter(keep).collect();
                        let spread = fx::reach(&grows, k).unwrap_or(size.0 + size.1);
                        let depth = kept(deep, deeper, (Arc::as_ptr(&far) as usize, spread.to_bits()), || {
                            Arc::new(Depth::new(far, (pw, ph), zoom, spread))
                        });
                        let of = Arc::as_ptr(&depth) as usize;
                        if c.matte.is_none() {
                            shades.extend(maps.into_iter().filter_map(|(n, px)| {
                                let l = lights(tl, c).nth(n)?.0;
                                let up = match l.diffusion > 0. || soft {
                                    true => kept(ups, upper, Arc::as_ptr(&px) as usize, || (px.clone(), Arc::new(up(&px, SIDE)))).1,
                                    false => Arc::default(),
                                };
                                Some((*c, f, l, inked(&px, SIDE), px, of, up))
                            }));
                        }
                        flats.push((*c, f, a, baked, mips, (size.0, size.1, 0.), (1., 1.), Some(depth)));
                    }
                    Some(_) => {}
                    None => ghosts.push((*c, f, a)),
                }
                continue;
            }
            let kids = match c.kind == Kind::Group {
                true => inside(tl, c.id, at),
                false => vec![],
            };
            let ((tw, th, ..), warm) = (
                place(c, size, k),
                c.kind == Kind::Video || kids.iter().any(|m| matches!(m.kind, Kind::Video | Kind::Model)),
            );
            let over = |k: f64| if baked { 0. } else { text::spill(c, k) as f64 };
            let (tw, th) = (tw + 2. * over(k), th + 2. * over(k));
            let slim = (c.kind == Kind::Path).then(|| {
                let [x0, y0, x1, y1] = shape::bounds(c).map(Val::Fixed);
                Clip {
                    points: vec![(x0, y0), (x1, y1)],
                    curve: false,
                    ..(*c).clone()
                }
            });
            let slim = slim.as_ref().unwrap_or(c);
            let turn = |s: f64| pasted(slim, f + s, size, (tw, th, over(k)), baked);
            if c.kind == Kind::Image {
                let name = format!("{}|{}x{}", c.src, tw as usize, th as usize);
                self.stills.extend(self.was.0.remove_entry(&name));
            }
            let hidden = !warm
                && (a <= 0.
                    || c.casts.is_empty() && {
                        let mut all = |f: &dyn Fn(&(f64, Eye)) -> bool| f(&(0., front)) && eyes.get_or_insert_with(&times).iter().all(f);
                        let span = if baked { size } else { (tw, th) };
                        let off = || plane(&turn(0.), &front, (pw + 32, ph + 32), span).is_none_or(|(_, p)| p[0] == p[1] || p[2] == p[3]);
                        let still = open == 0. || unmoved(c, i.saturating_sub(1), i + 1);
                        inky(c) && still && off() && all(&|(_, e)| *e == front)
                            || all(&|(s, e)| ahead(&mul(&e.view, &turn(*s)), e, size, 4.) == 0)
                    });
            let (left, whole) = self.lately[1].get(&c.id).copied().unwrap_or_default();
            if hidden && left == 0 {
                if a > 0. {
                    let sheet = |(s, e): &(f64, Eye)| {
                        let span = if baked { size } else { (tw, th) };
                        plane(&turn(*s), e, (pw, ph), span).filter(|(_, p)| p[0] < p[1] && p[2] < p[3])
                    };
                    let sheets: Vec<_> = eyes.get_or_insert_with(&times).iter().take(5).map(sheet).collect();
                    stirred |= sheets.iter().any(|p| *p != sheets[0]);
                }
                continue;
            }
            self.lately[0].insert(c.id, (if hidden { left - 1 } else { 30 }, whole));
            let got = if baked {
                let mut own = vec![0; pw * ph * 4];
                let bare = Clip {
                    depth: None,
                    rig: vec![],
                    blend: String::new(),
                    ..(*c).clone()
                };
                self.moved(&mut own, &bare, at, tl, (pw, ph), k, i, 1., false);
                Some((Arc::new(straight(own)), (pw, ph), [0, 0, pw, ph], (tw, th, 0.), (1., 1.), [0; 4]))
            } else {
                let seen = [(0., &front), (-open / 2., &ends[0]), (open / 2., &ends[1])]
                    .map(|(a, e)| (pasted(c, f + a, size, (tw, th, over(k)), false), e));
                let grain = |m: &Clip| m.fx.iter().any(|f| matches!(f, Fx::Noise(..) | Fx::Fractal { .. }));
                let small = c.kind == Kind::Group
                    && c.casts.is_empty()
                    && !grain(c)
                    && kids.iter().all(|m| !matches!(m.kind, Kind::Video | Kind::Model) && !grain(m));
                let most = match c.kind == Kind::Image && c.w > 0 && c.h > 0 && !grain(c) {
                    true => ((c.w as f64).max(size.0) / tw).min((c.h as f64).max(size.1) / th),
                    false => f64::INFINITY,
                };
                let fine = sharp(&seen, (tw, th), (inky(c), c.projected() || small, c.projected())).min(most);
                let fill = fine < 1. && matches!(c.kind, Kind::Rect | Kind::Line | Kind::Image | Kind::Color);
                let (fit, near) = ((size.0 * fine, size.1 * fine), tw * th * fine * fine / (size.0 * size.1));
                let full = || {
                    let ((w, h, ..), over) = (place(c, fit, k * fine), 2 * text::spill(c, k * fine));
                    (w as usize + over, h as usize + over)
                };
                let shape = matches!(c.kind, Kind::Rect | Kind::Line | Kind::Path | Kind::Star) && c.fx.is_empty();
                let even = c.grade.as_ref().is_none_or(|g| g.vignette.is_none());
                let hole = (shape && even && near > 1.).then(|| shape::hole(c, full(), k * fine)).flatten();
                let cut = shape && hole.is_none() && near > 8. && c.casts.is_empty() && front.iris == 0.;
                let sees = |n: f64| {
                    let e = later(n);
                    (mul(&e.view, &turn(n)), e.zoom)
                };
                let view = cut
                    .then(|| {
                        let poses: Vec<_> = eyes.get_or_insert_with(&times).iter().map(|(s, e)| (turn(*s), e)).collect();
                        let faced = poses.iter().all(|(m, e)| ahead(&mul(&e.view, m), e, size, 16.) == 4);
                        faced.then(|| window(&poses, (tw, th), size))
                    })
                    .flatten()
                    .filter(|v| {
                        !whole
                            && (v.is_none()
                                || (-30..31)
                                    .map(f64::from)
                                    .filter(|n| live(c, t + n / fps))
                                    .all(|n| sees(n) == sees(0.)))
                    });
                if cut && view.is_none() {
                    self.lately[0].entry(c.id).and_modify(|l| l.1 = true);
                }
                let some = match view {
                    Some(v) => v.map(|v| (within(v, full()), [0; 4])),
                    None => hole.map(|h| ([0, 0, full().0 - h[2], full().1 - h[3]], h)),
                };
                let waits = some.is_none() && view.is_none() && a > 0. && inky(c) && c.casts.is_empty() && c.matte.is_none();
                let got = match waits || view == Some(None) {
                    true => Some(full())
                        .filter(|s| s.0 * s.1 > 0)
                        .map(|s| (Arc::new(vec![]), s, (0, 0), [0; 4])),
                    false => self.layer(c, at, tl, fit, k * fine, 1., some),
                };
                if waits && got.is_some() {
                    late.push((flats.len(), at, fit, k * fine, left));
                }
                let hole = hole.unwrap_or([0; 4]);
                got.map(|(px, s, _, cut)| match fill {
                    true => (px, s, cut, (tw, th, 0.), (s.0 as f64 / tw, s.1 as f64 / th), hole),
                    false => {
                        let tile = (s.0 as f64 / fine, s.1 as f64 / fine, over(k * fine) / fine);
                        (px, s, cut, tile, (fine, fine), hole)
                    }
                })
            };
            if let Some((px, s, cut, tile, fine, hole)) = got
                && a > 0.
            {
                let [now, was] = &mut self.mips;
                let mips = match px.is_empty() {
                    true => Arc::new(Mips::new(px, s, cut, hole, false)),
                    false => kept(now, was, Arc::as_ptr(&px) as usize, || Arc::new(Mips::new(px, s, cut, hole, true))),
                };
                flats.push((*c, f, a, baked, mips, tile, fine, None));
            }
        }
        let (mut mask, mut last): (Mask, [Option<Px>; 2]) = Default::default();
        let ahead: Vec<f64> = (0..5).map(|q| (q as f64 / 4. - 0.5) * open).collect();
        let to = |m: &Flat, (u, v): (f64, f64)| {
            let p = m.map(|r| r[0] * u + r[1] * v + r[2]);
            (p[2] > 0.).then(|| (p[0] / p[2], p[1] / p[2]))
        };
        let mut cuts: Vec<Option<Cut>> = (flats.iter())
            .map(|(c, i, _, baked, mips, tile, fine, depth)| {
                let (id, how) = c.matte.as_ref()?;
                let ((w, h), how) = (mips.size(), (how.starts_with("luma"), how.ends_with("Inverted")));
                let lay = |a: f64| {
                    let world = pasted(c, i + a, size, *tile, *baked).map(|r| [r[0] / fine.0, r[1] / fine.1, r[2], r[3]]);
                    plane(&world, &see(a), (pw, ph), (w, h)).and_then(|(back, _)| Some((back, flip(&back)?)))
                };
                let base = lay(0.);
                let ride = |a: f64, s: (f64, f64)| match depth {
                    Some(_) => Some(s),
                    None => to(&lay(a)?.1, to(&base?.0, s)?),
                };
                let fits = |a: f64, s: Option<(f64, f64)>, p: Option<(f64, f64)>| {
                    matches!((s.and_then(|s| ride(a, s)), p), (Some(r), Some(p)) if (r.0 - p.0).hypot(r.1 - p.1) < 1e-3)
                };
                let rides = |m: &&Clip| match m.depth {
                    None => [(0., 0.), (w, 0.), (0., h), (w, h)].iter().all(|&u| {
                        let s = base.and_then(|b| to(&b.1, u));
                        depth.is_some() || ahead.iter().all(|&a| fits(a, s, s))
                    }),
                    Some(_) => {
                        let ((tw, th, ..), j) = (place(m, size, k), nth(m, held(m, t), fps));
                        let side = |a: f64| plane(&pose(m, j + a, size, (tw, th), false), &see(a), (pw, ph), (tw, th)).and_then(|p| flip(&p.0));
                        let at = |a: f64, u: (f64, f64)| to(&side(a)?, u);
                        [(0., 0.), (tw, 0.), (0., th), (tw, th)].iter().all(|&u| ahead.iter().all(|&a| fits(a, at(0., u), at(a, u))))
                    }
                };
                let onto = match depth {
                    _ if front.iris == 0. || w * h == 0. => None,
                    Some(d) => (d.blur(&front) > 1.).then_some([[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]]),
                    None => base.map(|b| b.1).filter(|m| {
                        [(0., 0.), (w, 0.), (0., h), (w, h)].iter().any(|&(u, v)| {
                            let z = m[2][0] * u + m[2][1] * v + m[2][2];
                            z <= front.near() || front.soft(z) > 1.
                        })
                    }),
                }
                .filter(|_| open == 0. || inside(tl, *id, t).iter().all(rides));
                if self.pinhole != (pinhole || onto.is_some()) {
                    (self.pinhole, mask.1) = (pinhole || onto.is_some(), vec![]);
                }
                if self.matte(&mut mask, tl, t, (pw, ph), k, *id) {
                    last = Default::default();
                }
                let last = last[how.0 as usize].get_or_insert_with(|| Arc::new(keyed(&mask.1, pw, mask.2, how.0)));
                let [x0, y0, x1, y1] = mask.2;
                let at = |x: f64, y: f64| match x >= x0 as f64 && y >= y0 as f64 && x < x1 as f64 && y < y1 as f64 {
                    true => shown(last, (y as usize - y0) * (x1 - x0) + x as usize - x0, how),
                    false => shows(&[0; 4], how),
                };
                let blend = |(x, y): (f64, f64)| {
                    let (gx, gy) = (x - 0.5, y - 0.5);
                    let ((ix, iy), (fx, fy)) = ((gx.floor(), gy.floor()), (gx - gx.floor(), gy - gy.floor()));
                    (at(ix, iy) * (1. - fx) + at(ix + 1., iy) * fx) * (1. - fy)
                        + (at(ix, iy + 1.) * (1. - fx) + at(ix + 1., iy + 1.) * fx) * fy
                };
                let soft = onto.map(|m| {
                    let mut seal = DefaultHasher::new();
                    (Arc::as_ptr(mips), &last[..], mask.2, how, m.map(|r| r.map(f64::to_bits))).hash(&mut seal);
                    let [now, was] = &mut self.carved;
                    let back = base.filter(|_| depth.is_none()).map_or(m, |b| b.0);
                    let ends = [x0 as f64 - 1., x1 as f64 + 1.].map(|x| [y0 as f64 - 1., y1 as f64 + 1.].map(|y| to(&back, (x, y))));
                    let part = match ends {
                        [[Some(a), Some(b)], [Some(c), Some(d)]] if !how.1 => {
                            let all = [a, b, c, d];
                            let low = |f: fn(&(f64, f64)) -> f64, n: f64| (all.iter().map(f).fold(n, f64::min) - 1.).max(0.) as usize;
                            let top = |f: fn(&(f64, f64)) -> f64, n: f64| (all.iter().map(f).fold(0., f64::max) + 1.).ceil().min(n) as usize;
                            let (left, up) = (low(|p| p.0, w - 1.), low(|p| p.1, h - 1.));
                            [left, up, top(|p| p.0, w).max(left + 1) - left, top(|p| p.1, h).max(up + 1) - up]
                        }
                        _ => [0, 0, w as usize, h as usize],
                    };
                    kept(now, was, seal.finish(), || {
                        (mips.clone(), Arc::new(mips.cut(part, |u, v| blend(to(&m, (u, v)).unwrap_or((-1., -1.))))))
                    })
                    .1
                });
                Some((last.clone(), mask.2, how, soft))
            })
            .collect();
        self.pinhole = pinhole;
        for (f, cut) in flats.iter_mut().zip(&mut cuts) {
            if let Some(m) = cut.as_ref().and_then(|c| c.3.clone()) {
                (f.4, *cut) = (m, None);
            }
        }
        if !mask.1.is_empty() {
            wipe(&mut mask.1, pw, mask.2);
            self.blank.push(mask.1);
        }
        let lamp = |l: &Clip, e: &Eye, ahead: f64| {
            let m = mul(&e.view, &pose(l, nth(l, t, fps) + ahead, size, (0., 0.), false));
            let (long, back) = ((0..3).map(|r| m[r][2].powi(2)).sum::<f64>().sqrt().max(1e-9), inverse(&e.view));
            let maps = shades.iter().filter(|s| ptr::eq(s.2, l)).map(|(c, i, _, span, px, of, up)| {
                let (to, ends) = lit(tl, c, l, (*i, 0.), size);
                Map {
                    px: px.clone(),
                    up: up.clone(),
                    n: SIDE,
                    of: *of,
                    span: *span,
                    to: mul(&to, &back),
                    lens: match l.lamp == "parallel" {
                        true => Lens::Flat(ends[0], ends[1], ends[2]),
                        false => Lens::Cone(ends[0], k),
                    },
                }
            });
            Lamp {
                at: (l.lamp != "parallel").then(|| [m[0][3], m[1][3], m[2][3]]),
                way: [0, 1, 2].map(|r| -m[r][2] / long),
                dark: l.darkness,
                glow: [2, 1, 0].map(|i| (rgba(&l.color)[i] as f64 / 255.).powf(2.2) * l.power),
                soft: l.diffusion * k,
                cone: (l.lamp == "spot").then(|| {
                    let inner = if l.inner > 0. { l.inner.min(l.size) } else { l.size * 0.8 };
                    let edge = (l.size.to_radians() / 2.).cos();
                    (edge, (inner.to_radians() / 2.).cos().max(edge + 1e-4))
                }),
                maps: maps.collect(),
            }
        };
        let shining = |l: &&Clip| l.kind == Kind::Light && l.shadow && l.lamp != "point" && sees(l, by, t) && self.look.is_none();
        let sheet = |ahead: f64, e: &Eye, ((c, i, a, baked, mips, tile, fine, depth), cut): (&'_ Flat3, &Option<Cut>)| {
            let world = pasted(c, i + ahead, size, *tile, *baked).map(|r| [r[0] / fine.0, r[1] / fine.1, r[2], r[3]]);
            let (back, span) = match depth {
                Some(d) => ([[0.; 3]; 3], d.span(e)?),
                None => plane(&world, e, (pw, ph), mips.size())?,
            };
            let span = match cut {
                Some((_, b, (_, false), _)) => [span[0].max(b[0]), span[1].min(b[2]), span[2].max(b[1]), span[3].min(b[3])],
                _ => span,
            };
            let seen = c.casts != "only" && span[0] < span[1] && span[2] < span[3];
            let casts = !c.casts.is_empty() && c.matte.is_none();
            (seen || casts).then_some((back, if seen { span } else { [0; 4] }, *a, c.blend == "multiply"))
        };
        let shot = |ahead: f64| {
            let e = see(ahead);
            let lamps: Vec<Lamp> = tl.clips.iter().filter(shining).map(|l| lamp(l, &e, ahead)).collect();
            (flats.iter().zip(&cuts).map(|f| sheet(ahead, &e, f)).collect::<Vec<_>>(), e, lamps)
        };
        let poses: Vec<_> = ahead.iter().map(|a| shot(*a)).collect();
        let plain = !self.live && poses.iter().all(|(_, e, lamps)| e.iris == 0. && lamps.is_empty());
        let cam = tl.clips.iter().rev().find(|c| c.kind == Kind::Camera && sees(c, by, t));
        let roam = cam.filter(|_| seen.is_none()).map_or(vec![], |c| leaps(c, nth(c, t, fps), open));
        fn laid<'a>(
            flats: &'a [Flat3],
            cuts: &'a [Option<Cut>],
            (j, s, part): (usize, Option<(Flat, [usize; 4], f64, bool)>, Option<(usize, usize, [f64; 3])>),
        ) -> Option<Sheet<'a>> {
            let ((back, span, alpha, mul), f) = (s?, &flats[j]);
            Some(Sheet {
                mips: &f.4,
                depth: f.7.as_deref(),
                casts: !f.0.casts.is_empty() && f.0.matte.is_none(),
                takes: match f.0.accepts.as_str() {
                    "off" => 0,
                    "only" => 2,
                    _ => 1,
                },
                back,
                span,
                alpha,
                mul,
                cut: cuts[j].as_ref().map(|(px, b, how, _)| (&px[..], *b, *how)),
                nth: j,
                part,
            })
        }
        let dim = |j: usize| poses.iter().all(|s| s.0[j].is_none_or(|f| f.1 == [0; 4]));
        let lurks = (0..flats.len()).any(|j| dim(j) && poses.iter().any(|s| s.0[j].is_some()));
        let rest = !stirred && poses.iter().all(|s| s.0 == poses[0].0);
        let mut reach = vec![false; flats.len()];
        for (found, e, lamps) in poses.iter().filter(|_| lurks && !rest) {
            let sheets: Vec<Sheet> = found
                .iter()
                .enumerate()
                .filter_map(|(j, s)| laid(&flats, &cuts, (j, *s, None)))
                .collect();
            for (_, _, falls, _) in lamps.iter().map(|l| l.sheds(&sheets, e, (size.0 / 2., size.1 / 2.))) {
                for (_, kept) in falls.iter().enumerate().filter(|f| sheets[f.0].span != [0; 4]) {
                    match kept {
                        Some(kept) => kept.iter().for_each(|k| reach[sheets[k.0].nth] = true),
                        None => reach.fill(true),
                    }
                }
            }
        }
        let asks: Vec<(f64, bool, usize)> = (0..flats.len())
            .map(|j| {
                if rest {
                    return (least, false, 0);
                }
                let hops = [leaps(flats[j].0, flats[j].1, open), roam.clone()].concat();
                let at = |a: f64| (a, sheet(a, &see(a), (&flats[j], &cuts[j])).map(|f| f.0));
                let mut path: Vec<_> = ahead.iter().zip(&poses).map(|(a, s)| (*a, s.0[j].map(|f| f.0))).collect();
                path.extend(hops.iter().flat_map(|h| [h - 1e-6, h + 1e-6]).map(at));
                let near = (reach[j] || !dim(j)).then(|| travel(&mut path, &hops, size, plain.then(|| flats[j].4.size())));
                let (across, own) = near.flatten().unwrap_or((0., None));
                let (asked, spans) = (
                    (across / gap).ceil().clamp(least, most),
                    poses.iter().filter_map(|s| Some(s.0[j]?.1)),
                );
                let big = spans.map(|s| (s[1] - s[0]) * (s[3] - s[2])).max().unwrap_or(0);
                (
                    own.map_or(asked, |own| asked.min((own * 2.).ceil().max(8.))),
                    big * 64 < pw * ph && flats[j].0.casts.is_empty() && flats[j].7.is_none() && cuts[j].is_none(),
                    big,
                )
            })
            .collect();
        let rests = |c: &Clip, i: f64, tile: (f64, f64, f64), baked: bool| {
            pasted(c, i - open / 2., size, tile, baked) == pasted(c, i + open / 2., size, tile, baked)
        };
        let cover = |small: bool| asks.iter().filter(|a| a.1 == small).map(|a| a.2).sum::<usize>();
        let apart = poses.iter().all(|s| s.1.iris == 0.)
            && cover(false) > cover(true)
            && (0..flats.len()).any(|j| !asks[j].1 && poses.iter().any(|s| s.0[j] != poses[0].0[j]))
            && flats.iter().all(|f| f.0.casts.is_empty() || rests(f.0, f.1, f.5, f.3))
            && tl
                .clips
                .iter()
                .filter(shining)
                .all(|l| rests(l, nth(l, t, fps), (0., 0., 0.), false));
        let needs = asks.iter().fold(least, |n, a| n.max(a.0));
        let shots = match (rest, apart) {
            (true, _) => 1,
            (false, true) => asks.iter().filter(|a| !a.1).fold(least, |n, a| n.max(a.0)) as usize,
            (false, false) => needs as usize,
        };
        let finer = match shots {
            1 => 1,
            _ => ((needs / shots as f64).ceil() as usize)
                .next_power_of_two()
                .min(1 << (most as usize / shots).max(1).ilog2()),
        };
        let between = |g: usize| ((g as f64 + 0.5) / (shots * finer) as f64 - 0.5) * open;
        let eyes: Vec<Eye> = (0..if finer > 1 { shots * finer } else { 0 }).map(|g| see(between(g))).collect();
        let all: Vec<_> = (0..shots).map(|n| shot(((n as f64 + 0.5) / shots as f64 - 0.5) * open)).collect();
        for (j, at, fit, k, left) in late {
            let (c, size) = (flats[j].0, flats[j].4.size());
            let read = (all.iter()).any(|s| s.0[j].is_some_and(|(back, span, ..)| s.1.iris > 0. || !unread(&back, span, size)));
            if !read {
                self.lately[0].entry(c.id).and_modify(|l| l.0 = left.saturating_sub(1));
            }
            if let Some((px, s, _, cut)) = (read || left > 0).then(|| self.layer(c, at, tl, fit, k, 1., None)).flatten() {
                let [now, was] = &mut self.mips;
                flats[j].4 = kept(now, was, Arc::as_ptr(&px) as usize, || {
                    Arc::new(Mips::new(px, s, cut, [0; 4], true))
                });
            }
        }
        let taps = match (self.live, shots > 1) {
            (true, _) => (6 / shots).max(1),
            (false, true) => 4,
            (false, false) => 12,
        };
        let lean = self.live && shots > 1;
        self.rough |= self.live && (shots > 1 || front.iris > 0.);
        let fixed = |j: usize| all.iter().all(|s| s.0[j] == all[0].0[j]);
        let dark = all.iter().all(|s| s.2.is_empty());
        let lone = |(_, e, lamps): &(_, Eye, Vec<Lamp>)| {
            *e == all[0].1 && lamps.iter().zip(&all[0].2).all(|(a, b)| (a.at, a.way) == (b.at, b.way))
        };
        let lit = shots > 1 && all.iter().all(lone) && (0..flats.len()).all(|j| flats[j].0.casts.is_empty() || fixed(j));
        let calm = all.iter().all(|s| s.1.iris == 0.) && (dark || lit);
        let still: Vec<bool> = (0..flats.len())
            .map(|j| calm && fixed(j) && (dark || flats[j].7.is_none()))
            .collect();
        let area = |keep: bool| {
            let held = all[0].0.iter().zip(&still).filter(|f| *f.1 == keep);
            held.filter_map(|f| Some(f.0.as_ref()?.1))
                .map(|s| (s[1] - s[0]) * (s[3] - s[2]))
                .sum::<usize>()
        };
        let still = if area(true) * 16 < area(false) {
            vec![false; flats.len()]
        } else {
            still
        };
        let quiet: Vec<Sheet> = (all[0].0.iter().enumerate())
            .filter(|f| still[f.0])
            .filter_map(|(j, s)| laid(&flats, &cuts, (j, *s, None)))
            .collect();
        let spans = all
            .iter()
            .flat_map(|s| &s.0)
            .filter_map(|f| Some(f.as_ref()?.1))
            .map(|s| [s[0], s[2], s[1], s[3]]);
        let used = spans.fold([0; 4], join);
        let (all, mid, halt): (Vec<_>, _, _) = (
            all.iter()
                .enumerate()
                .map(|(k, (found, e, lamps))| {
                    let loose = found.iter().enumerate().flat_map(|(j, s)| {
                        let (n, whole) = match still[j] {
                            true => ((!dark && !flats[j].0.casts.is_empty()) as usize, s.map(|s| (s.0, [0; 4], s.2, s.3))),
                            false => (if asks[j].1 { finer } else { 1 }, *s),
                        };
                        let (f, eyes, flats, cuts, sheet, between) = ((&flats[j], &cuts[j]), &eyes, &flats, &cuts, &sheet, &between);
                        (0..n).filter_map(move |i| match n {
                            1 => laid(flats, cuts, (j, whole, None)),
                            _ => {
                                let sub = sheet(between(k * n + i), &eyes[k * n + i], f)?;
                                laid(flats, cuts, (j, Some(sub), Some((i, n, whole.map_or(sub.0, |w| w.0)[2]))))
                            }
                        })
                    });
                    (loose.collect::<Vec<_>>(), e, lamps)
                })
                .collect(),
            (size.0 / 2., size.1 / 2.),
            self.halt.clone(),
        );
        let own = all.iter().flat_map(|s| &s.0).filter(|s| s.part.is_some());
        let whole = finer == 1;
        let mut used = own.map(|s| [s.span[0], s.span[2], s.span[1], s.span[3]]).fold(used, join);
        let hush: Vec<Sheds> = all[0].2.iter().map(|l| l.sheds(&quiet, all[0].1, mid)).collect();
        let calm: Shot = (&quiet, all[0].2, &hush, all[0].1);
        let pairs: Vec<_> = all
            .iter()
            .flat_map(|(sheets, e, lamps)| lamps.iter().map(move |l| (sheets, e, l)))
            .collect();
        let mut flat: Vec<Option<Sheds>> = pairs.iter().map(|_| None).collect();
        spread(&mut flat, 1, |from, part| {
            for (s, (sheets, e, l)) in part.iter_mut().zip(&pairs[from..]) {
                *s = Some(l.sheds(sheets, e, mid));
            }
        });
        let mut flat = flat.into_iter().flatten();
        let sheds: Vec<Vec<Sheds>> = all.iter().map(|s| flat.by_ref().take(s.2.len()).collect()).collect();
        let shots: Vec<Shot> = all
            .iter()
            .zip(&sheds)
            .map(|((sheets, e, lamps), sheds)| (&sheets[..], &lamps[..], &sheds[..], *e))
            .collect();
        spread(&mut out[used[1] * pw * 4..used[3] * pw * 4], pw * 4, |from, rows| {
            let at = (used[1] + from / (pw * 4), pw);
            match whole {
                true => cast::<false>(rows, at, &calm, &shots, mid, (taps, lean), &halt),
                false => cast::<true>(rows, at, &calm, &shots, mid, (taps, lean), &halt),
            }
        });
        for (c, i, a) in ghosts {
            let (m, zoom) = view(tl, c, (i, 0.), size, seen);
            let seen = |(x, y): (f64, f64)| {
                let p = m.map(|r| r[0] * x + r[1] * y + r[3]);
                (p[2] > zoom / 64.).then(|| (zoom * p[0] / p[2] + size.0 / 2., zoom * p[1] / p[2] + size.1 / 2.))
            };
            let metre = [(-0.5, -0.5), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)].into_iter().map(seen);
            if let Some(line) = metre.collect::<Option<Vec<_>>>().filter(|_| a > 0.) {
                trace(out, (pw, ph), line, [200, 200, 200]);
                used = [0, 0, pw, ph];
            }
        }
        used
    }

    fn film(&mut self, c: &Clip, t: f64, tl: &Timeline, size: (usize, usize), k: f64) -> Option<(Px, Px, Vec<(usize, Px)>)> {
        let (None, Film::Ready(file)) = (self.look, look(tl, c, t, self.wait, false)) else {
            return None;
        };
        let name = |f: &Path| f.to_string_lossy().into_owned();
        let maps: Vec<usize> = lights(tl, c).enumerate().filter(|l| l.1.1).map(|l| l.0).collect();
        let sides = maps.iter().map(|n| (name(&shade(&file, *n)), (SIDE, SIDE)));
        let sides: Vec<(String, (usize, usize))> = [(name(&deep(&file)), size)].into_iter().chain(sides).collect();
        self.filmed.extend(sides.iter().map(|s| s.0.clone()).chain([name(&file)]));
        let fps = tl.fps as f64;
        let (first, lead) = (crate::place::opens(c, fps), (c.handles.0 * fps).round());
        let t = (first + passed(c, t, fps)) / fps;
        let mut flat = Clip {
            kind: Kind::Video,
            src: name(&file),
            start: (first - lead) / fps,
            step: 0.,
            handles: (lead / fps, c.handles.1),
            w: 0,
            h: 0,
            src_in: 0.,
            speed: 1.,
            scale: Val::Fixed(1.),
            pos: (None, None),
            ..c.clone()
        };
        let mut open = self.opened(&flat, t, tl, size, k);
        for (src, size) in &sides {
            flat.src = src.clone();
            open &= self.opened(&flat, t, tl, *size, k);
        }
        self.rough |= !open;
        open.then_some(())?;
        flat.src = name(&file);
        let (_, i, rate) = Self::cell(&flat, t, tl.fps, (size.0, size.1, [0, 0, size.0, size.1]), false);
        let px = self.layer(&flat, t, tl, (size.0 as f64, size.1 as f64), k, 1., None)?.0;
        let mut read =
            |(src, (w, h)): &(String, (usize, usize))| self.video((src.clone(), *w, *h, [0, 0, *w, *h]), i, rate, self.back, None);
        let far = read(&sides[0])?;
        let shades = maps.iter().zip(&sides[1..]).map(|(n, side)| Some((*n, read(side)?)));
        Some((px, far, shades.collect::<Option<_>>()?))
    }

    fn draw(&mut self, out: &mut [u8], tl: &Timeline, t: f64, (pw, ph): (usize, usize), k: f64, (into, sides, ride): Set) -> [usize; 4] {
        let rides = |c: &Clip| ride.iter().any(|r| ptr::eq(*r, c));
        let side = |c: &Clip, n: usize| mixes(c, t).nth(n).filter(|_| !rides(c));
        let sided = |c: &&Clip| rides(c) || mixes(c, t).map(|m| (m.0, m.1)).take(sides.len()).eq(sides.iter().copied());
        let drawn = |c: &&Clip| c.into == into && c.scale.max() > 0. && (c.kind != Kind::Text || c.size > 0.);
        let on = tl.clips.iter().filter(|c| c.video && live(c, t));
        let (all, mut deep): (Vec<&Clip>, _) = (on.filter(drawn).filter(sided).collect(), 0);
        let mixed = !sides.is_empty() || all.iter().any(|c| side(c, 0).is_some());
        let (mut used, mut own, mut mask): (_, (Vec<u8>, _), Mask) = ([0; 4], Default::default(), Default::default());
        let (size, poses) = (
            (pw, ph, k.to_bits()),
            match into == 0 && self.look.is_none() && !mixed {
                true => all.iter().map_while(|c| rests(tl, c, t)).collect(),
                false => vec![],
            },
        );
        let (still, inside) = (poses.len(), |id: u32| {
            tl.clips.iter().filter(move |m| m.into == id && m.video && live(m, t))
        });
        let cast: Vec<&Clip> = all[..still]
            .iter()
            .flat_map(|c| {
                [*c].into_iter()
                    .chain(inside(c.id).take(if c.kind == Kind::Group { usize::MAX } else { 0 }))
            })
            .collect();
        let files: Vec<_> = cast.iter().map(|c| dated(c)).collect();
        if into == 0
            && !mixed
            && let Some(b) = self.backdrop.take()
            && b.1 == size
            && b.0.iter().eq(cast.iter().copied())
            && b.3.0 == files
            && b.4 == poses
        {
            out.copy_from_slice(&b.2);
            self.carry(&b.3);
            (deep, self.backdrop) = (still, Some(b));
        }
        let (mut over, mut runs, mut top, mut room) = (vec![vec![]; all.len()], vec![vec![]; all.len()], vec![], 1 << 27);
        for j in (if self.look.is_none() && !mixed { still } else { all.len() }..all.len()).rev() {
            over[j].clone_from(&top);
            runs[j] = self.cover(all[j], tl, t, (pw, ph), k, &mut room);
            wider(&mut top, &runs[j]);
        }
        for (j, c) in all.iter().enumerate() {
            if j < deep || self.look.is_some() && c.depth.is_none() {
                continue;
            }
            let run = j + all[j..].iter().take_while(|c| c.depth.is_some()).count();
            if let Some((id, ..)) = all[j..run.max(j + 1)].iter().find_map(|c| side(c, sides.len())) {
                let space = |i: usize| all[i].depth.is_some() && all[i - 1].depth.is_some();
                let joins = |i: &usize| side(all[*i], sides.len()).map_or(space(*i), |m| m.0 == id);
                deep = j + 1 + (j + 1..all.len()).take_while(joins).count();
                let along: Vec<&Clip> = all[j..deep].iter().filter(|m| side(m, sides.len()).is_none()).copied().collect();
                let weigh = |incoming: bool| {
                    all[j..deep]
                        .iter()
                        .filter_map(|m| side(m, sides.len()))
                        .find(|m| m.1 == incoming)
                        .map(|m| m.2)
                };
                let parts = [false, true].map(|incoming| {
                    let other = || weigh(!incoming).filter(|_| !along.is_empty()).map(|k| 1. - k);
                    weigh(incoming).or_else(other).map(|weight| {
                        let whole = all[j..deep]
                            .iter()
                            .any(|c| c.blend == "multiply" && side(c, sides.len()).is_some_and(|m| m.1 == incoming));
                        let (mut px, set) = (reuse(&mut self.blank, out.len()), [sides, &[(id, incoming)]].concat());
                        if whole {
                            px.copy_from_slice(out);
                        }
                        let dirty = self.draw(&mut px, tl, t, (pw, ph), k, (into, &set, &along));
                        (px, dirty, weight, whole)
                    })
                });
                used = join(used, blend(out, pw, &parts));
                for (mut px, dirty, ..) in parts.into_iter().flatten().filter(|p| !p.3) {
                    wipe(&mut px, pw, dirty);
                    self.blank.push(px);
                }
                continue;
            }
            if c.depth.is_some() {
                deep = run;
                used = join(used, self.scene(out, &all[j..deep], tl, t, (pw, ph), k));
                continue;
            }
            let Some((id, how)) = &c.matte else {
                if !over[j].is_empty() && !plain(c) {
                    self.skip = std::mem::take(&mut over[j]);
                }
                self.own = std::mem::take(&mut runs[j]);
                used = join(used, self.one(out, c, tl, t, (pw, ph), k));
                self.skip.clear();
                self.own.clear();
                if j + 1 == still {
                    let names = self.stills.keys().chain(self.texts.keys()).cloned().collect();
                    let (cast, spots) = (
                        cast.iter().map(|c| (*c).clone()).collect(),
                        self.groups[0].keys().copied().collect(),
                    );
                    self.backdrop = Some((cast, size, out.to_vec(), (files.clone(), false, names, spots), poses.clone()));
                }
                continue;
            };
            match own.0.is_empty() {
                true => own.0 = reuse(&mut self.blank, out.len()),
                false => wipe(&mut own.0, pw, own.1),
            }
            own.1 = self.one(&mut own.0, c, tl, t, (pw, ph), k);
            let mine = own.1;
            self.matte(&mut mask, tl, t, (pw, ph), k, *id);
            let (cut, own) = (&mask.1, &own.0);
            let (mul, how) = (c.blend == "multiply", (how.starts_with("luma"), how.ends_with("Inverted")));
            let [x0, y0, x1, y1] = if how.1 { mine } else { meet(mine, mask.2) };
            let paint = |from: usize, rows: &mut [u8]| {
                for (y, row) in (y0 + from / (pw * 4)..).zip(rows.chunks_exact_mut(pw * 4)) {
                    let at = (y * pw + x0) * 4..(y * pw + x1) * 4;
                    let pairs = own[at.clone()].chunks_exact(4).zip(cut[at].chunks_exact(4));
                    for (d, (s, m)) in row[x0 * 4..x1 * 4].chunks_exact_mut(4).zip(pairs).filter(|x| x.1.0[3] > 0) {
                        let key = shows(m, how);
                        if key == 0. {
                            continue;
                        }
                        if key == 1. && s[3] == 255 && !mul {
                            d.copy_from_slice(s);
                            continue;
                        }
                        let (sa, back) = (s[3] as f64 * key / 255., 255. - d[3] as f64);
                        for i in 0..3 {
                            let ink = if mul {
                                s[i] as f64 * (d[i] as f64 + back) / 255.
                            } else {
                                s[i] as f64
                            };
                            d[i] = (ink * key + d[i] as f64 * (1. - sa)) as u8;
                        }
                        d[3] = (d[3] as f64 + back * sa) as u8;
                    }
                }
            };
            let rows = &mut out[y0 * pw * 4..y1 * pw * 4];
            match ((x1 - x0) * (y1 - y0)) >> 13 {
                0 | 1 => paint(0, rows),
                n => bands(rows, pw * 4, n, paint),
            }
            used = join(used, [x0, y0, x1, y1]);
        }
        for (mut px, dirty) in [(own.0, own.1), (mask.1, mask.2)].into_iter().filter(|b| !b.0.is_empty()) {
            wipe(&mut px, pw, dirty);
            self.blank.push(px);
        }
        used
    }

    fn matte<'a>(&mut self, mask: &mut Mask<'a>, tl: &'a Timeline, t: f64, (pw, ph): (usize, usize), k: f64, id: u32) -> bool {
        let cast: Vec<&Clip> = tl.clips.iter().filter(|m| m.into == id).collect();
        let like = |a: &Clip, b: &Clip| {
            a.kind != Kind::Group
                && a.matte.is_none()
                && Clip {
                    id: b.id,
                    into: b.into,
                    z: b.z,
                    ..a.clone()
                } == *b
        };
        if !mask.1.is_empty() && cast.len() == mask.0.len() && cast.iter().zip(&mask.0).all(|(a, b)| like(a, b)) {
            return false;
        }
        match mask.1.is_empty() {
            true => mask.1 = reuse(&mut self.blank, pw * ph * 4),
            false => wipe(&mut mask.1, pw, mask.2),
        }
        mask.2 = self.draw(&mut mask.1, tl, t, (pw, ph), k, (id, &[], &[]));
        mask.0 = cast;
        true
    }

    fn opened(&mut self, c: &Clip, t: f64, tl: &Timeline, size: (usize, usize), k: f64) -> bool {
        let (key, i, rate) = Self::cell(c, t, tl.fps, seen(c, size, k), false);
        self.drain();
        if self.wait || self.frames.iter().any(|(at, _)| at.0 == key) {
            return true;
        }
        match self.decoders.iter().position(|(o, _)| *o == key) {
            Some(n) => {
                match self.decoders[n].1.feed.as_ref().map(|f| f.0.try_recv()) {
                    Some(Ok(px)) => {
                        self.keep((key, self.decoders[n].1.next), px);
                        self.decoders[n].1.next += 1;
                    }
                    Some(Err(TryRecvError::Empty)) => return false,
                    _ => {}
                }
                true
            }
            None => {
                if self.decoder(&key, i, i, rate, None).is_some()
                    && let Some((_, d)) = self.decoders.last_mut()
                {
                    d.feed(bytes(&key), i64::MAX, false);
                }
                false
            }
        }
    }

    fn one(&mut self, out: &mut [u8], c: &Clip, tl: &Timeline, t: f64, (pw, ph): (usize, usize), k: f64) -> [usize; 4] {
        let t = held(c, t);
        let i = nth(c, t, tl.fps as f64) as usize;
        let solid = c.kind == Kind::Video && !probe(&c.src).1.starts_with("premultiply") || c.kind == Kind::Color && rgba(&c.src)[3] == 255;
        let a = (alpha(c, t) * c.opacity.at(i)).clamp(0., 1.);
        if !plain(c) {
            return self.moved(out, c, t, tl, (pw, ph), k, i, a, c.kind == Kind::Text && steady(c));
        }
        let Some((px, _, (x, y), [left, top, sw, sh])) = self.layer(c, t, tl, (pw as f64, ph as f64), k, 1., None) else {
            return [0; 4];
        };
        let (x, y) = (x.saturating_add(left as i64), y.saturating_add(top as i64));
        let (x0, x1) = ((-x).max(0) as usize, (pw as i64 - x).clamp(0, sw as i64) as usize);
        let (y0, y1) = (
            y.clamp(0, ph as i64) as usize,
            y.saturating_add(sh as i64).clamp(0, ph as i64) as usize,
        );
        let mix = |s: u8, d: u8, sa: f64| (s as f64 * sa + d as f64 * (1. - sa)) as u8;
        let cover = |d: u8, sa: f64| (d as f64 + (255. - d as f64) * sa) as u8;
        let one = px
            .first_chunk::<4>()
            .filter(|s| solid && a < 1. && px.chunks_exact(4).all(|p| p == *s));
        let flat = one.map(|s| {
            let blend = |i: usize, d: u8| if i < 3 { mix(s[i], d, a) } else { cover(d, a) };
            [0, 1, 2, 3].map(|i| array::from_fn::<_, 256, _>(|d| blend(i, d as u8)))
        });
        let paint = |from: usize, rows: &mut [u8]| {
            for (sy, row) in ((y0 + from / (pw * 4)) as i64 - y..).zip(rows.chunks_exact_mut(pw * 4)) {
                let dst = &mut row[(x + x0 as i64) as usize * 4..][..(x1 - x0) * 4];
                let src = &px[(sy as usize * sw + x0) * 4..][..dst.len()];
                if solid && a >= 1. {
                    dst.copy_from_slice(src);
                    continue;
                }
                if let Some(table) = &flat {
                    dst.chunks_exact_mut(4)
                        .for_each(|d| (0..4).for_each(|i| d[i] = table[i][d[i] as usize]));
                    continue;
                }
                for (d, s) in dst.chunks_exact_mut(4).zip(src.chunks_exact(4)).filter(|(_, s)| solid || s[3] > 0) {
                    let sa = a * if solid { 1. } else { s[3] as f64 / 255. };
                    for i in 0..3 {
                        d[i] = mix(s[i], d[i], sa);
                    }
                    d[3] = cover(d[3], sa);
                }
            }
        };
        match x1.saturating_sub(x0) * (y1 - y0) {
            0 => return [0; 4],
            n if n < 1 << 16 || solid && a >= 1. => paint(0, &mut out[y0 * pw * 4..y1 * pw * 4]),
            _ => spread(&mut out[y0 * pw * 4..y1 * pw * 4], pw * 4, paint),
        }
        [(x + x0 as i64) as usize, y0, (x + x1 as i64) as usize, y1]
    }

    pub fn frame(&mut self, tl: &Timeline, t: f64, (pw, ph): (usize, usize)) -> Vec<u8> {
        text::recheck();
        let k = pw as f64 / tl.size.0 as f64;
        let (primed, size) = std::mem::take(&mut self.primed);
        if self.fast || size != (pw, ph) {
            self.decoders
                .retain(|(_, d)| d.child.as_ref().is_none_or(|c| !primed.contains(&c.id())));
        }
        if !self.fast && (t - self.at).abs() > 0.25 {
            self.ready(tl, t, (pw, ph));
        } else if !self.fast {
            near(tl, t);
        }
        self.gather(tl, t, (pw, ph));
        self.most_held = pw * ph * 4;
        let ink = if self.look.is_some() { 30 } else { 0 };
        let mut out = [ink, ink, ink, 255].repeat(pw * ph);
        let close = !self.fast && (t - self.at).abs() < 5. / tl.fps as f64;
        (self.rough, self.back, self.fore) = (false, close && t < self.at, close && t > self.at);
        (self.shown, self.chunk) = (showing(tl, t), chunk(tl, t, (pw * ph) as u64, *RAM / 3));
        let played = self.live && self.at < t && t < self.at + 0.25;
        self.at = t;
        let was = std::mem::replace(&mut self.was, (std::mem::take(&mut self.stills), std::mem::take(&mut self.texts)));
        self.mips[1] = std::mem::take(&mut self.mips[0]);
        self.small[1] = std::mem::take(&mut self.small[0]);
        self.groups[1] = std::mem::take(&mut self.groups[0]);
        self.lately[1] = std::mem::take(&mut self.lately[0]);
        self.depths[1] = std::mem::take(&mut self.depths[0]);
        self.carved[1] = std::mem::take(&mut self.carved[0]);
        self.ups[1] = std::mem::take(&mut self.ups[0]);
        self.spare
            .extend(was.0.into_values().flatten().filter_map(|px| Arc::try_unwrap(px).ok()));
        self.seen = None;
        self.filmed.clear();
        self.draw(&mut out, tl, t, (pw, ph), k, (0, &[], &[]));
        let reels = films();
        self.decoders
            .retain(|(k, _)| !Path::new(&k.0).starts_with(&reels) || self.filmed.contains(&k.0));
        if let Some(e) = self.chart(tl, (pw, ph)) {
            let size = (pw as f64, ph as f64);
            let deep = |c: &&Clip| c.video && c.depth.is_some() && c.kind != Kind::Model && live(c, t);
            let deep = tl.clips.iter().filter(deep);
            let boxes = deep
                .filter_map(|c| framed(&e, tl, c, t, size, k))
                .map(|q| (q.to_vec(), [200, 200, 200]));
            let cam = frustum(tl, t, size, &e).into_iter().map(|s| (s.to_vec(), [40, 150, 255]));
            for (line, ink) in boxes.chain(cam).collect::<Vec<_>>() {
                trace(&mut out, (pw, ph), line, ink);
            }
        }
        let once = self.once;
        let soon = |c: &&Clip| !once && c.kind == Kind::Video && t < c.start && c.start < t + 1.;
        let next = tl.clips.iter().filter(soon).map(|c| c.start).fold(f64::MAX, f64::min);
        for c in tl.clips.iter().filter(soon).filter(|c| c.start == next) {
            let (key, first, rate) = Self::cell(c, c.start, tl.fps, seen(c, (pw, ph), k), self.fast);
            let via = self.via(c, &key, false);
            if !self.frames.contains(&(key.clone(), first))
                && self.decoder(&key, first, first, rate, via.as_ref()).is_some()
                && let Some((_, d)) = self.decoders.last_mut()
                && d.feed.is_none()
            {
                d.feed(bytes(&key), i64::MAX, false);
            }
        }
        if played {
            self.close(tl, t);
        }
        let (fps, back) = (tl.fps as f64, self.back);
        let gone =
            |c: &&Clip| back && c.kind == Kind::Video && c.video && !c.reverse && c.scale.max() > 0. && c.end <= t + 1e-6 && t - 1. < c.end;
        let last = tl.clips.iter().filter(gone).map(|c| c.end).fold(f64::MIN, f64::max);
        for c in tl.clips.iter().filter(gone).filter(|c| c.end == last) {
            let at = (((c.end - 1e-6) * fps).ceil() - 1.) / fps;
            let (key, end, rate) = Self::cell(c, at, tl.fps, seen(c, (pw, ph), k), false);
            self.ahead(&key, end + 1, rate, true, None);
        }
        self.spare.clear();
        self.blank.clear();
        self.twins.clear();
        self.open = None;
        self.copies.clear();
        self.kin.clear();
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        export::hold,
        pixels::READ,
        rewind::make,
        tests::{TIDY, clip, film, grays, scratch, script, timeline, until},
    };
    use std::process::Command;

    fn footage(file: impl AsRef<Path>, (w, h): (u32, u32), end: f64) -> Clip {
        Clip {
            src: file.as_ref().to_string_lossy().into(),
            w,
            h,
            end,
            ..clip("video", "")
        }
    }

    // while scrubbing, a broken or too-short low-res proxy file is skipped and the real video is shown instead
    #[test]
    fn broken_sidecars_fall_back() {
        let dir = scratch("sidecar");
        for name in ["text", "short", "list", "pipe"] {
            film(&dir.join(format!("{name}.mp4")), "color=red:s=64x36:r=30:d=4", &[]);
        }
        film(&dir.join("a.ts"), "color=blue:s=64x36:r=30:d=1", &[]);
        fs::write(dir.join("live.m3u8"), "#EXTM3U\n#EXT-X-TARGETDURATION:100000\n#EXTINF:1,\na.ts\n").unwrap();
        fs::write(dir.join("text.LRF"), "not a video").unwrap();
        fs::write(dir.join("list.LRF"), "ffconcat version 1.0\nfile live.m3u8\n").unwrap();
        film(&dir.join("short.LRF"), "color=blue:s=64x36:r=30:d=1", &["-f", "mp4"]);
        let made = origami_lang::status(Command::new("mkfifo").arg(dir.join("pipe.LRF")));
        assert!(made.unwrap().success());
        let seen = |name: &str, t: f64| {
            let c = footage(dir.join(format!("{name}.mp4")), (64, 36), 4.);
            let tl = timeline(30, (64, 36), 4., vec![c]);
            let mut pv = Preview {
                fast: true,
                ..Default::default()
            };
            let px = pv.frame(&tl, t, (64, 36));
            (px[(18 * 64 + 32) * 4 + 2] > 128, px[(18 * 64 + 32) * 4] > 128)
        };
        let from = std::time::Instant::now();
        assert!([seen("list", 2.), seen("pipe", 2.)] == [(true, false); 2] && from.elapsed().as_secs() < 2);
        assert_eq!(
            [seen("text", 2.), seen("short", 0.5), seen("short", 2.)],
            [(true, false), (false, true), (true, false)]
        );
    }

    // timeline thumbnails come from the low-res proxy file when it is usable, and from the video itself otherwise
    #[test]
    fn thumbnails_read_sidecars() {
        let dir = scratch("thumbs");
        for name in ["good", "text", "short"] {
            film(&dir.join(format!("{name}.mp4")), "color=red:s=64x36:r=30:d=4", &["-g", "15"]);
        }
        film(&dir.join("good.LRF"), "color=blue:s=64x36:r=30:d=4", &["-g", "15", "-f", "mp4"]);
        film(&dir.join("short.LRF"), "color=blue:s=64x36:r=30:d=1", &["-g", "15", "-f", "mp4"]);
        fs::write(dir.join("text.LRF"), "not a video").unwrap();
        let blue = |name: &str, t: f64| {
            let px = thumb(&dir.join(name).to_string_lossy(), t, 16, 9, false).unwrap();
            (px[(4 * 16 + 8) * 4] > 128, px[(4 * 16 + 8) * 4 + 2] > 128)
        };
        assert_eq!(
            [
                blue("good.mp4", 2.),
                blue("text.mp4", 2.),
                blue("short.mp4", 0.5),
                blue("short.mp4", 2.)
            ],
            [(true, false), (false, true), (true, false), (false, true)]
        );
    }

    // a video with only one keyframe still gets the right thumbnail at every point in time
    #[test]
    fn thumbnails_reach_past_the_last_keyframe() {
        let file = scratch("sparse").join("a.mp4");
        let fade = "color=black:s=64x36:r=30:d=4,geq=lum='64*floor(T)':cb=128:cr=128";
        let sparse = ["-c:v", "mpeg4", "-g", "9999", "-sc_threshold", "1000000000", "-pix_fmt", "yuv420p"];
        film(&file, fade, &sparse);
        let grey = |t: f64| thumb(&file.to_string_lossy(), t, 16, 9, false).map(|px| px[(4 * 16 + 8) * 4]);
        let seen = [0.5, 1.5, 2.5, 3.5].map(grey);
        assert!(seen[0].is_some() && seen.windows(2).all(|w| w[0] < w[1]), "{seen:?}");
    }

    // a large video without colour tags shows as Rec. 709 in the preview, whole or in part, and as a thumbnail, as players
    // show it, while a tagged one, a small one and a jpeg keep the colours they were made from
    #[test]
    fn large_untagged_videos_show_as_rec709() {
        let dir = scratch("untagged");
        let at = |name: &str| dir.join(name).to_string_lossy().to_string();
        let red = |size: &str| format!("color=0xc02040:s={size}:r=30:d=1");
        film(Path::new(&at("large.mp4")), &red("1280x720"), &[]);
        film(Path::new(&at("wide.mp4")), &red("1280x544"), &[]);
        film(Path::new(&at("small.mp4")), &red("640x360"), &[]);
        film(Path::new(&at("photo.jpg")), &red("1280x720"), &["-frames:v", "1"]);
        let tags = ["-colorspace", "bt709", "-color_range", "tv"];
        film(Path::new(&at("tagged.mp4")), &red("1280x720"), &tags);
        for (name, want) in [
            ("large.mp4", [62u8, 49, 205]),
            ("wide.mp4", [62, 49, 205]),
            ("small.mp4", [64, 32, 192]),
            ("tagged.mp4", [64, 32, 192]),
            ("photo.jpg", [64, 32, 192]),
        ] {
            let clip = match name {
                "photo.jpg" => format!("image('{name}').for(1)"),
                _ => format!("video('{name}')"),
            };
            for (how, clip) in [("fit", clip.clone()), ("part", format!("{clip}.scale(4)"))] {
                let tl = crate::tests::script(&dir, &format!("settings({{ size: [64, 36] }})\nstack({clip})"));
                let px = Preview::default().frame(&tl, 0.5, (64, 36));
                let mid = &px[(18 * 64 + 32) * 4..][..3];
                assert!(mid.iter().zip(want).all(|(a, b)| a.abs_diff(b) < 5), "{name} {how}: {mid:?}");
            }
            let px = thumb(&at(name), 0., 64, 36, false).unwrap();
            let mid = &px[(18 * 64 + 32) * 4..][..3];
            assert!(mid.iter().zip(want).all(|(a, b)| a.abs_diff(b) < 5), "{name} thumb: {mid:?}");
        }
    }

    // a jpeg image shows in the preview and as a timeline thumbnail
    #[test]
    fn jpegs_draw() {
        let file = scratch("jpeg").join("bars.jpg");
        film(&file, "testsrc=s=640x360", &["-frames:v", "1"]);
        let path = file.to_string_lossy();
        assert!(still(&path, 16, 9, false).is_some() && thumb(&path, 0., 16, 9, false).is_some());
    }

    // a png image loads correctly, and so does a jpeg or an animation that is wrongly named .png
    #[test]
    fn pngs_are_read_once() {
        let dir = scratch("once");
        let at = |name: &str| dir.join(name).to_string_lossy().to_string();
        film(Path::new(&at("a.png")), "color=red@0.5:s=64x36,format=rgba", &["-frames:v", "1"]);
        film(Path::new(&at("b.jpg")), "testsrc=s=64x36", &["-frames:v", "1"]);
        film(Path::new(&at("c.png")), "testsrc=s=64x36", &["-frames:v", "3", "-f", "apng"]);
        fs::copy(at("a.png"), at("plain")).unwrap();
        fs::copy(at("b.jpg"), at("named.png")).unwrap();
        assert!(still(&at("a.png"), 40, 30, false).is_some_and(|px| Some(px) == still(&at("plain"), 40, 30, false)));
        assert_eq!(still(&at("named.png"), 40, 30, false), still(&at("b.jpg"), 40, 30, false));
        assert!(still(&at("named.png"), 40, 30, false).is_some() && still(&at("c.png"), 40, 30, false).is_some());
    }

    // a png thumbnail is read like a still without asking ffprobe first, while a jpeg named .png is still asked
    #[test]
    fn png_thumbnails_skip_the_probe() {
        let dir = scratch("png-thumb");
        let at = |name: &str| dir.join(name).to_string_lossy().to_string();
        film(Path::new(&at("a.png")), "testsrc=s=64x36", &["-frames:v", "1"]);
        film(Path::new(&at("b.jpg")), "testsrc=s=64x36", &["-frames:v", "1"]);
        fs::copy(at("b.jpg"), at("named.png")).unwrap();
        assert!(thumb(&at("a.png"), 0., 40, 30, false).is_some_and(|px| Some(px) == still(&at("a.png"), 40, 30, false)));
        assert_eq!(thumb(&at("named.png"), 0., 40, 30, false), thumb(&at("b.jpg"), 0., 40, 30, false));
        assert!(!known(&at("a.png")) && known(&at("named.png")));
    }

    // in a montage of very short clips, the clip on screen stays open while the next one is prepared
    #[test]
    fn montages_keep_the_decoder_on_screen() {
        let file = scratch("montage").join("a.mp4");
        film(&file, "color=red:s=64x36:r=30:d=1", &[]);
        let clips = (0..8).map(|i| Clip {
            start: i as f64 * 0.1,
            scale: Val::Fixed(1. - i as f64 * 0.05),
            ..footage(&file, (64, 36), (i + 1) as f64 * 0.1)
        });
        let tl = timeline(30, (64, 36), 0.8, clips.collect());
        let mut pv = Preview::default();
        pv.frame(&tl, 0., (64, 36));
        assert!(pv.decoders.iter().any(|(k, _)| k.1 == 64));
    }

    // a clip placed absurdly far outside the frame draws nothing instead of crashing the preview
    #[test]
    fn far_off_clips_draw_nothing() {
        let far = |y: f64| Clip {
            pos: (None, Some(Val::Fixed(y))),
            ..clip("rect", "")
        };
        let tl = timeline(30, (64, 36), 1., vec![far(1e21), far(-1e21)]);
        assert!(Preview::default().frame(&tl, 0., (64, 36)).chunks(4).all(|p| p == [0, 0, 0, 255]));
    }

    // many videos on screen at once keep playing without each one being reopened on every frame
    #[test]
    fn every_video_on_screen_keeps_its_decoder() {
        let file = scratch("wall").join("a.mp4");
        film(&file, "testsrc=s=64x36:r=30:d=1", &[]);
        let n = Preview::default().most + 2;
        let layer = |i: usize| Clip {
            scale: Val::Fixed(1. - i as f64 * 0.1),
            ..footage(&file, (64, 36), 1.)
        };
        let tl = timeline(30, (64, 36), 1., (0..n).map(layer).collect());
        let mut pv = Preview::default();
        let ids = |pv: &Preview| {
            let mut ids: Vec<u32> = pv.decoders.iter().flat_map(|(_, d)| d.child.as_ref().map(Child::id)).collect();
            ids.sort();
            ids
        };
        pv.frame(&tl, 0., (64, 36));
        let first = ids(&pv);
        for k in 1..20 {
            pv.frame(&tl, k as f64 / 30., (64, 36));
        }
        assert_eq!((first.len(), ids(&pv)), (n, first));
    }

    // a reversed video played forwards in a cache too small for one of its pictures still shows the pictures of
    // the plain clip in the opposite order
    #[test]
    fn reversed_videos_play_in_a_tiny_cache() {
        let file = scratch("tinyback").join("a.mp4");
        film(&file, "testsrc=s=64x36:r=30:d=2", &[]);
        let tl = |reverse| {
            let clip = Clip {
                reverse,
                ..footage(&file, (64, 36), 2.)
            };
            timeline(30, (64, 36), 2., vec![clip])
        };
        let (mut small, mut plain) = (Preview::default(), Preview::default());
        small.limit(64 * 36 * 4);
        let back: Vec<_> = (0..60).map(|k| small.frame(&tl(true), k as f64 / 30., (64, 36))).collect();
        let fore: Vec<_> = (0..60).map(|k| plain.frame(&tl(false), k as f64 / 30., (64, 36))).collect();
        assert!(back.iter().rev().eq(&fore));
    }

    // a reversed video whose keyframes are seconds apart is read from a copy in which every frame is a keyframe,
    // and shows byte for byte the pictures of the plain clip in the opposite order, at the file's size and at
    // half of it: with B-frames and full-range colour, starting late in its file, with uneven frame times,
    // see-through, decoded by the Mac's own decoder in 8 and 10 bits, with frame times in whole milliseconds,
    // and from the first keyframe of an AVI file; footage with close keyframes, 4:2:2 colour turned on its side
    // and a copy that is refused halfway get none, and a copy that turns out empty or cut short changes no
    // picture, whether the clip plays or is jumped about in; while a copy is made, the part of it that is done
    // grows to all of it, wherever in the file the clip starts
    #[test]
    fn reversed_videos_far_between_keyframes_read_a_copy() {
        let _tidy = TIDY.read();
        let dir = scratch("intra");
        let src = "testsrc2=s=64x36:r=24:d=12";
        let words = |text: &'static str| text.split(' ').collect::<Vec<_>>();
        let made = |file: &str, src: &str, how: &'static str| film(&dir.join(file), src, &words(how));
        let hard = "-c:v h264_videotoolbox -allow_sw 1 -b:v 4M -bf 3 -g 288 -color_range pc -colorspace bt709";
        made("far.mp4", src, hard);
        let far = dir.join("far.mp4").to_string_lossy().to_string();
        let late = [
            &["-itsoffset", "0.7", "-i", &far][..],
            &words("-map 1:v -map 0:a -c:v copy -c:a aac"),
        ]
        .concat();
        film(&dir.join("late.mp4"), "sine=d=12", &late);
        let uneven = "testsrc2=s=64x36:r=240:d=1.2,setpts='10*N+4*mod(N,3)'";
        made("uneven.mp4", uneven, "-c:v mpeg4 -q:v 2 -g 288 -fps_mode passthrough");
        let clear = format!("{src},format=yuva420p,geq=lum='lum(X,Y)':cb='cb(X,Y)':cr='cr(X,Y)':a='mod(4*X+N,256)'");
        made("clear.mkv", &clear, "-c:v ffv1 -g 288 -level 1");
        let deep = "-c:v hevc_videotoolbox -allow_sw 1 -profile:v main10 -pix_fmt p010le -b:v 4M -g 288 -tag:v hvc1 -color_range pc";
        made("deep.mov", src, deep);
        made("hard.mov", src, "-c:v hevc_videotoolbox -allow_sw 1 -b:v 4M -g 288 -tag:v hvc1");
        made("coarse.mkv", src, "-c:v mpeg4 -q:v 2 -g 288");
        made("old.avi", src, "-c:v mpeg4 -q:v 2 -g 288 -bf 2");
        made("wide.mkv", src, "-c:v ffv1 -g 288 -level 1 -pix_fmt yuv422p");
        let wide = dir.join("wide.mkv").to_string_lossy().to_string();
        let side = [&["-display_rotation", "90", "-i", &wide][..], &words("-map 1:v -c copy")].concat();
        film(&dir.join("side.mkv"), src, &side);
        made("near.mp4", src, "-c:v mpeg4 -q:v 2 -g 12");
        let close = "-c:v hevc_videotoolbox -allow_sw 1 -profile:v main10 -pix_fmt p010le -b:v 4M -g 12 -tag:v hvc1 -color_range pc";
        made("close.mov", src, close);
        let turns = [
            ("deep", "90"),
            ("deep", "180"),
            ("deep", "270"),
            ("close", "90"),
            ("close", "180"),
            ("close", "270"),
        ];
        for (base, turn) in turns {
            let file = dir.join(format!("{base}.mov")).to_string_lossy().to_string();
            let copy = [&["-display_rotation", turn, "-i", &file][..], &words("-map 1:v -c copy")].concat();
            film(&dir.join(format!("{base}{turn}.mov")), src, &copy);
        }
        let turned = |file: &str, from: usize, turn: &str| {
            let cut = format!("trim({from} / 24, {} / 24){turn}", from + 96);
            let text = format!("settings({{ size: [64, 36], fps: 24 }})\nvideo('{file}').{cut}");
            script(&dir, &text)
        };
        let frames = |tl: &Timeline, size: (usize, usize)| {
            let mut pv = Preview::default();
            pv.wait = true;
            (0..96).map(|k| pv.frame(tl, k as f64 / 24., size)).collect::<Vec<_>>()
        };
        for (file, from) in [
            ("far.mp4", 180),
            ("late.mp4", 180),
            ("uneven.mp4", 180),
            ("clear.mkv", 180),
            ("deep.mov", 180),
            ("hard.mov", 180),
            ("coarse.mkv", 145),
            ("old.avi", 97),
            ("side.mkv", 180),
            ("near.mp4", 180),
            ("deep90.mov", 180),
            ("deep180.mov", 180),
            ("deep270.mov", 180),
            ("close90.mov", 180),
            ("close180.mov", 180),
            ("close270.mov", 180),
        ] {
            let (plain, back) = (turned(file, from, ""), turned(file, from, ".reverse()"));
            let slow = ["side.mkv", "near.mp4"].contains(&file) || file.starts_with("close");
            assert!(slow || make(&back.clips[0], |_| false).is_none(), "{file}");
            let mut done = vec![];
            let copy = make(&back.clips[0], |part| {
                done.push(part);
                true
            });
            assert!(
                slow || done.windows(2).filter(|w| w[1] < w[0]).count() < 2 && done.last().is_some_and(|part| *part > 0.8),
                "{file} {done:?}"
            );
            assert_eq!(copy.is_none(), slow, "{file}");
            for size in [(64, 36), (32, 18)] {
                let how = || {
                    let read = probe(&dir.join(file).to_string_lossy());
                    (read.0, read.1, origami_lang::lost())
                };
                let was = how();
                let (fore, mut turned) = (frames(&plain, size), frames(&back, size));
                turned.reverse();
                let far = |a: &[u8], b: &[u8]| a.iter().zip(b).map(|(a, b)| a.abs_diff(*b)).max();
                let odd: Vec<_> = (0..96).filter(|&k| turned[k] != fore[k]).collect();
                if let Some(&k) = odd.first() {
                    let now = how();
                    soft(&plain.clips[0].src);
                    let easy = frames(&plain, size);
                    let [gap, there, back] = [(&fore, &turned), (&fore, &easy), (&turned, &easy)].map(|(a, b)| far(&a[k], &b[k]));
                    panic!(
                        "{file} {size:?} {} frames from {k} to {:?} differ by up to {gap:?}, forwards {there:?} and backwards {back:?} from software: {was:?} {now:?}",
                        odd.len(),
                        odd.last()
                    );
                }
                let mut pv = Preview::default();
                let mut same = |k: usize| pv.frame(&back, k as f64 / 24., size) == fore[95 - k];
                assert!([5, 80, 1, 40, 23, 6, 60].into_iter().all(&mut same), "{file} {size:?}");
            }
            if let Some(copy) = copy.filter(|_| file == "far.mp4") {
                let data = fs::read(&copy.0).unwrap();
                for left in [data.len() / 2, 0] {
                    fs::write(&copy.0, &data[..left]).unwrap();
                    assert!(frames(&back, (64, 36)).iter().rev().eq(&frames(&plain, (64, 36))), "{left}");
                }
            }
        }
    }

    // while only a decoder of a reversed clip's copy is open, a clip that reads the video itself and one that reads
    // another copy find none to share, and the clip it was opened for does; a decoder of the video serves them all
    #[test]
    fn copies_are_read_only_by_their_own_clips() {
        let _tidy = TIDY.read();
        let dir = scratch("own");
        let far = "-c:v mpeg4 -q:v 2 -g 288".split(' ').collect::<Vec<_>>();
        film(&dir.join("far.mkv"), "testsrc2=s=64x36:r=24:d=12", &far);
        let text =
            "settings({ size: [64, 36], fps: 24 })\nconst v = video('far.mkv')\ncat(v.trim(7, 9).reverse(), v.trim(8, 10).reverse())";
        let tl = script(&dir, text);
        let [mine, other] = [0, 1].map(|i| make(&tl.clips[i], |_| true).unwrap());
        assert_ne!(mine.0, other.0);
        let (key, _, rate) = Preview::cell(&tl.clips[0], 0., 24, (64, 36, [0, 0, 64, 36]), false);
        for (from, found) in [(Some(&mine), [false, true, false]), (None, [true; 3])] {
            let mut pv = Preview::default();
            pv.decoder(&key, 200, 200, rate, from).unwrap();
            let near = [None, Some(&mine), Some(&other)].map(|via| pv.near(&key, 200, via).is_some());
            assert_eq!(near, found);
        }
    }

    // stepping backwards through many videos at once shows the same pictures as playing forwards,
    // without reopening the videos on every step
    #[test]
    fn stepping_back_past_many_videos_keeps_its_decoders() {
        let file = scratch("wallback").join("a.mp4");
        film(&file, "testsrc=s=64x36:r=30:d=4", &[]);
        let n = Preview::default().most * 3;
        let layer = |i: usize| Clip {
            scale: Val::Fixed(1. - i as f64 * 0.04),
            ..footage(&file, (64, 36), 4.)
        };
        let tl = timeline(30, (64, 36), 4., (0..n).map(layer).collect());
        let (mut back, mut played, mut ids) = (Preview::default(), Preview::default(), vec![]);
        let mut stepped: Vec<_> = (20..=110)
            .rev()
            .map(|k| {
                let px = back.frame(&tl, k as f64 / 30., (64, 36));
                ids.extend(back.decoders.iter().flat_map(|(_, d)| d.child.as_ref().map(Child::id)));
                px
            })
            .collect();
        stepped.reverse();
        ids.sort();
        ids.dedup();
        assert!(ids.len() <= 20 * n, "{} ffmpegs for {n} videos", ids.len());
        assert!(stepped == (20..=110).map(|k| played.frame(&tl, k as f64 / 30., (64, 36))).collect::<Vec<_>>());
    }

    // a video file replaced on disk under the same name shows its new pictures in the preview
    #[test]
    fn replaced_files_show_again() {
        let dir = scratch("swap");
        let (file, take) = (dir.join("swap.mp4"), dir.join("take.mp4"));
        for (ink, path) in [("red", &file), ("blue", &take)] {
            film(path, &format!("color={ink}:s=64x36:r=30:d=2"), &[]);
        }
        let c = footage(&file, (64, 36), 2.);
        let tl = timeline(30, (64, 36), 2., vec![c]);
        let mut pv = Preview::default();
        let blue = |pv: &mut Preview| pv.frame(&tl, 1., (64, 36))[(18 * 64 + 32) * 4] > 128;
        assert!(!blue(&mut pv));
        thread::sleep(std::time::Duration::from_millis(20));
        fs::copy(&take, &file).unwrap();
        assert!(blue(&mut pv));
    }

    // jumping straight to any frame of a video shows the same picture as playing up to it
    #[test]
    fn jumps_before_keyframes_show_the_frame() {
        let dir = scratch("bframes");
        let src = "color=black:s=64x36:r=30:d=2,format=yuv444p,geq=lum='16+8*(N-25*floor(N/25))':cb=128:cr=128";
        for (name, codec) in [
            ("a.mp4", &["-c:v", "h264_videotoolbox", "-allow_sw", "1"][..]),
            ("b.mp4", &["-c:v", "mpeg2video", "-sc_threshold", "1000000000"]),
        ] {
            let file = dir.join(name);
            film(&file, src, &[codec, &["-bf", "3", "-g", "24", "-pix_fmt", "yuv420p"]].concat());
            let tl = timeline(30, (64, 36), 2., vec![footage(&file, (64, 36), 2.)]);
            let mut played = Preview::default();
            let wrong: Vec<usize> = (0..60)
                .filter(|k| played.frame(&tl, *k as f64 / 30., (64, 36)) != Preview::default().frame(&tl, *k as f64 / 30., (64, 36)))
                .collect();
            assert!(wrong.is_empty(), "{name} {wrong:?}");
        }
    }

    // stepping backwards through a video loads earlier frames in advance
    // and shows the same pictures as playing forwards
    #[test]
    fn stepping_back_reads_ahead() {
        let file = scratch("back").join("a.mp4");
        film(&file, "testsrc=s=64x36:r=30:d=4", &[]);
        let tl = timeline(30, (64, 36), 4., vec![footage(&file, (64, 36), 4.)]);
        let (mut back, mut played) = (Preview::default(), Preview::default());
        let shown = |pv: &mut Preview, k: i64| pv.frame(&tl, k as f64 / 30., (64, 36));
        let mut stepped: Vec<_> = (60..=100).rev().map(|k| shown(&mut back, k)).collect();
        let key = (file.to_string_lossy().into_owned(), 64, 36, [0, 0, 64, 36]);
        let kept = (0..500).any(|_| {
            thread::sleep(std::time::Duration::from_millis(10));
            shown(&mut back, 60);
            (30..60).all(|k| back.frames.contains(&(key.clone(), k)))
        });
        stepped.extend((0..60).rev().map(|k| shown(&mut back, k)));
        stepped.reverse();
        assert!(kept);
        assert!(stepped == (0..=100).map(|k| shown(&mut played, k)).collect::<Vec<_>>());
    }

    // stepping backwards across a cut has the previous clip's frames ready
    // and shows the same pictures as playing forwards
    #[test]
    fn stepping_back_reads_across_cuts() {
        let dir = scratch("cut");
        let files = [dir.join("a.mp4"), dir.join("b.mp4")];
        for f in &files {
            film(f, "testsrc=s=64x36:r=30:d=2", &[]);
        }
        let part = |i: usize| Clip {
            start: 2. * i as f64,
            ..footage(&files[i], (64, 36), 2. * i as f64 + 2.)
        };
        let tl = timeline(30, (64, 36), 4., vec![part(0), part(1)]);
        let (mut back, mut played) = (Preview::default(), Preview::default());
        let shown = |pv: &mut Preview, k: i64| pv.frame(&tl, k as f64 / 30., (64, 36));
        let mut stepped: Vec<_> = (70..=80).rev().map(|k| shown(&mut back, k)).collect();
        let key = (files[0].to_string_lossy().into_owned(), 64, 36, [0, 0, 64, 36]);
        let kept = (0..500).any(|_| {
            thread::sleep(std::time::Duration::from_millis(10));
            shown(&mut back, 70);
            (40..60).all(|k| back.frames.contains(&(key.clone(), k)))
        });
        stepped.extend((0..70).rev().map(|k| shown(&mut back, k)));
        stepped.reverse();
        assert!(kept);
        assert!(stepped == (0..=80).map(|k| shown(&mut played, k)).collect::<Vec<_>>());
    }

    // if a video's background reader dies during playback, the preview carries on with the right pictures
    #[test]
    fn dead_decoders_are_replaced() {
        let file = scratch("dead").join("a.mp4");
        film(&file, "testsrc=s=64x36:r=30:d=4", &[]);
        let tl = timeline(30, (64, 36), 4., vec![footage(&file, (64, 36), 4.)]);
        let (mut cut, mut played) = (Preview::default(), Preview::default());
        let shown = |pv: &mut Preview, k: i64| pv.frame(&tl, k as f64 / 30., (64, 36));
        let mut seen: Vec<_> = (0..40).map(|k| shown(&mut cut, k)).collect();
        for c in cut.decoders.iter_mut().flat_map(|(_, d)| d.child.as_mut()) {
            c.kill().unwrap();
        }
        seen.extend((40..90).map(|k| shown(&mut cut, k)));
        assert!(seen == (0..90).map(|k| shown(&mut played, k)).collect::<Vec<_>>());
    }

    // av1 videos show every frame correctly when played, jumped into and as thumbnails,
    // with or without the mac's hardware av1 support (skipped on ci)
    #[test]
    fn av1_draws_with_and_without_hardware() {
        if std::env::var_os("CI").is_some() {
            return;
        }
        let dir = scratch("av1");
        let copy = |name: &str, to: &str| {
            fs::copy(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/av1").join(name), dir.join(to)).unwrap();
            dir.join(to).to_string_lossy().to_string()
        };
        for (name, h, hard) in [
            ("8.mp4", 80, true),
            ("10.mp4", 80, true),
            ("8.mkv", 80, true),
            ("low.mp4", 36, false),
            ("444.mp4", 80, false),
        ] {
            let src = copy(name, name);
            let args = ["-v", "error", "-i", &src, "-f", "rawvideo", "-pix_fmt", "bgra", "-"];
            let all = output(ffmpeg().args(args)).unwrap().stdout;
            let plain: Vec<&[u8]> = all.chunks(64 * h * 4).collect();
            let grey = |k: usize| (k as f64 * 3. * 255. / 219.).round() as u8;
            assert!(
                plain.len() >= 30 && (0..30).all(|k| plain[k][(h / 2 * 64 + 8) * 4].abs_diff(grey(k)) < 3),
                "{name}"
            );
            let part = |start: f64, src_in: f64| Clip {
                start,
                src_in,
                ..footage(&src, (64, h as u32), start + 0.5)
            };
            let tl = timeline(30, (64, h as u32), 1., vec![part(0., 0.5), part(0.5, 0.1)]);
            let want = |k: usize| plain[if k < 15 { k + 15 } else { k - 12 }];
            let shown = |pv: &mut Preview, k: usize| pv.frame(&tl, k as f64 / 30., (64, h));
            for round in ["first", "software"] {
                let mut played = Preview::default();
                let wrong: Vec<usize> = (0..30).filter(|k| shown(&mut played, *k) != want(*k)).collect();
                assert!(wrong.is_empty(), "{name} {round} {wrong:?}");
                assert!(shown(&mut Preview::default(), 22) == want(22), "{name} {round}");
                assert!(thumb(&src, 0., 64, h, false).as_deref() == Some(plain[0]), "{name} {round}");
                assert!(round == "software" || !hard || probe(&src).0.is_empty() != *AV1, "{name}");
                soft(&src);
                assert!(probe(&src).0.is_empty(), "{name}");
            }
        }
        let twin = copy("low.mp4", "twin.mp4");
        assert!(
            thumb(&twin, 0., 64, 36, false).is_some_and(|px| Some(px) == thumb(&dir.join("low.mp4").to_string_lossy(), 0., 64, 36, false))
        );
    }

    // a single still reads only up to the frame it shows, also from a file it draws twice, so its decoders
    // stop instead of reading ahead, and it shows the same pictures as the preview, also for a later frame
    #[test]
    fn stills_read_only_their_frame() {
        let file = scratch("still-frame").join("a.mp4");
        film(&file, "testsrc2=s=320x180:r=30:d=3", &[]);
        let first = footage(&file, (320, 180), 2.);
        let again = Clip {
            src_in: 0.1,
            opacity: Val::Fixed(0.5),
            ..first.clone()
        };
        let tl = timeline(30, (320, 180), 2., vec![first, again]);
        let mut pv = Preview::default();
        (pv.wait, pv.once) = (true, true);
        assert!(pv.frame(&tl, 1., (320, 180)) == Preview::default().frame(&tl, 1., (320, 180)));
        let running = |pv: &mut Preview| {
            let all = pv.decoders.iter_mut().flat_map(|(_, d)| d.child.as_mut());
            all.map(|c| c.try_wait().unwrap().is_none()).filter(|&r| r).count()
        };
        until(|| running(&mut pv) == 0);
        assert_eq!((pv.decoders.len(), running(&mut pv)), (2, 0));
        assert!(pv.frame(&tl, 1.5, (320, 180)) == Preview::default().frame(&tl, 1.5, (320, 180)));
    }

    // a video that is open but not being played holds only a little memory
    #[test]
    fn waiting_decoders_hold_few_pictures() {
        let file = scratch("waiting").join("a.mp4");
        film(&file, "testsrc2=s=1920x1080:r=30:d=2", &[]);
        let layer = |scale: f64| Clip {
            scale: Val::Fixed(scale),
            ..footage(&file, (1920, 1080), 2.)
        };
        let tl = timeline(30, (1920, 1080), 2., vec![layer(1.), layer(0.05)]);
        let mut pv = Preview::default();
        pv.frame(&tl, 0., (1920, 1080));
        thread::sleep(std::time::Duration::from_secs(2));
        let held = |d: &Decoder| {
            let id = d.child.as_ref().unwrap().id().to_string();
            let rss = output(Command::new("ps").args(["-o", "rss=", "-p", &id])).unwrap().stdout;
            String::from_utf8_lossy(&rss).trim().parse::<usize>().unwrap() * 1024
        };
        let (big, small) = (held(&pv.decoders[0].1), held(&pv.decoders[1].1));
        let (big, small) = (big.max(small), big.min(small));
        assert!(big - small < 27 * 1920 * 1080 * 4, "{} MB more", (big - small) >> 20);
    }

    // during playback the next frame of each video is loaded while the current one is shown
    #[test]
    fn playing_reads_ahead() {
        let file = scratch("ahead").join("a.mp4");
        film(&file, "testsrc=s=256x144:r=30:d=1", &[]);
        let tl = timeline(30, (256, 144), 1., vec![footage(&file, (256, 144), 1.)]);
        let mut pv = Preview::default();
        let ids = |pv: &Preview| {
            pv.decoders
                .iter()
                .flat_map(|(_, d)| d.child.as_ref().map(Child::id))
                .collect::<Vec<_>>()
        };
        pv.frame(&tl, 0., (256, 144));
        let first = ids(&pv);
        thread::sleep(std::time::Duration::from_millis(500));
        for c in pv.decoders.iter_mut().flat_map(|(_, d)| d.child.as_mut()) {
            c.kill().unwrap();
        }
        let next = pv.frame(&tl, 1. / 30., (256, 144));
        assert_eq!((first.len(), ids(&pv)), (1, first));
        assert!(next == Preview::default().frame(&tl, 1. / 30., (256, 144)));
    }

    // a long jump forward that lands before the next keyframe reads on with the open video, keeping only the frame it lands on
    #[test]
    fn jumps_between_keyframes_keep_the_video() {
        let file = scratch("gap").join("a.mp4");
        film(&file, "testsrc=s=512x288:r=30:d=4", &["-g", "300", "-sc_threshold", "0"]);
        let src: String = file.to_string_lossy().into();
        let tl = timeline(30, (512, 288), 4., vec![footage(&src, (512, 288), 4.)]);
        let ids = |pv: &Preview| {
            pv.decoders
                .iter()
                .flat_map(|(_, d)| d.child.as_ref().map(Child::id))
                .collect::<Vec<_>>()
        };
        let mut pv = Preview::default();
        pv.frame(&tl, 0., (128, 72));
        let first = ids(&pv);
        until(|| keys(&src).is_some());
        let far = pv.frame(&tl, 2., (128, 72));
        assert_eq!((first.len(), ids(&pv), pv.frames.len()), (1, first, 2));
        assert!(far == Preview::default().frame(&tl, 2., (128, 72)));
    }

    // a picture just after a keyframe of a video with reordered pictures is read from that keyframe, and matches reading from the start
    #[test]
    fn seeks_just_past_a_keyframe_start_there() {
        let file = scratch("open").join("a.mp4");
        film(&file, "testsrc=s=64x36:r=30:d=2", &["-bf", "2", "-g", "30", "-sc_threshold", "0"]);
        let src: String = file.to_string_lossy().into();
        let tl = timeline(30, (64, 36), 2., vec![footage(&src, (64, 36), 2.)]);
        until(|| keys(&src).is_some());
        let mut pv = Preview::default();
        let read = (0..=35).map(|i| pv.frame(&tl, i as f64 / 30., (64, 36))).last();
        assert_eq!(begin(&src, 35), 32);
        assert!(read.unwrap() == Preview::default().frame(&tl, 35. / 30., (64, 36)));
    }

    // a video's keyframes are kept with its other probe answers, so the next session knows them without reading the whole file again
    #[test]
    fn keyframes_are_remembered() {
        let file = scratch("kept").join("a.mp4");
        film(&file, "testsrc=s=64x36:r=30:d=1.9", &["-bf", "2", "-g", "30", "-sc_threshold", "0"]);
        let src: String = file.to_string_lossy().into();
        until(|| keys(&src).is_some());
        let kept = key(&asking(&src, "v", "packet=pts,flags"), &src).map(|k| k + "\nkeys");
        assert_eq!(memo(kept, || (String::new(), false)), "0 30");
    }

    // keyframes read while their video changes on disk are not kept, and a video already being read is not read twice at once
    #[test]
    fn keyframes_of_a_changing_video_are_read_once_and_dropped() {
        let file = scratch("changing").join("a.mp4");
        film(&file, "testsrc=s=64x36:r=30:d=1.9", &["-bf", "2", "-g", "30", "-sc_threshold", "0"]);
        let src: String = file.to_string_lossy().into();
        let asked = || key(&asking(&src, "v", "packet=pts,flags"), &src).map(|k| k + "\nkeys");
        let kept = |asked: Option<String>| memo(asked, || (String::new(), false));
        let wait = || until(|| !SCANS.lock().unwrap().contains(&src));
        let (gate, was) = (turn(src.clone()), asked());
        let held = gate.lock();
        assert!(keys(&src).is_none());
        let at = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1 << 30);
        fs::File::options().append(true).open(&file).unwrap().set_modified(at).unwrap();
        drop(held);
        wait();
        assert!(kept(was).is_empty() && kept(asked()).is_empty() && !KEYS.lock().unwrap().contains_key(&src));
        let held = gate.lock();
        KNOWN.lock().unwrap().remove(&src);
        assert!(keys(&src).is_none());
        KEYS.lock().unwrap().remove(&src);
        assert!(keys(&src).is_none() && !KEYS.lock().unwrap().contains_key(&src));
        drop(held);
        wait();
        assert!(keys(&src).is_some() && kept(asked()) == "0 30");
    }

    // keyframes read from a video that ends early are used but not stored, so a read cut short by a failing drive is tried again next time
    #[test]
    fn keyframes_of_a_cut_short_video_are_not_stored() {
        let dir = scratch("cut");
        let (whole, file) = (dir.join("whole.mp4"), dir.join("a.mp4"));
        film(
            &whole,
            "testsrc=s=64x36:r=30:d=6",
            &["-bf", "2", "-g", "30", "-sc_threshold", "0", "-movflags", "+faststart"],
        );
        let bytes = fs::read(&whole).unwrap();
        fs::write(&file, &bytes[..bytes.len() / 2]).unwrap();
        let src: String = file.to_string_lossy().into();
        assert!(keys(&src).is_none());
        until(|| !SCANS.lock().unwrap().contains(&src));
        let kept = key(&asking(&src, "v", "packet=pts,flags"), &src).map(|k| k + "\nkeys");
        assert!(memo(kept, || ("unread".into(), false)) == "unread" && keys(&src).is_some());
    }

    // a video where every picture is a keyframe stores an empty keyframe list, since opening at a picture is already the cheapest way to it
    #[test]
    fn intra_videos_store_no_keyframe_list() {
        let file = scratch("intra").join("a.mov");
        film(&file, "testsrc=s=64x36:r=30:d=2", &["-c:v", "prores_ks"]);
        let src: String = file.to_string_lossy().into();
        assert!(keys(&src).is_none());
        until(|| !SCANS.lock().unwrap().contains(&src));
        let kept = key(&asking(&src, "v", "packet=pts,flags"), &src).map(|k| k + "\nkeys");
        assert!(memo(kept, || ("unread".into(), false)).is_empty() && keys(&src).is_none());
    }

    // during playback, videos whose clips have ended are closed, keeping only the current one and the next
    #[test]
    fn playing_closes_decoders_left_behind() {
        let dir = scratch("behind");
        let files: Vec<String> = ["a", "b", "c"]
            .map(|n| dir.join(format!("{n}.mp4")).to_string_lossy().into())
            .into();
        for f in &files {
            film(Path::new(f), "testsrc=s=64x36:r=30:d=1", &[]);
        }
        let part = |i: usize| Clip {
            start: i as f64,
            ..footage(&files[i], (64, 36), i as f64 + 1.)
        };
        let tl = timeline(30, (64, 36), 3., (0..3).map(part).collect());
        let mut pv = Preview {
            live: true,
            ..Preview::default()
        };
        for k in 0..40 {
            pv.frame(&tl, k as f64 / 30., (64, 36));
        }
        let mut open: Vec<&String> = pv.decoders.iter().map(|(k, _)| &k.0).collect();
        open.sort();
        assert_eq!(open, [&files[1], &files[2]]);
    }

    // frames past the end of a video file do not make the preview reopen the file over and over
    #[test]
    fn file_ends_start_no_decoders() {
        let file = scratch("end").join("a.mp4");
        film(&file, "testsrc=s=64x36:r=30:d=1", &[]);
        let (mut pv, key) = (Preview::default(), (file.to_string_lossy().into_owned(), 64, 36, [0, 0, 64, 36]));
        let mut shown = |ks: std::ops::Range<i64>| ks.filter(|k| pv.video(key.clone(), *k, (30., 1.), false, None).is_some()).count();
        assert_eq!(shown(20..31), 10);
        film(&file, "testsrc=s=64x36:r=30:d=3", &[]);
        assert_eq!(shown(31..61), 0);
    }

    // a sound's waveform covers at most a day of audio, however odd the file
    #[test]
    fn waves_stop_after_a_day() {
        let file = scratch("slow").join("a.wav");
        film(&file, "aevalsrc=0.5*sin(t):s=1:d=120", &["-c:a", "pcm_u8"]);
        assert_eq!(peaks(&file.to_string_lossy()).len(), DAY.parse::<usize>().unwrap() * 20);
    }

    // an export starts a trimmed clip on the right frame even if an earlier look at the file failed
    #[test]
    fn exports_ask_again_after_a_failed_look() {
        let _tidy = TIDY.read();
        let dir = scratch("again");
        let (file, out) = (dir.join("a.mp4"), dir.join("out.mp4").to_string_lossy().into_owned());
        let path = file.to_string_lossy().into_owned();
        lands(&path, 0.38, 0.);
        film(&file, "color=black:s=64x36:r=30:d=1,geq=lum='N*12':cb=128:cr=128", &["-bf", "2"]);
        let c = Clip {
            src_in: 0.38,
            opacity: Val::Fixed(0.999),
            ..footage(&path, (64, 36), 0.2)
        };
        crate::render(&timeline(30, (64, 36), 0.2, vec![c]), &out, &Default::default(), |_| {}).unwrap();
        let first = grays(&out)[18 * 64 + 32];
        assert!(first.abs_diff(12 * 12) < 5, "{first}");
    }

    // opening a project works out up front where every trimmed clip starts, so drawing frames never stops for it,
    // also for a clip beside a dissolve, played forwards or reversed, and in a file whose picture starts after its sound
    #[test]
    fn warming_finds_every_first_frame() {
        let dir = scratch("warm");
        let [file, late] = ["a.mp4", "late.mp4"].map(|f| dir.join(f));
        film(&file, "testsrc=s=64x36:r=30:d=2", &["-bf", "2"]);
        let [file, late] = [file, late].map(|f| f.to_string_lossy().into_owned());
        let args = ["-v", "error", "-itsoffset", "0.7", "-i", &file, "-f", "lavfi", "-i", "sine=d=2.7"];
        assert!(
            origami_lang::status(ffmpeg().args(args).args(["-c:v", "copy", &late]))
                .unwrap()
                .success()
        );
        for path in [file, late] {
            let clips: Vec<Clip> = (0..6)
                .map(|i| Clip {
                    start: i as f64 * 0.2,
                    src_in: 0.1 + i as f64 * 0.13,
                    reverse: i % 2 == 0,
                    handles: if i % 2 == 0 { (0., 0.05) } else { (0.05, 0.) },
                    ..footage(&path, (64, 36), (i + 1) as f64 * 0.2)
                })
                .collect();
            let tl = timeline(30, (64, 36), 1.2, clips);
            let found = |tl: &Timeline| {
                let lands = LANDS.lock().unwrap();
                tl.clips
                    .iter()
                    .filter(|c| lands.contains_key(&(path.clone(), (c.src_in + 0.05 + shift(&path)).to_bits())))
                    .count()
            };
            assert!(probe(&path).6 > 0 && (shift(&path) > 0.5) == path.ends_with("late.mp4") && found(&tl) == 0);
            warm(&tl, 0.);
            assert_eq!(found(&tl), 6, "{path}");
        }
    }

    // before a frame is drawn, the clips on screen and the next cut are prepared together,
    // and later cuts are left for later
    #[test]
    fn frames_find_their_first_frames_together() {
        let file = scratch("near").join("a.mp4");
        film(&file, "testsrc=s=64x36:r=30:d=2", &["-bf", "2"]);
        let path = file.to_string_lossy().into_owned();
        let cut = |i: usize, start: f64| Clip {
            start,
            src_in: 0.1 + i as f64 * 0.13,
            ..footage(&path, (64, 36), start + 0.2)
        };
        let tl = timeline(
            30,
            (64, 36),
            0.8,
            vec![cut(0, 0.), cut(1, 0.), cut(2, 0.2), cut(3, 0.2), cut(4, 0.4)],
        );
        near(&tl, 0.);
        let lands = LANDS.lock().unwrap();
        let found: Vec<bool> = tl
            .clips
            .iter()
            .map(|c| lands.contains_key(&(path.clone(), c.src_in.to_bits())))
            .collect();
        assert_eq!(found, [true, true, true, true, false]);
    }

    // several images that appear in the same frame each land in their own place
    #[test]
    fn pictures_in_one_frame_keep_their_places() {
        let dir = scratch("pictures");
        let at = |color: &str, x: f64| {
            let file = dir.join(format!("{color}.png"));
            film(&file, &format!("color={color}:s=40x20"), &["-frames:v", "1"]);
            Clip {
                src: file.to_string_lossy().into(),
                pos: (Some(Val::Fixed(x)), Some(Val::Fixed(0.))),
                ..clip("image", "")
            }
        };
        let tl = timeline(30, (80, 20), 1., vec![at("red", 0.), at("blue", 0.5)]);
        let mut pv = Preview::default();
        let px = pv.frame(&tl, 0., (80, 20));
        let bgr = |x: usize| (px[x * 4] > 200, px[x * 4 + 2] > 200);
        assert_eq!((bgr(10), bgr(50)), ((false, true), (true, false)));
        assert_eq!(pv.frame(&tl, 0., (80, 20)), px);
    }

    // during playback, images about to appear are loaded ahead of time within the memory limit,
    // and a changed image file is loaded again
    #[test]
    fn coming_pictures_are_read_ahead() {
        let dir = scratch("ahead");
        let paint = |i: usize, color: &str| {
            film(
                &dir.join(format!("{i}.png")),
                &format!("color={color}:s=40x20"),
                &["-frames:v", "1"],
            )
        };
        let flash = |i: usize| {
            paint(i, &format!("#{:02x}0000", 100 + i * 10));
            Clip {
                src: dir.join(format!("{i}.png")).to_string_lossy().into(),
                start: i as f64 / 30.,
                end: (i + 1) as f64 / 30.,
                ..clip("image", "")
            }
        };
        let tl = timeline(30, (40, 20), 1., (0..12).map(flash).collect());
        let fresh = |i: usize| Preview::default().frame(&tl, i as f64 / 30., (40, 20));
        let mut pv = Preview {
            room: 16 * (4 * 3200 + 1),
            most: 3,
            live: true,
            ..Default::default()
        };
        let rest = |pv: &Preview| {
            while !pv.soon.values().all(JoinHandle::is_finished) {
                thread::yield_now();
            }
        };
        pv.frame(&tl, 0., (40, 20));
        assert!(pv.soon.is_empty());
        pv.frame(&tl, 1. / 30., (40, 20));
        assert_eq!(pv.soon.len(), 3);
        rest(&pv);
        paint(3, "blue");
        for i in 2..6 {
            assert_eq!(pv.frame(&tl, i as f64 / 30., (40, 20)), fresh(i));
            rest(&pv);
            assert_eq!(pv.soon.len(), 4);
        }
        pv.frame(&tl, 0., (40, 20));
        assert!(pv.soon.is_empty());
        let mut still = Preview::default();
        (0..3).for_each(|i| drop(still.frame(&tl, i as f64 / 30., (40, 20))));
        assert!(still.soon.is_empty());
    }

    // a file that could not be read is checked again later, so it works once it becomes readable
    #[test]
    fn failed_probes_are_asked_again() {
        let file = scratch("unread").join("a.mp4");
        fs::write(&file, "not a film").unwrap();
        let path = file.to_string_lossy();
        assert_eq!(probe(&path).2, 0.);
        film(&file, "testsrc=s=64x36:r=30:d=1", &[]);
        let rates: Vec<f64> = (0..301).map(|_| probe(&path).2).collect();
        assert!(rates[..300].iter().all(|n| *n == 0.) && rates[300] == 30.);
    }

    // a trimmed clip whose start frame could not be found is checked again later, once the file is readable
    #[test]
    fn failed_lands_are_asked_again() {
        let file = scratch("unlanded").join("a.mp4");
        fs::write(&file, "not a film").unwrap();
        let path = file.to_string_lossy();
        assert_eq!(lands(&path, 0.51, 0.), 0.51);
        film(&file, "testsrc=s=64x36:r=30:d=1", &[]);
        let found: Vec<f64> = (0..301).map(|_| lands(&path, 0.51, 0.)).collect();
        assert!(found[..300].iter().all(|t| *t == 0.51) && found[300] > 0.52);
    }

    // once an unreadable file becomes readable, the preview shows its real pictures instead of stale ones
    #[test]
    fn recovered_probes_drop_old_frames() {
        let file = scratch("healed").join("a.mp4");
        fs::write(&file, "not a film").unwrap();
        let path = file.to_string_lossy().into_owned();
        assert_eq!(probe(&path).2, 0.);
        film(
            &file,
            "color=black:s=64x36:r=25:d=2,format=yuv444p,geq=lum='16+4*N':cb=128:cr=128",
            &[],
        );
        let tl = timeline(30, (64, 36), 2., vec![footage(&path, (64, 36), 2.)]);
        let shown = |pv: &mut Preview| (0..30).map(|k| pv.frame(&tl, k as f64 / 30., (64, 36))).collect::<Vec<_>>();
        let mut pv = Preview::default();
        shown(&mut pv);
        (0..301).for_each(|_| drop(probe(&path)));
        assert!(shown(&mut pv) == shown(&mut Preview::default()));
    }

    // a cut in a file whose video starts after its sound shows the same frame in the preview as in the export,
    // also when its frames are unevenly spaced
    #[test]
    fn late_videos_match_export() {
        let _tidy = TIDY.read();
        let dir = scratch("late-video");
        let uneven = (",setpts='(N+floor(N/3))/30/TB'", &["-fps_mode", "passthrough", "-bf", "2"][..]);
        let ends = [
            (3.4667, 4.2, 3., vec![5]),
            (4.5, 4.9, 1., vec![10, 11, 12, 13]),
            (5.1, 5.3, 1., vec![24; 6]),
        ];
        for (name, (pace, more), cuts) in [
            ("even", ("", &[][..]), &ends[..]),
            ("uneven", uneven, &[(3.4667, 4.2, 3., vec![4])]),
        ] {
            let [base, late] = ["base", "late"].map(|f| dir.join(format!("{f}-{name}.mp4")).to_string_lossy().to_string());
            let src = format!("color=black:s=64x36:r=30:d=5,format=yuv420p,geq=lum='16+8*mod(N,25)':cb=128:cr=128{pace}");
            film(
                Path::new(&base),
                &src,
                &[&["-c:v", "mpeg4", "-q:v", "2", "-g", "12"], more].concat(),
            );
            let args = ["-v", "error", "-itsoffset", "0.7", "-i", &base, "-f", "lavfi", "-i", "sine=d=6"];
            let args = [&args[..], &["-c:v", "copy", &late]].concat();
            assert!(origami_lang::status(ffmpeg().args(args)).unwrap().success());
            let out = dir.join("out.mp4").to_string_lossy().to_string();
            let frame = |lum: u8| (lum as f64 * 219. / 255. / 8.).round() as i64;
            for (from, to, speed, first) in cuts {
                let cut = format!("settings({{ size: [64, 36] }})\nvideo('late-{name}.mp4').trim({from}, {to}).speed({speed})");
                let tl = script(&dir, &cut);
                crate::render(&tl, &out, &Default::default(), |_| {}).unwrap();
                let px = grays(&out);
                let made: Vec<i64> = px.chunks(64 * 36).map(|f| frame(f[18 * 64 + 32])).collect();
                let shown = |k| frame(Preview::default().frame(&tl, k as f64 / 30., (64, 36))[(18 * 64 + 32) * 4]);
                assert_eq!(made[..first.len()], first[..], "{name} {from}");
                assert_eq!(made, (0..made.len()).map(shown).collect::<Vec<_>>(), "{name} {from}");
            }
        }
    }

    // a fade on footage at another frame rate than the project's is as deep on each frame of the export as in the preview
    #[test]
    fn fades_step_once_a_frame() {
        let _tidy = TIDY.read();
        let dir = scratch("fade-rate");
        film(&dir.join("black.mp4"), "color=black:s=64x36:r=24:d=2", &[]);
        let src = "settings({ size: [64, 36], fps: 30 })\nstack(color('#fff').for(2), video('black.mp4').fade(0.5, 0.5))";
        let (tl, out) = (script(&dir, src), dir.join("out.mp4").to_string_lossy().to_string());
        crate::render(&tl, &out, &Default::default(), |_| {}).unwrap();
        let made: Vec<i32> = grays(&out).chunks(64 * 36).map(|f| f[18 * 64 + 32] as i32).collect();
        let shown = |k| Preview::default().frame(&tl, k as f64 / 30., (64, 36))[(18 * 64 + 32) * 4] as i32;
        let far: Vec<_> = (0..made.len()).filter(|k| (made[*k] - shown(*k)).abs() > 3).collect();
        assert!(made[1] < 250 && far.is_empty(), "{far:?} {made:?}");
    }

    // a recording at about the project's frame rate whose frames come a few milliseconds early or late, or with one
    // missing now and then, shows each of its frames once and in order, in the preview and in the export, and at
    // another rate or speed it steps as evenly as footage with steady frame times would, however rough its times
    // are and after a pause in the recording
    #[test]
    fn uneven_recordings_show_every_frame() {
        let _tidy = TIDY.read();
        let dir = scratch("uneven");
        let path = |name: &str| dir.join(name).to_string_lossy().to_string();
        let code = "geq=lum='16+10*if(lt(X,32),mod(N+1,16),floor((N+1)/16))':cb=128:cr=128";
        let late = "N*3000+720*eq(mod(N,3),1)";
        let lost = "N*3000+3000*floor(N/20)+90*(mod(N*7919+3,7)-3)";
        let gap = "N*3600+3600*gte(N,10)";
        let fast = "trunc(N*1500+300+270*sin(N*2.4))";
        let rough = "N*3000+90*(mod(N*7919+12,25)-12)";
        let paused = "N*3000+720*eq(mod(N,3),1)+180000*gte(N,12)";
        let drift = "trunc(N*3000+N*N*3+900*sin(N*N))";
        let harsh = "trunc(N*3000+1500+1080*sin(N*N))";
        for (name, times) in [
            ("late.mp4", late),
            ("lost.mp4", lost),
            ("gap.mp4", gap),
            ("fast.mp4", fast),
            ("rough.mp4", rough),
            ("paused.mp4", paused),
            ("drift.mp4", drift),
            ("harsh.mp4", harsh),
        ] {
            let src = format!("color=black:s=64x36:r=90000:d=1,format=yuv420p,{code},setpts='{times}'");
            let clock = ["-fps_mode", "passthrough", "-frames:v", "60", "-video_track_timescale", "90000"];
            film(
                Path::new(&path(name)),
                &src,
                &[&["-c:v", "mpeg4", "-q:v", "2", "-g", "12"], &clock[..]].concat(),
            );
        }
        for (from, to) in [("late.mp4", "web.mkv"), ("harsh.mp4", "harsh.mkv")] {
            let args = ["-v", "error", "-i", &path(from), "-c", "copy", &path(to)];
            assert!(origami_lang::status(ffmpeg().args(args)).unwrap().success());
        }
        let digit = |lum: u8| (lum as f64 * 219. / 255. / 10.).round() as i64;
        let read = |px: &[u8], step: usize| digit(px[(18 * 64 + 16) * step]) + 16 * digit(px[(18 * 64 + 48) * step]) - 1;
        let out = path("out.mp4");
        for (clip, held) in [
            ("video('late.mp4')", 0),
            ("video('web.mkv')", 0),
            ("video('lost.mp4')", 2),
            ("stack(color('#fff').for(3), video('late.mp4').at(0.05))", 0),
        ] {
            let tl = script(&dir, &format!("settings({{ size: [64, 36], fps: 30 }})\n{clip}"));
            crate::render(&tl, &out, &Default::default(), |_| {}).unwrap();
            let made: Vec<i64> = grays(&out).chunks(64 * 36).map(|f| read(f, 1)).collect();
            let shown = |k| read(&Preview::default().frame(&tl, k as f64 / 30., (64, 36)), 4);
            let from = made.iter().position(|n| *n == 0).unwrap();
            let steps: Vec<i64> = made[from..from + 56].windows(2).map(|w| w[1] - w[0]).collect();
            assert!(steps.iter().all(|s| *s == 0 || *s == 1), "{clip} {made:?}");
            assert_eq!(steps.iter().filter(|s| **s == 0).count(), held, "{clip} {made:?}");
            assert_eq!(made, (0..made.len()).map(shown).collect::<Vec<_>>(), "{clip}");
        }
        for (fps, clip, first) in [
            (30, "video('late.mp4').speed(2)", &[0, 2, 4, 6, 8, 10, 12, 14][..]),
            (30, "video('gap.mp4')", &[0, 0, 1, 2, 3, 4, 5, 5, 6, 7, 8, 9, 9, 9, 10]),
            (24, "video('web.mkv')", &[0, 1, 2, 3, 5, 6, 7, 8, 10]),
            (
                24,
                "video('lost.mp4')",
                &[0, 1, 2, 3, 5, 6, 7, 8, 10, 11, 12, 13, 15, 16, 17, 18, 19, 20],
            ),
            (30, "video('fast.mp4')", &[0, 2, 4, 6, 8, 10, 12, 14, 16, 18, 20]),
            (30, "video('rough.mp4').speed(2)", &[0, 2, 4, 6, 8, 10, 12, 14, 16, 18, 20]),
            (24, "video('paused.mp4')", &[0, 1, 2, 3, 5, 6, 7, 8, 10, 11, 11, 11]),
            (24, "video('drift.mp4')", &[0, 1, 3, 4, 5, 6, 7, 8, 10, 11, 12, 14, 15, 16, 17, 19]),
            (
                30,
                "video('drift.mp4').speed(2)",
                &[0, 2, 4, 6, 8, 10, 12, 14, 16, 18, 20, 21, 23, 25, 27, 29],
            ),
            (24, "video('harsh.mp4')", &[0, 1, 2, 3, 5, 6, 7, 8, 10, 11, 12, 13]),
            (30, "video('harsh.mp4').speed(2)", &[0, 2, 4, 6, 8, 10, 12, 14]),
            (24, "video('harsh.mkv')", &[0, 1, 3, 4, 5, 7, 7, 8, 10, 11, 13, 14, 15, 17]),
        ] {
            let tl = script(&dir, &format!("settings({{ size: [64, 36], fps: {fps} }})\n{clip}"));
            crate::render(&tl, &out, &Default::default(), |_| {}).unwrap();
            let made: Vec<i64> = grays(&out).chunks(64 * 36).map(|f| read(f, 1)).collect();
            let shown = |k| read(&Preview::default().frame(&tl, k as f64 / fps as f64, (64, 36)), 4);
            assert_eq!(&made[..first.len()], first, "{clip}");
            assert_eq!(made, (0..made.len()).map(shown).collect::<Vec<_>>(), "{clip}");
        }
        let look = "vignette({ amount: -5, midpoint: 0, roundness: 0, feather: 40 })";
        let tl = script(&dir, &format!("settings({{ size: [64, 36], fps: 24 }})\nvideo('drift.mp4').{look}"));
        crate::render(&tl, &out, &Default::default(), |_| {}).unwrap();
        assert!(grays(&out)[0] < 4);
    }

    // a video whose rate is neither whole nor a TV rate is read frame by frame when its first 512 frames stray from
    // that rate or it has fewer, and is taken as steady when they keep it, with B-frames or without
    #[test]
    fn odd_rates_are_read_frame_by_frame() {
        let _tidy = TIDY.read();
        let dir = scratch("odd-rates");
        let rough = "setts=pts='PTS+if(eq(mod(N,3),1),20,0)':dts=PTS";
        for (name, rate, len, more, read) in [
            ("30.mp4", "30", 2, &["-video_track_timescale", "15360"][..], false),
            ("2997.mp4", "2997/100", 2, &["-video_track_timescale", "2997"], false),
            ("short.mp4", "25/2", 2, &["-video_track_timescale", "12800"], true),
            ("long.mp4", "25/2", 60, &["-video_track_timescale", "12800"], false),
            ("deep.mp4", "2398/100", 30, &["-video_track_timescale", "2398", "-bf", "3"], false),
            ("rough.mkv", "25/2", 60, &["-bf", "0", "-bsf:v", rough], true),
        ] {
            let file = dir.join(name);
            film(&file, &format!("color=black:s=64x36:r={rate}:d={len}"), more);
            assert_eq!(!probe(&file.to_string_lossy()).8.0.is_empty(), read, "{name}");
        }
    }

    // footage at another frame rate than the project's, sped up or slowed, in a file whose clock ticks once a frame,
    // in milliseconds or in a GIF, shows the source frame that is on screen at each output frame's time, in the preview
    // and in the export, and a clip that starts between two ticks of its file's clock is there from its first frame
    #[test]
    fn frames_follow_the_clock() {
        let _tidy = TIDY.read();
        let dir = scratch("clock");
        for (name, rate, clock) in [
            ("n24.mp4", "24", &[][..]),
            ("n30.mp4", "30", &[]),
            ("n60.mp4", "60", &[]),
            ("n24.avi", "24", &[]),
            ("n30.avi", "30", &[]),
            ("n2997.avi", "30000/1001", &[]),
            ("n30.mov", "30", &["-video_track_timescale", "30"]),
            ("m30.mkv", "30", &[]),
            ("m60.mkv", "60", &[]),
            ("m2997.mkv", "30000/1001", &[]),
        ] {
            let code = "geq=lum='16+10*if(lt(X,32),mod(N+1,16),floor((N+1)/16))':cb=128:cr=128";
            let src = format!("color=black:s=64x36:r={rate}:d=2,format=yuv420p,{code}");
            film(
                &dir.join(name),
                &src,
                &[&["-c:v", "mpeg4", "-q:v", "2", "-g", "12"], clock].concat(),
            );
        }
        let digit = |lum: u8| (lum as f64 * 219. / 255. / 10.).round() as i64;
        let read = |px: &[u8], step: usize| digit(px[(18 * 64 + 16) * step]) + 16 * digit(px[(18 * 64 + 48) * step]) - 1;
        let out = dir.join("out.mp4").to_string_lossy().to_string();
        let (white, join) = (
            "stack(color('#fff').for(3), ",
            "cat(video('n30.mp4').trim(0, 0.5), video('n2997.avi'))",
        );
        for (clip, first, last) in [
            (
                &format!("{white}video('n30.mp4').at(0.075))")[..],
                &[373, 373, 373, 1, 2, 3, 4, 5, 6, 7][..],
                &[][..],
            ),
            ("video('n24.mp4')", &[0, 0, 1, 2, 3, 4, 4, 5], &[43, 44, 44, 45, 46, 47]),
            ("video('n60.mp4')", &[0, 2, 4, 6, 8, 10, 12, 14], &[108, 110, 112, 114, 116, 118]),
            (
                "video('n30.mp4').trim(0.2, 1.4).speed(4)",
                &[6, 10, 14, 18, 22, 26, 30, 34],
                &[18, 22, 26, 30, 34, 38],
            ),
            (
                "video('n30.mp4').trim(0, 1).speed(0.5)",
                &[0, 0, 1, 1, 2, 2, 3, 3],
                &[27, 27, 28, 28, 29, 29],
            ),
            ("video('n24.mp4').speed(2)", &[0, 1, 3, 4, 6, 8, 9, 11], &[38, 40, 41, 43, 44, 46]),
            ("video('n24.mp4').speed(0.5)", &[0, 0, 0, 1, 1, 2, 2, 2], &[45, 46, 46, 46, 47, 47]),
            ("video('n24.avi')", &[0, 0, 1, 2, 3, 4, 4, 5], &[43, 44, 44, 45, 46, 47]),
            ("video('n30.avi')", &[0, 1, 2, 3, 4, 5, 6, 7], &[54, 55, 56, 57, 58, 59]),
            ("video('n30.mov')", &[0, 1, 2, 3, 4, 5, 6, 7], &[54, 55, 56, 57, 58, 59]),
            ("video('n2997.avi')", &[0, 1, 2, 3, 4, 5, 6, 7], &[54, 55, 56, 57, 58, 59]),
            ("video('m2997.mkv')", &[0, 1, 2, 3, 4, 5, 6, 7], &[54, 55, 56, 57, 58, 59]),
            ("video('n24.avi').speed(2)", &[0, 1, 3, 4, 6, 8, 9, 11], &[38, 40, 41, 43, 44, 46]),
            ("video('n24.avi').speed(5)", &[0, 4, 8, 12, 16, 20, 24, 28], &[32, 36, 40, 44]),
            ("video('n2997.avi').speed(2)", &[0, 1, 3, 5, 7, 9, 11, 13], &[]),
            ("video('m30.mkv').speed(5)", &[0, 5, 10, 15, 20, 25, 30, 35], &[40, 45, 50, 55]),
            ("video('m60.mkv').speed(4)", &[0, 8, 16, 24, 32, 40, 48, 56], &[]),
            (
                &format!("{white}video('n24.avi').at(0.1))"),
                &[373, 373, 373, 0, 0, 1, 2, 3, 4, 4],
                &[],
            ),
            (
                &format!("{white}video('n2997.avi').at(0.1))"),
                &[373, 373, 373, 0, 1, 2, 3, 4, 5, 6],
                &[],
            ),
            (
                &format!("{white}video('n24.avi').trim(0, 1.5).speed(5).at(0.12))"),
                &[373, 373, 373, 373, 1, 5, 9, 13, 17],
                &[],
            ),
            (
                &format!("{white}video('n30.mp4').speed(2).at(0.066667))"),
                &[373, 373, 0, 2, 4, 6, 8, 10],
                &[],
            ),
            (
                &format!("{white}video('n24.mp4').at(0.066667))"),
                &[373, 373, 0, 0, 1, 2, 3, 4, 4, 5],
                &[],
            ),
            (join, &[], &[]),
        ] {
            let tl = script(&dir, &format!("settings({{ size: [64, 36], fps: 30 }})\n{clip}"));
            crate::render(&tl, &out, &Default::default(), |_| {}).unwrap();
            let made: Vec<i64> = grays(&out).chunks(64 * 36).map(|f| read(f, 1)).collect();
            let shown = |k| read(&Preview::default().frame(&tl, k as f64 / 30., (64, 36)), 4);
            assert_eq!((&made[..first.len()], &made[made.len() - last.len()..]), (first, last), "{clip}");
            assert_eq!(made, (0..made.len()).map(shown).collect::<Vec<_>>(), "{clip}");
            assert!(clip != join || made[12..18] == [12, 13, 14, 0, 1, 2], "{made:?}");
        }
        film(
            &dir.join("g25.gif"),
            "color=black:s=64x36:r=25:d=2,format=gray,geq=lum='255*eq(X,N)'",
            &[],
        );
        let lit = |px: &[u8], step: usize| (0..64).max_by_key(|x| px[(18 * 64 + x) * step]).unwrap();
        for (fps, clip, from, first) in [
            (30, "video('g25.gif')", 0, [0, 0, 1, 2, 3, 4, 5, 5]),
            (
                60,
                "stack(color('#fff').for(3), video('g25.gif').at(0.05))",
                3,
                [0, 0, 0, 1, 1, 2, 2, 2],
            ),
        ] {
            let tl = script(&dir, &format!("settings({{ size: [64, 36], fps: {fps} }})\n{clip}"));
            crate::render(&tl, &out, &Default::default(), |_| {}).unwrap();
            let made: Vec<usize> = grays(&out).chunks(64 * 36).map(|f| lit(f, 1)).collect();
            let shown = |k| lit(&Preview::default().frame(&tl, k as f64 / fps as f64, (64, 36)), 4);
            assert_eq!(made[from..from + 8], first, "{clip}");
            assert_eq!(made, (0..made.len()).map(shown).collect::<Vec<_>>(), "{clip}");
        }
    }

    fn coded(dir: &Path, gop: &str) {
        let path = |name: &str| dir.join(name).to_string_lossy().to_string();
        let code = "geq=lum='16+10*if(lt(X,32),mod(N+1,16),floor((N+1)/16))':cb=128:cr=128";
        let uneven = ",setpts='N*3000+720*eq(mod(N,3),1)'";
        let clock = ["-fps_mode", "passthrough", "-frames:v", "120", "-video_track_timescale", "90000"];
        for (name, rate, times, more) in [
            ("n24", "24", "", &[][..]),
            ("n25", "25", "", &[]),
            ("n30", "30", "", &[]),
            ("n2997", "30000/1001", "", &[]),
            ("avi", "30000/1001", "", &["-f", "avi"]),
            ("n60", "60", "", &[]),
            ("uneven", "90000", uneven, &clock),
        ] {
            let len = if name == "uneven" { 1 } else { 4 };
            let src = format!("color=black:s=64x36:r={rate}:d={len},format=yuv420p,{code}{times}");
            let base = path(&format!("{name}.mp4"));
            film(
                Path::new(&base),
                &src,
                &[&["-c:v", "mpeg4", "-q:v", "2", "-sc_threshold", "1000000000", "-g", gop], more].concat(),
            );
            let late = path(&format!("late-{name}.mp4"));
            let args = ["-v", "error", "-itsoffset", "0.7", "-i", &base, "-f", "lavfi", "-i", "sine=d=5"];
            let args = [&args[..], &["-c:v", "copy", &late]].concat();
            assert!(origami_lang::status(ffmpeg().args(args)).unwrap().success());
        }
    }

    // footage at any frame rate, sped up, unevenly timed, in an AVI or starting after its sound keeps its frames when a
    // dissolve is put beside it, trimmed between two of its frames and cut between two of the project's too, and the
    // export shows what the preview shows, with spare and with held frames in the dissolve; an AVI's trim starts on the
    // nearest frame, so it is compared with itself only
    #[test]
    fn frame_rates_mix_with_dissolves_and_late_videos() {
        let _tidy = TIDY.read();
        let dir = scratch("rates-mixed");
        let path = |name: &str| dir.join(name).to_string_lossy().to_string();
        coded(&dir, "12");
        let digit = |lum: u8| (lum as f64 * 219. / 255. / 10.).round() as i64;
        let read = |[a, b]: &[u8; 2]| digit(*a) + 16 * digit(*b) - 1;
        let out = path("out.mp4");
        for name in ["n24", "n25", "n30", "n2997", "avi", "n60", "uneven"] {
            for (fps, a, b) in [
                (30, "v.trim(1.01, 2.01)", "v.trim(2.51, 3.51)"),
                (30, "v.trim(0.52, 2.52).speed(2)", "v.trim(1.03, 3.03).speed(2)"),
                (30, "v.trim(2.9, 3.9)", "v.trim(0, 1)"),
                (30, "v.trim(1.01, 2.025)", "v.trim(2.51, 3.51)"),
                (24, "v.trim(1.01, 2.01)", "v.trim(2.51, 3.51)"),
            ] {
                if name == "avi" && fps == 24 {
                    continue;
                }
                let mut all: Vec<Vec<i64>> = vec![];
                let files = [name.to_string(), format!("late-{name}")];
                for file in files.iter().take(if name == "avi" { 1 } else { 2 }) {
                    let mixed = fps * 3 / 4 - 1..fps * 5 / 4 + 1;
                    for mix in ["", "dissolve(0.5), "] {
                        let head = format!("settings({{ size: [64, 36], fps: {fps} }})\nconst v = video('{file}.mp4').mute()");
                        let tl = script(&dir, &format!("{head}\ncat({a}, {mix}{b})"));
                        crate::render(&tl, &out, &Default::default(), |_| {}).unwrap();
                        let made: Vec<[u8; 2]> = grays(&out).chunks(64 * 36).map(|f| [16, 48].map(|x| f[18 * 64 + x])).collect();
                        let mut pv = Preview::default();
                        let shown: Vec<[u8; 2]> = (0..fps * 2)
                            .map(|k| pv.frame(&tl, k as f64 / fps as f64, (64, 36)))
                            .map(|px| [16, 48].map(|x| px[(18 * 64 + x) * 4]))
                            .collect();
                        let near = |(a, b): (&[u8; 2], &[u8; 2])| (0..2).all(|i| a[i].abs_diff(b[i]) < 5);
                        assert_eq!(made.len(), shown.len());
                        let far: Vec<_> = (0..made.len()).filter(|k| !near((&made[*k], &shown[*k]))).collect();
                        assert!(far.is_empty(), "{file} {fps} {a} {mix}{b}: {far:?} {made:?} {shown:?}");
                        let outside = (0..shown.len()).filter(|k| !mixed.contains(&(*k as i32)));
                        all.push(outside.map(|k| read(&shown[k])).collect());
                    }
                }
                assert!(all.iter().all(|seen| *seen == all[0]), "{name} {fps} {a} {b}: {all:?}");
            }
        }
    }

    // reversed footage beside a dissolve borrows its spare frames from the other end of its trim: a `cat` of reversed
    // clips shows the source frames of the opposite `cat` in the opposite order, at other frame rates, sped up, unevenly
    // timed, starting after its sound, read from a copy and past either end of the file, and the export shows what the
    // preview shows
    #[test]
    fn reversed_videos_dissolve_from_their_other_end() {
        let _tidy = TIDY.read();
        let dir = scratch("reverse-mixed");
        coded(&dir, "288");
        let digit = |lum: u8| (lum as f64 * 219. / 255. / 10.).round() as i64;
        let out = dir.join("out.mp4").to_string_lossy().to_string();
        for name in [
            "n24",
            "n30",
            "n2997",
            "avi",
            "n60",
            "uneven",
            "late-n24",
            "late-n30",
            "late-n2997",
            "late-n60",
            "late-uneven",
        ] {
            let mut copies = 0;
            for (fps, a, b) in [
                (30, "trim(1.01, 2.01)", "trim(2.51, 3.51)"),
                (30, "trim(0.52, 2.52).speed(2)", "trim(1.03, 3.03).speed(2)"),
                (30, "trim(0, 1)", "trim(2.9, 3.9)"),
                (24, "trim(2.9, 3.9)", "trim(0.1, 1.1)"),
            ] {
                let tl = |src: &str| {
                    let head = format!("settings({{ size: [64, 36], fps: {fps} }})\nconst v = video('{name}.mp4').mute()");
                    script(&dir, &format!("{head}\n{src}"))
                };
                let fore = tl(&format!("cat(v.{b}, dissolve(0.5), v.{a})"));
                let back = tl(&format!("cat(v.{a}.reverse(), dissolve(0.5), v.{b}.reverse())"));
                let case = format!("{name} {fps} {a} {b}");
                for (c, twin) in back.clips.iter().zip(fore.clips.iter().rev()) {
                    let cell = |c: &Clip, k: i64| {
                        let t = k as f64 / fps as f64;
                        live(c, t).then(|| Preview::cell(c, t, fps as u32, (64, 36, [0, 0, 64, 36]), false).1)
                    };
                    let seen = |k: i64| Some((cell(c, k)?, cell(twin, fps * 2 - 1 - k)?));
                    let both: Vec<_> = (0..fps * 2).filter_map(seen).collect();
                    assert!(
                        both.len() as i64 >= fps * 5 / 4 && both.iter().all(|(a, b)| a == b),
                        "{case}: {both:?}"
                    );
                    copies += make(c, |_| true).iter().count();
                }
                crate::render(&back, &out, &Default::default(), |_| {}).unwrap();
                let made: Vec<[u8; 2]> = grays(&out).chunks(64 * 36).map(|f| [16, 48].map(|x| f[18 * 64 + x])).collect();
                let mut pv = Preview::default();
                pv.wait = true;
                let mut look = |tl: &Timeline, k: i64| {
                    let px = pv.frame(tl, k as f64 / fps as f64, (64, 36));
                    [16, 48].map(|x| px[(18 * 64 + x) * 4])
                };
                let shown: Vec<_> = (0..fps * 2).map(|k| look(&back, k)).collect();
                let near = |(a, b): (&[u8; 2], &[u8; 2])| (0..2).all(|i| a[i].abs_diff(b[i]) < 5);
                assert!(
                    made.len() == shown.len() && made.iter().zip(&shown).all(near),
                    "{case}: {made:?} {shown:?}"
                );
                for k in (0..fps * 2).filter(|k| (k - fps).abs() > fps / 4 + 1) {
                    let want = look(&fore, fps * 2 - 1 - k);
                    assert_eq!(shown[k as usize].map(digit), want.map(digit), "{case} {k}");
                }
            }
            assert_eq!(copies > 0, name.ends_with("n60"), "{name}");
        }
    }

    // a reversed clip shows byte for byte what a film with its frames written in the opposite order shows, late in its
    // file or not: with keys, steps and functions, blurred along its move by an open shutter in 2d and in space, held to
    // ten frames a second, in a merged group and beside a dissolve, and the export shows what the preview shows
    #[test]
    fn reversed_videos_keep_their_animation() {
        let _tidy = TIDY.read();
        let dir = scratch("reverse-keyed");
        for (name, n) in [("fore", "N"), ("back", "(89-N)")] {
            let base = dir.join(format!("{name}.mov"));
            let src = format!("color=black:s=64x36:r=30:d=3,format=yuv420p,geq=lum='20+2*X+{n}':cb=128:cr=128");
            film(&base, &src, &["-c:v", "ffv1", "-g", "1"]);
            let [base, late] = [base, dir.join(format!("late-{name}.mov"))].map(|f| f.to_string_lossy().to_string());
            let args = ["-v", "error", "-itsoffset", "0.7", "-i", &base, "-f", "lavfi", "-i", "sine=d=4"];
            let args = [&args[..], &["-c:v", "copy", "-c:a", "pcm_s16le", &late]].concat();
            assert!(origami_lang::status(ffmpeg().args(args)).unwrap().success());
        }
        let out = dir.join("out.mp4").to_string_lossy().to_string();
        let moves = ".scale(0.5).centered().pos(keys([0, 0.2], [0.4, 0.8, 'step'], [0.9, 0.3]), t => 0.4 + t / 5).rotate(t => t * 90)";
        let deep = ".scale(0.5).centered().depth(keys([0, 0], [0.5, 0.4], [1, -0.2])).rotateY(t => t * 50).pos(keys([0, 0.3], [0.5, 0.7, 'step']), 0.5)";
        for late in ["", "late-"] {
            for (shutter, scene) in [
                (0, format!("cat(A{moves}, dissolve(0.5), B.opacity(keys([0, 1], [1, 0.4])))")),
                (
                    180,
                    format!("stack(color('#304050').for(2), cat(A{moves}, dissolve(0.4), B{moves}))"),
                ),
                (
                    180,
                    format!("cat(color('#304050').for(0.5), dissolve(0.3), A{deep}, dissolve(0.5), B{deep})"),
                ),
                (
                    360,
                    format!("cat(stack(A{moves}).merge().scale(keys([0, 1], [1, 0.5])), dissolve(0.5), B{deep}.fps(10))"),
                ),
                (0, format!("stack(color('#304050').for(2), A{moves}.fps(10).fade(0.3))")),
            ] {
                let tl = |[a, b]: [&str; 2]| {
                    let head = format!("settings({{ size: [64, 36], fps: 30, shutter: {shutter} }})");
                    script(&dir, &format!("{head}\n{}", scene.replace('A', a).replace('B', b)))
                };
                let cut = |name: &str, from: f64, more: &str| format!("video('{late}{name}.mov').mute().trim({from}, {}){more}", from + 1.);
                let [a, b] = [cut("fore", 1.5, ".reverse()"), cut("fore", 2., ".reverse()")];
                let [c, d] = [cut("back", 0.5, ""), cut("back", 0., "")];
                let (turned, written) = (tl([&a, &b]), tl([&c, &d]));
                let (mut one, mut two) = (Preview::default(), Preview::default());
                let n = (turned.duration * 30.).round() as usize;
                let shown: Vec<_> = (0..n).map(|k| one.frame(&turned, k as f64 / 30., (64, 36))).collect();
                let far: Vec<_> = (0..n)
                    .filter(|k| shown[*k] != two.frame(&written, *k as f64 / 30., (64, 36)))
                    .collect();
                assert!(far.is_empty(), "{late} {shutter} {scene}: {far:?}");
                crate::render(&turned, &out, &Default::default(), |_| {}).unwrap();
                let made = grays(&out);
                assert_eq!(made.len(), n * 64 * 36);
                for (k, (made, shown)) in made.chunks(64 * 36).zip(&shown).enumerate() {
                    let luma = |p: &[u8]| (p[0] as f64 * 0.0722 + p[1] as f64 * 0.7152 + p[2] as f64 * 0.2126).round();
                    let off = made
                        .iter()
                        .zip(shown.chunks(4))
                        .map(|(a, b)| (*a as f64 - luma(b)).abs())
                        .sum::<f64>();
                    assert!(off / 2304. < 2., "{late} {shutter} {scene} {k}: {}", off / 2304.);
                }
            }
        }
    }

    // a film with two pictures in it shows the one marked as the default, at its size, in the preview, in
    // thumbnails and in an export
    #[test]
    fn films_show_their_default_picture() {
        let _tidy = TIDY.read();
        let dir = scratch("two-films");
        let path = |name: &str| dir.join(name).to_string_lossy().to_string();
        film(Path::new(&path("red.mp4")), "color=red:s=128x72:r=30:d=1", &[]);
        film(Path::new(&path("blue.mp4")), "color=blue:s=64x36:r=30:d=1", &[]);
        for (name, first, second, blue) in [
            ("second.mov", "0", "default", true),
            ("first.mov", "default", "0", false),
            ("none.mkv", "0", "0", false),
        ] {
            let args = [
                "-v",
                "error",
                "-i",
                &path("red.mp4"),
                "-i",
                &path("blue.mp4"),
                "-map",
                "0:v",
                "-map",
                "1:v",
                "-c",
                "copy",
            ];
            let marks = ["-disposition:v:0", first, "-disposition:v:1", second, &path(name)];
            assert!(origami_lang::status(ffmpeg().args(args).args(marks)).unwrap().success());
            let tl = script(&dir, &format!("settings({{ size: [64, 36] }})\nvideo('{name}')"));
            assert_eq!(tl.clips[0].w == 64, blue, "{name}");
            let out = path("out.mp4");
            crate::render(&tl, &out, &Default::default(), |_| {}).unwrap();
            let args = ["-v", "error", "-i", &out, "-f", "rawvideo", "-pix_fmt", "bgra", "-"];
            let made = output(ffmpeg().args(args)).unwrap().stdout;
            let shown = Preview::default().frame(&tl, 0.5, (64, 36));
            let small = thumb(&path(name), 0.5, 64, 36, false).unwrap();
            let is_blue = |px: &[u8]| px[(18 * 64 + 32) * 4] > px[(18 * 64 + 32) * 4 + 2];
            assert_eq!([is_blue(&made), is_blue(&shown), is_blue(&small)], [blue; 3], "{name}");
        }
    }

    // .ts and .mpg videos show the same frames in the preview as in the export, including when trimmed
    #[test]
    fn transport_streams_match_export() {
        let _tidy = TIDY.read();
        let dir = scratch("streams");
        let lum = "if(between(Y,60,119),16+8*(N-25*floor(N/25)),255*random(1))";
        let src = format!("color=black:s=320x180:r=30:d=4,format=yuv444p,geq=lum='{lum}':cb=128:cr=128");
        for (file, codec) in [
            (
                "a.ts",
                &["-c:v", "h264_videotoolbox", "-allow_sw", "1", "-bf", "3", "-g", "24", "-c:a", "aac"][..],
            ),
            (
                "h.ts",
                &["-c:v", "hevc_videotoolbox", "-allow_sw", "1", "-bf", "2", "-g", "24", "-c:a", "aac"],
            ),
            ("a.mpg", &["-c:v", "mpeg1video", "-q:v", "3", "-g", "12", "-bf", "2", "-c:a", "ac3"]),
        ] {
            film(
                &dir.join(file),
                &src,
                &[&["-f", "lavfi", "-i", "sine=d=4", "-shortest", "-pix_fmt", "yuv420p"], codec].concat(),
            );
        }
        for (file, fps, trim, frames) in [
            ("a.ts", 30, "trim(0.72, 2.2)", 44),
            ("h.ts", 30, "trim(0.72, 2.2)", 44),
            ("a.mpg", 30, "trim(2.5)", 45),
            ("a.mpg", 24, "trim(0.72, 2.2)", 36),
        ] {
            let tl = script(&dir, &format!("settings({{ fps: {fps}, size: [64, 36] }})\nvideo('{file}').{trim}"));
            let out = dir.join("out.mp4").to_string_lossy().to_string();
            crate::render(&tl, &out, &Default::default(), |_| {}).unwrap();
            let px = grays(&out);
            let mut played = Preview::default();
            let wrong: Vec<usize> = (0..px.len() / (64 * 36))
                .filter(|k| {
                    let t = *k as f64 / fps as f64;
                    let made = px[k * 64 * 36 + 18 * 64 + 32];
                    let [a, b] = [played.frame(&tl, t, (64, 36)), Preview::default().frame(&tl, t, (64, 36))];
                    [a, b].iter().any(|p| p[(18 * 64 + 32) * 4].abs_diff(made) > 4)
                })
                .collect();
            assert!(px.len() == frames * 64 * 36 && wrong.is_empty(), "{file} {trim} {wrong:?}");
        }
    }

    // a clip cut just before a keyframe of an HEVC file with open groups, where that picture is stored after the
    // keyframe, starts on it in the preview and in an export, also with sound at 8 times the speed, and a file with
    // closed groups is read as before
    #[test]
    fn open_groups_start_on_their_frame() {
        let _tidy = TIDY.read();
        let dir = scratch("open-gop");
        let src = "color=black:s=320x180:r=30:d=3,format=yuv420p,geq=lum='16+2*N':cb=128:cr=128";
        let codec = [
            "-c:v",
            "hevc_videotoolbox",
            "-allow_sw",
            "1",
            "-tag:v",
            "hvc1",
            "-b:v",
            "3M",
            "-bf",
            "2",
            "-g",
            "30",
        ];
        for (file, more, marked) in [("open.mp4", &[][..], true), ("closed.mp4", &["-flags", "+cgop"], false)] {
            let path = dir.join(file).to_string_lossy().to_string();
            let inputs = ["-v", "error", "-f", "lavfi", "-i", src, "-f", "lavfi", "-i", "sine=r=48000:d=3"];
            let args = [&inputs, &codec[..], more, &[&path]].concat();
            if !origami_lang::status(ffmpeg().args(args)).unwrap().success() {
                return;
            }
            assert_eq!(
                (lead(&path) > 0., sealed(&path, 1., 3.), sealed(&path, 0., 0.5)),
                (marked, !marked, true)
            );
            let tl = script(
                &dir,
                &format!("settings({{ size: [64, 36] }})\nvideo('{file}').trim(1.966667, 2.1)"),
            );
            let out = dir.join("out.mp4").to_string_lossy().to_string();
            crate::render(&tl, &out, &Default::default(), |_| {}).unwrap();
            let px = grays(&out);
            let made: Vec<u8> = px.chunks(64 * 36).map(|f| f[18 * 64 + 32]).collect();
            let shown = (0..4).map(|k| Preview::default().frame(&tl, k as f64 / 30., (64, 36))[(18 * 64 + 32) * 4]);
            let frames = |lums: Vec<u8>| lums.iter().map(|l| (*l as f64 * 219. / 510.).round() as i64).collect::<Vec<_>>();
            assert_eq!(
                (frames(made), frames(shown.collect())),
                (vec![59, 60, 61, 62], vec![59, 60, 61, 62]),
                "{file}"
            );
            if marked {
                let tl = script(
                    &dir,
                    &format!("settings({{ size: [64, 36] }})\nvideo('{file}').trim(2.133333, 2.4).speed(8)"),
                );
                crate::render(&tl, &out, &Default::default(), |_| {}).unwrap();
            }
        }
    }

    // a rotated or mirrored 10 bit HEVC video, as phones record HDR, shows turned in the preview, forwards, backwards,
    // enlarged and sped up, and in its thumbnail: its top left quarter is white, the one beside it grey, the rest black
    #[test]
    fn rotated_deep_videos_show_upright() {
        let dir = scratch("turned-deep");
        let quarters = "color=black:s=640x360:r=30:d=1,geq=lum='if(lt(Y,180),if(lt(X,320),235,126),16)':cb=128:cr=128";
        let deep = [
            "-c:v",
            "hevc_videotoolbox",
            "-allow_sw",
            "1",
            "-profile:v",
            "main10",
            "-pix_fmt",
            "p010le",
        ];
        film(&dir.join("flat.mp4"), quarters, &deep);
        for (n, turn, (w, h), want) in [
            (0, &["-display_rotation", "90"][..], (180, 320), [1, 0, 2, 0]),
            (1, &["-display_rotation", "180"], (320, 180), [0, 0, 1, 2]),
            (2, &["-display_rotation", "270"], (180, 320), [0, 2, 0, 1]),
            (3, &["-display_hflip"], (320, 180), [1, 2, 0, 0]),
            (4, &["-display_vflip"], (320, 180), [0, 0, 2, 1]),
            (5, &["-display_rotation", "90", "-display_hflip"], (180, 320), [0, 1, 0, 2]),
            (6, &["-display_rotation", "270", "-display_hflip"], (180, 320), [2, 0, 1, 0]),
        ] {
            let path = dir.join(format!("{n}.mov")).to_string_lossy().to_string();
            let mut copy = ffmpeg();
            copy.args(["-v", "error"]).args(turn).arg("-i").arg(dir.join("flat.mp4"));
            assert!(origami_lang::status(copy.args(["-c", "copy", &path])).unwrap().success());
            let lit = |px: &[u8]| [(1, 1), (3, 1), (1, 3), (3, 3)].map(|(x, y)| px[(h * y / 4 * w + w * x / 4) * 4] / 100);
            assert_eq!(lit(&thumb(&path, 0., w, h, false).unwrap()), want, "{turn:?} thumbnail");
            for clip in ["", ".trim(0.3, 0.9)", ".speed(2)", ".scale(1.5)"] {
                let tl = script(&dir, &format!("settings({{ size: [{w}, {h}] }})\nvideo('{n}.mov'){clip}"));
                let mut pv = Preview::default();
                for t in [0., 0.1, 0.4, 0.3, 0.2, 0.1] {
                    assert_eq!(lit(&pv.frame(&tl, t, (w, h))), want, "{turn:?} {clip} {t}");
                }
            }
        }
    }

    // when the hardware stops reading a 10 bit HEVC video, upright or rotated, the preview and the thumbnail go on in
    // software with the same pictures, and a reversed one still gets its copy
    #[test]
    fn deep_videos_go_on_without_hardware() {
        let _tidy = TIDY.read();
        let dir = scratch("deep-soft");
        let deep = "-c:v hevc_videotoolbox -allow_sw 1 -profile:v main10 -pix_fmt p010le -b:v 4M -tag:v hvc1";
        film(
            &dir.join("0.mov"),
            "testsrc2=s=64x36:r=30:d=1",
            &deep.split(' ').collect::<Vec<_>>(),
        );
        let flat = dir.join("0.mov").to_string_lossy().to_string();
        for (name, turn) in [
            ("0.mov", &[][..]),
            ("90.mov", &["-display_rotation", "90"]),
            ("180.mov", &["-display_rotation", "180"]),
            ("flip.mov", &["-display_hflip"]),
        ] {
            if !turn.is_empty() {
                let args = [&["-v", "error"], turn, &["-i", &flat, "-c", "copy"]].concat();
                assert!(origami_lang::status(ffmpeg().args(args).arg(dir.join(name))).unwrap().success());
            }
            let src = dir.join(name).to_string_lossy().to_string();
            let tl = timeline(30, (64, 36), 1., vec![footage(&src, (64, 36), 1.)]);
            let shown = || {
                let mut pv = Preview::default();
                (0..30).map(|k| pv.frame(&tl, k as f64 / 30., (64, 36))).collect::<Vec<_>>()
            };
            let small = || thumb(&src, 0., 64, 36, false).unwrap();
            let want = (shown(), small());
            assert!(!probe(&src).0.is_empty() && want.0[0] != want.0[20], "{name}");
            let fail = || KNOWN.lock().unwrap().get_mut(&src).unwrap().0.0 = &["-no_such_option", "videotoolbox_vld"];
            fail();
            let played = shown();
            let wrong: Vec<usize> = (0..30).filter(|k| played[*k] != want.0[*k]).collect();
            assert!(wrong.is_empty() && probe(&src).0.is_empty(), "{name} {wrong:?}");
            KNOWN.lock().unwrap().remove(&src);
            probe(&src);
            KNOWN.lock().unwrap().get_mut(&src).unwrap().0.0 = &[
                "-bsf:v",
                "noise=amount='if(gt(n,20),1,1000000000)'",
                "-hwaccel",
                "videotoolbox",
                "-hwaccel_output_format",
                "videotoolbox_vld",
                "-threads",
                "1",
            ];
            let played = shown();
            let wrong: Vec<usize> = (0..30).filter(|k| played[*k] != want.0[*k]).collect();
            assert!(wrong.is_empty() && probe(&src).0.is_empty(), "{name} {wrong:?}");
            KNOWN.lock().unwrap().remove(&src);
            probe(&src);
            fail();
            assert!(small() == want.1, "{name}");
        }
        let long = [&deep.split(' ').collect::<Vec<_>>()[..], &["-g", "288"]].concat();
        film(&dir.join("long.mov"), "testsrc2=s=64x36:r=24:d=12", &long);
        let back = script(
            &dir,
            "settings({ size: [64, 36], fps: 24 })\nvideo('long.mov').trim(7, 9).reverse()",
        );
        let src = back.clips[0].src.clone();
        assert!(make(&back.clips[0], |_| false).is_none() && !probe(&src).0.is_empty());
        KNOWN.lock().unwrap().get_mut(&src).unwrap().0.0 = &["-no_such_option", "videotoolbox_vld"];
        assert!(make(&back.clips[0], |_| true).is_some());
        assert!(probe(&src).0.is_empty());
        film(
            &dir.join("plain.mov"),
            "testsrc2=s=64x36:r=24:d=12",
            &["-c:v", "mpeg4", "-g", "288"],
        );
        let back = script(
            &dir,
            "settings({ size: [64, 36], fps: 24 })\nvideo('plain.mov').trim(7, 9).reverse()",
        );
        let src = back.clips[0].src.clone();
        probe(&src);
        KNOWN.lock().unwrap().get_mut(&src).unwrap().0.0 = &["-no_such_option", "videotoolbox"];
        assert!(make(&back.clips[0], |_| true).is_some());
    }

    // a reversed video whose hardware reader stops answering halfway through its copy gets the copy in software
    #[test]
    fn stuck_copies_are_made_in_software() {
        let _tidy = TIDY.write();
        let dir = scratch("stuck");
        let deep = "-c:v hevc_videotoolbox -allow_sw 1 -profile:v main10 -pix_fmt p010le -b:v 4M -tag:v hvc1 -g 288";
        film(
            &dir.join("long.mov"),
            "testsrc2=s=64x36:r=24:d=12",
            &deep.split(' ').collect::<Vec<_>>(),
        );
        let next = script(
            &dir,
            "settings({ size: [64, 36], fps: 24 })\nvideo('long.mov').trim(5, 8).reverse()",
        );
        let src = next.clips[0].src.clone();
        probe(&src);
        KNOWN.lock().unwrap().get_mut(&src).unwrap().0.0 = &[
            "-readrate",
            "0.5",
            "-hwaccel",
            "videotoolbox",
            "-hwaccel_output_format",
            "videotoolbox_vld",
        ];
        thread::scope(|s| {
            let made = s.spawn(|| make(&next.clips[0], |_| true).is_some());
            let tell = |how: &str| {
                let copy = Command::new("pkill").args([how, "-f", &format!("{src}.*ffv1")]).status();
                copy.unwrap().success()
            };
            until(|| made.is_finished() || tell("-STOP"));
            until(|| made.is_finished());
            tell("-CONT");
            assert!(made.join().unwrap() && probe(&src).0.is_empty());
        });
    }

    // an flv film shows and sounds from its first frame to its last in the preview and in an export, both
    // hold its last picture to the end of the clip, and a thumbnail from its first moments has a picture.
    #[test]
    fn flash_video_plays_from_the_start() {
        let _tidy = TIDY.read();
        let dir = scratch("flash");
        let lum = "if(between(Y,60,119),16+8*(N-25*floor(N/25)),255*random(1))";
        let src = format!("color=black:s=320x180:r=30:d=2,format=yuv444p,geq=lum='{lum}':cb=128:cr=128");
        let codec = ["-c:v", "h264_videotoolbox", "-allow_sw", "1", "-bf", "3", "-g", "24", "-c:a", "aac"];
        let more = [&["-f", "lavfi", "-i", "sine=d=2", "-shortest", "-pix_fmt", "yuv420p"], &codec[..]].concat();
        film(&dir.join("a.flv"), &src, &more);
        for (trim, first, frames) in [("", 0, 61), (".trim(0.1, 1.5)", 3, 42)] {
            let tl = script(&dir, &format!("settings({{ size: [64, 36] }})\nvideo('a.flv'){trim}"));
            let out = dir.join("out.mp4").to_string_lossy().to_string();
            crate::render(&tl, &out, &Default::default(), |_| {}).unwrap();
            let px = grays(&out);
            let mut played = Preview::default();
            let wrong: Vec<usize> = (0..px.len() / (64 * 36))
                .filter(|k| {
                    let (made, meant) = (px[k * 64 * 36 + 18 * 64 + 32], ((k + first).min(59) % 25 * 8 * 255 / 219) as u8);
                    let [a, b] = [
                        played.frame(&tl, *k as f64 / 30., (64, 36)),
                        Preview::default().frame(&tl, *k as f64 / 30., (64, 36)),
                    ];
                    [a[(18 * 64 + 32) * 4], b[(18 * 64 + 32) * 4], meant]
                        .iter()
                        .any(|p| p.abs_diff(made) > 4)
                })
                .collect();
            let pcm = output(ffmpeg().args(["-v", "error", "-i", &out, "-f", "f32le", "-"]))
                .unwrap()
                .stdout;
            let loud = |part: &[u8]| part.chunks_exact(4).any(|s| f32::from_le_bytes(s.try_into().unwrap()).abs() > 0.05);
            let heard = pcm.chunks(pcm.len() / 8 + 1).all(loud);
            assert!(
                (px.len() / (64 * 36)).abs_diff(frames) < 2 && wrong.is_empty() && heard,
                "{trim} {} {wrong:?} {heard}",
                px.len() / (64 * 36)
            );
        }
        assert!(thumb(&dir.join("a.flv").to_string_lossy(), 0.1, 64, 36, false).is_some());
    }

    // a clip that is not text is drawn as itself even if it carries text-only settings
    #[test]
    fn only_text_is_laid_out() {
        let c = Clip {
            src: "#ff0000".into(),
            size: 4e9,
            shown: Val::Fixed(0.5),
            ..clip("color", "")
        };
        let tl = timeline(30, (64, 36), 1., vec![c]);
        let mid = (18 * 64 + 32) * 4;
        assert_eq!(Preview::default().frame(&tl, 0.5, (64, 36))[mid..mid + 4], [0, 0, 255, 255]);
    }

    // a colour covers what is under it, and blends with it when faded or see-through
    #[test]
    fn colours_cover_or_blend() {
        let layer = |src: &str, opacity: f64| Clip {
            src: src.into(),
            opacity: Val::Fixed(opacity),
            ..clip("color", "")
        };
        let mid = |top: Clip| {
            let tl = timeline(30, (64, 36), 1., vec![layer("#ff0000", 1.), top]);
            Preview::default().frame(&tl, 0.5, (64, 36))[(18 * 64 + 32) * 4..][..4].to_vec()
        };
        assert_eq!(
            [mid(layer("#0000ff", 1.)), mid(layer("#0000ff", 0.5)), mid(layer("#00ff0080", 1.))],
            [[255, 0, 0, 255], [127, 0, 127, 255], [0, 128, 127, 255]]
        );
    }

    // the preview is drawn at the size of the window (up to 1920 wide while playing), a quality set in
    // settings() wins, and nothing goes over 8192 pixels on a side
    #[test]
    fn sizes_follow_the_screen() {
        let size = |w, h, preview: &str, wide, still| {
            let tl = Timeline {
                size: (w, h),
                preview: preview.into(),
                ..Default::default()
            };
            Preview::size(&tl, wide, still)
        };
        let hd = |wide| size(1920, 1080, "auto", wide, false);
        assert_eq!(
            [hd(1900.), hd(3024.), hd(950.), hd(1300.), hd(1.)],
            [(1920, 1080), (1920, 1080), (960, 540), (1440, 810), (240, 135)]
        );
        assert_eq!(size(3840, 2160, "auto", 3024., false), (1920, 1080));
        assert_eq!(size(3840, 2160, "auto", 3024., true), (3360, 1890));
        assert_eq!(size(3840, 2160, "", 5000., true), (3840, 2160));
        assert_eq!(
            ["full", "half", "quarter"].map(|q| size(1920, 1080, q, 100., false)),
            [(1920, 1080), (960, 540), (480, 270)]
        );
        assert_eq!(size(2, 2, "quarter", 100., false), (1, 1));
        assert_eq!(
            [
                (7680, 4320, "full"),
                (8192, 4320, "full"),
                (16384, 16384, "full"),
                (16384, 2, "half"),
                (16384, 9000, "")
            ]
            .map(|(w, h, q)| size(w, h, q, 20000., true)),
            [(7680, 4320), (8192, 4320), (8192, 8192), (8192, 1), (8192, 4500)]
        );
        let turned = Clip {
            rotate: Val::Fixed(30.),
            ..clip("rect", "")
        };
        let tl = timeline(30, (2, 2), 1., vec![turned]);
        assert!(Preview::default().frame(&tl, 0., (0, 0)).is_empty());
    }

    // a turned shape far bigger than the frame is drawn from only the part of it the frame can show,
    // and looks the same as when drawn from all of it
    #[test]
    fn turned_shapes_draw_only_what_shows() {
        let size = (160., 90.);
        for (deg, w, h, x) in [
            (12., 4000, 3000, 0.4),
            (-33., 300, 40, 0.97),
            (90., 30, 500, 0.1),
            (200., 170, 100, 0.5),
        ] {
            let c = Clip {
                w,
                h,
                rotate: Val::Fixed(deg),
                pos: (Some(Val::Fixed(x)), Some(Val::Fixed(0.5))),
                mid: true,
                ..clip("rect", "")
            };
            let (tw, th, ..) = place(&c, size, 1.);
            let (tw, th) = (tw as usize, th as usize);
            let all = shape::cut(&c, size, 1., 0, [0, 0, tw, th], rgba(&c.color));
            let mut want = [0, 0, 0, 255].repeat(160 * 90);
            let at = seat(&c, size, (tw as f64, th as f64), 0.);
            blit(&mut want, (160, 90), &all, (tw, th), 1., deg, at, 1., false, [0, 0, tw, th]);
            let (tl, mut pv) = (timeline(30, (160, 90), 1., vec![c]), Preview::default());
            assert_eq!(pv.frame(&tl, 0., (160, 90)), want);
            assert!(pv.stills.values().flatten().map(|px| px.len()).sum::<usize>() <= (tw * th).min(8 * 160 * 90) * 4);
        }
    }

    // a mac with 8 gb of memory or less keeps fewer frames and videos in memory than a bigger mac
    #[test]
    fn limits_follow_the_machine() {
        let sized = [2, 8, 12, 16, 96].map(|gb| fit(gb << 30));
        assert_eq!(sized, [(1 << 28, 4), (1 << 30, 4), (1 << 30, 6), (1 << 30, 6), (1 << 30, 6)]);
        let (room, most) = fit(8 << 30);
        let mut pv = Preview {
            room,
            most,
            ..Default::default()
        };
        for i in 0..9 {
            pv.decoder(&(format!("/none/{i}.mp4"), 64, 36, [0, 0, 64, 36]), 0, 0, (30., 1.), None);
        }
        assert_eq!(pv.decoders.len(), 4);
    }

    // text is drawn from its outlines at its exact place for its whole life when only its position moves between
    // pixels, and not when it is still, moves in whole pixels, or its size or angle changes
    #[test]
    fn only_drifting_text_is_drawn_between_pixels() {
        let dir = scratch("drift");
        let fine = |how: &str| {
            let src = format!("settings({{ size: [64, 40] }})\nstack(color('#203040'), text('hi', {{ size: 20 }}){how}).for(1)");
            let (tl, mut pv) = (script(&dir, &src), Preview::default());
            let texts = (0..12).map(|i| {
                let t = i as f64 / 30.;
                assert!(
                    pv.frame(&tl, t, (64, 40)) == Preview::default().frame(&tl, t, (64, 40)),
                    "{how} {t}"
                );
                pv.texts.len()
            });
            texts.max().unwrap()
        };
        let slow = "(t, d, T) => 0.1 + T / 10";
        assert_eq!(fine(&format!(".pos({slow}, 0.2)")), 1);
        for how in [
            ".pos(0.111, 0.222).blend('multiply')".into(),
            ".pos(() => 0.111, 0.222)".into(),
            ".pos((t, d, T) => (5 + Math.round(T * 30)) / 64, 0.2)".into(),
            format!(".pos({slow}, 0.2).scale((t, d, T) => 1 + Math.sin(T * 9) / 9)"),
            format!(".pos({slow}, 0.2).rotate((t, d, T) => Math.max(0, 5 - T * 30))"),
        ] {
            assert_eq!(fine(&how), 0, "{how}");
        }
    }

    // an outline changes nothing inside the letters and darkens what is around them, however the text is placed, moved or
    // animated, flat or in 3D, and in a smaller preview too
    #[test]
    fn outlines_stay_around_the_letters() {
        let dir = scratch("outlines");
        for how in [
            "",
            ".pos(0.1, 0.2)",
            ".centered().pos(0.5, 0.5).rotate(20)",
            ".pos((t, d, T) => 0.1 + T / 97, 0.2)",
            ".pos(0.1, 0.2).scale(t => 0.6 + t / 5)",
            ".pos(0.1, 0.2).shown(0.8)",
            ".pos(0.1, 0.2).each('char', i => ({ y: i / 50, rotate: i * 4, scale: 0.9 }))",
            ".pos(0.1, 0.2).exposure(0)",
            ".pos(0.1, 0.2).depth(0).rotateY(25)",
            ".pos(0.1, 0.2).depth(-0.3).shown(0.9)",
        ] {
            let draw = |more: &str, k: usize| {
                let text = format!("text('Way\\nfox', {{ font: 'Impact', size: 60{more} }}){how}");
                let src = format!("settings({{ size: [320, 180] }})\nstack(color('#406080'), {text}).for(1)");
                Preview::default().frame(&script(&dir, &src), 0.2, (320 / k, 180 / k))
            };
            for k in [1, 2] {
                let (plain, lined) = (draw("", k), draw(", outline: '#000000', outlineWidth: 6", k));
                let white = |p: &&[u8]| p[..3].iter().all(|v| *v >= 250);
                let black = |px: &[u8]| px.chunks(4).filter(|p| p[..3].iter().all(|v| *v < 20)).count();
                assert!(plain.chunks(4).filter(white).count() > 40 && black(&plain) == 0, "{how} {k}");
                assert!(black(&lined) > 150, "{how} {k} {}", black(&lined));
                let mut held = plain.chunks(4).zip(lined.chunks(4)).filter(|(p, _)| white(p));
                assert!(held.all(|(_, q)| q[0] > 240), "{how} {k}");
            }
        }
    }

    // an outline shows while its letters are off the frame, counts in the size limits, and two widths of one text stay apart
    #[test]
    fn outlines_count_past_the_letters() {
        let dir = scratch("outline-reach");
        let read = |body: &str| {
            script(
                &dir,
                &format!("settings({{ size: [320, 180] }})\nstack(color('#ffffff').for(2), {body})"),
            )
        };
        let draw = |body: &str| Preview::default().frame(&read(body), 0., (320, 180));
        let black = |px: &[u8]| px.chunks(4).filter(|p| p[..3].iter().all(|v| *v < 20)).count();
        for how in ["", ".scale(t => 1 + t)", ".rotate(3)"] {
            let text = format!("text('HHH', {{ size: 60, outline: '#000', outlineWidth: 30 }}).pos(1.02, 0.3){how}.for(2)");
            assert!(black(&draw(&text)) > 500, "{how} {}", black(&draw(&text)));
        }
        let mut view = Preview::default();
        let two = |n: usize| format!("text('Way', {{ size: 60, outline: '#000', outlineWidth: {n} }}).shown(0.9).pos(0.2, 0.2).for(2)");
        let [thin, wide] = [2, 9].map(|n| view.frame(&read(&two(n)), 0., (320, 180)));
        assert!(thin == draw(&two(2)) && wide == draw(&two(9)) && black(&wide) > 2 * black(&thin));
        let tall = |more: &str| read(&format!("text('H', {{ size: 1000{more} }}).for(2)"));
        let out = dir.join("out.mp4").to_string_lossy().to_string();
        let opts = crate::export::Opts {
            height: 1440,
            ..Default::default()
        };
        let e = crate::export::render(&tall(", outline: '#000', outlineWidth: 1000"), &out, &opts, |_| {}).unwrap_err();
        assert!(e.to_string().contains("over 16384 pixels"), "{e}");
        let sizes = |more: &str| crate::footprint(&tall(more).clips, (320., 180.))[1];
        let (bare, lined) = (sizes(""), sizes(", outline: '#000', outlineWidth: 50"));
        assert_eq!(lined, (bare.0 + 100., bare.1 + 100.));
    }

    // letters fading in on their own, each at its own strength, do not show their outlines through themselves
    #[test]
    fn fading_letters_hide_their_outline() {
        let dir = scratch("outline-fade");
        let draw = |how: &str| {
            let text = format!("text('O   O', {{ size: 90, outline: '#000000', outlineWidth: 5 }}){how}");
            let src = format!("settings({{ size: [320, 120] }})\nstack(color('#406080'), {text}).for(1)");
            Preview::default().frame(&script(&dir, &src), 0., (320, 120))
        };
        let own = draw(".each('char', i => ({ opacity: i ? 0.7 : 0.4 }))");
        let (faint, strong) = (draw(".opacity(0.4)"), draw(".opacity(0.7)"));
        let halves = own.chunks(4).zip(faint.chunks(4).zip(strong.chunks(4))).enumerate();
        let mut apart = halves.map(|(i, (o, (f, s)))| (o, if i % 320 < 160 { f } else { s }));
        assert!(faint != strong && apart.all(|(a, b)| a.iter().zip(b).all(|(a, b)| a.abs_diff(*b) <= 2)));
    }

    // letters drawn one by one at one shared strength look like the whole text at that strength, also where their outlines
    // meet, when the text fades, is typed or moves by letter, with a see-through outline and over a background
    #[test]
    fn typed_letters_share_one_outline() {
        let dir = scratch("outline-shared");
        let draw = |ink: &str, how: &str| {
            let text = format!("text('Wavy', {{ font: 'Impact', size: 160, outline: '{ink}' }}){how}");
            let src = format!("settings({{ size: [480, 270] }})\nstack(color('#406080'), {text}).for(2)");
            Preview::default().frame(&script(&dir, &src), 0.5, (480, 270))
        };
        for (ink, whole, own) in [
            ("#000", ".opacity(0.5)", ".opacity(0.5).shown(0.99)"),
            ("#000", ".fade(1)", ".fade(1).shown(0.99)"),
            ("#000", ".opacity(0.5)", ".each('char', () => ({ opacity: 0.5 }))"),
            ("#00000080", "", ".shown(0.99)"),
            ("#ff000080", ".opacity(0.6)", ".opacity(0.6).each('char', () => ({ y: 0 }))"),
        ] {
            let (a, b) = (draw(ink, whole), draw(ink, own));
            let off = |n: u8| a.iter().zip(&b).filter(|(a, b)| a.abs_diff(**b) > n).count();
            assert!(off(16) == 0 && off(2) < 200, "{ink} {own} {} {}", off(16), off(2));
        }
    }

    // the same words at half the size and twice the scale have an outline twice as wide, also in one frame
    #[test]
    fn scaled_words_keep_their_own_outline() {
        let dir = scratch("outline-scaled");
        let (large, small) = (
            "text('Way', { size: 80, outline: '#000', outlineWidth: 5 }).shown(0.9).pos(0.3, 0.3)",
            "text('Way', { size: 40, outline: '#000', outlineWidth: 5 }).scale(2).shown(0.9).pos(0.3, 0.6)",
        );
        let draw = |text: &str| {
            let src = format!("settings({{ size: [480, 400] }})\nstack(color('#ffffff'), {text}).for(1)");
            Preview::default().frame(&script(&dir, &src), 0., (480, 400))
        };
        let (both, one, two) = (draw(&format!("{large}, {small}")), draw(large), draw(small));
        let least = one.iter().zip(&two).map(|(a, b)| *a.min(b));
        assert!(one != two && both.iter().copied().eq(least));
    }

    // an export sends a frame again only while nothing in it changes, whatever makes it change, also in a clip that
    // starts between two frames
    #[test]
    fn unchanged_frames_repeat() {
        let _tidy = TIDY.read();
        let dir = scratch("repeats");
        film(&dir.join("a.mp4"), "testsrc2=s=64x36:r=10:d=1", &[]);
        let (deep, go) = (
            "rect(30, 20, { color: '#f04020' }).centered().depth(0.2)",
            "rect(20, 9, { color: '#40f020' }).pos(t => t, 0.2)",
        );
        let calm = "rect(30, 20, { color: '#f04020' }).centered()";
        for (many, open, src) in [
            (11, 0, format!("{calm}.rotate(20), {deep}.rotateY(30)")),
            (
                11,
                180,
                format!("{deep}.rotateY(30), light({{ shadow: true }}), camera().pos(0.4, 0.5)"),
            ),
            (6, 0, format!("{deep}.pos(t => t < 0.15 ? t : 0.5, 0.5)")),
            (5, 180, format!("{deep}.pos(t => t < 0.15 ? t : 0.5, 0.5)")),
            (10, 0, format!("{deep}, {deep}.pos(0.1, 0.1).at(0.2)")),
            (9, 0, format!("{deep}.pos(t => t < 0.15 ? 0.2 : 0.5, 0.5).at(0.05)")),
            (8, 0, format!("{go}.fps(10)")),
            (8, 0, format!("stack({go}, {calm}).merge().fps(10)")),
            (8, 0, "video('a.mp4').rotate(5)".into()),
            (0, 0, format!("stack({go}, {calm}).merge()")),
            (0, 0, format!("{calm}.matte({go})")),
            (0, 0, format!("{deep}, light().pos(t => t, 0.5)")),
            (0, 0, format!("stack({deep}, light().pos(t => t, 0.5)).merge()")),
            (0, 0, format!("{deep}, camera().pos(t => t, 0.5)")),
            (0, 0, format!("{deep}, camera({{ focus: t => t }})")),
            (0, 0, format!("{deep}, camera().aim(t => t, 0.5, 0)")),
            (0, 0, format!("{deep}.parent(empty().rotate(t => t * 90))")),
            (0, 0, format!("{calm}.noise(0.4, t => t * 30)")),
            (0, 0, format!("{calm}.blur(t => 1 + t * 9)")),
            (0, 0, "text('abcd', { size: 9 }).shown(t => t)".into()),
            (0, 0, format!("{calm}.fade(0.4)")),
        ] {
            let tl = script(
                &dir,
                &format!("settings({{ fps: 30, size: [64, 36], shutter: {open} }})\nstack({src}).for(0.4)"),
            );
            let mut pv = Preview {
                wait: true,
                ..Default::default()
            };
            let shown: Vec<_> = (0..12).map(|k| pv.frame(&tl, k as f64 / 30., (64, 36))).collect();
            let mut last = HashMap::new();
            let same: Vec<usize> = (0..11)
                .filter(|&k| Preview::repeats(&tl, 0, (k as f64 / 30., (k + 1) as f64 / 30.), &mut last))
                .collect();
            assert_eq!(same.len(), many, "{src} {same:?}");
            assert!(same.iter().all(|&k| shown[k] == shown[k + 1]), "{src}");
        }
    }

    // a group of clips that do not move is drawn once and reused, and always looks the same as drawing it fresh
    #[test]
    fn still_groups_are_drawn_once() {
        let group = Clip {
            id: 7,
            w: 64,
            h: 36,
            opacity: Val::Frames(1, vec![1., 0., 0.5, 1.], vec![]),
            ..clip("group", "")
        };
        let dot = |more: &str| Clip {
            into: 7,
            ..clip("rect", more)
        };
        let moving = Clip {
            end: 1.25,
            pos: (Some(Val::Frames(1, vec![0.1, 0.2, 0.3, 0.4, 0.5], vec![])), None),
            ..dot("")
        };
        for (last, kept) in [(dot(r#","radius":4"#), true), (moving, false)] {
            let tl = timeline(4, (64, 36), 1., vec![group.clone(), dot(""), last]);
            let mut pv = Preview::default();
            let px = [0, 1, 2, 3].map(|i| pv.frame(&tl, i as f64 / 4., (64, 36)));
            assert!((0..4).all(|i| px[i] == Preview::default().frame(&tl, i as f64 / 4., (64, 36))));
            assert!(px[0] != px[1] && px[1] != px[2] && px[1].chunks_exact(4).all(|p| p == [0, 0, 0, 255]));
            assert_eq!((pv.stills.is_empty(), pv.groups[0].len()), (kept, kept as usize));
        }
    }

    // still layers under a moving one are drawn once, are drawn again when one of them changes or the moving one comes
    // to rest and joins them, and every frame looks the same as one drawn fresh
    #[test]
    fn still_layers_are_drawn_once() {
        let dir = scratch("backdrop");
        let tl = script(
            &dir,
            "settings({ size: [64, 36] })\nstack(color('#203040'), color('#000000').opacity(0.5), cat(rect(9, 9).for(0.5), text('hi', { size: 9 }).for(0.5)), rect(9, 9, { color: '#ff0000' }).pos(keys([0, 0.1], [1, 0.9]), 0.5)).for(1)",
        );
        let (mut pv, mut drawn) = (Preview::default(), 0);
        for (i, w) in (0..30).map(|i| (i, 64)).chain([(29, 32), (3, 32), (3, 64)]) {
            let (t, size) = (i as f64 / 30., (w, w * 9 / 16));
            assert!(pv.frame(&tl, t, size) == Preview::default().frame(&tl, t, size), "{t}");
            let held = pv.backdrop.as_mut().unwrap();
            assert_eq!((held.0.len(), pv.stills.len()), (3 + (i == 29) as usize, 4), "{i}");
            drawn += held.3.2.insert("seen".into()) as usize;
        }
        assert_eq!(drawn, 6);
    }

    // layers that hold still for a while under a moving clip are kept as one picture for as long as they hold, a merged
    // and blurred group among them, and every frame looks the same as one drawn fresh, in any order, played or stepped
    #[test]
    fn layers_at_rest_are_kept() {
        let dir = scratch("atrest");
        let tl = script(
            &dir,
            "settings({ size: [64, 36] })\nstack(color('#203040'), stack(rect(30, 20, { color: '#ff0000' })).merge().blur(2).scale(1.07).opacity(keys([0, 0], [0.3, 1], [0.7, 1], [0.9, 0.2])), color('#000000').opacity(keys([0, 0], [0.4, 0.5])), rect(9, 9).pos(keys([0, 0.1], [1, 0.9]), 0.5)).for(1)",
        );
        let (mut pv, mut kept) = (Preview::default(), vec![]);
        for (n, i) in (0..30).chain([20, 5, 14, 28, 13, 12, 19]).enumerate() {
            let (t, live) = (i as f64 / 30., n % 5 == 0);
            let mut fresh = Preview {
                live,
                ..Preview::default()
            };
            pv.live = live;
            assert!(pv.frame(&tl, t, (64, 36)) == fresh.frame(&tl, t, (64, 36)), "{t}");
            let under = pv.backdrop.as_mut().unwrap();
            kept.push((under.0.len(), under.3.2.insert("seen".into())));
        }
        let whole = |new: bool| kept.iter().filter(|k| **k == (4, new)).count();
        assert!(
            kept[5] == (1, false) && kept[16] == (4, false) && kept[29].0 == 5 && (whole(true), whole(false)) == (6, 11),
            "{kept:?}"
        );
    }

    // a merged group is kept as one picture while everything in it holds still: a blurred group whose member stops and
    // starts again is drawn once for each stop, also when stepped from one stop to the other and back, a moving group
    // holding a matted clip, a blurred clip and a group only once and again when playing starts, a group holding text
    // whose letters move on their own never; the pictures of what is inside stay ready, and every frame looks the same
    // as one drawn fresh
    #[test]
    fn groups_at_rest_are_kept() {
        let dir = scratch("grouprest");
        let tl = script(
            &dir,
            "settings({ size: [64, 36] })\nstack(color('#203040'), rect(9, 9).pos(t => t, 0.9), stack(rect(30, 20, { color: '#ff0000' }).centered().pos(keys([0, 0.3], [0.3, 0.5], [0.6, 0.5], [0.8, 0.7]), 0.5)).merge().blur(2), stack(text('hi', { size: 20 }).matte(rect(20, 10)), stack(rect(8, 8)).merge().blur(1), rect(12, 12).blur(4)).merge().pos(keys([0, 0], [1, 0.3]), 0), stack(text('ab', { size: 12 }).pos(0.7, 0.1).each('char', () => ({ y: keys([0, 0], [0.3, 0], [0.6, 0.2]) }))).merge().pos(0, keys([0, 0], [1, 0.1]))).for(1)",
        );
        let (mut pv, mut kept, mut ready) = (Preview::default(), vec![], vec![]);
        for (n, i) in (0..30).chain([20, 5, 14, 28, 13, 12, 19, 4, 9]).enumerate() {
            let (t, live) = (i as f64 / 30., n > 36);
            let mut fresh = Preview {
                live,
                ..Preview::default()
            };
            pv.live = live;
            assert!(pv.frame(&tl, t, (64, 36)) == fresh.frame(&tl, t, (64, 36)), "{t}");
            let held = pv.groups[0].values_mut().filter(|g| !g.4.1.is_empty());
            kept.extend(held.map(|g| (n < 30, g.0.len(), g.3.2.insert("seen".into()))));
            ready.push(pv.stills.len());
        }
        let count = |played: bool, cast: usize| [true, false].map(|new| kept.iter().filter(|k| **k == (played, cast, new)).count());
        assert_eq!(
            [count(true, 1), count(true, 5), count(false, 1), count(false, 5)],
            [[2, 14], [1, 29], [4, 1], [1, 8]],
            "{kept:?}"
        );
        assert!(ready[..30].iter().all(|n| *n == ready[0]), "{ready:?}");
    }

    // a merged group kept while it rests and then shown small looks the same as one that is drawn again on every frame
    #[test]
    fn groups_at_rest_shrink_like_drawn_ones() {
        let shown = |more: &str| {
            let tl = script(
                &scratch("restsmall"),
                &format!(
                    "settings({{ size: [320, 180] }})\nstack(color('#131316'), stack(text('SCALE', {{ size: 60 }}).centered().pos(0.5, 0.5).matte(rect(250, 30).centered().pos(0.5, 0.45)), rect(250, 6, {{ color: '#ff5a36' }}).centered().pos(0.5, 0.75){more}).merge().scale(keys([0, 1], [0.5, 0.2], [1, 1.4])).rotate(keys([0, 0], [1, 20]))).for(2)"
                ),
            );
            let mut pv = Preview::default();
            let px: Vec<_> = (0..30).map(|i| pv.frame(&tl, i as f64 / 30., (320, 180))).collect();
            (px, pv.groups[0].values().filter(|g| !g.4.1.is_empty()).count())
        };
        let ((kept, held), (drawn, none)) = (shown(""), shown(", rect(4, 4).opacity(0).pos(t => t, 0)"));
        assert_eq!((held, none), (1, 0));
        assert!((0..30).all(|i| kept[i] == drawn[i]));
    }

    // a still picture under a moving clip and a merged group holding one are drawn once, are drawn again when the file
    // appears, is replaced, or is written over with another length at the same time of day, and every frame looks the same
    // as one drawn fresh, played or stepped
    #[test]
    fn still_pictures_are_drawn_once() {
        let (dir, mut first) = (scratch("stillpicture"), vec![]);
        let file = dir.join("a.png");
        film(&file, "testsrc=s=64x36", &["-frames:v", "1"]);
        let tl = script(
            &dir,
            "settings({ size: [64, 36] })\nstack(image('a.png'), stack(image('a.png')).merge().blur(3).opacity(keys([0, 0.2], [1, 0.9])), rect(9, 9).pos(keys([0, 0.1], [1, 0.9]), 0.5)).for(1)",
        );
        fs::remove_file(&file).unwrap();
        let (mut pv, mut drawn) = (Preview::default(), [0, 0]);
        for i in 0..24 {
            match i {
                6 => film(&file, "testsrc=s=64x36", &["-frames:v", "1"]),
                12 => {
                    first = fs::read(&file).unwrap();
                    film(&file, "color=red:s=64x36", &["-frames:v", "1"]);
                }
                18 => {
                    let (at, long) = (fs::metadata(&file).unwrap(), first.len() as u64);
                    fs::write(&file, &first).unwrap();
                    let now = fs::File::options().write(true).open(&file).unwrap();
                    now.set_modified(at.modified().unwrap()).unwrap();
                    assert!(at.len() != long && lut::stamp(&file.to_string_lossy()).is_some_and(|s| s.3 == at.modified().ok()));
                }
                _ => {}
            }
            let (t, live) = (i as f64 / 30., i % 6 < 3);
            let mut fresh = Preview {
                live,
                ..Preview::default()
            };
            pv.live = live;
            assert!(pv.frame(&tl, t, (64, 36)) == fresh.frame(&tl, t, (64, 36)), "{t}");
            let (under, group) = (pv.backdrop.as_mut().unwrap(), pv.groups[0].values_mut().next().unwrap());
            assert_eq!(under.0.len(), 1);
            drawn[0] += under.3.2.insert("seen".into()) as usize;
            drawn[1] += group.3.2.insert("seen".into()) as usize;
        }
        assert_eq!(drawn, [4, 4]);
    }

    // a merged group that does not change is drawn once and kept small, and looks the same as one redrawn every frame
    #[test]
    fn still_groups_keep_only_what_they_draw() {
        let group = |fx: &str| Clip {
            id: 7,
            w: 64,
            h: 36,
            rotate: Val::Frames(1, vec![0., 20., 45.], vec![]),
            ..clip("group", fx)
        };
        let dot = Clip {
            into: 7,
            w: 10,
            h: 6,
            ..clip("rect", r#","radius":2"#)
        };
        let ghost = Clip {
            into: 7,
            opacity: Val::Fixed(0.),
            pos: (Some(Val::Frames(1, vec![0.1, 0.2, 0.3, 0.4], vec![])), None),
            ..clip("rect", "")
        };
        for fx in ["", r#","fx":[{"blur":3}]"#] {
            let draw = |more: Vec<Clip>| {
                let (tl, mut pv) = (
                    timeline(4, (64, 36), 1., [vec![group(fx), dot.clone()], more].concat()),
                    Preview::default(),
                );
                let px = [0, 1, 2].map(|i| pv.frame(&tl, i as f64 / 4., (64, 36)));
                (px, pv.groups[0].values().map(|g| g.2.1.len()).max())
            };
            let ((kept, small), (fresh, none)) = (draw(vec![]), draw(vec![ghost.clone()]));
            assert!(kept == fresh && kept[0] != kept[1] && small < Some(64 * 36 * 2) && none.is_none());
        }
    }

    // a merged group far away in 3d is drawn at the size it shows instead of the size of the frame, and looks as if drawn at
    // full size, while one holding noise, fractal noise or a model is drawn at the size of the frame
    #[test]
    fn far_groups_are_drawn_at_the_size_they_show() {
        let dir = scratch("fargroup");
        fs::write(dir.join("m.glb"), "x").unwrap();
        let shot = |inner: &str, casts: &str| {
            let src = format!(
                "settings({{ fps: 30, size: [640, 360] }})
stack(color('#000000'), stack(rect(300, 200, {{ color: '#ff8800' }}).centered().pos(0.5, 0.5),
  text('Far', {{ size: 80 }}).centered().pos(0.5, 0.5){inner}).merge().depth(3){casts}).for(0.1)"
            );
            let mut pv = Preview::default();
            let px = pv.frame(&crate::tests::script(&dir, &src), 0., (640, 360));
            (px, pv.mips[0].values().map(|m| m.size()).collect::<Vec<_>>())
        };
        let ((small, size), (full, whole)) = (shot("", ""), shot("", ".casts()"));
        let kept = [shot("", ".noise(0.2)"), shot("", ".fractal()"), shot(", model('m.glb')", "")].map(|s| s.1);
        let off: Vec<_> = small.iter().zip(&full).map(|(a, b)| a.abs_diff(*b) as u64).collect();
        let (most, sum) = (off.iter().max(), off.iter().sum::<u64>());
        assert!(
            size == [(320., 180.)] && whole == [(640., 360.)] && kept.iter().all(|k| *k == whole),
            "{size:?} {whole:?} {kept:?}"
        );
        assert!(most < Some(&96) && sum < off.len() as u64 / 16, "{most:?} {sum}");
    }

    // a video scaled past the frame is decoded only as far as the frame can show it, with the same pixels as decoding it whole
    #[test]
    fn videos_past_the_frame_decode_only_what_shows() {
        let dir = scratch("pastframe");
        film(&dir.join("a.mp4"), "testsrc2=s=64x36:r=30:d=1", &["-pix_fmt", "yuv420p"]);
        let tl = crate::tests::script(&dir, "settings({ fps: 30, size: [64, 36] })\nvideo('a.mp4').scale(4).pos(0.3, 0.6)");
        let mut pv = Preview::default();
        let shown = pv.frame(&tl, 0.5, (64, 36));
        let ((key, i), part) = pv
            .frames
            .iter()
            .max_by_key(|f| f.1.len())
            .map(|(k, p)| (k.clone(), p.clone()))
            .unwrap();
        let ([x, y, w, h], (tw, th)) = (key.3, (key.1, key.2));
        let whole = pv
            .video((key.0.clone(), tw, th, [0, 0, tw, th]), i, (30., 1.), false, None)
            .unwrap();
        assert!(shown.iter().any(|&v| v > 0) && w * h * 3 < tw * th, "{:?}", key.3);
        assert!(*part == lift(&whole, [0, 0, tw, th], [x, y, x + w, y + h]));
    }

    // a picture in 3d is drawn no bigger than the larger of its file and the frame, over two frames, unless it has grain
    #[test]
    fn pictures_in_3d_are_never_drawn_past_their_size() {
        let dir = scratch("bigpicture");
        film(&dir.join("a.png"), "testsrc=s=640x360", &["-frames:v", "1"]);
        let shot = |extra: &str| {
            let src = format!("settings({{ fps: 30, size: [320, 180] }})\nstack(color('#04050a'), {extra}camera({{ lens: 24 }})).for(1)");
            let (tl, mut pv) = (crate::tests::script(&dir, &src), Preview::default());
            let px = pv.frame(&tl, 0., (320, 180));
            pv.frame(&tl, 1. / 30., (320, 180));
            let read = pv.stills.iter().chain(&pv.was.0).filter(|s| s.0.contains("a.png"));
            (px, read.flat_map(|s| s.1).map(|p| p.len()).max())
        };
        let map = |fx: &str| {
            shot(&format!(
                "image('a.png').scale(8).centered().pos(0.5, 0.5).depth(0.5).rotateX(60){fx}, "
            ))
        };
        let ((none, _), (flat, most), (_, grain)) = (shot(""), map(""), map(".noise(0.2)"));
        assert!(flat != none && most == Some(640 * 360 * 4) && grain > most, "{most:?} {grain:?}");
    }

    // shapes standing well beside the view are not drawn while the camera flies past them, with or without a shutter,
    // also where they reach behind the camera, and the frame stays the same; in view they are drawn
    #[test]
    fn shapes_beside_a_moving_camera_are_not_drawn() {
        let dir = scratch("beside");
        let shot = |shutter: u32, tris: &str| {
            let src = format!(
                "settings({{ fps: 30, size: [160, 90], shutter: {shutter} }})
const tri = at => path([[0.4, 0.4], [0.6, 0.4], [0.5, 0.75]], {{ color: '#5a8f4a' }}).pos(at, 0.75).centered().depth(0).rotateX(-88)
stack(color('#04050a'), rect(60, 40, {{ color: '#ff8800' }}).centered().pos(0.5, 0.5).depth(1), {tris}
  camera({{ lens: 30 }}).depth(t => -0.1 + 0.05 * t).rotate(3)).for(1)"
            );
            let mut pv = Preview::default();
            let px = pv.frame(&crate::tests::script(&dir, &src), 0.5, (160, 90));
            let kept = pv.stills.values().chain(pv.was.0.values()).flatten().map(|p| p.len());
            (px, kept.sum::<usize>())
        };
        for shutter in [0, 180] {
            let ((none, bare), (beside, kept), (ahead, held)) = (
                shot(shutter, ""),
                shot(shutter, "...[6, 6.2, -5].map(tri),"),
                shot(shutter, "tri(0.3).depth(0.6),"),
            );
            assert!(
                beside == none && kept == bare && ahead != none && held > bare,
                "{shutter} {kept} {bare} {held}"
            );
        }
    }

    // through an open aperture a shape standing outside the frame, too far for a sharp picture to show, still blurs
    // into it, so it is drawn
    #[test]
    fn shapes_outside_an_open_aperture_still_blur_in() {
        let dir = scratch("blur-in");
        let shot = |aperture: u32, shape: &str| {
            let src = format!(
                "settings({{ fps: 30, size: [160, 90] }})
stack(color('#04050a'), {shape} camera({{ lens: 30, aperture: {aperture}, focus: 0.1 }})).for(1)"
            );
            let mut pv = Preview::default();
            let px = pv.frame(&crate::tests::script(&dir, &src), 0.5, (160, 90));
            let kept = pv.stills.values().chain(pv.was.0.values()).flatten().map(|p| p.len());
            (px, kept.sum::<usize>())
        };
        let ((none, bare), (hazy, _)) = (shot(0, ""), shot(600, ""));
        let seen: Vec<_> = [1.2, 1.225]
            .iter()
            .map(|x| {
                let shape = format!("rect(16, 16, {{ color: '#ff8800' }}).centered().pos({x}, 0.5).depth(0),");
                let ((sharp, kept), (soft, _)) = (shot(0, &shape), shot(600, &shape));
                (sharp == none && kept == bare, soft != hazy)
            })
            .collect();
        assert!(seen == [(true, true); 2], "{seen:?}");
    }

    // a shape that showed a moment ago is still drawn when it has left the view, ready for the way back
    #[test]
    fn shapes_that_just_left_the_view_stay_drawn() {
        let dir = scratch("just-left");
        let src = "settings({ fps: 30, size: [160, 90] })
stack(color('#04050a'), rect(60, 60, { color: '#ff8800' }).centered().pos(t => t < 0.1 ? 0.5 : 3, 0.5).depth(0),
  camera({ lens: 30 })).for(1)";
        let tl = crate::tests::script(&dir, src);
        let kept = |times: &[f64]| {
            let mut pv = Preview::default();
            times.iter().for_each(|t| drop(pv.frame(&tl, *t, (160, 90))));
            let kept = pv.stills.values().chain(pv.was.0.values()).flatten().map(|p| p.len());
            kept.sum::<usize>()
        };
        let (warm, cold) = (kept(&[0., 0.5, 0.6]), kept(&[0.5, 0.6]));
        assert!(warm > cold, "{warm} {cold}");
    }

    // 3d clips behind the camera at every shutter sample, or fully transparent, are not drawn, and the frame stays the same;
    // a picture behind the camera is read once and kept, and so is a merged group that blinks
    #[test]
    fn clips_behind_the_camera_or_unseen_are_not_drawn() {
        let dir = scratch("behind");
        film(&dir.join("a.png"), "testsrc=s=64x36", &["-frames:v", "1"]);
        let shot = |extra: &str| {
            let src = format!(
                "settings({{ fps: 30, size: [160, 90], shutter: 180 }})
const ring = j => path([[0.2, 0.2], [0.8, 0.3 + j * 0.1], [0.5, 0.9]], {{ width: 4, closed: true, color: '#2ad8ff' }})
stack(color('#04050a'), rect(60, 40, {{ color: '#ff8800' }}).centered().pos(0.5, 0.5).depth(1), {extra}
  camera({{ lens: 24 }})).for(1)"
            );
            let mut pv = Preview::default();
            let px = pv.frame(&crate::tests::script(&dir, &src), 0.5, (160, 90));
            (
                px,
                pv.stills
                    .values()
                    .chain(pv.was.0.values())
                    .flatten()
                    .map(|p| p.len())
                    .sum::<usize>(),
            )
        };
        let moving = |casts: &str| format!("...[0, 1, 2].map(j => ring(j).depth(keys([0, -1 - j], [1, -2 - j])){casts}),");
        let ((none, bare), (gone, kept), (cast, all)) = (shot(""), shot(&moving("")), shot(&moving(".casts()")));
        let ((clear, held), (lit, seen)) = (
            shot("...[0, 1, 2].map(j => ring(j).depth(2).opacity(0)),"),
            shot("ring(0).depth(2),"),
        );
        let (tl, mut pv) = (
            crate::tests::script(
                &dir,
                "settings({ fps: 30, size: [160, 90] })\nstack(image('a.png').depth(-2)).for(1)",
            ),
            Preview::default(),
        );
        let mut read = |i: usize| {
            pv.frame(&tl, i as f64 / 30., (160, 90));
            let px = pv.stills.iter().find(|s| s.0.contains("a.png")).and_then(|s| s.1.as_ref());
            px.map(Arc::as_ptr)
        };
        let first = read(0);
        assert!(first.is_some() && (1..4).all(|i| read(i) == first));
        let blink = "settings({ fps: 30, size: [160, 90] })
stack(stack(rect(60, 40, { color: '#ff8800' })).merge().depth(1).opacity(t => Math.round(t * 30) % 2 ? 0 : 1)).for(1)";
        let (tl, mut pv) = (crate::tests::script(&dir, blink), Preview::default());
        let mut group = |i: usize| {
            pv.frame(&tl, i as f64 / 30., (160, 90));
            pv.groups[0].values().next().map(|g| Arc::as_ptr(&g.2.1))
        };
        let first = group(0);
        assert!(first.is_some() && (1..4).all(|i| group(i) == first));
        assert!(gone == cast && kept == bare && all > bare, "{} {kept} {bare} {all}", gone == cast);
        assert!(
            clear == none && held == bare && lit != none && seen > bare,
            "{} {held} {seen}",
            clear == none
        );
    }

    // under a light that stands still, clips that stand still are shaded once while small clips move:
    // the ground and the shadow on it come out the same however fast a small clip flies past,
    // and a small clip moving inside the shadow of a still clip is still darkened by it
    #[test]
    fn still_clips_under_a_still_light_are_shaded_once() {
        let dir = scratch("shaded-once");
        let shot = |to: f64, casts: &str| {
            let src = format!(
                "settings({{ fps: 30, size: [160, 90], shutter: 180 }})
stack(color('#04050a'), rect(150, 80, {{ color: '#d0d0d0' }}).centered().pos(0.5, 0.5).depth(1),
  rect(30, 30).centered().pos(0.3, 0.6).depth(0.5){casts},
  rect(6, 6, {{ color: '#ff2020' }}).centered().pos(keys([0, 0.29], [1, 0.31]), 0.6).depth(0.55),
  rect(4, 4, {{ color: '#2ad8ff' }}).centered().pos(keys([0, 0.2], [1, {to}]), 0.2).depth(0.5),
  light({{ shadow: true }}).rotateY(30), camera({{ lens: 24 }})).for(1)"
            );
            Preview::default().frame(&crate::tests::script(&dir, &src), 0.5, (160, 90))
        };
        let (slow, fast, bare, below) = (
            shot(0.4, ".casts('only')"),
            shot(0.9, ".casts('only')"),
            shot(0.4, ".opacity(0)"),
            160 * 4 * 40,
        );
        let reds = |px: &[u8]| px.chunks(4).filter(|p| p[2] > 0x80 && p[1] < 0x40).count();
        assert!(slow[..below] != fast[..below] && slow[below..] == fast[below..]);
        assert!(reds(&slow) == 0 && reds(&bare) > 0, "{} {}", reds(&slow), reds(&bare));
    }

    // a small fast clip does not set how often the whole frame is drawn for motion blur: a larger clip
    // comes out as it does beside a small clip that stands still, and the small one still blurs
    // into an unbroken streak; a fast clip that is not small does change the larger one
    #[test]
    fn small_fast_clips_blur_between_the_frame_samples() {
        let dir = scratch("specks");
        let shot = |side: usize, x: &str| {
            let src = format!(
                "settings({{ fps: 30, size: [160, 90], shutter: 180 }})
stack(color('#000000'), rect(100, 40, {{ color: '#808080' }}).centered().pos(t => 0.3 + 0.75 * t, 0.5).depth(0.1),
  rect({side}, {side}, {{ color: '#ffffff' }}).centered().pos(t => {x}, 0.1).depth(0)).for(1)"
            );
            Preview::default().frame(&crate::tests::script(&dir, &src), 0.5, (160, 90))
        };
        let (still, small, big, below) = (shot(4, "0.5"), shot(4, "-4 + 9 * t"), shot(16, "-4 + 9 * t"), 160 * 4 * 20);
        assert!(small[below..] == still[below..] && big[below..] != still[below..]);
        let row: Vec<u8> = small[160 * 4 * 9..][..160 * 4].chunks(4).map(|p| p[0]).collect();
        let lit = |p: &u8| *p > 0;
        let (from, to) = (row.iter().position(lit).unwrap(), row.iter().rposition(lit).unwrap());
        assert!(to - from > 20 && row[from..to].iter().all(lit), "{:?}", &row[from..=to]);
    }

    // a caster that is never seen and whose shadow reaches nothing seen does not set how often the
    // frame is drawn for motion blur: the picture is the one drawn without it
    #[test]
    fn unseen_casters_that_shade_nothing_cost_no_samples() {
        let dir = scratch("far");
        let shot = |casts: &str| {
            let src = format!(
                "settings({{ fps: 30, size: [480, 270], shutter: 180 }})
stack(color('#f7b79a'), rect(175, 175, {{ color: '#ffd9b8' }}).depth(0),
  ...Array.from({{ length: 400 }}, (_, i) => rect(65, 155).centered().pos(0.5 + i * 0.1354, 3 + i * 0.1389).depth(0).rotateX(-90){casts}),
  ...Array.from({{ length: 400 }}, (_, i) => rect(155, 38).centered().pos(0.5677 + i * 0.1354, 3.0694 + i * 0.1389).depth(0).rotateY(90){casts}),
  camera().pos(t => 0.5 + t, 0.5), light({{ shadow: true }}).pos(0, -0.6).depth(-0.35).aim(0.5, 0.5, 0)).for(1)"
            );
            Preview::default().frame(&crate::tests::script(&dir, &src), 0.5, (480, 270))
        };
        assert!(shot(".casts()") == shot(""));
    }

    // a big 3d shape is drawn only where it can reach the frame, with or without a vignette, and not at all when it is
    // off screen, and looks the same
    #[test]
    fn shapes_in_3d_draw_only_what_can_be_seen() {
        let dir = scratch("seenpart");
        let shot = |clip: String| {
            let src = format!("settings({{ fps: 30, size: [320, 180] }})\nstack({clip}).for(0.1)");
            let mut pv = Preview::default();
            let px = pv.frame(&crate::tests::script(&dir, &src), 0., (320, 180));
            (px, pv.stills.values().flatten().map(|p| p.len()).sum::<usize>())
        };
        let card = |x: f64, casts: &str| {
            shot(format!(
                "star(9, 600, 480, {{ color: '#ff8800' }}).centered().pos({x}, 0.5).rotateY(40).depth(0.2){casts}"
            ))
        };
        let floor = |casts: &str| {
            shot(format!(
                "path([[-12, -2.3], [13, -2.3], [13, 3.3], [-12, 3.3]], {{ color: '#ff8800' }}).centered().pos(0.5, 0.51).rotateX(89).depth(0.5){casts}"
            ))
        };
        let ((part, kept), (whole, all)) = (card(0.9, ""), card(0.9, ".casts()"));
        let ((gone, held), (none, had)) = (card(4., ""), card(4., ".casts()"));
        let ((low, _), (flat, _)) = (floor(""), floor(".casts()"));
        assert!(part == whole && kept > 0 && kept * 2 < all, "{} {kept} {all}", part == whole);
        assert!(gone == none && held == 0 && had > 0, "{held} {had}");
        let vig = ".vignette({ amount: -2, midpoint: 30, feather: 60 })";
        let ((dim, shown), (dark, every)) = (card(0.9, vig), card(0.9, &format!("{vig}.casts()")));
        assert!(
            dim == dark && dim != part && shown > 0 && shown * 2 < every,
            "{} {shown} {every}",
            dim == dark
        );
        let off = low.iter().zip(&flat).filter(|(a, b)| a != b).count();
        assert!(off == 0 && flat != none, "{off}");
        let sea = |shape: &str, casts: &str| {
            let look = "camera({ lens: 28 }).pos(0.3, 0.45).depth(-0.6).rotateY(-10)";
            shot(format!("{shape}.pos(0.5, 0.8).rotateX(-82).rotate(12){casts}, {look}")).0
        };
        for shape in [
            "star(40, 2000, 1734, { color: '#d8b070' }).centered()",
            "path([[-2.6, -4], [3.6, -4], [3.4, 5], [-2.4, 5]], { color: '#d8b070' })",
        ] {
            assert!(sea(shape, "") == sea(shape, ".casts()"), "{shape}");
        }
    }

    // merged groups drawn one after another in a frame each start from a clear picture, after mattes too
    #[test]
    fn merged_groups_start_clear() {
        let group = |id: u32, opacity: f64| Clip {
            id,
            w: 64,
            h: 36,
            opacity: Val::Fixed(opacity),
            ..clip("group", "")
        };
        let dot = |into: u32, (x, y): (f64, f64)| Clip {
            into,
            w: 8,
            h: 6,
            color: "#00ff00".into(),
            pos: (Some(Val::Fixed(x)), Some(Val::Fixed(y))),
            ..clip("rect", "")
        };
        let cutout = Clip {
            matte: Some((5, "alpha".into())),
            ..dot(7, (0.45, 0.45))
        };
        let mask = Clip {
            into: 5,
            w: 64,
            h: 36,
            ..clip("rect", "")
        };
        let first = vec![group(7, 0.5), cutout, mask];
        let second = vec![group(8, 1.), dot(8, (0.1, 0.1)), dot(8, (0.8, 0.8))];
        let draw = |clips: Vec<Clip>| Preview::default().frame(&timeline(1, (64, 36), 1., clips), 0., (64, 36));
        let (both, one, two, none) = (
            draw([first.clone(), second.clone()].concat()),
            draw(first),
            draw(second),
            draw(vec![]),
        );
        let px = |f: &Vec<u8>| f.chunks_exact(4).map(<[u8]>::to_vec).collect::<Vec<_>>();
        let (one, two, none) = (px(&one), px(&two), px(&none));
        let fair = (0..none.len()).map(|i| if one[i] != none[i] { &one[i] } else { &two[i] });
        assert!(px(&both).iter().eq(fair) && one != none && two != none);
    }

    // a group at a lower frame rate is drawn once a step, looks the same as drawn fresh, and shows edits to its clips and mattes at once
    #[test]
    fn stepped_groups_are_drawn_once_a_step() {
        let group = Clip {
            id: 7,
            w: 64,
            h: 36,
            step: 10.,
            ..clip("group", "")
        };
        let dot = Clip {
            into: 7,
            pos: (Some(Val::Frames(1, (0..30).map(|i| i as f32 / 40.).collect(), vec![])), None),
            ..clip("rect", "")
        };
        let cut = |x: f64| Clip {
            into: 5,
            w: 32,
            h: 36,
            color: "#ffffff".into(),
            pos: (Some(Val::Fixed(x)), None),
            ..clip("rect", "")
        };
        let cutout = Clip {
            into: 7,
            w: 64,
            h: 36,
            color: "#00ff00".into(),
            matte: Some((5, "alpha".into())),
            ..clip("rect", "")
        };
        let tl = |x: f64| timeline(30, (64, 36), 1., vec![group.clone(), cutout.clone(), dot.clone(), cut(x)]);
        let fresh = |x: f64, i: usize| Preview::default().frame(&tl(x), i as f64 / 30., (64, 36));
        let mut pv = Preview::default();
        let px: Vec<_> = (0..7).map(|i| pv.frame(&tl(0.), i as f64 / 30., (64, 36))).collect();
        assert!((0..7).all(|i| px[i] == fresh(0., i)) && px[0] == px[2] && px[2] != px[3] && px[3] != px[6]);
        assert!(pv.groups[0].keys().all(|k| k.3.is_some()) && pv.groups[0].len() == 1);
        assert!(pv.frame(&tl(0.5), 6. / 30., (64, 36)) == fresh(0.5, 6) && fresh(0.5, 6) != px[6]);
    }

    // a video file replaced on disk inside a group at a lower frame rate shows its new pictures within the same step
    #[test]
    fn stepped_groups_show_replaced_files() {
        let dir = scratch("stepswap");
        let (file, take) = (dir.join("swap.mp4"), dir.join("take.mp4"));
        for (ink, path) in [("red", &file), ("blue", &take)] {
            film(path, &format!("color={ink}:s=64x36:r=30:d=2"), &[]);
        }
        let group = Clip {
            id: 7,
            w: 64,
            h: 36,
            step: 5.,
            end: 2.,
            ..clip("group", "")
        };
        let c = Clip {
            into: 7,
            ..footage(&file, (64, 36), 2.)
        };
        let dot = Clip {
            into: 7,
            pos: (Some(Val::Frames(1, vec![0., 0.5], vec![])), None),
            ..clip("rect", "")
        };
        let tl = timeline(30, (64, 36), 2., vec![group, c, dot]);
        let mut pv = Preview::default();
        let blue = |pv: &mut Preview, i: usize| pv.frame(&tl, i as f64 / 30., (64, 36))[(30 * 64 + 60) * 4] > 128;
        assert!(!blue(&mut pv, 0) && !blue(&mut pv, 1) && pv.groups[0].len() == 1);
        thread::sleep(std::time::Duration::from_millis(20));
        fs::copy(&take, &file).unwrap();
        assert!(blue(&mut pv, 2));
    }

    // a merged group used again in the same frame is drawn once, and every use looks the same as drawing it alone
    #[test]
    fn copies_of_a_group_are_drawn_once() {
        let place = |id: u32, more: &str| Clip {
            id,
            w: 64,
            h: 36,
            ..clip("group", more)
        };
        let cast = |id: u32, ink: &str, cut: bool| {
            let dot = Clip {
                into: id,
                w: 12,
                h: 8,
                color: ink.into(),
                pos: (Some(Val::Frames(1, vec![0.2, 0.4, 0.6], vec![])), None),
                ..clip("rect", "")
            };
            let cutout = Clip {
                matte: cut.then(|| (id + 2, "alpha".into())),
                opacity: Val::Fixed(0.5),
                ..dot.clone()
            };
            let hole = Clip {
                into: id + 2,
                h: 3,
                ..dot.clone()
            };
            let inner = Clip {
                into: id,
                ..place(id + 1, r#","fx":[{"blur":2}]"#)
            };
            let deep = Clip {
                into: id + 1,
                rotate: Val::Fixed(30.),
                ..dot.clone()
            };
            vec![dot, inner, deep, cutout, hole]
        };
        let blurred = place(20, r#","fx":[{"blur":3}]"#);
        let tl = |ink: &str, cut: bool| {
            let all = [
                vec![place(10, "")],
                cast(10, "#00ff00", true),
                vec![blurred.clone()],
                cast(20, ink, cut),
            ];
            timeline(30, (64, 36), 1., all.concat())
        };
        let split = |ink: &str, cut: bool| {
            let mut tl = tl(ink, cut);
            tl.clips.iter_mut().filter(|c| c.into == 20).for_each(|c| c.total += 1.);
            tl
        };
        for (ink, cut, shared) in [("#00ff00", true, true), ("#ff0000", true, false), ("#00ff00", false, false)] {
            for (tl, shared) in [(tl(ink, cut), shared), (split(ink, cut), false)] {
                assert_eq!(alike(&tl, &kin(&tl, 0.).cast, 10, 20), shared);
            }
            assert!(!shared || kin(&tl(ink, cut), 0.).like.values().any(|g| g.iter().map(|g| g.1).eq([10, 20])));
            let (mut pv, mut apart) = (Preview::default(), Preview::default());
            let px = [0, 1, 2].map(|i| pv.frame(&tl(ink, cut), i as f64 / 30., (64, 36)));
            assert!((0..3).all(|i| px[i] == apart.frame(&split(ink, cut), i as f64 / 30., (64, 36))));
            assert!(px[0] != px[1] && px[1] != px[2] && pv.copies.is_empty());
        }
    }

    // a merged group seen on screen and again as the matte of a 3d clip is drawn for each, as the lens blurs only the one on screen
    #[test]
    fn mattes_share_no_blurred_groups() {
        let dir = crate::tests::scratch("matte-copies");
        let card = "() => stack(rect(20, 20).centered().pos(0.5, 0.5).depth(0.5), camera({ aperture: 900, focus: 0.1 })).merge()";
        let frame = |made: String| {
            let src = format!(
                "settings({{ size: [64, 36] }})\n{made}\nstack(color('#203040'), rect(64, 36, {{ color: '#ff0000' }}).depth(0.2).matte(a()), b().pos(0.2, 0), camera({{ aperture: 900, focus: 0.2 }})).for(1)"
            );
            Preview::default().frame(&crate::tests::script(&dir, &src), 0., (64, 36))
        };
        assert!(frame(format!("const a = {card}, b = a")) == frame(format!("const a = {card}\nconst b = {card}")));
    }

    // pictures of merged groups kept for later in the frame stay under a limit, and those used again soonest are kept
    #[test]
    fn held_copies_stay_under_a_limit() {
        let mut pv = Preview {
            most_held: 8,
            ..Default::default()
        };
        let copy = |next: usize, len: usize| {
            (
                (0, (1, 1), 0, false),
                vec![(next, 7)],
                (Arc::new(vec![0; len]), [0; 4]),
                Trail::default(),
            )
        };
        let mut left = |next: usize, len: usize| {
            pv.hold(copy(next, len));
            pv.copies.iter().map(|c| c.1[0].0).collect::<Vec<_>>()
        };
        assert_eq!(
            [left(9, 4), left(5, 4), left(7, 4), left(8, 4)],
            [vec![9], vec![9, 5], vec![5, 7], vec![5, 7]]
        );
        assert!(left(1, 9).is_empty());
    }

    // a layer held small keeps only the copies it is drawn from, and one whose size sways makes none of them again
    #[test]
    fn small_layers_keep_the_copies_they_draw() {
        let (px, mut small): (Px, [Shrunk; 2]) = (Arc::new(vec![255; 64 * 64 * 4]), Default::default());
        let mut held = |ks: &[f64]| {
            small[1] = std::mem::take(&mut small[0]);
            for &k in ks {
                assert!(shrunk(&mut small, &px, (64, 64), k).is_some());
            }
            let levels = &small[0].values().next().unwrap().1;
            levels.iter().map(|l| (l.0.len(), l.0.as_ptr() as usize)).collect::<Vec<_>>()
        };
        let sizes = |levels: Vec<(usize, usize)>| levels.iter().map(|l| l.0).collect::<Vec<_>>();
        assert_eq!(sizes(held(&[0.1 + 1e-9])), [0, 0, 256]);
        assert_eq!(sizes(held(&[0.1, 0.4])), [4096, 0, 256]);
        assert_eq!(held(&[0.1, 0.4]), held(&[0.1, 0.4]));
        let swayed = [0.21, 0.19, 0.21, 0.19].map(|k| held(&[k])[..2].to_vec());
        assert!(swayed.iter().all(|l| *l == swayed[0]));
        held(&[0.1]);
        held(&[0.1]);
        assert_eq!(sizes(held(&[0.1])), [0, 0, 256]);
    }

    // a layer growing from nothing or shrinking to nothing reads its picture three times or so for all its copies
    #[test]
    fn growing_layers_read_their_picture_a_few_times() {
        let (w, h) = (70, 90);
        let px: Px = Arc::new(vec![255; w * h * 4]);
        let grown: Vec<f64> = (0..=60).map(|i| (i as f64 / 60.).powi(4)).collect();
        for ks in [grown.clone(), grown.into_iter().rev().collect()] {
            let mut small: [Shrunk; 2] = Default::default();
            READ.set(0);
            for k in ks {
                small[1] = std::mem::take(&mut small[0]);
                shrunk(&mut small, &px, (w, h), k);
            }
            let read = READ.get();
            assert!((w * h..w * h * 7 / 2).contains(&read), "{read} pixels read");
        }
    }

    // clips outside the frame are not drawn, flat or in 3D, until they come in; one that casts a shadow still is
    #[test]
    fn clips_outside_the_frame_are_not_drawn() {
        let dir = scratch("outside");
        let made = |shutter: u32, more: &str| {
            let around = ["-1, 0.5", "2, 0.5", "0.5, -1", "0.5, 2"].map(|at| {
                let kinds = ["text('out', { size: 12 })", "rect(20, 9, { radius: 3 })", "star(5, 9, 4)"];
                kinds.map(|c| format!("{c}.centered().pos({at}).rotate(20){more}")).join(", ")
            });
            let tl = script(
                &dir,
                &format!(
                    "settings({{ size: [160, 90], shutter: {shutter} }})\nstack(color('#203040'), {}).for(1)",
                    around.join(", ")
                ),
            );
            let mut pv = Preview::default();
            pv.frame(&tl, 0.5, (160, 90));
            pv.stills.keys().filter(|k| !k.starts_with("#203040")).count()
        };
        assert_eq!(
            [made(0, ""), made(0, ".depth(0.1)"), made(180, ".depth(0.1)"), made(0, ".blur(2)")],
            [0; 4]
        );
        assert_eq!(made(0, ".depth(0.1).casts()"), 3);
        let tl = script(
            &dir,
            "settings({ size: [160, 90] })\nstack(text('in', { size: 30 }).pos(t => 1.5 - t, 0.4), text('in', { size: 31 }).pos(t => t * 2 - 1, 0.1).depth(0)).for(1)",
        );
        let mut pv = Preview::default();
        let lit = [0., 0.9].map(|t| pv.frame(&tl, t, (160, 90)).chunks_exact(4).any(|p| p[0] > 200));
        assert_eq!(lit, [false, true]);
    }

    // a clip whose position wraps round from one side of the frame to the other is blurred up to the jump and
    // from it on, with nothing drawn across the frame in between
    #[test]
    fn blur_stops_at_a_jump() {
        let dir = scratch("wraps");
        let tl = script(
            &dir,
            "settings({ size: [160, 90], fps: 30, shutter: 180 })\nstack(color('#000'), rect(8, 8, { color: '#fff' }).centered().pos(t => (0.851 + 2.4 * t) % 1, 0.5).depth(0)).for(1)",
        );
        let mut pv = Preview::default();
        for f in [1., 2.] {
            let px = pv.frame(&tl, f / 30., (160, 90));
            let lit = |cols: std::ops::Range<usize>| px.chunks_exact(4).enumerate().any(|(n, p)| cols.contains(&(n % 160)) && p[0] > 0);
            assert_eq!([lit(0..160), lit(20..140)], [true, false], "{f}");
        }
    }

    // a child reads its parent's place between frames as it does on them, also when the parent is not centred, so a
    // parent that starts sharply does not look like a jump to its child
    #[test]
    fn a_parents_sharp_start_is_no_jump() {
        let tl = script(
            &scratch("sharpstart"),
            "settings({ fps: 30, shutter: 180 })
const p = rect(400, 200).pos(t => 0.3 + 0.2 * (1 - Math.exp(-25 * t)), 0.3)
stack(color('#000'), p, rect(40, 40).parent(p)).for(1)",
        );
        assert!(matches!(&tl.clips[2].rig[0].x, Val::Frames(_, s, j) if s.len() == 30 && j.is_empty()));
    }

    // a clip that follows one whose length is not a whole number of frames is asked for one frame more than it
    // has values for: without motion blur that frame is drawn where the last value puts it, not a step further
    #[test]
    fn a_frame_past_the_last_value_holds() {
        let dir = scratch("pastend");
        let tl = script(
            &dir,
            "settings({ fps: 24, size: [160, 90] })
cat(color('#000').for(0.3), stack(color('#000'), rect(20, 20, { color: '#fff' }).centered().pos(t => 0.2 + 0.6 * t, 0.5)).for(1))",
        );
        let [last, before] = [31., 30.].map(|f| Preview::default().frame(&tl, f / 24., (160, 90)));
        assert!(last == before);
    }

    // a keyed move that ends on its clip's last frame holds there, so that frame blurs on one side only and is
    // the frame of the same keys on a longer clip; the same move written as a function carries on and blurs further,
    // and so do keys that are still moving where the clip ends
    #[test]
    fn keyed_moves_hold_past_a_clips_ends() {
        let dir = scratch("keyends");
        let shot = |pos: &str, long: f64, f: f64| {
            let src = format!(
                "settings({{ size: [160, 90], fps: 30, shutter: 180 }})
stack(color('#000'), rect(20, 20, {{ color: '#fff' }}).centered().pos({pos}, 0.5).depth(0)).for({long})"
            );
            Preview::default().frame(&crate::tests::script(&dir, &src), f / 30. + 1e-4, (160, 90))
        };
        let (keyed, lit) = ("keys([0, 0.2], [4 / 30, 0.8])", |px: &[u8]| {
            px.chunks_exact(4).filter(|p| p[0] > 0).count()
        });
        for f in [0., 4.] {
            let (short, long, free) = (
                shot(keyed, 5. / 30., f),
                shot(keyed, 1., f),
                shot("t => 0.2 + 4.5 * t", 5. / 30., f),
            );
            assert!(short == long && lit(&free) > lit(&short), "{f} {} {}", lit(&free), lit(&short));
        }
        let (cut, whole) = (shot("keys([0, 0.2], [8 / 30, 1.4])", 5. / 30., 4.), shot(keyed, 5. / 30., 4.));
        assert!(lit(&cut) > lit(&whole) + 60, "{} {}", lit(&cut), lit(&whole));
    }

    // what stays still in a merged group shown small does not shimmer when another member moves the group's edge
    #[test]
    fn small_groups_hold_still() {
        let dir = scratch("holdstill");
        let tl = script(
            &dir,
            "settings({ size: [320, 180] })\nstack(stack(text('small words\\nthat stay', { size: 30 }).pos(0.6, 0.4), rect(30, 20).pos(t => 0.5 - Math.floor(t * 30 + 0.01) / 320, t => 0.3 - Math.floor(t * 30 + 0.01) / 180)).merge().scale(t => t < 0.01 ? 1 : 0.3)).for(0.7)",
        );
        let (mut pv, words) = (Preview::default(), [172, 84, 210, 108]);
        let shown: Vec<_> = (1..20)
            .map(|i| lift(&pv.frame(&tl, i as f64 / 30., (320, 180)), [0, 0, 320, 180], words))
            .collect();
        assert!(shown[0].iter().any(|v| *v > 90) && shown.iter().all(|px| *px == shown[0]));
    }

    // while playing, a blurred clip shown small is blurred at that small size, close to the exact still picture
    #[test]
    fn small_blurs_play_at_their_drawn_size() {
        let c = Clip {
            w: 200,
            h: 100,
            scale: Val::Frames(1, vec![1., 0.2], vec![]),
            fx: vec![Fx::Blur(Val::Fixed(12.))],
            ..clip("rect", "")
        };
        let tl = timeline(30, (320, 180), 1., vec![c]);
        let exact = Preview::default().frame(&tl, 1. / 30., (320, 180));
        let mut pv = Preview {
            live: true,
            ..Preview::default()
        };
        let played = pv.frame(&tl, 1. / 30., (320, 180));
        let (rough, small) = (pv.rough, pv.stills.values().flatten().any(|p| p.len() == 50 * 25 * 4));
        pv.live = false;
        let near = exact.iter().zip(&played).all(|(a, b)| a.abs_diff(*b) < 32);
        assert!(rough && small && near && exact != played && pv.frame(&tl, 1. / 30., (320, 180)) == exact && !pv.rough);
    }

    // a shape far larger than the frame only keeps the visible part in memory and still looks the same
    #[test]
    fn shapes_keep_what_shows() {
        let wedge = Clip {
            size: 0.,
            ..clip("path", r#","points":[[-3,-2.5],[-3,-2.4],[[1,[0.6,0.7]],0.5]]"#)
        };
        let turned = Clip {
            rotate: Val::Frames(1, vec![0.; 2], vec![]),
            ..wedge.clone()
        };
        let draw = |c: &Clip| {
            let (tl, mut pv) = (timeline(30, (64, 36), 1., vec![c.clone()]), Preview::default());
            let px = [0, 1].map(|i| pv.frame(&tl, i as f64 / 30., (64, 36)));
            (px, pv.stills.values().flatten().map(|px| px.len()).max())
        };
        let ((cut, most), (whole, all)) = (draw(&wedge), draw(&turned));
        assert!(cut == whole && cut[0] != cut[1] && most <= Some(68 * 40 * 4) && all > Some(190 * 100 * 4));
    }

    // once the shapes of a frame fill their room, a large one is kept as runs of one colour, and draws the same from them
    #[test]
    fn large_shapes_are_kept_small() {
        let band = clip("path", r#","points":[[0,0.5],[1,0],[1,0.1],[0,0.6]]"#);
        let (tl, size) = (timeline(30, (1600, 900), 1., vec![]), (1600., 900.));
        let draw = |pv: &mut Preview| pv.layer(&band, 0., &tl, size, 1., 1., None).unwrap().0;
        let (mut pv, plain) = (Preview::default(), draw(&mut Preview::default()));
        let mut full = HashMap::from([(String::new(), Some(Arc::new(vec![0; ROOM])))]);
        pv.stills = full.clone();
        assert!(plain.len() > 1 << 20 && draw(&mut pv) == plain && draw(&mut pv) == plain);
        let held = |pv: &Preview| pv.stills.values().flatten().map(|px| px.len()).sum::<usize>();
        assert!(held(&pv) > ROOM && held(&pv) < ROOM + plain.len() / 8);
        full.clear();
        (pv.was.0, pv.open) = (std::mem::replace(&mut pv.stills, full), None);
        assert!(draw(&mut pv) == plain && held(&pv) == plain.len());
    }

    // a shape with a colour grade looks the same as grading the shape's finished picture
    #[test]
    fn graded_shapes_match_their_graded_pixels() {
        let shapes = [
            clip("rect", r#","radius":8"#),
            clip("line", r#","ends":[0.2,0.8,0.7,0.3]"#),
            Clip {
                size: 0.,
                ..clip("path", r#","points":[[0.1,0.2],[0.8,0.3],[0.4,0.9]]"#)
            },
            Clip {
                h: 40,
                radius: 4.,
                ..clip("star", "")
            },
        ];
        let grades = [
            r##"{"duotone":["#ff5c8a","#ff5c8a"]}"##,
            r#"{"contrast":40,"saturation":30,"exposure":0.5}"#,
            r#"{"curve":{"luma":[[0,0.2],[1,0.7]]}}"#,
        ];
        for (c, g) in shapes.iter().flat_map(|c| grades.map(|g| (c, g))) {
            let graded = Clip {
                grade: serde_json::from_str(g).ok(),
                ..c.clone()
            };
            let (tl, mut pv) = (timeline(30, (200, 100), 1., vec![]), Preview::default());
            let (plain, ..) = pv.layer(c, 0., &tl, (200., 100.), 1., 1., None).unwrap();
            let (got, (w, h), ..) = pv.layer(&graded, 0., &tl, (200., 100.), 1., 1., None).unwrap();
            assert_eq!(
                *got,
                *grade::paint(graded.grade.as_ref().unwrap(), plain, (w, h), [0, 0, w, h], vec![])
            );
        }
    }

    // a long run of different titles and shapes does not keep using more memory
    #[test]
    fn pictures_last_one_frame() {
        let flash = (0..40).map(|i| Clip {
            start: i as f64 / 30.,
            end: (i + 1) as f64 / 30.,
            color: format!("#{i:02x}0000"),
            ..clip("rect", "")
        });
        let stay = Clip {
            end: 2.,
            w: 80,
            ..clip("rect", "")
        };
        let tl = timeline(30, (200, 100), 2., flash.chain([stay]).collect());
        let mut p = Preview::default();
        let wide = |p: &Preview| p.stills.values().flatten().find(|px| px.len() == 80 * 20 * 4).cloned().unwrap();
        p.frame(&tl, 0., (200, 100));
        let first = wide(&p);
        for i in 1..40 {
            p.frame(&tl, i as f64 / 30., (200, 100));
            assert_eq!((p.stills.len(), p.was.0.len()), (2, 1));
            assert!(Arc::ptr_eq(&first, &wide(&p)));
        }
    }

    // an effect on a still clip is worked out once and reused until its settings change,
    // and looks the same as drawing it fresh
    #[test]
    fn effects_on_stills_are_kept() {
        let fx = r#"[{"roughen":{"border":4,"scale":20,"sharp":1,"seed":[1,[0,0,1,1]]}},{"blur":2}]"#;
        let tl = timeline(
            4,
            (200, 100),
            1.,
            vec![Clip {
                fx: serde_json::from_str(fx).unwrap(),
                ..clip("rect", "")
            }],
        );
        let mut pv = Preview::default();
        let mut made = vec![];
        for k in 0..4 {
            let px = pv.frame(&tl, k as f64 / 4., (200, 100));
            assert!(px == Preview::default().frame(&tl, k as f64 / 4., (200, 100)));
            made.extend(pv.stills.iter().filter(|(k, _)| k.contains("Roughen")).flat_map(|(_, v)| v.clone()));
        }
        let same: Vec<bool> = made.windows(2).map(|w| Arc::ptr_eq(&w[0], &w[1])).collect();
        assert_eq!((made.len(), same), (4, vec![true, false, true]));
    }

    // an effect on text animated letter by letter changes the letters just as it does on plain text
    #[test]
    fn letters_take_effects() {
        let ink = |fx: &str, shown: f64| {
            let tl = timeline(
                4,
                (200, 100),
                1.,
                vec![Clip {
                    src: "HH".into(),
                    size: 60.,
                    color: "#ffffff".into(),
                    shown: Val::Fixed(shown),
                    fx: serde_json::from_str(fx).unwrap(),
                    ..clip("text", "")
                }],
            );
            let px = Preview::default().frame(&tl, 0., (200, 100));
            px.chunks(4).filter(|p| p[0] > 250 && p[1] > 250 && p[2] > 250).count()
        };
        let grey = r#"[{"fractal":{"scale":20,"seed":0}}]"#;
        let (whole, letters) = (ink("[]", 1.), ink("[]", 0.99));
        assert!(whole > 400 && letters > 400, "{whole} {letters}");
        assert!(ink(grey, 1.) < whole / 8 && ink(grey, 0.99) < letters / 8);
    }

    // a text split into parts that stay still, or typed out to its last letter, draws on the same pixels as the
    // text drawn whole, give or take one level of rounding, whether its box and the frame are an odd or an even
    // number of pixels across
    #[test]
    fn still_parts_draw_like_the_whole_text() {
        let dir = scratch("still-parts");
        for (size, w) in [(12, 320), (20, 321), (33, 320), (33, 321)] {
            let frame = |more: &str| {
                let src = format!("settings({{ size: [{w}, 181] }})\ntext('Kinetic art and bold steel', {{ size: {size} }}){more}.for(1)");
                Preview::default().frame(&script(&dir, &src), 0., (w as usize, 181))
            };
            let whole = frame("");
            for more in [
                ".each('char', () => ({}))",
                ".each('word', () => ({}))",
                ".each('line', () => ({}))",
                ".shown(0.99)",
            ] {
                let near = frame(more).iter().zip(&whole).all(|(a, b)| a.abs_diff(*b) <= 1);
                assert!(near, "{size} {w} {more}");
            }
        }
    }

    // each() calls stack whatever their order: a letter takes every part it is in, the smallest first, with x, y
    // and rotate added and scale and opacity multiplied, and a word turned whole stays turned whole
    #[test]
    fn each_calls_stack() {
        let dir = scratch("each-stack");
        let frame = |more: &str| {
            let src = format!("settings({{ size: [320, 180] }})\ntext('Kinetic art\\nand bold steel', {{ size: 24 }}){more}.for(1)");
            Preview::default().frame(&script(&dir, &src), 0., (320, 180))
        };
        for (a, b) in [
            (
                ".each('word', i => ({ y: 0.25 * i })).each('word', () => ({ y: 0.125 }))",
                ".each('word', i => ({ y: 0.25 * i + 0.125 }))",
            ),
            (
                ".each('char', () => ({ opacity: 0.5 })).each('word', () => ({ opacity: 0.5 }))",
                ".each('char', () => ({ opacity: 0.25 }))",
            ),
            (
                ".each('word', () => ({ rotate: 90, scale: 2 })).each('char', () => ({}))",
                ".each('word', () => ({ rotate: 90, scale: 2 }))",
            ),
            (
                ".each('line', () => ({ rotate: 30 })).each('word', () => ({})).each('char', () => ({}))",
                ".each('line', () => ({ rotate: 30 }))",
            ),
            (
                ".each('line', () => ({ y: 0.0625 })).each('word', () => ({ y: 0.0625 })).each('char', () => ({ y: 0.0625 }))",
                ".each('char', () => ({ y: 0.1875 }))",
            ),
            (
                ".each('char', () => ({ rotate: 90 })).each('word', () => ({ rotate: 90 }))",
                ".each('word', () => ({ rotate: 90 })).each('char', () => ({ rotate: 90 }))",
            ),
        ] {
            assert!(frame(a) == frame(b), "{a}");
        }
        let turned = frame(".each('word', () => ({ rotate: 90 })).each('char', () => ({ rotate: 90 }))");
        assert!(turned != frame(".each('word', () => ({ rotate: 180 }))") && turned != frame(""));
    }

    // changing only the width of a text redraws it with its new rows, whether it is shown whole or
    // revealed letter by letter
    #[test]
    fn text_widths_redraw() {
        let frame = |pv: &mut Preview, wrap: f64, shown: f64| {
            let c = Clip {
                src: "some more rows now".into(),
                size: 30.,
                color: "#ffffff".into(),
                wrap,
                shown: Val::Fixed(shown),
                ..clip("text", "")
            };
            pv.frame(&timeline(4, (320, 180), 1., vec![c]), 0., (320, 180))
        };
        for shown in [1., 0.99] {
            let mut pv = Preview::default();
            let (wide, narrow) = (frame(&mut pv, 0., shown), frame(&mut pv, 120., shown));
            assert!(wide != narrow && narrow == frame(&mut Preview::default(), 120., shown), "{shown}");
        }
    }

    // a still clip with an unchanging effect keeps only its finished picture in memory
    #[test]
    fn fixed_effects_keep_only_the_result() {
        let tl = timeline(
            4,
            (200, 100),
            1.,
            vec![Clip {
                fx: serde_json::from_str(r#"[{"roughen":{"border":4,"scale":20,"sharp":1,"seed":2}}]"#).unwrap(),
                grade: serde_json::from_str(r#"{"exposure":1}"#).unwrap(),
                ..clip("rect", "")
            }],
        );
        let mut pv = Preview::default();
        let mut made = vec![];
        for k in 0..3 {
            assert!(pv.frame(&tl, k as f64 / 4., (200, 100)) == Preview::default().frame(&tl, k as f64 / 4., (200, 100)));
            made.extend(pv.stills.values().flatten().cloned());
        }
        assert!(made.len() == 3 && made.windows(2).all(|w| Arc::ptr_eq(&w[0], &w[1])));
    }

    // an effect on a video is only reused across frames while the video holds the same picture
    #[test]
    fn effects_on_video_are_kept_when_stepped() {
        let file = scratch("fxvideo").join("a.mp4");
        film(&file, "testsrc=s=64x36:r=30:d=1", &[]);
        let kept = |step: f64| {
            let c = Clip {
                src: file.to_string_lossy().into(),
                w: 64,
                h: 36,
                step,
                fx: serde_json::from_str(r#"[{"blur":2}]"#).unwrap(),
                ..clip("video", "")
            };
            let tl = timeline(30, (64, 36), 1., vec![c]);
            let mut pv = Preview::default();
            let same = (0..6).all(|k| pv.frame(&tl, k as f64 / 30., (64, 36)) == Preview::default().frame(&tl, k as f64 / 30., (64, 36)));
            (same, pv.stills.keys().any(|k| k.contains("Blur")))
        };
        assert_eq!([kept(0.), kept(10.)], [(true, false), (true, true)]);
    }

    // a matte shows its clip only where the matte is drawn, or only where it is not when inverted,
    // using the matte's transparency or its brightness
    #[test]
    fn mattes_cut_their_clips() {
        let shown = |how: &str| {
            let cut = Clip {
                w: 32,
                h: 36,
                color: "#ffffff".into(),
                into: 5,
                pos: (Some(Val::Fixed(0.)), None),
                ..clip("rect", "")
            };
            let red = Clip {
                w: 64,
                h: 36,
                color: "#ff0000".into(),
                matte: Some((5, how.into())),
                ..clip("rect", "")
            };
            let tl = timeline(
                30,
                (64, 36),
                1.,
                vec![
                    Clip {
                        src: "#00ff00".into(),
                        ..clip("color", "")
                    },
                    red,
                    cut,
                ],
            );
            let px = Preview::default().frame(&tl, 0.5, (64, 36));
            [(10, 0), (50, 0), (10, 35), (50, 35)].map(|(x, y)| px[(y * 64 + x) * 4 + 2] > 128)
        };
        let left = [true, false, true, false];
        assert_eq!(["alpha", "luma"].map(shown), [left; 2]);
        assert_eq!(["alphaInverted", "lumaInverted"].map(shown), [left.map(|v| !v); 2]);
    }

    // several clips with look-alike mattes are each cut by their own matte, and an empty matte hides its clip
    #[test]
    fn like_mattes_cut_each_clip() {
        let part = |into: u32, x: f64, y: f64, h: u32| Clip {
            w: 32,
            h,
            color: "#ffffff".into(),
            into,
            pos: (Some(Val::Fixed(x)), Some(Val::Fixed(y))),
            ..clip("rect", "")
        };
        let cut = |color: &str, h: u32, matte: u32| Clip {
            w: 64,
            h,
            color: color.into(),
            pos: (None, Some(Val::Fixed(0.))),
            matte: Some((matte, "alpha".into())),
            ..clip("rect", "")
        };
        let group = |id: u32, into: u32| Clip {
            kind: Kind::Group,
            id,
            into,
            ..clip("rect", "")
        };
        let clips = vec![
            cut("#ff0000", 36, 5),
            part(5, 0., 0., 36),
            cut("#00ff00", 18, 6),
            part(6, 0., 0., 36),
            cut("#0000ff", 36, 7),
            group(20, 7),
            part(20, 0.5, 0., 18),
            cut("#ffff00", 36, 8),
            group(21, 8),
            part(21, 0.5, 0.5, 18),
        ];
        let bare = Preview::default().frame(&timeline(30, (64, 36), 1., vec![cut("#ff0000", 36, 5)]), 0.5, (64, 36));
        assert!(bare.chunks(4).all(|p| p[2] == 0));
        let px = Preview::default().frame(&timeline(30, (64, 36), 1., clips), 0.5, (64, 36));
        let seen = [(10, 5), (10, 30), (50, 5), (50, 30)].map(|(x, y)| [2, 1, 0].map(|c| px[(y * 64 + x) * 4 + c] > 128));
        let (t, f) = (true, false);
        assert_eq!(seen, [[f, t, f], [t, f, f], [f, f, t], [t, t, f]]);
    }

    // a model's films are read in short runs only when they would not fit in memory at the size being drawn
    #[test]
    fn short_runs_follow_the_drawn_size() {
        let tl = timeline(30, (3840, 2160), 1., vec![clip("model", "")]);
        let runs = [(1920, 1080), (2560, 1440), (3840, 2160)].map(|(w, h)| chunk(&tl, 0.5, w * h, 139 * 1920 * 1080));
        assert_eq!(runs, [i64::MAX, 2, 1]);
    }

    // an export of overlapping slow-motion videos keeps enough frames in memory to never reopen a video
    #[test]
    fn export_cache_fits_the_layers() {
        let dir = scratch("hold");
        let files = ["a", "b", "c"].map(|f| dir.join(format!("{f}.mp4")));
        for f in &files {
            film(f, "testsrc=s=64x36:r=30:d=1", &[]);
        }
        let layer = |i: usize| Clip {
            speed: 0.5,
            opacity: Val::Fixed([1., 0.5, 1.][i]),
            scale: Val::Fixed([1., 1., 0.5][i]),
            ..footage(&files[i], (64, 36), 2.)
        };
        let tl = |n: usize| timeline(30, (64, 36), 2., (0..n).map(layer).collect());
        assert_eq!(hold(&tl(1), (64, 36), 1.), 2 * 64 * 36 * 4);
        let mut pv = Preview {
            room: hold(&tl(3), (64, 36), 1.),
            ..Default::default()
        };
        let ids = |pv: &Preview| {
            let mut ids: Vec<u32> = pv.decoders.iter().flat_map(|(_, d)| d.child.as_ref().map(Child::id)).collect();
            ids.sort();
            ids
        };
        pv.frame(&tl(3), 0., (64, 36));
        let first = ids(&pv);
        for k in 1..60 {
            pv.frame(&tl(3), k as f64 / 30., (64, 36));
        }
        assert_eq!((first.len(), ids(&pv)), (3, first));
    }

    // editing a look file on disk changes the colours in the preview straight away
    #[test]
    fn edited_looks_show_at_once() {
        let dir = scratch("looks");
        let cube = |k: f64| std::fs::write(dir.join("look.cube"), crate::lut::Lut::bake(5, |c| c.map(|v| v * k)).text()).unwrap();
        for src in [
            "rect(40, 20).look('look.cube').blur(1)",
            "text('H', { size: 30 }).each('char', () => ({})).look('look.cube')",
        ] {
            cube(1.);
            let tl = script(&dir, &format!("settings({{ size: [64, 36] }})\n{src}"));
            let mut pv = Preview::default();
            let was = pv.frame(&tl, 0., (64, 36));
            cube(0.5);
            assert!(pv.frame(&tl, 0., (64, 36)) != was, "{src}");
        }
    }

    // clips with .depth() are drawn far to near whatever order they are written in,
    // and a clip twice as far away is half as big
    #[test]
    fn deep_clips_are_drawn_far_to_near() {
        let card = |color: &str, depth: Option<f64>| Clip {
            w: 32,
            h: 18,
            color: color.into(),
            depth: depth.map(Val::Fixed),
            ..clip("rect", "")
        };
        let shot = |clips: Vec<Clip>| Preview::default().frame(&timeline(30, (64, 36), 1., clips), 0.5, (64, 36));
        let at = |px: &[u8], x: usize, y: usize| px[(y * 64 + x) * 4..][..3].to_vec();
        let crossed = shot(vec![card("#ff0000", Some(-0.2)), card("#00ff00", Some(0.2))]);
        assert_eq!(at(&crossed, 32, 18), [0, 0, 255]);
        assert_eq!(shot(vec![card("#ff0000", Some(0.))]), shot(vec![card("#ff0000", None)]));
        let far = shot(vec![card("#ff0000", Some(50. / 36.))]);
        assert_eq!([at(&far, 20, 18), at(&far, 28, 18)], [vec![0, 0, 0], vec![0, 0, 255]]);
    }

    // a matted clip with a depth is sorted by its distance like the others, and its matte still cuts it
    #[test]
    fn matted_deep_clips_are_sorted() {
        let dir = scratch("matte-deep");
        let src = "settings({ size: [64, 36] })
const at = c => c.centered().pos(0.5, 0.5)
stack(color('#000000'), at(rect(10, 10, { color: '#ffffff' })).depth(0.1),
  at(rect(60, 30, { color: '#ff0000' })).depth(0.4).matte(at(rect(40, 20)).depth(0.4))).for(1)";
        let px = Preview::default().frame(&crate::tests::script(&dir, src), 0., (64, 36));
        let at = |x: usize| px[(18 * 64 + x) * 4..][..3].to_vec();
        assert_eq!([at(32), at(22), at(12)], [vec![255, 255, 255], vec![0, 0, 255], vec![0, 0, 0]]);
    }

    // clips in 3D cut by one matte or by two, by shape or by brightness, draw as each does alone
    #[test]
    fn deep_clips_share_a_matte_read_both_ways() {
        let dir = scratch("matte-ways");
        let shot = |ways: &[(f64, &str, &str)]| {
            let row =
                |(y, matte, how): &(f64, &str, &str)| format!("rect(90, 20).centered().pos(0.5, {y}).depth(0).matte({matte}, '{how}')");
            let src = format!(
                "settings({{ size: [128, 72] }})
const at = c => c.centered().pos(0.5, 0.5)
const shape = at(star(5, 34, 20, {{ color: '#30a060' }})), bar = at(rect(20, 70, {{ color: '#a03060' }}))
stack(color('#000000'), {}).for(1)",
                ways.iter().map(row).collect::<Vec<_>>().join(", ")
            );
            Preview::default().frame(&crate::tests::script(&dir, &src), 0., (128, 72))
        };
        for [(a, how), (b, then)] in [
            [("shape", "alpha"), ("shape", "luma")],
            [("shape", "lumaInverted"), ("shape", "alphaInverted")],
            [("shape", "alpha"), ("bar", "alpha")],
            [("bar", "luma"), ("shape", "luma")],
        ] {
            let [top, low] = [(0.3, a, how), (0.7, b, then)];
            let (both, half) = (shot(&[top, low]), 128 * 36 * 4);
            assert!(both == [&shot(&[top])[..half], &shot(&[low])[half..]].concat() && both[..half] != both[half..]);
        }
    }

    // out of focus, a matted clip blurs like the shape its matte cuts would on its own
    #[test]
    fn matted_deep_clips_blur_once() {
        let dir = scratch("matte-blur");
        let shot = |clip: &str| {
            let src = format!(
                "settings({{ size: [128, 72] }})
const at = c => c.centered().pos(0.5, 0.5).depth(0.8)
stack(color('#000000'), {clip}, camera({{ aperture: 600, focus: 0.5 }})).for(1)"
            );
            Preview::default().frame(&crate::tests::script(&dir, &src), 0., (128, 72))
        };
        let cut = shot("at(rect(40, 40, { color: '#ffffff' })).matte(at(rect(40, 40, { radius: 12 })))");
        let own = shot("at(rect(40, 40, { color: '#ffffff', radius: 12 }))");
        let most = cut.iter().zip(&own).map(|(a, b)| a.abs_diff(*b)).max();
        assert!(most < Some(10), "{most:?}");
    }

    // out of focus, a clip cut by a small matte keeps only the part of its picture that the matte lets through
    #[test]
    fn matted_deep_clips_blur_only_what_shows() {
        let dir = scratch("matte-part");
        let src = "settings({ size: [128, 72] })
const at = (c, turn) => c.centered().pos(0.4, 0.5).depth(0.8).rotateY(turn)
stack(color('#000000'), [0, 40].map(turn => at(image('a.png'), turn).matte(at(rect(12, 20, { radius: 4 }), turn))),
  camera({ aperture: 600, focus: 0.5 })).for(1)";
        film(&dir.join("a.png"), "testsrc2=s=128x72", &["-frames:v", "1"]);
        let (tl, mut pv) = (crate::tests::script(&dir, src), Preview::default());
        let shown = pv.frame(&tl, 0., (128, 72));
        let area = |m: &Mips| (m.ink()[2] - m.ink()[0]) * (m.ink()[3] - m.ink()[1]);
        let cut: Vec<(f64, f64)> = pv.carved[0].values().map(|(all, part)| (area(all), area(part))).collect();
        assert!(cut.len() == 2 && cut.iter().all(|(all, part)| part * 8. < *all), "{cut:?}");
        assert!(shown.chunks_exact(4).any(|p| p[1] > 40));
    }

    // a camera riding a curved road stays in the road's own plane, where the road has no thickness to see
    #[test]
    fn cameras_ride_level_with_a_curved_road() {
        let dir = scratch("ride");
        let src = "settings({ size: [480, 270] })
const road = path([[0.1, 0.4], [0.5, 0.2], [0.9, 0.7]], { width: 3, curve: true }).depth(0.2).rotateX(-90)
stack(color('#000000'), road, camera({ lens: 35 }).follow(road, 0.2)).for(1)";
        let px = Preview::default().frame(&crate::tests::script(&dir, src), 0., (480, 270));
        assert!(px.chunks(4).all(|p| p[..3] == [0; 3]));
    }

    // a light() with shadows puts a clip's shadow where the light throws it,
    // honouring .casts() and .accepts()
    #[test]
    fn shadows_fall_where_the_light_throws_them() {
        let dir = scratch("shadow");
        let shot = |wall: &str, card: &str, light: &str| {
            let src = format!(
                "settings({{ fps: 30, size: [64, 36] }})
stack(color('#0000ff'), rect(60, 32, {{ color: '#ffffff' }}).centered().depth(0.2){wall},
  rect(12, 8, {{ color: '#ff0000' }}).centered().depth(0){card}{light}).for(0.1)"
            );
            let px = Preview::default().frame(&crate::tests::script(&dir, &src), 0., (64, 36));
            [20, 30, 41].map(|x| px[(18 * 64 + x) * 4..][..3].to_vec())
        };
        let (lit, sun) = ([255, 255, 255], ", light({ shadow: true }).rotateY(30)");
        assert_eq!(shot("", ".casts()", ""), [lit.to_vec(), vec![0, 0, 255], lit.to_vec()]);
        assert_eq!(shot("", ".casts()", sun), [lit.to_vec(), vec![0, 0, 255], vec![0, 0, 0]]);
        assert_eq!(shot("", "", sun)[2], lit);
        assert_eq!(shot(".accepts(false)", ".casts()", sun)[2], lit);
        let half = shot("", ".casts()", ", light({ shadow: true, darkness: 0.5 }).rotateY(30)");
        assert!(half[2].iter().all(|v| (127..=128).contains(v)), "{half:?}");
        assert_eq!(
            shot(".accepts('only')", ".casts()", sun),
            [vec![255, 0, 0], vec![0, 0, 255], vec![0, 0, 0]]
        );
        assert_eq!(shot("", ".casts('only')", sun), [lit.to_vec(), lit.to_vec(), vec![0, 0, 0]]);
    }

    // during playback motion blur is drawn at lower quality,
    // close to the full-quality picture shown when paused
    #[test]
    fn playback_draws_motion_blur_lighter() {
        let card = |x: Val| Clip {
            w: 32,
            h: 18,
            color: "#ff0000".into(),
            depth: Some(Val::Fixed(0.)),
            pos: (Some(x), Some(Val::Fixed(0.25))),
            ..clip("rect", "")
        };
        let slide = Val::Frames(1, (0..30).map(|i| (i as f32 - 12.) / 6.).collect(), vec![]);
        let shot = |x: &Val, live: bool| {
            let tl = Timeline {
                shutter: 180.,
                ..timeline(30, (64, 36), 1., vec![card(x.clone())])
            };
            let mut p = Preview {
                live,
                ..Preview::default()
            };
            (p.frame(&tl, 0.5, (64, 36)), p.rough)
        };
        let ((full, fine), (lean, rough)) = (shot(&slide, false), shot(&slide, true));
        let off = full.iter().zip(&lean).map(|(a, b)| a.abs_diff(*b) as usize).sum::<usize>() / full.len();
        assert!(rough && !fine && full != lean && off < 2, "{off}");
        assert_eq!(shot(&Val::Fixed(0.25), true), shot(&Val::Fixed(0.25), false));
    }

    // two shapes of the same size on screen that are scaled differently, or whose paths reach elsewhere later, each keep
    // their own corners, points and lines when they are in one frame or follow each other
    #[test]
    fn shapes_of_one_size_keep_their_own_corners() {
        let dir = scratch("corners");
        for (a, b) in [
            ("rect(40, 40, { radius: 16 })", "rect(80, 80, { radius: 16 }).scale(0.5)"),
            ("star(5, 20, 8)", "star(5, 40, 8).scale(0.5)"),
            (
                "path([[0.2, 0.2], [0.4, 0.4], [0.4, keys([0, 0.2], [0.9, 0.8])]])",
                "path([[0.2, 0.2], [0.4, 0.4], [0.4, keys([0, 0.2], [0.9, -0.2])]])",
            ),
        ] {
            let stage = |body: &str| script(&dir, &format!("settings({{ size: [200, 100] }})\nstack({body}).for(1)"));
            let (one, two) = (format!("{a}.pos(0.05, 0.2)"), format!("{b}.pos(0.55, 0.2)"));
            let mut pv = Preview::default();
            pv.frame(&stage(&one), 0., (200, 100));
            let both = pv.frame(&stage(&format!("{one}, {two}")), 0., (200, 100));
            let alone = Preview::default().frame(&stage(&two), 0., (200, 100));
            let right = |px: &[u8]| px.chunks_exact(800).flat_map(|r| r[400..].to_vec()).collect::<Vec<_>>();
            assert!(
                right(&both) == right(&alone) && right(&alone).iter().any(|v| *v > 0 && *v < 255),
                "{b}"
            );
        }
    }
}
