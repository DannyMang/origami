use crate::place::{bent, place, plain, sounding};
use crate::preview::{
    Preview, exact, flat, head, last, lead, learn, mark, probe, rate, recheck, recolour, sealed, shift, torn, track, voice, warm, zero,
};
use crate::{
    grade,
    lut::{Lut, bands},
    model::{self, wait},
    rewind::{make, reversed},
    shape, text, timing,
};
use anyhow::{Result, anyhow, bail};
use origami_lang::{Clip, Kind, Timeline, Val, ffmpeg, literal, lost, picture, start, stop};
use std::{
    cell::Cell,
    collections::{BTreeMap, HashMap},
    env,
    fs::{self, DirBuilder},
    io::{self, BufRead, BufReader, ErrorKind, Read, Write},
    iter,
    os::{
        fd::AsFd,
        unix::{
            fs::{DirBuilderExt, MetadataExt},
            process::{CommandExt, ExitStatusExt},
        },
    },
    path::{Path, PathBuf},
    process::{self, Child, Command, Output, Stdio},
    sync::{
        Arc, LazyLock, Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed},
        mpsc::{self, RecvTimeoutError},
    },
    thread,
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Codec {
    H264,
    Hevc,
    ProRes,
    M4a,
    Wav,
    Mp3,
}

impl Codec {
    pub fn sound(self) -> bool {
        matches!(self, Codec::M4a | Codec::Wav | Codec::Mp3)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Opts {
    pub height: u32,
    pub codec: Codec,
    pub quality: u8,
    pub audio: bool,
    pub range: Option<(f64, f64)>,
}

impl Default for Opts {
    fn default() -> Self {
        Self {
            height: 0,
            codec: Codec::H264,
            quality: 70,
            audio: true,
            range: None,
        }
    }
}

impl Opts {
    pub fn named(out: &str) -> Self {
        let ext = Path::new(out).extension().unwrap_or_default().to_ascii_lowercase();
        let codec = match ext.to_str() {
            Some("m4a") => Codec::M4a,
            Some("wav") => Codec::Wav,
            Some("mp3") => Codec::Mp3,
            _ => Codec::H264,
        };
        Self { codec, ..Self::default() }
    }
}

static MP3: LazyLock<bool> = LazyLock::new(|| {
    let told = origami_lang::output(ffmpeg().args(["-v", "error", "-encoders"]));
    told.is_ok_and(|o| String::from_utf8_lossy(&o.stdout).contains(" libmp3lame "))
});

pub fn mp3() -> bool {
    *MP3
}

pub const SILENT: &str = "nothing to export: the timeline has no sound";

pub fn silent(tl: &Timeline) -> bool {
    !tl.clips.iter().any(sounds)
}

fn sounds(c: &Clip) -> bool {
    c.audio && c.gain > 0.
}

pub fn sized(tl: &Timeline, o: &Opts) -> (f64, (usize, usize)) {
    let k = match o.height {
        0 => 1.,
        h => (h as f64 / tl.size.0.min(tl.size.1) as f64).min(16384. / tl.size.0.max(tl.size.1) as f64),
    };
    let even = |v: u32| ((v as f64 * k / 2.).round() as usize).max(1) * 2;
    (k, (even(tl.size.0), even(tl.size.1)))
}

fn span(tl: &Timeline, o: &Opts) -> (f64, f64) {
    let (a, b) = o.range.unwrap_or((0., tl.duration));
    (a.clamp(0., tl.duration), b.clamp(0., tl.duration))
}

static ROOMS: AtomicUsize = AtomicUsize::new(0);
pub(crate) static LIVE: Mutex<Vec<(u32, String, PathBuf)>> = Mutex::new(vec![]);
thread_local! {
    pub(crate) static CEASED: Cell<bool> = const { Cell::new(false) };
}
const LANES: usize = 16;
const CHECK: Duration = Duration::from_secs(10);
const STALL: Duration = Duration::from_secs(if cfg!(test) { 5 } else { 30 });

pub fn cease() {
    CEASED.set(true);
}

pub fn halt() {
    model::halt();
    let live = LIVE.lock().map(|l| l.clone()).unwrap_or_default();
    for (pid, part, dir) in live {
        stop(pid);
        let _ = (fs::remove_file(part), fs::remove_dir_all(dir));
    }
}

pub(crate) fn tether(pid: u32, part: &str, dir: &Path) -> Option<Child> {
    start(
        Command::new("/bin/sh")
            .args([
                "-c",
                "read x; kill -9 \"$0\"; /bin/rm -f -- \"$1\"; /bin/rm -rf -- \"$2\"",
                &pid.to_string(),
                part,
            ])
            .arg(dir)
            .process_group(0)
            .stdin(Stdio::piped())
            .stderr(Stdio::null()),
    )
    .ok()
}

fn room() -> PathBuf {
    loop {
        let dir = env::temp_dir().join(format!("origami-{}-{}", process::id(), ROOMS.fetch_add(1, Relaxed)));
        match DirBuilder::new().mode(0o700).create(&dir) {
            Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
            _ => return dir,
        }
    }
}

fn tempo(mut s: f64) -> String {
    let mut out = vec![];
    while s < 0.5 {
        out.push("atempo=0.5".to_string());
        s *= 2.;
    }
    while s > 100. {
        out.push("atempo=100".into());
        s /= 100.;
    }
    out.push(if s == 1. { "anull".into() } else { format!("atempo={s}") });
    out.join(",")
}

pub(crate) const FILL: &str = "first_pts=0:min_comp=0.00001:min_hard_comp=0.025:max_soft_comp=0.00125";

pub(crate) fn synced(late: f64, speed: f64) -> String {
    let start = format!("if(lt(STARTPTS*TB-{late},0.025),STARTPTS,{late}/TB)");
    let short = format!("if(N,ld(0),st(0,NB_SAMPLES*lt(NB_SAMPLES,{})))", speed / 2.);
    let slide = "st(4,ld(3)-ld(1));if(N*lte(abs(ld(4)-ld(2)),0.025/TB),st(2,ld(2)+(ld(4)-ld(2))*NB_SAMPLES*TB/20),st(1,ld(3));st(2,0))";
    let place = "st(3,ld(1)+(ld(2)-clip(ld(2),-0.01/TB,0.01/TB)))";
    format!("asetpts='st(3,PTS-{start}-{short});{slide};{place};st(1,ld(1)+NB_SAMPLES);ld(3)'")
}

fn backward(c: &Clip) -> bool {
    c.reverse && c.kind == Kind::Video && c.video
}

fn heard(c: &Clip) -> bool {
    c.reverse && c.audio && c.gain > 0.
}

fn sound(c: &Clip) -> Vec<String> {
    let from = c.src_in.max(0.) + shift(&c.src);
    let (len, slack, whole) = ((c.end - c.start) * c.speed + c.src_in.min(0.), lead(&c.src), from < head(&c.src));
    let lead = if whole { from } else { slack.min(from) };
    let (seek, trim) = match slack > 0. || whole {
        true => (from - lead, format!("atrim=start={}:duration={len},", lead - 2e-5)),
        false => (from, String::new()),
    };
    let chain = format!(
        "{trim}{},aresample={FILL},apad=whole_dur={len},atrim=duration={len},volume='if(eq(nb_channels,1),sqrt(2),1)',aresample=48000,aformat=channel_layouts=stereo",
        synced(if trim.is_empty() { 0. } else { lead }, c.speed)
    );
    let seek = if whole { vec![] } else { own(&["-ss", &seek.to_string()]) };
    let (read, track) = ((len + lead + slack).to_string(), format!("0:{}", voice(&c.src)));
    let rest = [
        "-t",
        &read,
        "-protocol_whitelist",
        "file",
        "-i",
        &c.src,
        "-map",
        &track,
        "-af",
        &chain,
        "-ar",
        "48000",
        "-ac",
        "2",
    ];
    [seek, own(&rest)].concat()
}

fn piped(tl: &Timeline, o: &Opts) -> bool {
    let many = tl.clips.iter().filter(|c| c.video).count() > 64;
    let plain = |c: &Clip| plain(c) && c.opacity == Val::Fixed(1.) && !backward(c);
    !o.codec.sound() && (many || span(tl, o) != (0., tl.duration) || !tl.clips.iter().all(plain))
}

pub(crate) fn hold(tl: &Timeline, (w, h): (usize, usize), k: f64) -> usize {
    let (mut ends, mut back) = (vec![], 0);
    for c in tl.clips.iter().filter(|c| matches!(c.kind, Kind::Video | Kind::Model) && c.video) {
        let (tw, th, ..) = place(c, (w as f64, h as f64), k);
        let len = (tw as usize * th as usize * if c.kind == Kind::Model { 6 } else { 4 }) as i64;
        ends.extend([(c.start, len), (c.end, -len)]);
        if backward(c) {
            back = back.max(len as usize * 64);
        }
    }
    ends.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    let peak = ends.iter().scan(0, |s, e| {
        *s += e.1;
        Some(*s)
    });
    let peak = peak.fold(0, i64::max);
    let most = ends.iter().map(|e| e.1).fold(0, i64::max);
    ((peak + most) as usize).min((peak as usize).max(1 << 26)) + back.min(1 << 30)
}

fn us(s: &str) -> i64 {
    let (sign, s) = s.trim().strip_prefix('-').map_or((1, s.trim()), |s| (-1, s));
    let (whole, part) = s.split_once('.').unwrap_or((s, ""));
    sign * (whole.parse::<i64>().unwrap_or(0) * 1_000_000 + format!("{part:0<6.6}").parse::<i64>().unwrap_or(0))
}

fn tick(us: i64, tb: f64) -> i64 {
    let x = us as i128 * tb as i128;
    ((x.abs() + 500_000) / 1_000_000 * x.signum()) as i64
}

fn own(a: &[&str]) -> Vec<String> {
    a.iter().map(|s| s.to_string()).collect()
}

fn raw(size: &str, more: &[&str]) -> Vec<String> {
    own(&[&["-f", "rawvideo", "-pixel_format", "bgra", "-video_size", size], more].concat())
}

fn inputs(a: &[String]) -> usize {
    a.iter().filter(|a| *a == "-i").count()
}

fn ticks(c: &Clip, fps: f64) -> (i64, i64) {
    (((c.start - 1e-6) * fps).ceil() as i64, ((c.end - 1e-6) * fps).ceil() as i64)
}

fn reads(tl: &Timeline, clips: impl Iterator<Item = (usize, f64)>) -> Vec<(Vec<usize>, f64, f64)> {
    let mut reads: Vec<(Vec<usize>, f64, f64)> = vec![];
    for (i, at) in clips {
        let (c, (n, d, tb)) = (&tl.clips[i], rate(&tl.clips[i].src, tl.fps as f64));
        let off = shift(&c.src);
        if tb <= 0. || last(&c.src).is_some_and(|(top, _)| at > top + 1e-6) || lead(&c.src) > 0. || at + off < head(&c.src) {
            continue;
        }
        let at = at + off;
        let on = reads.iter().rposition(|r| tl.clips[r.0[0]].src == c.src).filter(|&j| {
            let (r, last, first) = &reads[j];
            c.start >= tl.clips[r[r.len() - 1]].end - 1e-6 && (last - 1e-6..=last + 0.5).contains(&at) && (last - first) * n / d <= 16.
        });
        let end = c.src_in + off + (c.end - c.start) * c.speed;
        match on {
            Some(j) => {
                reads[j].0.push(i);
                reads[j].1 = end;
            }
            None => reads.push((vec![i], end, at)),
        }
    }
    reads.retain(|(r, last, first)| {
        let src = &tl.clips[r[0]].src;
        r.len() > 1 && (probe(src).6 == 0 || sealed(src, first - 1., last + 1.))
    });
    reads
}

fn parts(tl: &Timeline) -> Vec<(i64, i64)> {
    let run = |c: &Clip| (ticks(c, tl.fps as f64), c.w as u64 * c.h as u64, c.kind == Kind::Video);
    let shown = |c: &&Clip| c.video && matches!(c.kind, Kind::Video | Kind::Image);
    let mut runs: Vec<_> = tl.clips.iter().filter(shown).map(run).filter(|(t, ..)| t.0 < t.1).collect();
    runs.sort();
    let (mut cuts, mut from, mut reach, mut load, mut mine) = (vec![], 0, 0, 0, vec![]);
    for ((on, off), px, film) in runs {
        let freed: u64 = mine.iter().filter(|m: &&(i64, u64)| m.0 <= on).map(|m| m.1).sum();
        if on > from && on >= reach && load >= 1 << 23 && freed >= load - freed {
            cuts.push((from, on));
            (from, load) = (on, 0);
            mine.clear();
        }
        (reach, load) = (if film { reach.max(off) } else { reach }, load + px);
        mine.push((off, px));
    }
    cuts.push((from, i64::MAX));
    cuts
}

fn hushed(opens: bool, from: f64, len: f64, mid: Option<f64>) -> String {
    let way = if opens { "in" } else { "out" };
    let Some(mid) = mid else {
        return format!(",afade=t={way}:st={from}:d={len}:curve=qsin");
    };
    if mid == 0.5 || len < 0.02 {
        return format!(",afade=t={way}:st={from}:d={len}");
    }
    let at = |i: usize| (i as f64 / 16.).powi(2);
    let part = |i: usize| {
        let (a, b) = (at(i), at(i + 1));
        let start = from + len * if opens { a } else { 1. - b };
        let low = bent(a, mid) / bent(b, mid);
        format!(",afade=t={way}:st={start:.6}:d={:.6}:silence={low}", len * (b - a))
    };
    (0..16).map(part).collect()
}

fn blend(sounds: &mut [(u64, usize, String)], from: u64, tier: usize) -> (String, String) {
    sounds.sort_by_key(|s| s.1);
    let late = |(at, i, s): &(u64, usize, String)| format!("{s},adelay={}S:all=1,asetpts=N/SR/TB[s{tier}-{i}];", at - from);
    let names = sounds.iter().map(|s| format!("[s{tier}-{}]", s.1));
    (sounds.iter().map(late).collect(), names.collect())
}

fn graph(
    tl: &Timeline,
    video: bool,
    part: Option<(i64, i64)>,
    from: f64,
    dir: &Path,
    (k, (w, h)): (f64, (usize, usize)),
) -> (Vec<String>, String) {
    let size = (w as f64, h as f64);
    let (mut ins, mut f, mut sounds, mut b0, mut fills, mut films) = (vec![], vec![], vec![], 0, 0, vec![]);
    learn(tl, from);
    let grown = |b: usize| format!("[b{b}]scale={w}:{h}:flags=neighbor[b{}]", b + 1);
    let seen = |c: &Clip| {
        part.is_none_or(|(a, b)| {
            let (on, off) = ticks(c, tl.fps as f64);
            on.max(a) < off.min(b)
        })
    };
    let skip = |c: &Clip| match part {
        Some(_) if c.kind == Kind::Video || c.fade != (0., 0.) => 0.,
        Some(_) => (from - c.start - 0.1).max(0.),
        None => (from - c.start).max(0.),
    };
    let shown = |c: &&Clip| {
        let (tw, th, ..) = place(c, size, k);
        c.kind == Kind::Video && video && c.video && tw >= 1. && th >= 1. && (part.is_some() || !c.audio || c.gain <= 0.)
    };
    let runs = reads(
        tl,
        tl.clips
            .iter()
            .enumerate()
            .filter(|(_, c)| c.end > from && seen(c) && shown(c))
            .map(|(i, c)| (i, c.src_in + skip(c) * c.speed)),
    );
    for (i, c) in tl.clips.iter().enumerate().filter(|(_, c)| c.end > from && seen(c)) {
        let (skip, run) = (skip(c), runs.iter().find(|r| r.0.contains(&i)));
        let quiet = if c.reverse { 0. } else { (-c.src_in / c.speed - skip).max(0.) };
        let (len, on) = (
            c.end - c.start - skip - quiet,
            format!("enable='gte(t+1e-6,{})*lt(t+1e-6,{})'", c.start, c.end),
        );
        let n = inputs(&ins);
        let ((tw, th, x, y), over) = (place(c, size, k), text::spill(c, k) as f64);
        let (tw, th, x, y) = (tw + 2. * over, th + 2. * over, x - over, y - over);
        let whole = c.fade == (0., 0.) && (tw, th, x, y) == (size.0, size.1, 0., 0.);
        let bare = c.grade.as_ref().is_none_or(|g| g.vignette.is_none());
        let solid = c.kind == Kind::Color && text::rgba(&c.src)[3] == 255 && whole && bare && fills == b0;
        let (video, mut cut, mut pick, mut trim, mut late) =
            (video && tw >= 1. && th >= 1., String::new(), String::new(), String::new(), 0.);
        let layer = match c.kind {
            Kind::Image if video && c.native => picture(&c.src, tw as usize, th as usize).map(|px| ("image", px)),
            Kind::Text | Kind::Rect | Kind::Line | Kind::Path | Kind::Star | Kind::Color if video && !solid => {
                Some(("text", shape::image(c, size, k, 0).0))
            }
            _ => None,
        };
        let matrix = match layer.is_none() && video && matches!(c.kind, Kind::Video | Kind::Image) {
            true => recolour(&c.src),
            false => "",
        };
        match (layer, c.kind) {
            (Some((name, px)), _) => {
                let file = dir.join(format!("{name}-{i}.bgra")).to_string_lossy().to_string();
                let _ = fs::write(&file, px);
                ins.extend(raw(&format!("{tw}x{th}"), &["-framerate", &tl.fps.to_string(), "-i", &file]));
            }
            (None, Kind::Image) if video => {
                let rate = tl.fps.to_string();
                ins.extend(own(&[
                    &["-r", &rate, "-protocol_whitelist", "file"],
                    literal(&c.src),
                    &["-i", &c.src],
                ]
                .concat()))
            }
            (None, Kind::Video | Kind::Sound) if part.is_none() && heard(c) => {
                let file = reversed(&c.src, &sound(c)).map_or_else(|_| "/dev/zero".into(), |kept| kept.0);
                let (at, span) = ((skip * c.speed).to_string(), (len * c.speed).to_string());
                let raw = ["-ss", &at, "-t", &span, "-f", "f32le", "-ar", "48000", "-ac", "2", "-i"];
                ins.extend(own(&[&raw[..], &[&file.to_string_lossy()]].concat()));
            }
            (None, Kind::Video | Kind::Sound) if video && c.video || part.is_none() && c.audio && c.gain > 0. => {
                if video && c.video && run.is_none_or(|r| r.0[0] == i) {
                    films.push((ins.len(), c.start, run.map_or(c.end, |r| tl.clips[r.0[r.0.len() - 1]].end)));
                }
                let from = (c.src_in + skip * c.speed).max(0.);
                let at = match last(&c.src) {
                    Some((top, step)) if video && c.video && from > top + 1e-6 => top - step / 2.,
                    _ => from,
                };
                late = from - at;
                if at < from {
                    trim = format!("atrim=start={late},");
                }
                let (from, at) = (from + shift(&c.src), at + shift(&c.src));
                let slack = lead(&c.src);
                let whole = at < head(&c.src);
                let lead = if whole { at } else { slack.min(at) };
                if slack > 0. || whole {
                    late += lead;
                    cut = format!("trim=start={}:duration={},", lead - 2e-5, len * c.speed);
                    trim = format!("atrim=start={}:duration={},", late - 2e-5, len * c.speed);
                }
                let span = len * c.speed + (lead + slack + from - at);
                let tb = rate(&c.src, tl.fps as f64).2;
                let pts = |x: f64| tick(us(&x.to_string()) + us(&zero(&c.src)), tb);
                pick = match slack > 0. && !whole && tb > 0. {
                    true => format!("trim=start_pts={}:duration={},", pts(at) - pts(at - lead), len * c.speed),
                    false => cut.clone(),
                };
                match run {
                    Some((r, _, first)) if r[0] != i => {
                        pick = format!("trim=start_pts={}:duration={span},", pts(at) - pts(*first));
                    }
                    _ => {
                        if !whole {
                            ins.extend(own(&["-ss", &(at - lead).to_string()]));
                        }
                        let (fr, fd, _) = rate(&c.src, tl.fps as f64);
                        let read = run.map_or(span, |r| r.1 - r.2 + 2. * fd / fr);
                        if let Some((r, ..)) = run {
                            pick = format!("trim=duration={span},");
                            f.push(format!(
                                "[{n}:{}]split={}{}",
                                track(&c.src),
                                r.len(),
                                r.iter().map(|j| format!("[x{j}]")).collect::<String>()
                            ));
                        }
                        ins.extend(own(&["-t", &read.to_string(), "-protocol_whitelist", "file", "-i", &c.src]))
                    }
                }
            }
            _ => {}
        }
        if video && c.video {
            let temp = |name: &str, data: &[u8]| {
                let file = dir.join(format!("{i}-{name}")).to_string_lossy().to_string();
                let _ = fs::write(&file, data);
                file
            };
            let lut = c.grade.as_ref().and_then(grade::lut);
            let mask = c.grade.as_ref().and_then(|g| g.vignette.as_ref()).map(|v| {
                let m = inputs(&ins);
                let file = temp(
                    "vignette.bgra",
                    &grade::mask(v, (tw as usize, th as usize), [0, 0, tw as usize, th as usize]),
                );
                ins.extend(raw(&format!("{tw}x{th}"), &["-i", &file]));
                m
            });
            if fills == b0 && fills > 0 && !solid {
                f.push(grown(b0));
                b0 += 1;
            }
            fills += usize::from(solid);
            f.push(match solid {
                true => {
                    let [r, g, b, _] = text::rgba(&c.src);
                    let px = lut.map_or(vec![b, g, r], |l| l.apply(&[b, g, r, 255], vec![]));
                    let fill = format!("color=0x{:02x}{:02x}{:02x}", px[2], px[1], px[0]);
                    format!("[b{b0}]drawbox=w=iw:h=ih:{fill}:t=fill:{on}[b{}]", b0 + 1)
                }
                false => {
                    let (ox, oy) = (x.rem_euclid(2.), y.rem_euclid(2.));
                    let (at, fps) = (c.start + skip, tl.fps as f64);
                    let (flat, pad, fine, to, grid, soon, once) = match c.kind {
                        Kind::Video => {
                            let held = format!("trim=duration={},tpad=stop=2:stop_mode=clone,", len * c.speed);
                            let fine = match lut.is_some() || mask.is_some() || ox + oy > 0. {
                                true => exact(&c.src, tw as usize, th as usize),
                                false => "",
                            };
                            let (fr, fd, tb) = rate(&c.src, fps);
                            let (stamps, fit) = Path::new(&c.src).is_file().then(|| probe(&c.src).8).unwrap_or_default();
                            let pace = timing::paced(&stamps, fit, tb * c.speed / fps);
                            let per = fr / fd * c.speed / fps;
                            let (own, tick) = match stamps.is_empty() {
                                true => (timing::own(1. / per), timing::fine(c.speed, fps, (fr, fd, tb))),
                                false => (pace.is_none(), tb),
                            };
                            let once = own && tick == tb;
                            let (at, lag) = match own {
                                true => timing::nearest(at, c.speed, fps, (fr, fd, tick), fit),
                                false => (at, 0.),
                            };
                            let up = !once && tb < fps;
                            let to = match once {
                                true => format!("floor((PTS-STARTPTS)/{}+{at}/TB+1e-6)", c.speed),
                                false => {
                                    let (step, lean) = match pace {
                                        None => (fd / fr, 0.),
                                        Some(fit) => (fit.0 / tb, timing::lean(&stamps, c.src_in + skip * c.speed + shift(&c.src), tb, fit)),
                                    };
                                    let past = format!("round((PTS-STARTPTS)*TB/{step}+{lean})*{step}/{}", c.speed);
                                    match own {
                                        true => format!("round((floor(({past}+{at})*{tick}+1e-6)-{lag})*{fps}/{tick})/{fps}/TB+1e-6"),
                                        false => format!("ceil(({past}+{at}-1e-6)*{fps})/{fps}/TB+1e-6"),
                                    }
                                }
                            };
                            let lift = match up {
                                true => format!("fps={},", fps * (8. * tb.max(fr / fd) / fps).ceil()),
                                false => String::new(),
                            };
                            let pad = format!("tpad=stop=-1:stop_mode=clone,{held}{lift}");
                            let grid = match once {
                                true => format!(",setpts=PTS-{lag}"),
                                false => format!(",fps={}:round=up", tl.fps),
                            };
                            (flat(&c.src), pad, fine, to, grid, !once && (per > 1. || up), once)
                        }
                        _ => (String::new(), String::new(), "", format!("(PTS-STARTPTS)/1+{at}/TB+1e-6"), String::new(), false, true),
                    };
                    let [left, top, wide, high] = crate::place::part(c, (tw, th, x, y), (size.0 as usize, size.1 as usize));
                    let input = match (run, c.kind) {
                        (Some(_), _) => format!("[x{i}]"),
                        (_, Kind::Video) => format!("[{n}:{}]", track(&c.src)),
                        _ => format!("[{n}:v]"),
                    };
                    let early = if soon { &grid } else { "" };
                    let mut s = format!("{input}{flat}{pick}{pad}setpts={to}{early},scale={tw}:{th}{matrix}{fine}");
                    if [left, top, wide, high] != [0, 0, tw as usize, th as usize] {
                        s += &format!(",crop={wide}:{high}:{left}:{top}:exact=1");
                    }
                    if lut.is_some() || mask.is_some() {
                        s += ",format=bgra";
                    }
                    if let Some(l) = lut {
                        s += &format!(",lut3d=file={}:interp=trilinear", temp("lut.cube", l.text().as_bytes()));
                    }
                    if let Some(m) = mask {
                        s += &format!(
                            ",split[p{i}][q{i}];[p{i}]format=bgr24[o{i}];[q{i}]alphaextract[a{i}];[o{i}][{m}:v]overlay=format=rgb,format=bgra[v{i}];[v{i}][a{i}]alphamerge"
                        );
                    }
                    if ox + oy > 0. {
                        s += &format!(",format=rgba,pad=w=iw+{ox}:h=ih+{oy}:x={ox}:y={oy}:color=black@0");
                    }
                    s += ",format=yuva420p";
                    if c.kind != Kind::Video {
                        s += &format!(",tpad=stop=-1:stop_mode=clone,trim=duration={}", len + 2. / tl.fps as f64);
                    }
                    let mut fades = String::new();
                    if c.fade.0 > 0. {
                        fades += &format!(",fade=in:st={}:d={}:alpha=1", c.start, c.fade.0);
                    }
                    if c.fade.1 > 0. {
                        fades += &format!(",fade=out:st={}:d={}:alpha=1", c.end - c.fade.1, c.fade.1);
                    }
                    s += &match (soon, once) {
                        (true, _) => fades,
                        (_, true) => fades + &grid,
                        _ => grid + &fades,
                    };
                    let (x, y) = (x - ox + left as f64, y - oy + top as f64);
                    format!("{s}[c{i}];[b{b0}][c{i}]overlay={x}:{y}:eof_action=pass:{on}[b{}]", b0 + 1)
                }
            });
            b0 += 1;
        }
        if part.is_none() && c.audio && c.gain > 0. {
            let (pace, rate) = match c.speed == 1. {
                true => (String::new(), format!("48000:{FILL}")),
                false => (format!("aresample={FILL},{},", tempo(c.speed)), "48000".into()),
            };
            let mut s = format!(
                "[{n}:{}]{trim}{},{pace}volume='{}*if(eq(nb_channels,1),sqrt(2),1)',aresample={rate},aformat=channel_layouts=stereo",
                if c.reverse { "a:0".into() } else { voice(&c.src) },
                synced(late, c.speed),
                c.gain
            );
            if quiet > 0. {
                s += &format!(",adelay={}S:all=1", (quiet * 48000.).round());
            }
            let own = (c.handles.0, c.end - c.start - c.handles.1, c.fade.0, c.fade.1, true, c.bend);
            let bent = iter::once(&own).chain(&c.veils).map(|v| (v.0, v.1, v.2, v.3, Some((v.5.0, v.5.1))));
            let soft = sounding(c).map(|v| (v.0, v.1, v.2, v.3, None));
            for v in bent.chain(soft).filter(|v| v.2 + v.3 > 0.) {
                s += &format!(",asetpts=PTS+{}/TB", skip - v.0);
                if v.2 > 0. {
                    s += &hushed(true, 0., v.2, v.4.map(|m| m.0));
                }
                if v.3 > 0. {
                    s += &hushed(false, (v.1 - v.0 - v.3).max(0.), v.3, v.4.map(|m| m.1));
                }
                s += ",asetpts=PTS-STARTPTS";
            }
            let at = ((c.start - from).max(0.) * 1000.).round() as f32 * 48000. / 1000.;
            sounds.push((at as u64, i, s));
        }
    }
    for &(at, on, off) in films.iter().rev() {
        if films.iter().any(|f| f.0 != at && f.1 < off && on < f.2) {
            ins.splice(at..at, own(&["-threads", "2"]));
        }
    }
    if part.is_none() {
        let mut tier = 0;
        while sounds.len() > LANES {
            sounds.sort_by_key(|s| s.0);
            sounds = sounds
                .chunks_mut(LANES)
                .map(|s| {
                    let (heard, names) = blend(s, s[0].0, tier);
                    let mix = format!("{heard}{names}amix=inputs={}:normalize=0:duration=longest", s.len());
                    (s.iter().map(|s| s.0).min().unwrap(), s[0].1, mix)
                })
                .collect();
            tier += 1;
        }
        let (heard, names) = blend(&mut sounds, 0, tier);
        f.push(format!(
            "{heard}anullsrc=r=48000:cl=stereo,atrim=0:{}[all];[all]{names}amix=inputs={}:normalize=0:duration=first[a]",
            tl.duration - from,
            sounds.len() + 1
        ));
    }
    if video {
        let cut = part.map_or(String::new(), |(a, b)| format!(",trim=start_frame={a}:end_frame={b}"));
        if fills == b0 && fills > 0 {
            f.push(grown(b0));
            b0 += 1;
        }
        let base = match fills > 0 {
            true => format!("2x2:sar={w}/{h}:r={}:d={}{cut},format=rgb24", tl.fps, tl.duration),
            false => format!("{w}x{h}:r={}:d={}{cut}", tl.fps, tl.duration),
        };
        f.insert(0, format!("color=black:s={base}[b0]"));
        f.push(format!("[b{b0}]null[v]"));
    }
    (ins, f.join(";"))
}

fn command(tl: &Timeline, out: &str, o: &Opts) -> Vec<String> {
    let dir = room();
    let line = args(tl, out, o, &dir, (false, false));
    let _ = fs::remove_dir(dir);
    line
}

pub fn shell(tl: &Timeline, out: &str, o: &Opts) -> String {
    let quote = |a: String| format!(" '{}'", a.replace('\'', "'\\''"));
    format!("ffmpeg{}", command(tl, out, o).into_iter().map(quote).collect::<String>())
}

const TAGS: [&str; 4] = ["-colorspace", "bt709", "-color_range", "tv"];

fn coding(o: &Opts, (w, h): (usize, usize)) -> (&'static str, &'static str, &'static str) {
    match o.codec {
        Codec::ProRes => ("prores_videotoolbox", "apcn", "p210le"),
        Codec::H264 if w <= 4096 && h <= 4096 => ("h264_videotoolbox", "avc1", "yuv420p"),
        _ => ("hevc_videotoolbox", "hvc1", "yuv420p"),
    }
}

fn piece(tl: &Timeline, o: &Opts, dir: &Path, part: (i64, i64)) -> Vec<String> {
    let (mut a, f) = graph(tl, true, Some(part), part.0 as f64 / tl.fps as f64, dir, sized(tl, o));
    let tail = ["-filter_complex", &f, "-map", "[v]", "-fps_mode", "passthrough", "-f", "rawvideo"];
    a.extend(own(&[&tail[..], &TAGS, &["-pix_fmt", coding(o, sized(tl, o).1).2, "-"]].concat()));
    a
}

fn args(tl: &Timeline, out: &str, o: &Opts, dir: &Path, (cut, soft): (bool, bool)) -> Vec<String> {
    if o.codec.sound() {
        return sound_args(tl, out, o, dir);
    }
    let ((k, (w, h)), (from, to), pipe) = (sized(tl, o), span(tl, o), piped(tl, o));
    let (codec, tag, fmt) = coding(o, (w, h));
    let (mut a, mut f) = graph(tl, !pipe && !cut, None, from, dir, (k, (w, h)));
    if cut {
        f += &format!(";[{}:v]null[v]", inputs(&a));
        let (size, fps) = (format!("{w}x{h}"), tl.fps.to_string());
        let told = ["-f", "rawvideo", "-pixel_format", fmt, "-video_size", &size, "-framerate", &fps];
        a.extend(own(&[&told[..], &TAGS, &["-i", "-"]].concat()));
    }
    if pipe {
        f += &format!(";[{}:v]scale=out_color_matrix=bt709:out_range=tv,format={fmt}[v]", inputs(&a));
        a.extend(raw(&format!("{w}x{h}"), &["-framerate", &tl.fps.to_string(), "-i", "-"]));
    }
    if !o.audio {
        f += ";[a]anullsink";
    }
    let (q, sound) = (o.quality.to_string(), ["-map", "[a]", "-c:a", "aac", "-b:a", "256k"]);
    let tail = [
        "-filter_complex",
        &f,
        "-map",
        "[v]",
        "-c:v",
        codec,
        "-tag:v",
        tag,
        "-allow_sw",
        "1",
        "-pix_fmt",
        fmt,
    ];
    let bits = 0.05 * 2f64.powf((o.quality as f64 - 50.) / 10.).max(0.4);
    let area = (w * h) as f64;
    let rate = format!("{:.0}", bits * area * (2e6 / area).max(1.).powf(0.25) * tl.fps as f64);
    let grade: &[&str] = match o.codec {
        Codec::ProRes => &["-profile:v", "standard"],
        _ if soft => &["-require_sw", "1", "-b:v", &rate],
        _ => &["-q:v", &q],
    };
    let sound: &[&str] = if o.audio { &sound } else { &["-an"] };
    #[cfg(test)]
    let sound = &[sound, if tests::BARE.get() { &["-require_sw", "1"] } else { &[] }].concat();
    let end = (to - from).to_string();
    a.extend(
        tail.iter()
            .chain(&TAGS)
            .chain(grade)
            .chain(sound)
            .chain(&["-t", &end, "-y", out])
            .map(|s| s.to_string()),
    );
    a
}

fn sound_args(tl: &Timeline, out: &str, o: &Opts, dir: &Path) -> Vec<String> {
    let (from, to) = span(tl, o);
    let (mut a, f) = graph(tl, false, None, from, dir, sized(tl, o));
    let coded: &[&str] = match o.codec {
        Codec::Wav => &["-c:a", "pcm_s16le"],
        Codec::Mp3 => &["-c:a", "libmp3lame", "-b:a", "256k"],
        _ => &["-c:a", "aac", "-b:a", "256k"],
    };
    let end = (to - from).to_string();
    a.extend(own(
        &[&["-filter_complex", &f, "-map", "[a]"], coded, &["-t", &end, "-y", out]].concat()
    ));
    a
}

pub fn audio_args(tl: &Timeline, t: f64, rate: u32, speed: f64) -> Vec<String> {
    let (mut a, f) = graph(tl, false, None, t, &env::temp_dir(), (1., (tl.size.0 as usize, tl.size.1 as usize)));
    let f = format!("{f};[a]{},aresample={FILL},{}[o]", synced(0., speed), tempo(speed));
    let tail = [
        "-filter_complex",
        &f,
        "-map",
        "[o]",
        "-f",
        "f32le",
        "-ar",
        &rate.to_string(),
        "-ac",
        "2",
        "-",
    ];
    a.extend(tail.map(String::from));
    a
}

pub fn guard(tl: &Timeline, out: &str) -> Result<()> {
    let id = |p: &Path| fs::metadata(p).map(|m| (m.dev(), m.ino())).ok();
    if let Some((line, file, _)) = id(out.as_ref()).and_then(|o| tl.files.iter().find(|(_, f, _)| id(f) == Some(o))) {
        bail!(
            "export to {out} would overwrite {}, which line {line} reads: pick another name",
            file.display()
        );
    }
    Ok(())
}

fn brief(cmd: &mut Command, until: Instant) -> Option<Output> {
    let child = start(cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped())).ok()?;
    let (pid, (done, ended)) = (child.id(), mpsc::channel::<()>());
    LIVE.lock().unwrap().push((pid, String::new(), PathBuf::new()));
    let tie = tether(pid, "", Path::new(""));
    let timer = thread::spawn(move || {
        if ended.recv_timeout(until.saturating_duration_since(Instant::now())) == Err(RecvTimeoutError::Timeout) {
            stop(pid);
        }
    });
    let out = child.wait_with_output().ok();
    LIVE.lock().unwrap().retain(|l| l.0 != pid);
    drop(done);
    let _ = timer.join();
    if let Some(mut t) = tie {
        let _ = (t.kill(), t.wait());
    }
    out.filter(|o| o.status.signal().is_none())
}

type Used = BTreeMap<String, (u32, f64, Option<String>)>;

fn stops(used: Used) -> Vec<String> {
    let until = Instant::now() + CHECK;
    let note = |(src, (line, end, was)): &(String, (u32, f64, Option<String>))| {
        let read = |cmd: &mut Command| Some(until).filter(|u| *u > Instant::now()).and_then(|u| brief(cmd, u));
        let (stop, whole) = torn(src, was.as_deref()?, read).filter(|t| *end > t.0 + 0.1)?;
        let name = Path::new(src).file_name()?.to_string_lossy();
        Some(format!(
            "line {line}: {name} stops at {stop:.1} s of {whole:.1} s: its picture stands still from there, so the file may be damaged or only partly copied"
        ))
    };
    let mut all: Vec<_> = used.into_iter().map(|u| (u, None)).collect();
    bands(&mut all, 1, 4, |_, part| {
        part.iter_mut().for_each(|(film, told)| *told = note(film))
    });
    all.into_iter().filter_map(|(_, told)| told).collect()
}

pub fn render(tl: &Timeline, out: &str, o: &Opts, mut progress: impl FnMut(f64)) -> Result<Vec<String>> {
    if o.codec.sound() {
        if silent(tl) {
            bail!(SILENT);
        }
        if o.codec == Codec::Mp3 && !mp3() {
            bail!("this ffmpeg cannot make MP3: export M4A or WAV");
        }
        let mut heard = tl.clone();
        heard.clips.retain(sounds);
        for c in &mut heard.clips {
            (c.kind, c.video, c.grade) = (Kind::Sound, false, None);
        }
        return encode(&heard, out, &Opts { audio: true, ..*o }, false, progress);
    }
    let made = encode(tl, out, o, false, &mut progress);
    let hard = coding(o, sized(tl, o).1).0 == "h264_videotoolbox";
    let gone = [
        "Error while opening encoder",
        "video frame to the encoder",
        "ffmpeg made no progress",
    ];
    match made {
        Err(e) if hard && gone.iter().any(|why| format!("{e:#}").contains(why)) => encode(tl, out, o, true, progress),
        made => made,
    }
}

fn encode(tl: &Timeline, out: &str, o: &Opts, soft: bool, mut progress: impl FnMut(f64)) -> Result<Vec<String>> {
    if tl.duration <= 0. {
        bail!("nothing to export: the timeline is empty");
    }
    let ((from, to), pipe) = (span(tl, o), piped(tl, o));
    if to - from < 1. / tl.fps as f64 {
        bail!("nothing to export: the range is empty");
    }
    for c in &tl.clips {
        let mut files = c.grade.iter().flat_map(|g| g.input_lut.iter().chain(g.look.iter().map(|l| &l.0)));
        if let Some(file) = files.find(|f| Lut::read(f).is_none()) {
            bail!("line {}: {file} is not a .cube file with a 0 to 1 domain", c.line);
        }
    }
    if let Some(lost) = text::fontless(&tl.clips) {
        bail!(lost);
    }
    let (k, size) = sized(tl, o);
    let drawn = |c: &&Clip| !o.codec.sound() && !c.projected() && c.kind != Kind::Group;
    if let Some(c) = tl.clips.iter().filter(drawn).find(|c| {
        let ((w, h, ..), over) = (place(c, (size.0 as f64, size.1 as f64), k), 2. * text::spill(c, k) as f64);
        let (w, h) = (w + over, h + over);
        w.max(h) > 16384. || w * h > 64e6_f64.max((size.0 * size.1) as f64) || (w + 128.) * (h + 128.) >= (1 << 28) as f64
    }) {
        let fix = if c.flat() {
            ", and a clip that casts a shadow is drawn whole: export at a smaller size, lower its size or scale, or drop casts()"
        } else {
            ": export at a smaller size or lower its size or scale"
        };
        bail!(
            "line {}: {} would be drawn over 16384 pixels on a side or 64 million in all at this export size{fix}",
            c.line,
            c.name()
        );
    }
    guard(tl, out)?;
    let mut held = vec![];
    for c in tl.clips.iter().filter(|c| o.audio && heard(c)) {
        let why = |e| anyhow!("line {}: the sound of {} could not be reversed: {e}", c.line, c.name());
        held.push(reversed(&c.src, &sound(c)).map_err(why)?.1);
    }
    CEASED.set(false);
    let (turned, mut done) = (|c: &&Clip| backward(c) && c.start < to && c.end > from, 0.);
    let many = tl.clips.iter().filter(turned).count() as f64;
    for (i, c) in tl.clips.iter().filter(turned).enumerate() {
        let copy = make(c, |part| {
            done = 0.3 * (i as f64 + part) / many;
            progress(done);
            !CEASED.get()
        });
        held.extend(copy.map(|via| via.4));
        if CEASED.get() {
            bail!("stopped while a reversed video was being copied");
        }
    }
    let mut progress = |part: f64| progress(done + (1. - done) * part);
    let mut films = 0.;
    wait(tl, (from, to), |k, n| {
        films = n as f64 * 8. / (n as f64 * 8. + (to - from) * tl.fps as f64);
        progress(films * k as f64 / n.max(1) as f64)
    })?;
    recheck(tl);
    let mut used = Used::new();
    for c in tl
        .clips
        .iter()
        .filter(|c| c.kind == Kind::Video && c.video && c.start < to && c.end > from)
    {
        let (_, end, _) = used.entry(c.src.clone()).or_insert_with(|| (c.line, 0., mark(&c.src)));
        let till = if c.reverse { c.end } else { c.end.min(to) };
        *end = end.max(c.src_in + (till - c.start) * c.speed);
    }
    let (dir, mut salt, calm) = (room(), [0; 8], lost());
    fs::File::open("/dev/urandom")?.read_exact(&mut salt)?;
    let part = Path::new(out).with_file_name(format!(
        ".{:016x}.{}",
        u64::from_le_bytes(salt),
        Path::new(out).file_name().unwrap_or_default().to_string_lossy()
    ));
    let part = &*part.to_string_lossy();
    let cuts = if pipe { vec![] } else { parts(tl) };
    let (mut said, say) = io::pipe()?;
    let mut child = start(
        ffmpeg()
            .args(["-v", "error", "-nostats", "-progress", "pipe:1"])
            .args(args(tl, part, o, &dir, (cuts.len() > 1, soft)))
            .stdin(if pipe || cuts.len() > 1 { Stdio::piped() } else { Stdio::null() })
            .stdout(Stdio::piped())
            .stderr(say.try_clone()?),
    )
    .inspect_err(|_| drop(fs::remove_dir_all(&dir)))?;
    let (mut pipe, pid, stuck) = (child.stdin.take(), child.id(), &AtomicBool::new(false));
    let dir = dir.as_path();
    LIVE.lock().unwrap().push((pid, part.into(), dir.into()));
    let err = thread::scope(|s| {
        let err = s.spawn(move || {
            let mut err = vec![];
            let _ = said.by_ref().take(1 << 20).read_to_end(&mut err);
            let _ = io::copy(&mut said, &mut io::sink());
            err
        });
        let (beat, pulse) = mpsc::channel();
        s.spawn(move || {
            let tie = tether(pid, part, dir);
            if iter::repeat_with(|| pulse.recv_timeout(STALL)).find_map(Result::err) == Some(RecvTimeoutError::Timeout) {
                stuck.store(true, Relaxed);
                stop(pid);
            }
            if let Some(mut t) = tie {
                let _ = (t.kill(), t.wait());
            }
        });
        if let Some(pipe) = pipe.take_if(|_| cuts.len() > 1) {
            s.spawn(move || {
                let fed = cuts.iter().try_for_each(|&cut| {
                    let (out, err) = (pipe.as_fd().try_clone_to_owned().ok()?, say.try_clone().ok()?);
                    let mut one = ffmpeg();
                    one.args(["-v", "error"]).args(piece(tl, o, dir, cut)).stdin(Stdio::null());
                    start(one.stdout(out).stderr(err)).ok()?.wait().ok()?.success().then_some(())
                });
                if fed.is_none() {
                    stop(pid);
                }
            });
        } else {
            drop(say);
        }
        if let Some(mut pipe) = pipe {
            let ((send, take), idle) = (mpsc::sync_channel::<Arc<Vec<u8>>>(1), beat.clone());
            s.spawn(move || {
                loop {
                    match take.recv_timeout(STALL / 2) {
                        Ok(px) if pipe.write_all(&px).is_err() => break,
                        Err(RecvTimeoutError::Disconnected) => break,
                        _ => drop(idle.send(())),
                    }
                }
            });
            s.spawn(move || {
                let (mut pv, fps) = (Preview::default(), tl.fps as f64);
                (pv.room, pv.wait) = (hold(tl, size, k), true);
                warm(tl, from);
                let (mut again, mut last) = (None, HashMap::new());
                ((from * fps).round() as u32..(to * fps).round() as u32).try_for_each(|k| {
                    let t = k as f64 / fps;
                    let px = again.take().unwrap_or_else(|| Arc::new(pv.frame(tl, t, size)));
                    again = Preview::repeats(tl, 0, (t, (k + 1) as f64 / fps), &mut last).then(|| px.clone());
                    send.send(px).ok()
                })
            });
        }
        let mut at = String::new();
        for line in BufReader::new(child.stdout.take().unwrap()).lines().map_while(Result::ok) {
            let Some(us) = line.strip_prefix("out_time_us=").filter(|us| *us != at || *us == "N/A") else {
                continue;
            };
            let _ = beat.send(());
            at = us.to_string();
            if let Ok(us) = us.parse::<f64>() {
                progress(films + (1. - films) * (us / 1e6 / (to - from)).clamp(0., 1.));
            }
            if CEASED.get() {
                stop(pid);
            }
        }
        err.join().unwrap_or_default()
    });
    LIVE.lock().unwrap().retain(|l| l.0 != pid);
    let err = String::from_utf8_lossy(&err);
    let (done, shaky) = (child.wait()?.success(), lost() != calm);
    let _ = fs::remove_dir_all(dir);
    if !done || stuck.load(Relaxed) || shaky {
        let _ = fs::remove_file(part);
    }
    if stuck.load(Relaxed) {
        bail!("export of {out} stopped: ffmpeg made no progress for {} seconds", STALL.as_secs());
    }
    if !done {
        let why = err.lines().find(|l| !l.trim().is_empty()).unwrap_or("ffmpeg failed").trim();
        let why = why.strip_prefix('[').and_then(|w| w.split_once("] ")).map_or(why, |w| w.1);
        let clip = tl
            .clips
            .iter()
            .find(|c| matches!(c.kind, Kind::Video | Kind::Sound | Kind::Image) && err.contains(&c.src));
        let at = clip.map_or(String::new(), |c| format!(" at line {} ({})", c.line, c.name()));
        let last = err.char_indices().rev().nth(1999).map_or(&*err, |c| &err[c.0..]);
        let told = format!("export of {out} failed{at}: {}", why.chars().take(200).collect::<String>());
        return Err(anyhow!("{}", last.trim()).context(told));
    }
    if shaky {
        bail!("export of {out} failed: reading the media took too long while the Mac was busy, so frames could be wrong: try again");
    }
    fs::rename(part, out).or_else(|e| {
        let _ = fs::remove_file(part);
        bail!("export of {out} failed: {e}")
    })?;
    let (tell, told) = mpsc::channel();
    thread::spawn(move || tell.send(stops(used)));
    Ok(told.recv_timeout(CHECK + Duration::from_secs(1)).unwrap_or_default())
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::{
        footprint,
        tests::{TIDY, film, grays, scratch, script, until},
    };
    use origami_lang::{Val, status};

    fn told(out: &str, what: &str) -> String {
        let show = format!("stream={what}");
        let args = [
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            &show,
            "-of",
            "csv=p=0",
            out,
        ];
        let said = origami_lang::output(origami_lang::ffprobe().args(args)).unwrap().stdout;
        String::from_utf8_lossy(&said).trim().to_string()
    }

    thread_local!(pub static BARE: Cell<bool> = const { Cell::new(false) });

    // an outlined text at its own place is exported as the preview shows it, at full and at half size
    #[test]
    fn an_outline_exports_as_shown() {
        let dir = scratch("outline-export");
        let text = "text('Way\\nfox', { size: 60, outline: '#000000', outlineWidth: 6 }).pos(0.1, 0.1)";
        let tl = script(
            &dir,
            &format!("settings({{ size: [320, 180] }})\nstack(color('#808080'), {text}).for(0.2)"),
        );
        for (height, size) in [(0, (320, 180)), (90, (160, 90))] {
            let out = dir.join(format!("{height}.mp4")).to_string_lossy().to_string();
            let opts = Opts {
                height,
                ..Default::default()
            };
            render(&tl, &out, &opts, |_| {}).unwrap();
            let (film, seen) = (grays(&out), Preview::default().frame(&tl, 0., size));
            let off = film.iter().zip(seen.chunks(4)).filter(|(a, b)| a.abs_diff(b[0]) > 60).count();
            let dark = film[..size.0 * size.1].iter().filter(|v| **v < 30).count();
            assert!(off * 100 < size.0 * size.1 && dark * 20 > size.0 * size.1, "{height} {off} {dark}");
        }
    }

    // without a hardware H.264 encoder an export comes out in software, plain and engine-drawn, with every frame and
    // a size that follows the quality
    #[test]
    fn exports_without_a_hardware_encoder() {
        let _tidy = TIDY.read();
        let dir = scratch("soft-encoder");
        film(&dir.join("a.mp4"), "testsrc2=s=640x360:r=30:d=1", &["-c:v", "mpeg4", "-q:v", "2"]);
        BARE.set(true);
        for (name, more, drawn) in [("plain", "", false), ("drawn", ".rotate(5)", true)] {
            let tl = script(&dir, &format!("settings({{ size: [640, 360] }})\nvideo('a.mp4'){more}"));
            let size = |quality: u8| {
                let (o, out) = (
                    Opts {
                        quality,
                        ..Opts::default()
                    },
                    dir.join(format!("{name}-{quality}.mp4")),
                );
                assert_eq!(piped(&tl, &o), drawn, "{name}");
                render(&tl, &out.to_string_lossy(), &o, |_| {}).unwrap();
                assert_eq!(told(&out.to_string_lossy(), "codec_name,nb_frames"), "h264,30", "{name} {quality}");
                fs::metadata(out).unwrap().len()
            };
            let (low, high) = (size(20), size(70));
            assert!(low * 2 < high, "{name}: {low} {high}");
        }
        let steps = "color=gray:s=64x36:r=20:d=12,geq=lum='30+20*mod(floor(N/if(lt(X,21),100,if(lt(X,42),10,1))),10)':cb=128:cr=128";
        film(&dir.join("steps.mkv"), steps, &["-c:v", "mpeg4", "-q:v", "1", "-g", "1"]);
        let tl = script(&dir, "settings({ size: [64, 36], fps: 20 })\nvideo('steps.mkv')");
        let [src, out] = ["steps.mkv", "steps.mp4"].map(|name| dir.join(name).to_string_lossy().to_string());
        render(&tl, &out, &Opts::default(), |_| {}).unwrap();
        let [meant, made] = [&src, &out].map(|file| grays(file));
        let far = |x: usize| {
            meant
                .iter()
                .zip(&made)
                .skip(18 * 64 + x)
                .step_by(64 * 36)
                .map(|(a, b)| a.abs_diff(*b))
                .max()
        };
        assert!(
            meant.len() == made.len() && [far(10), far(31), far(53)].iter().all(|gap| *gap < Some(6)),
            "{:?}",
            [far(10), far(31), far(53)]
        );
        BARE.set(false);
    }

    // a clip with more frames than the project shows has the spare ones dropped before it is resized
    #[test]
    fn spare_frames_are_dropped_before_resizing() {
        let _tidy = TIDY.read();
        let dir = scratch("spare");
        film(&dir.join("fast.mp4"), "color=black:s=64x36:r=60:d=1", &[]);
        let tl = script(&dir, "settings({ size: [32, 18], fps: 30 })\nvideo('fast.mp4')");
        let (_, made) = graph(&tl, true, None, 0., &dir, (1., (32, 18)));
        assert!(made.contains(",fps=30:round=up,scale=32:18"), "{made}");
    }

    // extreme speeds, overlong fades and invisible layers export fine, two exports at once do not clash,
    // and a failed export names the script line and keeps the old file
    #[test]
    fn exports_odd_timelines() {
        let _tidy = TIDY.write();
        let dir = scratch("odd");
        for file in ["a.mp4", "b.mp4"] {
            film(
                &dir.join(file),
                "color=black:s=64x36:r=30:d=10",
                &["-f", "lavfi", "-i", "sine=d=10", "-shortest"],
            );
        }
        let tl = |src: &str| script(&dir, src);
        let out = |name: &str| dir.join(name).to_string_lossy().to_string();
        for (i, src) in [
            "video('a.mp4').trim(0, 2).speed(0.25)",
            "video('a.mp4').speed(150)",
            "video('a.mp4').trim(0, 1).fade(5)",
            "stack(color('#333').for(1), text('').for(1), text('a').for(1).scale(0), video('a.mp4').trim(0, 1).scale(0))",
            "stack(color('#333').for(1), text('a').for(1).scale(t => -1), video('a.mp4').trim(0, 1).scale(t => -1))",
        ]
        .into_iter()
        .enumerate()
        {
            render(&tl(src), &out(&format!("{i}.mp4")), &Opts::default(), |_| {}).unwrap();
            let heard = origami_lang::output(ffmpeg().args(["-v", "error"]).args(audio_args(&tl(src), 0., 48000, 1.)));
            assert!(heard.unwrap().status.success(), "{src}");
        }
        let (one, two) = (tl("text('one').for(2)"), tl("text('two').for(2)"));
        thread::scope(|s| {
            let a = s.spawn(|| render(&one, &out("one.mp4"), &Opts::default(), |_| {}));
            render(&two, &out("two.mp4"), &Opts::default(), |_| {}).unwrap();
            a.join().unwrap().unwrap();
        });
        assert_ne!(fs::read(dir.join("one.mp4")).unwrap(), fs::read(dir.join("two.mp4")).unwrap());
        let mine = format!("origami-{}-", process::id());
        let left = || {
            let all = fs::read_dir(env::temp_dir()).unwrap().flatten();
            all.filter(|e| e.file_name().to_string_lossy().starts_with(&mine)).count()
        };
        until(|| left() == 0);
        assert_eq!(left(), 0);
        let gone = tl("text('a').for(1)\nvideo('b.mp4').trim(0, 1)");
        fs::remove_file(dir.join("b.mp4")).unwrap();
        fs::write(out("gone.mp4"), "old").unwrap();
        let e = render(&gone, &out("gone.mp4"), &Opts::default(), |_| {}).unwrap_err().to_string();
        assert_eq!(fs::read_to_string(out("gone.mp4")).unwrap(), "old");
        assert!(
            fs::read_dir(&dir)
                .unwrap()
                .flatten()
                .all(|e| !e.file_name().to_string_lossy().starts_with('.'))
        );
        assert!(
            e.starts_with(&format!("export of {} failed at line 2 (b): ", out("gone.mp4"))),
            "{e}"
        );
        let e = render(&tl("text('a').for(1)"), &out("no/where.mp4"), &Opts::default(), |_| {})
            .unwrap_err()
            .to_string();
        assert!(e.starts_with(&format!("export of {} failed: ", out("no/where.mp4"))), "{e}");
        let e = render(&tl("stack()"), &out("empty.mp4"), &Opts::default(), |_| {})
            .unwrap_err()
            .to_string();
        assert_eq!(e, "nothing to export: the timeline is empty");
    }

    // export options do what they say: a time range, an output size like 1080p, no audio, and the chosen format
    #[test]
    fn exports_with_options() {
        let _tidy = TIDY.read();
        let dir = scratch("opts");
        film(&dir.join("s.wav"), "sine=d=3", &[]);
        let src = "settings({ fps: 30, size: [64, 36] })\nstack(cat(color('#ff0000').for(1), color('#00ff00').for(1)), sound('s.wav').trim(0, 2))";
        let tl = script(&dir, src);
        let at = |size, height| sized(&Timeline { size, ..tl.clone() }, &Opts { height, ..Opts::default() }).1;
        assert_eq!([0, 720, 1080, 2160].map(|h| at((16384, 2), h)), [(16384, 2); 4]);
        assert_eq!(
            [0, 720, 2160].map(|h| at((1920, 1080), h)),
            [(1920, 1080), (1280, 720), (3840, 2160)]
        );
        assert_eq!(
            [720, 1080, 2160].map(|h| at((1080, 1920), h)),
            [(720, 1280), (1080, 1920), (2160, 3840)]
        );
        let probe = |out: &str, what: &[&str]| {
            let args = [&["-v", "error", "-i", out][..], what].concat();
            origami_lang::output(ffmpeg().args(args)).unwrap()
        };
        let small = Opts {
            height: 72,
            codec: Codec::Hevc,
            quality: 50,
            audio: false,
            range: Some((1., 2.)),
        };
        let out = dir.join("small.mp4").to_string_lossy().to_string();
        render(&tl, &out, &small, |_| {}).unwrap();
        let px = probe(&out, &["-f", "rawvideo", "-pix_fmt", "rgb24", "-"]).stdout;
        assert_eq!(px.len(), 128 * 72 * 3 * 30);
        assert!(px[(36 * 128 + 64) * 3 + 1] > 200 && px[(36 * 128 + 64) * 3] < 60);
        assert!(!probe(&out, &["-map", "0:a", "-f", "null", "-"]).status.success());
        let big = dir.join("big.mp4").to_string_lossy().to_string();
        render(&tl, &big, &Opts { range: None, ..small }, |_| {}).unwrap();
        let px = probe(&big, &["-f", "rawvideo", "-pix_fmt", "rgb24", "-"]).stdout;
        assert_eq!(px.len(), 128 * 72 * 3 * 60);
        assert!(px[(36 * 128 + 64) * 3] > 200 && px[128 * 72 * 3 * 45 + (36 * 128 + 64) * 3 + 1] > 200);
        let pro = dir.join("pro.mov").to_string_lossy().to_string();
        let opts = Opts {
            codec: Codec::ProRes,
            ..Opts::default()
        };
        render(&tl, &pro, &opts, |_| {}).unwrap();
        assert!(probe(&pro, &["-map", "0:a", "-f", "null", "-"]).status.success());
        let frames = probe(&pro, &["-f", "rawvideo", "-pix_fmt", "gray", "-"]).stdout.len() / (64 * 36);
        assert_eq!(frames, 60);
        let codec = origami_lang::output(origami_lang::ffprobe().args([
            "-v",
            "error",
            "-show_entries",
            "stream=codec_name",
            "-of",
            "csv=p=0",
            &pro,
        ]));
        assert!(String::from_utf8_lossy(&codec.unwrap().stdout).starts_with("prores"));
        fs::write(dir.join("huge.js"), "settings({ size: [64, 36] })\ntext('A', { size: 9000 })").unwrap();
        let huge = origami_lang::eval(&dir.join("huge.js"), false, footprint).unwrap();
        let e = render(&huge, &big, &Opts { height: 2160, ..opts }, |_| {}).unwrap_err().to_string();
        assert!(e.starts_with("line 2: A would be drawn over 16384 pixels on a side"), "{e}");
    }

    // a clip that follows lengths like 0.1 + 0.2 seconds starts on the right frame in the preview and the export
    #[test]
    fn clips_meet_on_the_frame() {
        let _tidy = TIDY.read();
        let dir = scratch("meet");
        film(&dir.join("w.mp4"), "color=white:s=64x36:r=30:d=2", &[]);
        let src =
            "settings({ fps: 30, size: [64, 36] })\ncat(color('#ff0000').for(0.1), color('#00ff00').for(0.2), video('w.mp4').trim(0, 1))";
        let tl = script(&dir, src);
        assert!(tl.clips[2].start > 0.3);
        let out = dir.join("meet.mp4").to_string_lossy().to_string();
        render(&tl, &out, &Opts::default(), |_| {}).unwrap();
        let px = grays(&out);
        let shown = Preview::default().frame(&tl, 9. / 30., (64, 36))[(18 * 64 + 32) * 4];
        assert!(px[9 * 64 * 36 + 18 * 64 + 32] > 200 && shown > 200);
    }

    // a scaled video cut to the frame keeps its last column at an odd width, and one wholly off frame still exports
    #[test]
    fn videos_cut_to_the_frame_keep_their_edges() {
        let _tidy = TIDY.read();
        let dir = scratch("cutedge");
        film(&dir.join("w.mp4"), "color=white:s=64x36:r=30:d=1", &[]);
        let src = "settings({ fps: 30, size: [64, 36] })
stack(color('#000000'), video('w.mp4').scale(0.8).pos(-0.5, 0), video('w.mp4').scale(0.5).pos(1.5, 0)).for(0.5)";
        let out = dir.join("cut.mp4").to_string_lossy().to_string();
        render(&script(&dir, src), &out, &Opts::default(), |_| {}).unwrap();
        let px = grays(&out);
        assert!(
            px[10 * 64 + 18] > 100 && px[10 * 64 + 19] < 50,
            "{:?}",
            &px[10 * 64 + 16..10 * 64 + 22]
        );
    }

    // a clip whose video runs out slightly early holds its last picture instead of flashing black
    #[test]
    fn ends_hold_the_last_frame() {
        let _tidy = TIDY.read();
        let dir = scratch("ends");
        for (file, rate) in [("w30.mp4", 30), ("w15.mp4", 15)] {
            film(&dir.join(file), &format!("color=white:s=64x36:r={rate}:d=6"), &[]);
        }
        let src = "settings({ fps: 30 })\ncat(video('w30.mp4').trim(4.01), video('w30.mp4').trim(0, 1).speed(0.5), video('w15.mp4').trim(0, 1), video('w30.mp4').trim(5.51))";
        let tl = script(&dir, src);
        let n = (tl.duration * 30.).round() as usize;
        let mut pv = Preview::default();
        let shown: Vec<u8> = (0..n)
            .map(|k| pv.frame(&tl, k as f64 / 30., (64, 36))[(18 * 64 + 32) * 4])
            .collect();
        let out = dir.join("ends.mp4").to_string_lossy().to_string();
        render(&tl, &out, &Opts::default(), |_| {}).unwrap();
        let px = grays(&out);
        let made: Vec<u8> = px.chunks(64 * 36).map(|f| f[18 * 64 + 32]).collect();
        assert_eq!(made.len(), n);
        assert!(shown.iter().chain(&made).all(|v| *v > 200), "{shown:?} {made:?}");
    }

    // fades, sped-up stills and short videos look the same in the export as in the preview,
    // and a sound's fade-in is just as loud when playback starts in the middle of it
    #[test]
    fn exports_match_the_preview() {
        let _tidy = TIDY.read();
        let dir = scratch("match");
        film(&dir.join("w.mp4"), "color=white:s=64x36:r=30:d=1", &[]);
        film(&dir.join("s.wav"), "sine=d=4", &[]);
        let tl = |src: &str| script(&dir, &format!("settings({{ size: [64, 36] }})\n{src}"));
        let out = dir.join("out.mp4").to_string_lossy().to_string();
        for src in [
            "stack(color('#000').for(2), color('#fff').for(2).fade(1))",
            "stack(color('#000').for(2), rect(64, 36).for(2).speed(2))",
            "stack(color('#000').for(3), video('w.mp4').for(3))",
        ] {
            let (tl, mut pv) = (tl(src), Preview::default());
            let n = (tl.duration * 30.).round() as usize;
            let shown: Vec<u8> = (0..n)
                .map(|k| pv.frame(&tl, k as f64 / 30., (64, 36))[(18 * 64 + 32) * 4])
                .collect();
            render(&tl, &out, &Opts::default(), |_| {}).unwrap();
            let px = grays(&out);
            let made: Vec<u8> = px.chunks(64 * 36).map(|f| f[18 * 64 + 32]).collect();
            assert_eq!(made.len(), n, "{src}");
            assert!(
                shown.iter().zip(&made).all(|(a, b)| a.abs_diff(*b) < 24),
                "{src}: {shown:?} {made:?}"
            );
        }
        let tl = tl("sound('s.wav').fade(2)");
        let loud = |from: f64, skip: usize| {
            let heard = origami_lang::output(ffmpeg().args(["-v", "error"]).args(audio_args(&tl, from, 48000, 1.)));
            let all = heard.unwrap().stdout;
            let part = all.chunks_exact(4).skip(skip * 2).take(9600);
            part.map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]).powi(2))
                .sum::<f32>()
                .sqrt()
        };
        let (whole, late) = (loud(0., 48000), loud(1., 0));
        assert!((late / whole - 1.).abs() < 0.1, "{whole} {late}");
    }

    // a solid colour under text exports with square pixels, whatever the shape of the frame and the codec
    #[test]
    fn solid_grounds_keep_square_pixels() {
        let _tidy = TIDY.read();
        let dir = scratch("square");
        for (size, codec, name) in [
            ("64, 36", Codec::H264, "wide.mp4"),
            ("36, 64", Codec::Hevc, "tall.mp4"),
            ("48, 48", Codec::H264, "even.mp4"),
            ("64, 36", Codec::ProRes, "wide.mov"),
        ] {
            let src = format!("settings({{ size: [{size}] }})\nstack(color('#203040').for(1), text('hi', {{ size: 12 }}).for(1))");
            let (tl, out) = (script(&dir, &src), dir.join(name).to_string_lossy().to_string());
            let opts = Opts { codec, ..Opts::default() };
            render(&tl, &out, &opts, |_| {}).unwrap();
            assert_eq!(told(&out, "sample_aspect_ratio"), "1:1", "{name}");
        }
    }

    // an export is Rec. 709 and says so, whether ffmpeg or the engine draws it: a solid colour alone, under a clip and
    // above one, a rect, a JPEG, and the same rect in a script the engine draws, in H.264, HEVC and ProRes; a small video
    // without colour tags is taken as BT.601 and converted, a large one as Rec. 709, as players do, and keeps its values,
    // also when it is graded, dissolved, drawn by the engine, at another frame rate or reversed
    #[test]
    fn exports_are_rec709_on_both_paths() {
        let _tidy = TIDY.read();
        let dir = scratch("rec709");
        let out = dir.join("out.mp4").to_string_lossy().to_string();
        film(&dir.join("small.mp4"), "color=0xc02040:s=64x36:r=30:d=1", &[]);
        film(&dir.join("red.jpg"), "color=0xc02040:s=64x36", &["-frames:v", "1"]);
        film(&dir.join("large.mp4"), "color=0xc02040:s=1280x720:r=30:d=1", &[]);
        film(&dir.join("wide.mp4"), "color=0xc02040:s=1280x544:r=30:d=1", &[]);
        for (name, rate, len, gop) in [("quick.mp4", 25, 1, "12"), ("far.mp4", 30, 12, "400")] {
            let src = format!("color=0xc02040:s=1280x32:r={rate}:d={len}");
            film(&dir.join(name), &src, &["-c:v", "mpeg4", "-q:v", "2", "-g", gop]);
        }
        let (large, turned) = (dir.join("large.mp4"), dir.join("turned.mp4"));
        let copy = ["-v", "error", "-display_rotation", "90", "-i"];
        assert!(
            status(ffmpeg().args(copy).arg(large).args(["-c", "copy"]).arg(turned))
                .unwrap()
                .success()
        );
        let same = "LUT_3D_SIZE 2\n0 0 0\n1 0 0\n0 1 0\n1 1 0\n0 0 1\n1 0 1\n0 1 1\n1 1 1\n";
        fs::write(dir.join("same.cube"), same).unwrap();
        let (red, dot) = ("color('#c02040').for(1)", "rect(2, 2).pos(0, 0).for(1)");
        for (clips, want) in [
            (red.to_string(), [75u8, 126, 197]),
            (format!("{red}, {dot}"), [75, 126, 197]),
            (format!("{dot}, {red}"), [75, 126, 197]),
            (
                "color('#000').for(1), rect(64, 36, { color: '#c02040' }).for(1)".to_string(),
                [75, 126, 197],
            ),
            (
                format!("rect(64, 36, {{ color: '#c02040' }}).for(1), {dot}.rotate(45)"),
                [75, 126, 197],
            ),
            ("video('small.mp4')".to_string(), [75, 126, 197]),
            ("image('red.jpg').for(1)".to_string(), [75, 126, 197]),
            (
                "cat(color('#c02040').for(1), dissolve(), color('#c02040').for(1))".to_string(),
                [75, 126, 197],
            ),
            (
                "cat(video('small.mp4'), dissolve(), image('red.jpg').for(1))".to_string(),
                [75, 126, 197],
            ),
            ("video('large.mp4')".to_string(), [88, 118, 196]),
            ("video('wide.mp4')".to_string(), [88, 118, 196]),
            ("video('turned.mp4')".to_string(), [88, 118, 196]),
            ("video('quick.mp4').scale(8)".to_string(), [88, 118, 196]),
            ("video('quick.mp4').scale(8).speed(1.5)".to_string(), [88, 118, 196]),
            ("video('far.mp4').scale(8).trim(5, 6).reverse()".to_string(), [88, 118, 196]),
            (format!("video('large.mp4'), {dot}.rotate(45)"), [88, 118, 196]),
            (format!("video('turned.mp4'), {dot}.rotate(45)"), [88, 118, 196]),
            ("cat(video('large.mp4'), dissolve(), video('wide.mp4'))".to_string(), [88, 118, 196]),
            ("video('large.mp4').inputLut('same.cube')".to_string(), [88, 118, 196]),
            (
                format!("video('large.mp4').inputLut('same.cube'), {dot}.rotate(45)"),
                [88, 118, 196],
            ),
        ] {
            let tl = script(&dir, &format!("settings({{ size: [64, 36] }})\nstack({clips})"));
            render(&tl, &out, &Opts::default(), |_| {}).unwrap();
            let args = [
                "-v",
                "error",
                "-i",
                &out,
                "-frames:v",
                "1",
                "-f",
                "rawvideo",
                "-pix_fmt",
                "yuv420p",
                "-",
            ];
            let px = origami_lang::output(ffmpeg().args(args)).unwrap().stdout;
            let made = [px[18 * 64 + 32], px[64 * 36 + 9 * 32 + 16], px[64 * 36 + 32 * 18 + 9 * 32 + 16]];
            assert!(made.iter().zip(want).all(|(a, b)| a.abs_diff(b) < 3), "{clips}: {made:?}");
            assert_eq!(told(&out, "color_range,color_space"), "tv,bt709", "{clips}");
        }
        let tl = script(&dir, &format!("settings({{ size: [64, 36] }})\nstack({red}, {dot})"));
        for (codec, name) in [(Codec::Hevc, "out.mp4"), (Codec::ProRes, "out.mov")] {
            let out = dir.join(name).to_string_lossy().to_string();
            let opts = Opts { codec, ..Opts::default() };
            render(&tl, &out, &opts, |_| {}).unwrap();
            assert_eq!(told(&out, "color_range,color_space"), "tv,bt709", "{name}");
        }
    }

    // a picture or a shape that ends between two frames is still there on its last frame, as in the preview
    #[test]
    fn stills_last_to_their_final_frame() {
        let _tidy = TIDY.read();
        let dir = scratch("still-end");
        film(&dir.join("w.png"), "color=white:s=64x36", &["-frames:v", "1"]);
        let out = dir.join("out.mp4").to_string_lossy().to_string();
        for clip in ["image('w.png')", "rect(64, 36)"] {
            let src = format!("settings({{ size: [64, 36] }})\nstack(color('#000').for(1), {clip}.at(0.3).for(0.37))");
            let (tl, mut pv) = (script(&dir, &src), Preview::default());
            let shown: Vec<bool> = (0..30)
                .map(|k| pv.frame(&tl, k as f64 / 30., (64, 36))[(18 * 64 + 32) * 4] > 128)
                .collect();
            render(&tl, &out, &Opts::default(), |_| {}).unwrap();
            let made: Vec<bool> = grays(&out).chunks(64 * 36).map(|f| f[18 * 64 + 32] > 128).collect();
            assert!(shown[20] && !shown[21] && made == shown, "{clip}: {made:?}");
        }
    }

    // a still picture fades on the project's own frames in an export, level for level with the preview: alone, late in a
    // cat, on every repeat of a loop, and in projects at 24, 30 and 60 frames a second
    #[test]
    fn stills_fade_on_the_frame() {
        let _tidy = TIDY.read();
        let dir = scratch("still-fade");
        for name in ["w.png", "w.jpg"] {
            film(&dir.join(name), "color=white:s=64x36", &["-frames:v", "1"]);
        }
        let out = dir.join("out.mp4").to_string_lossy().to_string();
        for (fps, clip) in [
            (30, "image('w.png').for(1).fade(0, 1)"),
            (30, "image('w.jpg').for(1).fade(1, 0)"),
            (30, "cat(image('w.png').for(0.3), image('w.png').for(0.7).fade(0.5, 0.2))"),
            (30, "image('w.png').for(0.5).fade(0.3, 0.2).loop(2)"),
            (24, "image('w.png').for(1).fade(0.5, 0.5)"),
            (60, "image('w.png').for(1).fade(0, 1)"),
        ] {
            let tl = script(
                &dir,
                &format!("settings({{ size: [64, 36], fps: {fps} }})\nstack(color('#000').for(1), {clip})"),
            );
            let mut pv = Preview::default();
            let shown: Vec<u8> = (0..fps)
                .map(|k| pv.frame(&tl, k as f64 / fps as f64, (64, 36))[(18 * 64 + 32) * 4])
                .collect();
            render(&tl, &out, &Opts::default(), |_| {}).unwrap();
            let made: Vec<u8> = grays(&out).chunks(64 * 36).map(|f| f[18 * 64 + 32]).collect();
            assert!(
                made.len() == shown.len() && shown.iter().zip(&made).all(|(a, b)| a.abs_diff(*b) < 4),
                "{fps} {clip}: {shown:?} {made:?}"
            );
        }
    }

    // an export told to stop ends early, leaves the older file as it was and nothing half-made beside it, and the next
    // export runs to its end
    #[test]
    fn ceased_exports_keep_the_older_file() {
        let _tidy = TIDY.read();
        let dir = scratch("cease");
        let out = dir.join("out.mp4");
        let made = |src: &str, stop: bool| {
            let tl = script(&dir, &format!("settings({{ size: [64, 36] }})\n{src}"));
            let _ = fs::write(&out, "older");
            let mut far = 0.;
            let done = render(&tl, &out.to_string_lossy(), &Opts::default(), |p| {
                far = p;
                if stop {
                    cease();
                }
            });
            let left = fs::read_dir(&dir)
                .unwrap()
                .filter(|f| f.as_ref().unwrap().file_name().to_string_lossy().starts_with('.'));
            (done.is_ok(), far, left.count(), fs::read(&out).unwrap() == b"older")
        };
        let (done, far, left, kept) = made("color('#fff').for(3000)", true);
        assert!(!done && far < 0.9 && left == 0 && kept, "{done} {far} {left} {kept}");
        let (done, _, left, kept) = made("color('#fff').for(1)", false);
        assert!(done && left == 0 && !kept);
    }

    // a fade written after loop runs once over all the repeats, in picture and in sound, from any start and when for()
    // cuts them short, while a fade written before loop still fades every repeat
    #[test]
    fn looped_fades_run_once() {
        let _tidy = TIDY.read();
        let dir = scratch("loop-fade");
        film(&dir.join("s.wav"), "sine=r=48000:d=1", &[]);
        let level = |tl: &Timeline, from: f64, at: f64| {
            let pcm = origami_lang::output(ffmpeg().args(["-v", "error"]).args(audio_args(tl, from, 48000, 1.)));
            let all: Vec<f32> = pcm
                .unwrap()
                .stdout
                .chunks_exact(8)
                .map(|b| f32::from_le_bytes(b[..4].try_into().unwrap()))
                .collect();
            let i = ((at - from) * 48000.) as usize;
            all[i..i + 2400].iter().fold(0f32, |a, b| a.max(b.abs())) as f64
        };
        for (chain, fades) in [
            (".for(1).loop(4).fade(1.5, 2)", [0.2, 0.867, 1., 0.5, 0.1]),
            (".for(1).loop(6).fade(1.5, 2).for(4)", [0.2, 0.867, 1., 0.5, 0.1]),
            (".for(1).fade(0, 0.5).loop(4)", [1., 0.4, 0.4, 1., 0.4]),
        ] {
            let tl = script(
                &dir,
                &format!("settings({{ size: [64, 36] }})\nstack(color('#000').for(4), color('#fff'){chain}, sound('s.wav'){chain})"),
            );
            assert_eq!(tl.duration, 4.);
            let (mut pv, out) = (Preview::default(), dir.join("out.mp4").to_string_lossy().to_string());
            render(&tl, &out, &Opts::default(), |_| {}).unwrap();
            let px = grays(&out);
            let made: Vec<u8> = px.chunks(64 * 36).map(|f| f[18 * 64 + 32]).collect();
            let full = level(&script(&dir, "sound('s.wav')"), 0., 0.5);
            for (t, want) in [0.3, 1.3, 1.8, 3., 3.8].into_iter().zip(fades) {
                let want = if chain.ends_with("loop(4)") {
                    ((1. - t % 1.) / 0.5f64).min(1.)
                } else {
                    want
                };
                let shown = pv.frame(&tl, t, (64, 36))[(18 * 64 + 32) * 4] as f64 / 255.;
                let kept = made[(t * 30f64).round() as usize] as f64 / 255.;
                let (whole, late) = (level(&tl, 0., t) / full, level(&tl, t, t) / full);
                assert!(
                    [shown, kept, whole, late].iter().all(|v| (v - want).abs() < 0.08),
                    "{chain} {t}: {want} {shown} {kept} {whole} {late}"
                );
            }
        }
    }

    // a bent fade follows the same curve in the preview, in an export and in sound, from any start, on a clip, over a loop
    // and on a merged group
    #[test]
    fn bent_fades_match_everywhere() {
        let _tidy = TIDY.read();
        let dir = scratch("bent-fade");
        film(&dir.join("s.wav"), "sine=r=48000:d=4", &[]);
        let level = |tl: &Timeline, from: f64, at: f64| {
            let heard = origami_lang::output(ffmpeg().args(["-v", "error"]).args(audio_args(tl, from, 48000, 1.)));
            let pcm = heard.unwrap().stdout;
            let all: Vec<f32> = pcm
                .chunks_exact(8)
                .map(|b| f32::from_le_bytes(b[..4].try_into().unwrap()))
                .collect();
            let i = ((at - from) * 48000.) as usize;
            all[i..i + 480].iter().fold(0f32, |a, b| a.max(b.abs())) as f64
        };
        let full = level(&script(&dir, "sound('s.wav')"), 0., 0.5);
        for (chain, merged) in [
            (".fade(1, 2, 0.8, 0.2)", false),
            (".for(2).loop(2).fade(1, 2, 0.8, 0.2)", false),
            (".fade(1, 2, 0.8, 0.2)", true),
        ] {
            let (all, one) = match merged {
                true => (format!("stack(color('#fff').for(4), sound('s.wav')).merge(){chain}"), String::new()),
                false => (format!("color('#fff').for(4){chain}"), format!(", sound('s.wav'){chain}")),
            };
            let tl = script(
                &dir,
                &format!("settings({{ size: [64, 36] }})\nstack(color('#000').for(4), {all}{one})"),
            );
            let (mut pv, out) = (Preview::default(), dir.join("out.mp4").to_string_lossy().to_string());
            render(&tl, &out, &Opts::default(), |_| {}).unwrap();
            let px = grays(&out);
            let made: Vec<u8> = px.chunks(64 * 36).map(|f| f[18 * 64 + 32]).collect();
            for (t, x, mid) in [
                (0.1, 0.1, 0.8),
                (0.5, 0.5, 0.8),
                (1.5, 1., 0.5),
                (2.5, 0.75, 0.2),
                (3., 0.5, 0.2),
                (3.5, 0.25, 0.2),
            ] {
                let want = f64::powf(x, f64::ln(mid) / 0.5f64.ln());
                let shown = pv.frame(&tl, t, (64, 36))[(18 * 64 + 32) * 4] as f64 / 255.;
                let kept = made[(t * 30f64).round() as usize] as f64 / 255.;
                let (whole, late) = (level(&tl, 0., t) / full, level(&tl, t, t) / full);
                assert!(
                    [shown, kept, whole, late].iter().all(|v| (v - want).abs() < 0.04),
                    "{chain} {merged} {t}: {want} {shown} {kept} {whole} {late}"
                );
            }
        }
    }

    // a dissolve keeps the cat as long as it was and mixes the next clip in on the curve measured in Premiere, plays
    // footage past a trim where the file has some and holds the end frames where it has none, fades sound with
    // constant power from any start, and exports as the preview shows it
    #[test]
    fn dissolves_mix_like_premiere() {
        let _tidy = TIDY.read();
        let dir = scratch("dissolve");
        let ramp = "color=black:s=64x36:r=30:d=4,geq=lum='16+floor(N*1.84)':cb=128:cr=128";
        film(
            &dir.join("n.mp4"),
            ramp,
            &["-c:v", "mpeg4", "-q:v", "1", "-g", "1", "-pix_fmt", "yuv420p"],
        );
        film(&dir.join("s.wav"), "sine=r=48000:d=4", &[]);
        let tl = |src: &str| script(&dir, &format!("settings({{ size: [64, 36] }})\n{src}"));
        let mid = (18 * 64 + 32) * 4;
        let mut pv = Preview::default();
        let both = tl("cat(color('#0e1620').for(4), dissolve(), color('#ffffff').for(4))");
        assert_eq!((both.duration, both.clips[0].end, both.clips[1].start), (8., 4.5, 3.5));
        let eased = |x: f64| x * x * (3. - 2. * x);
        for (k, premiere) in [(0, [32, 22, 14]), (7, [64, 56, 48]), (15, [144, 139, 135]), (30, [255, 255, 255])] {
            let px = pv.frame(&both, 3.5 + k as f64 / 30., (64, 36));
            let near = |i: usize| {
                let from = [32., 22., 14.][i];
                (px[mid + i] as f64 - from - (255. - from) * eased(k as f64 / 30.)).abs() <= 1. && px[mid + i].abs_diff(premiere[i]) <= 2
            };
            assert!((0..3).all(near), "{k}: {:?}", &px[mid..mid + 3]);
        }
        let ends = tl("cat(dissolve(), color('#ffffff').for(2), dissolve(0.5))");
        let shown: Vec<u8> = [0., 0.5, 1., 1.75].iter().map(|t| pv.frame(&ends, *t, (64, 36))[mid]).collect();
        assert!(
            ends.duration == 2. && shown.iter().zip([0, 128, 255, 128]).all(|(a, b)| a.abs_diff(b) <= 1),
            "{shown:?}"
        );
        let plain = tl("video('n.mp4')");
        let frames: Vec<f64> = (0..120).map(|k| pv.frame(&plain, k as f64 / 30., (64, 36))[mid] as f64).collect();
        let spare = tl("const v = video('n.mp4')\ncat(v.trim(1, 2), dissolve(), v.trim(3, 4))");
        let held = tl("const v = video('n.mp4')\ncat(v.trim(3), dissolve(), v.trim(0, 1))");
        assert_eq!((spare.duration, spare.clips[1].src_in, held.clips[1].src_in), (2., 2.5, -0.5));
        for f in 15..45usize {
            let (s, t) = (eased((f - 15) as f64 / 30.), f as f64 / 30.);
            for (tl, a, b) in [(&spare, 30 + f, 60 + f), (&held, (90 + f).min(119), f.saturating_sub(30))] {
                let (got, want) = (pv.frame(tl, t, (64, 36))[mid] as f64, frames[a] * (1. - s) + frames[b] * s);
                assert!((got - want).abs() <= 1.5, "{f} {a} {b}: {got} {want}");
            }
        }
        let level = |tl: &Timeline, from: f64, at: f64| {
            let heard = origami_lang::output(ffmpeg().args(["-v", "error"]).args(audio_args(tl, from, 48000, 1.)));
            let pcm = heard.unwrap().stdout;
            let all: Vec<f32> = pcm
                .chunks_exact(8)
                .map(|b| f32::from_le_bytes(b[..4].try_into().unwrap()))
                .collect();
            let i = ((at - from) * 48000.) as usize;
            all[i..i + 480].iter().fold(0f32, |a, b| a.max(b.abs())) as f64
        };
        let full = level(&tl("sound('s.wav')"), 0., 0.5);
        let sound = |trim: &str| format!("stack(color('#fff').for(2), sound('s.wav'){trim})");
        for (src, times, gains) in [
            (
                format!("cat(color('#000').for(2), dissolve(), {})", sound(".trim(1, 3)")),
                [1.75, 2., 2.25],
                [0.383, 0.707, 0.924],
            ),
            (
                format!("cat({}, dissolve(), color('#000').for(2))", sound(".trim(0, 2)")),
                [1.75, 2., 2.25],
                [0.924, 0.707, 0.383],
            ),
            (
                format!("cat(color('#000').for(2), dissolve(), {})", sound(".for(2)")),
                [1.9, 2.25, 2.4],
                [0., 0.707, 0.951],
            ),
            (
                format!("cat({}, dissolve(), color('#000').for(2))", sound(".trim(2, 4)")),
                [1.6, 1.75, 2.1],
                [0.951, 0.707, 0.],
            ),
        ] {
            let tl = tl(&src);
            for (t, want) in times.into_iter().zip(gains) {
                let (whole, late) = (level(&tl, 0., t + 0.001) / full, level(&tl, t, t + 0.001) / full);
                assert!(
                    [whole, late].iter().all(|v| (v - want).abs() < 0.03),
                    "{src} {t}: {want} {whole} {late}"
                );
            }
        }
        let out = dir.join("out.mp4").to_string_lossy().to_string();
        for src in [
            "cat(color('#202020').for(2), dissolve(), color('#ffffff').for(2))",
            "const v = video('n.mp4')\ncat(v.trim(3), dissolve(), v.trim(0, 1))",
        ] {
            let tl = tl(src);
            let n = (tl.duration * 30.).round() as usize;
            let shown: Vec<u8> = (0..n).map(|k| pv.frame(&tl, k as f64 / 30., (64, 36))[mid]).collect();
            render(&tl, &out, &Opts::default(), |_| {}).unwrap();
            let made: Vec<u8> = grays(&out).chunks(64 * 36).map(|f| f[18 * 64 + 32]).collect();
            assert_eq!(made.len(), n, "{src}");
            let per = (made[n - 1] as f64 - made[0] as f64) / (shown[n - 1] as f64 - shown[0] as f64);
            let fits = |(a, b): (&u8, &u8)| (made[0] as f64 + (*a as f64 - shown[0] as f64) * per - *b as f64).abs() < 2.5;
            assert!(shown.iter().zip(&made).all(fits), "{src}: {shown:?} {made:?}");
        }
    }

    // a dissolve mixes the whole picture of the clip before it into the whole picture of the clip after it: a clip
    // that covers part of the frame, a merged group with its own scale, a clip that multiplies or a clip moved away
    // from the cut never dips or leaves the other clip to vanish in one frame
    #[test]
    fn dissolves_mix_whole_pictures() {
        let _tidy = TIDY.read();
        let dir = scratch("dissolve-whole");
        let ramp = "color=black:s=64x36:r=30:d=4,geq=lum='16+floor(N*1.84)':cb=128:cr=128";
        film(
            &dir.join("n.mp4"),
            ramp,
            &["-c:v", "mpeg4", "-q:v", "1", "-g", "1", "-pix_fmt", "yuv420p"],
        );
        let tl = |src: &str| script(&dir, &format!("settings({{ size: [64, 36] }})\n{src}"));
        let mut pv = Preview::default();
        let mut run = |src: &str, at: usize| -> Vec<f64> {
            let tl = tl(src);
            let n = (tl.duration * 30.).round() as usize;
            (0..n).map(|k| pv.frame(&tl, k as f64 / 30., (64, 36))[at * 4] as f64).collect()
        };
        let (mid, corner) = (18 * 64 + 32, 2 * 64 + 2);
        let grey = run(
            "cat(color('#808080').for(2), dissolve(), rect(32, 36, { color: '#808080' }).for(2))",
            mid,
        );
        assert!(grey.iter().all(|v| (v - 128.).abs() <= 1.), "{grey:?}");
        let moved = run(
            "const v = video('n.mp4')\ncat(v.trim(1, 2), dissolve(), v.trim(2, 3).shift(0.5))",
            mid,
        );
        let jumps = |px: &[f64]| px.windows(2).map(|p| (p[0] - p[1]).abs()).fold(0., f64::max);
        assert!(moved.len() == 75 && jumps(&moved) < 20., "{moved:?}");
        for group in [
            "stack(color('#000'), text('x')).merge().scale(0.5).for(2)",
            "cat(text('x').for(1), color('#000').for(1))",
            "stack(text('x').for(2), color('#000').for(1).at(1))",
            "color('#000').for(2).opacity(0)",
        ] {
            let edge = run(&format!("cat(color('#fff').for(2), dissolve(), {group})"), corner);
            assert!(
                edge[44] == 255. && edge[74] < 8. && edge[75] == 0. && jumps(&edge) < 20.,
                "{group}: {edge:?}"
            );
        }
        let dark = "stack(color('#204060').for(4), cat(color('#fff').for(2), dissolve(), color('#808080').for(2).blend('multiply')))";
        let dark = run(dark, mid);
        assert!(dark[44] == 255. && jumps(&dark) < 20. && (dark[100] - 48.).abs() <= 1., "{dark:?}");
        let faded = run("cat(color('#fff').for(2), dissolve(), color('#000').for(2).fade(2))", mid);
        assert!(jumps(&faded) < 20. && faded[74] < 8., "{faded:?}");
    }

    // a dissolve of half a frame's worth, a sped-up cat and loops beside a dissolve keep every frame outside the
    // dissolve as it is without one, and text beside a dissolve is drawn as sharp as without one
    #[test]
    fn dissolves_leave_other_frames_alone() {
        let _tidy = TIDY.read();
        let dir = scratch("dissolve-frames");
        let hashed = "color=black:s=64x36:r=30:d=4,geq=lum='16+mod(N*37,110)*2':cb=128:cr=128";
        film(
            &dir.join("h.mp4"),
            hashed,
            &["-c:v", "mpeg4", "-q:v", "1", "-g", "1", "-pix_fmt", "yuv420p"],
        );
        let tl = |src: &str| script(&dir, &format!("settings({{ size: [64, 36] }})\nconst v = video('h.mp4')\n{src}"));
        let mut pv = Preview::default();
        let mut run = |tl: &Timeline| -> Vec<u8> {
            let n = (tl.duration * 30.).round() as usize;
            (0..n).map(|k| pv.frame(tl, k as f64 / 30., (64, 36))[(18 * 64 + 32) * 4]).collect()
        };
        for (a, b, mixed) in [
            ("v.trim(1, 2)", "v.trim(2.5, 3.5)", 22..38),
            ("v.trim(0, 2).speed(2)", "v.trim(1, 3).speed(2)", 22..38),
            ("v.trim(1, 1.5).loop(2)", "v.trim(2, 2.5).loop(2)", 22..38),
        ] {
            let (plain, soft) = (
                run(&tl(&format!("cat({a}, {b})"))),
                run(&tl(&format!("cat({a}, dissolve(0.5), {b})"))),
            );
            let same = |k: usize| mixed.contains(&k) || plain[k] == soft[k];
            assert!(
                plain.len() == 60 && soft.len() == 60 && (0..60).all(same),
                "{a}: {plain:?} {soft:?}"
            );
            assert!(mixed.clone().any(|k| plain[k] != soft[k]), "{a}");
        }
        let fast = tl("cat(v.trim(0, 2), dissolve(), v.trim(2, 4)).speed(2)");
        let spans: Vec<_> = fast.clips.iter().map(|c| (c.start, c.end, c.src_in)).collect();
        assert_eq!(spans, [(0., 1.25, 0.), (0.75, 2., 1.5)]);
        let looped = tl("cat(text('a').for(1).loop(3), dissolve(), v.trim(1, 2).loop(2))");
        let spans: Vec<_> = looped.clips.iter().map(|c| (c.start, c.end, c.src_in)).collect();
        assert_eq!(spans, [(0., 1., 0.), (1., 2., 0.), (2., 3.5, 0.), (2.5, 4., 0.5), (4., 5., 1.)]);
        let words = |mix: &str| tl(&format!("cat(color('#333').for(1), {mix}text('x', {{ size: 24 }}).for(1))"));
        let (plain, soft) = (
            pv.frame(&words(""), 1.5, (64, 36)),
            pv.frame(&words("dissolve(0.5), "), 1.5, (64, 36)),
        );
        assert!(plain == soft && plain.chunks(4).any(|px| px[0] > 200));
    }

    // 3D clips around a dissolve keep their order in depth while it runs: a nearer clip listed before the cat stays in
    // front, a farther one listed after it stays behind, and a clip inside one side comes in with that side; the nearer
    // clip, soft edges included, moves by no more than one level when the dissolve starts and ends
    #[test]
    fn dissolves_keep_depth_order() {
        let _tidy = TIDY.read();
        let dir = scratch("dissolve-depth");
        let near = "rect(10, 10, { color: '#0f0' }).depth(0.3).pos(0.25, 0.5).for(4)";
        let next = "stack(color('#fff').depth(0.5).for(2), rect(10, 10, { color: '#ff0' }).depth(0.4).pos(0.75, 0.5))";
        let cat = format!("cat(color('#f00').depth(0.5).for(2), dissolve(), {next})");
        let src = format!("settings({{ size: [64, 36] }})\nstack(camera(), {near}, {cat}, color('#00f').depth(2).for(4))");
        let (tl, mut pv) = (script(&dir, &src), Preview::default());
        let (mut greens, mut riders) = (vec![], vec![]);
        for k in 40..=80 {
            let px = pv.frame(&tl, k as f64 / 30., (64, 36));
            let at = |x: usize| [2, 1, 0].map(|i| px[(18 * 64 + x) * 4 + i]);
            let ([front, mid, side], g) = ([22, 32, 48].map(at), at(32)[1]);
            assert!(front[0] <= 20 && front[1] >= 235 && front[2] <= 20, "{k}: {front:?}");
            assert!(mid[0] >= 254 && mid[1].abs_diff(mid[2]) <= 2, "{k}: {mid:?}");
            assert!(side[0] >= 254 && side[1].abs_diff(g) <= 2 && side[2] <= 20, "{k}: {side:?}");
            greens.push(g);
            riders.push([18, 19, 22, 26, 27].map(at));
        }
        assert!(
            greens.is_sorted() && greens[5] <= 1 && greens[20].abs_diff(128) <= 3 && greens[35] >= 254,
            "{greens:?}"
        );
        let close = |a: usize, b: usize| {
            let pairs = riders[a].as_flattened().iter().zip(riders[b].as_flattened());
            pairs.map(|(a, b)| a.abs_diff(*b)).all(|d| d <= 1)
        };
        assert!(close(4, 6) && close(36, 34), "{riders:?}");
        assert!(
            riders.iter().all(|r| (0..5).all(|i| r[i][0].abs_diff(riders[0][i][0]) <= 1)),
            "{riders:?}"
        );
    }

    // two dissolves that run on the same frames in one 3D space both mix: a nearer pair listed after a farther pair
    // stays in front of it from start to end, and a clip nearer than both holds still
    #[test]
    fn dissolves_run_together_in_one_space() {
        let _tidy = TIDY.read();
        let dir = scratch("dissolve-pairs");
        let wall = "cat(color('#f00').depth(0.5).for(2), dissolve(), color('#fff').depth(0.5).for(2))";
        let tile = |color: &str| format!("rect(10, 10, {{ color: '{color}' }}).depth(0.4).pos(0.75, 0.5).for(2)");
        let pair = format!("cat({}, dissolve(), {})", tile("#00f"), tile("#0f0"));
        let near = "rect(10, 10, { color: '#ff0' }).depth(0.3).pos(0.25, 0.5).for(4)";
        let src = format!("settings({{ size: [64, 36] }})\nstack(camera(), {wall}, {pair}, {near})");
        let (tl, mut pv) = (script(&dir, &src), Preview::default());
        let (mut walls, mut tiles) = (vec![], vec![]);
        for k in 40..=80 {
            let px = pv.frame(&tl, k as f64 / 30., (64, 36));
            let [front, mid, tile] = [22, 32, 48].map(|x| [2, 1, 0].map(|i| px[(18 * 64 + x) * 4 + i]));
            assert!(front[0] >= 254 && front[1] >= 235 && front[2] <= 20, "{k}: {front:?}");
            assert!(mid[0] >= 254 && mid[1].abs_diff(mid[2]) <= 2, "{k}: {mid:?}");
            assert!(tile[0] <= 20 && tile[1].abs_diff(mid[1]) <= 2, "{k}: {tile:?}");
            walls.push(mid[1]);
            tiles.push(255 - tile[2]);
        }
        for levels in [walls, tiles] {
            assert!(
                levels.is_sorted() && levels[5] <= 20 && levels[20].abs_diff(128) <= 3 && levels[35] >= 235,
                "{levels:?}"
            );
        }
    }

    // each side of a dissolve is drawn through its own camera: the clip going out stays where its camera shows it until
    // it is gone, and the clip coming in starts where its camera shows it, with a camera on both sides or on one
    #[test]
    fn dissolves_keep_each_side_its_camera() {
        let _tidy = TIDY.read();
        let dir = scratch("dissolve-cameras");
        let wall = "color('#fff').depth(0.5).for(2)";
        let mut pv = Preview::default();
        for (a, b) in [
            ("camera().rotateY(-25), ", "camera().rotateY(25), "),
            ("camera().rotateY(-25), ", ""),
            ("", "camera().rotateY(25), "),
        ] {
            let src = format!("settings({{ size: [64, 36] }})\ncat(stack({a}{wall}), dissolve(), stack({b}{wall}))");
            let tl = script(&dir, &src);
            let mut lit = |t: f64| -> Vec<bool> {
                let px = pv.frame(&tl, t, (64, 36));
                (0..64).map(|x| px[(18 * 64 + x) * 4] > 128).collect()
            };
            let (first, last) = (lit(1.4), lit(2.6));
            assert!(first != last && first.contains(&true) && last.contains(&true), "{a}{b}");
            assert_eq!([lit(46. / 30.), lit(74. / 30.)], [first, last], "{a}{b}");
        }
    }

    // a dissolve leaves sound where it was: a click keeps its time to the sample with held or spare sound before the
    // cut, in a whole render and in one started inside the dissolve, also in a file that does not state its length, and
    // the sound never steps at the cut
    #[test]
    fn dissolves_keep_sound_in_sync() {
        let _tidy = TIDY.read();
        let dir = scratch("dissolve-sync");
        for (name, n) in [("c.wav", 28800), ("d.wav", 52800)] {
            film(&dir.join(name), &format!("aevalsrc='if(eq(n,{n}),1,0)':s=48000:d=4"), &[]);
        }
        film(&dir.join("s.wav"), "sine=r=48000:d=4", &[]);
        let click = "aevalsrc='if(between(t,1.1,1.103),0.9,0)':s=48000:d=4";
        let piped = ["-v", "error", "-f", "lavfi", "-i", click, "-c:a", "aac", "-f", "matroska", "-"];
        fs::write(dir.join("open.mka"), origami_lang::output(ffmpeg().args(piped)).unwrap().stdout).unwrap();
        let tl = |src: &str| script(&dir, &format!("settings({{ size: [64, 36] }})\n{src}"));
        let heard = |tl: &Timeline, from: f64| -> Vec<f32> {
            let made = origami_lang::output(ffmpeg().args(["-v", "error"]).args(audio_args(tl, from, 48000, 1.)));
            let pcm = made.unwrap().stdout;
            pcm.chunks_exact(8)
                .map(|b| f32::from_le_bytes(b[..4].try_into().unwrap()))
                .collect()
        };
        let peak = |all: &[f32]| (0..all.len()).max_by(|a, b| all[*a].abs().total_cmp(&all[*b].abs())).unwrap();
        let after = |sound: &str| {
            tl(&format!(
                "cat(color('#000').for(2), dissolve(), stack(color('#fff').for(2), {sound}))"
            ))
        };
        for (tl, at) in [
            (after("sound('c.wav').for(2)"), 124800usize),
            (after("sound('d.wav').trim(1, 3)"), 100800),
        ] {
            let (whole, late) = (peak(&heard(&tl, 0.)), peak(&heard(&tl, 1.9)) + 91200);
            assert!(whole.abs_diff(at) <= 1 && late.abs_diff(at) <= 1, "{at}: {whole} {late}");
        }
        let open = after("sound('open.mka').trim(1, 3)");
        assert_eq!(open.clips[2].total, 0.);
        let at = peak(&heard(&open, 0.));
        assert!(at.abs_diff(100800) < 1200, "{at}");
        let step = |tl: &Timeline| {
            let all = heard(tl, 0.);
            all[95760..96240].windows(2).map(|w| (w[1] - w[0]).abs()).fold(0f32, f32::max)
        };
        let tone = step(&tl("sound('s.wav')"));
        let before = "cat(stack(color('#fff').for(2), sound('s.wav').trim(2, 4)), dissolve(), color('#000').for(2))";
        for tl in [after("sound('s.wav').for(2)"), after("sound('s.wav').trim(1, 3)"), tl(before)] {
            assert!(tone > 0. && step(&tl) <= tone * 1.01, "{} {tone}", step(&tl));
        }
    }

    // a dissolve beside a clip leaves the clip's own clock alone: its keys, "100%" and functions of time count from
    // the cut as they do without the dissolve, a clip that follows it reads the same values, and the parts played
    // before the cut and after the end hold the first and the last value
    #[test]
    fn dissolves_keep_animation_on_the_cut() {
        let _tidy = TIDY.read();
        let dir = scratch("dissolve-keys");
        let tl = |cat: &str| {
            let head = "settings({ size: [64, 36] })\nconst dark = color('#000').for(1)";
            let b = "rect(8, 36, { color: '#fff' }).for(2).pos(keys([0, 0.2], ['100%', 0.8]), 0.5).opacity(t => 1 - t / 4)";
            let tag = "rect(4, 4).pos(b.pos.x, 0.1).for(4)";
            script(&dir, &format!("{head}\nconst b = {b}\nstack({cat}, {tag})"))
        };
        let (plain, mixed) = (tl("cat(dark, b, dark)"), tl("cat(dark, dissolve(), b, dissolve(), dark)"));
        assert_eq!(
            (mixed.clips[1].start, mixed.clips[1].end, mixed.clips[1].handles),
            (0.5, 3.5, (0.5, 0.5))
        );
        let run = |v: &Val| match v {
            Val::Frames(line, s, _) => (*line, s.clone()),
            Val::Fixed(v) => (0, vec![*v as f32]),
        };
        for (a, b) in plain.clips.iter().zip(&mixed.clips) {
            let [a, b] = [a, b].map(|c| [Some(&c.opacity), c.pos.0.as_ref(), c.pos.1.as_ref()].map(|v| v.map(run)));
            assert_eq!(a, b);
        }
        let mut pv = Preview::default();
        for t in [1.5, 2., 2.5] {
            assert!(pv.frame(&plain, t, (64, 36)) == pv.frame(&mixed, t, (64, 36)), "{t}");
        }
        let mut lit = |tl: &Timeline, t: f64| -> Vec<bool> {
            let px = pv.frame(tl, t, (64, 36));
            (0..64).map(|x| px[(18 * 64 + x) * 4] > 0).collect()
        };
        let (first, last) = (lit(&plain, 1.), lit(&plain, 89. / 30.));
        assert!(first != last && first.contains(&true) && last.contains(&true));
        assert_eq!([lit(&mixed, 0.6), lit(&mixed, 0.9)], [first.clone(), first]);
        assert_eq!([lit(&mixed, 3.1), lit(&mixed, 3.4)], [last.clone(), last]);
    }

    // under motion blur a clip that moves in 3D holds sharp where a dissolve shows it outside its cuts and blurs
    // between them as it does without the dissolve, a jump beside a cut included
    #[test]
    fn dissolves_hold_sharp_outside_the_cuts() {
        let _tidy = TIDY.read();
        let dir = scratch("dissolve-blur");
        let tl = |shutter: u32, mix: &str, pos: &str| {
            let b = format!("rect(16, 36, {{ color: '#fff' }}).pos({pos}, 0.5).depth(0).for(2)");
            let head = format!("settings({{ size: [64, 36], shutter: {shutter} }})\nconst dark = color('#000').for(1)");
            script(&dir, &format!("{head}\ncat(dark, {mix}{b}, {mix}dark)"))
        };
        let mut pv = Preview::default();
        let mut shot = |tl: &Timeline, f: usize| pv.frame(tl, f as f64 / 30., (64, 36));
        for pos in [
            "t => 0.2 + t / 4",
            "keys([0, 0.2], [2, 0.8])",
            "t => t < 0.02 || t > 1.95 ? 0.7 : 0.2 + t / 4",
        ] {
            let (mixed, still, plain) = (tl(180, "dissolve(), ", pos), tl(0, "dissolve(), ", pos), tl(180, "", pos));
            for f in (16..30).chain(90..105) {
                assert!(shot(&mixed, f) == shot(&still, f), "{pos} {f}");
            }
            for f in 45..=75 {
                assert!(shot(&mixed, f) == shot(&plain, f), "{pos} {f}");
            }
            assert!(shot(&mixed, 60) != shot(&still, 60), "{pos}");
        }
    }

    // inside a dissolve a clip is blurred for the jumps of its own side's camera: where that camera jumps while the shutter
    // is open the clip shows in both places, each as strong as without the dissolve
    #[test]
    fn dissolves_blur_by_their_own_cameras_jumps() {
        let dir = scratch("dissolve-jump");
        let shot = |mix: &str| {
            let a =
                "camera().pos(t => t < 54.03 / 30 ? 0.5 : 0.2, 0.5), color('#000'), rect(16, 40, { color: '#fff' }).centered().depth(0)";
            let head = "settings({ size: [160, 90], fps: 30, shutter: 180 })";
            let src = format!("{head}\ncat(stack({a}).for(2), {mix}stack(camera(), color('#000')).for(2))");
            Preview::default().frame(&script(&dir, &src), 1.8, (160, 90))
        };
        let (plain, mixed) = (shot(""), shot("dissolve(), "));
        let row = |px: &[u8]| -> Vec<f64> { (0..160).map(|x| px[(45 * 160 + x) * 4] as f64).collect() };
        let (plain, mixed) = (row(&plain), row(&mixed));
        let (old, new) = (80, (81..160).rev().find(|x| plain[*x] > 0.).unwrap() - 8);
        assert!(plain[old] > 0. && new > 100, "{plain:?}");
        let part = |row: &[f64]| row[new] / (row[old] + row[new]);
        assert!((part(&plain) - part(&mixed)).abs() < 0.02, "{plain:?} {mixed:?}");
    }

    // a file whose picture starts after its sound dissolves with the same pictures as one whose picture starts at
    // once, with spare pictures beside the cut and with its first and its last one held, and a photo beside it holds
    // still; the export shows what the preview shows
    #[test]
    fn dissolves_mix_late_videos_and_photos() {
        let _tidy = TIDY.read();
        let dir = scratch("dissolve-late");
        let path = |name: &str| dir.join(name).to_string_lossy().to_string();
        let ramp = "color=black:s=64x36:r=30:d=4,geq=lum='16+floor(N*1.84)':cb=128:cr=128";
        film(
            Path::new(&path("n.mp4")),
            ramp,
            &["-c:v", "mpeg4", "-q:v", "1", "-g", "12", "-pix_fmt", "yuv420p"],
        );
        film(Path::new(&path("p.png")), "color=#808080:s=64x36", &["-frames:v", "1"]);
        let args = [
            "-v",
            "error",
            "-itsoffset",
            "0.7",
            "-i",
            &path("n.mp4"),
            "-f",
            "lavfi",
            "-i",
            "sine=d=5",
        ];
        assert!(
            status(ffmpeg().args(args).args(["-c:v", "copy", &path("late.mp4")]))
                .unwrap()
                .success()
        );
        let (out, at) = (path("out.mp4"), 18 * 64 + 32);
        for cat in [
            "v.trim(1, 2), dissolve(), v.trim(2.5, 3.5)",
            "v.trim(3, 4), dissolve(), v.trim(0, 1)",
            "image('p.png').for(1), dissolve(), v.trim(0, 1), dissolve(), image('p.png').for(1).fade(0, 0.5)",
        ] {
            let [plain, late] = ["n.mp4", "late.mp4"].map(|file| {
                let src = format!("settings({{ size: [64, 36] }})\nconst v = video('{file}').mute()\ncat({cat})");
                script(&dir, &src)
            });
            let n = (plain.duration * 30.).round() as usize;
            let [a, b] = [&plain, &late].map(|tl| {
                let mut pv = Preview::default();
                let all = (0..n).map(|k| pv.frame(tl, k as f64 / 30., (64, 36))[at * 4]);
                all.collect::<Vec<u8>>()
            });
            assert_eq!(a, b, "{cat}");
            render(&late, &out, &Opts::default(), |_| {}).unwrap();
            let made: Vec<u8> = grays(&out).chunks(64 * 36).map(|f| f[at]).collect();
            assert_eq!(made.len(), n, "{cat}");
            let [seen, sent] = [&b, &made].map(|all| {
                let low = *all.iter().min().unwrap() as f64;
                (low, *all.iter().max().unwrap() as f64 - low)
            });
            let fits = |(a, b): (&u8, &u8)| (sent.0 + (*a as f64 - seen.0) / seen.1 * sent.1 - *b as f64).abs() < 3.;
            assert!(b.iter().zip(&made).all(fits), "{cat}: {b:?} {made:?}");
        }
    }

    // a video that does not state its length dissolves with the same pictures as one that does, forwards and reversed
    #[test]
    fn dissolves_mix_videos_of_unknown_length() {
        let dir = scratch("dissolve-open");
        let ramp = "color=black:s=64x36:r=30:d=5,geq=lum='16+N':cb=128:cr=128";
        let video = ["-c:v", "mpeg4", "-q:v", "1", "-pix_fmt", "yuv420p"];
        film(&dir.join("full.mkv"), ramp, &video);
        let piped = [&["-v", "error", "-f", "lavfi", "-i", ramp][..], &video, &["-f", "matroska", "-"]].concat();
        fs::write(dir.join("open.mkv"), origami_lang::output(ffmpeg().args(piped)).unwrap().stdout).unwrap();
        for back in ["", ".reverse()"] {
            let [full, open] = ["full.mkv", "open.mkv"].map(|file| {
                let cat = format!("cat(v.trim(1, 2){back}, dissolve(), v.trim(3, 4){back})");
                let tl = script(&dir, &format!("settings({{ size: [64, 36] }})\nconst v = video('{file}')\n{cat}"));
                assert_eq!(tl.clips[0].total > 0., file == "full.mkv");
                let mut pv = Preview::default();
                (0..60)
                    .map(|k| pv.frame(&tl, k as f64 / 30., (64, 36))[(18 * 64 + 32) * 4])
                    .collect::<Vec<u8>>()
            });
            assert_eq!(full, open, "{back}");
        }
    }

    // fading a merged group fades its sound with its picture, on every repeat or once over a loop, and leaves the
    // sound of an unfaded group alone
    #[test]
    fn merged_groups_fade_their_sound() {
        let dir = scratch("group-fade");
        film(&dir.join("s.wav"), "sine=r=48000:d=4", &[]);
        let level = |src: &str, at: f64| {
            let tl = script(&dir, src);
            let pcm = origami_lang::output(ffmpeg().args(["-v", "error"]).args(audio_args(&tl, 0., 48000, 1.)));
            let all: Vec<f32> = pcm
                .unwrap()
                .stdout
                .chunks_exact(8)
                .map(|b| f32::from_le_bytes(b[..4].try_into().unwrap()))
                .collect();
            let i = (at * 48000.) as usize;
            all[i..i + 2400].iter().fold(0f32, |a, b| a.max(b.abs())) as f64
        };
        let full = level("sound('s.wav')", 1.);
        let group = "stack(rect(9, 9).for(2), sound('s.wav').trim(0, 1), sound('s.wav').trim(0, 1).at(1)).merge()";
        for (more, t, want) in [
            ("", 0.1, 1.),
            (".fade(2, 0)", 0.5, 0.26),
            (".fade(2, 0)", 1.5, 0.76),
            (".fade(0, 1)", 0.5, 1.),
            (".fade(0, 1)", 1.75, 0.25),
            (".fade(0, 1).loop(2)", 1.75, 0.25),
            (".loop(2).fade(0, 1)", 1.75, 1.),
            (".loop(2).fade(0, 1)", 3.75, 0.25),
        ] {
            let got = level(&format!("{group}{more}"), t) / full;
            assert!((got - want).abs() < 0.05, "{more} {t}: {got}");
        }
    }

    // an export at a larger size refuses a clip that would become too big to draw, naming its script line, and
    // names casts() when only casting a shadow keeps a 3D clip from being drawn at the size it shows
    #[test]
    fn refuses_layers_too_large_at_the_export_size() {
        let dir = scratch("hold");
        for (more, fix) in [
            ("", ": export at a smaller size or lower its size or scale"),
            (
                ".depth(0).casts()",
                ", and a clip that casts a shadow is drawn whole: export at a smaller size, lower its size or scale, or drop casts()",
            ),
        ] {
            let src = format!("settings({{ size: [64, 36] }})\nstack(color('#000').for(1), rect(4100, 4100){more}.for(1))");
            let tl = script(&dir, &src);
            let opts = Opts {
                height: 72,
                ..Opts::default()
            };
            let e = render(&tl, &dir.join("out.mp4").to_string_lossy(), &opts, |_| {}).unwrap_err();
            assert_eq!(
                e.to_string(),
                format!("line 2: rect would be drawn over 16384 pixels on a side or 64 million in all at this export size{fix}")
            );
        }
    }

    // a merged group is drawn at the size of the frame however far it is scaled, so a large scale loads and
    // exports, while a single clip that would be drawn too large is still refused
    #[test]
    fn merged_groups_scale_past_the_size_limit() {
        let dir = scratch("zoomed");
        let read = |src: &str| {
            fs::write(dir.join("edit.js"), format!("settings({{ size: [64, 36] }})\n{src}.for(0.1)")).unwrap();
            origami_lang::eval(&dir.join("edit.js"), false, footprint)
        };
        for more in ["", ".depth(0).rotateY(20)", ".depth(0).casts()"] {
            let tl = read(&format!("stack(rect(9, 9)).merge(){more}.scale(1000)")).unwrap();
            render(&tl, &dir.join("out.mp4").to_string_lossy(), &Opts::default(), |_| {}).unwrap();
        }
        let e = read("stack(rect(90, 90).scale(1000)).merge()").unwrap_err().to_string();
        assert!(e.starts_with("line 2: rect would be drawn 90000x90000 pixels"), "{e}");
    }

    // a star() that does not move exports looking like it does in the preview
    #[test]
    fn still_stars_export() {
        let _tidy = TIDY.read();
        let dir = scratch("star");
        let src = "settings({ size: [64, 36] })\nstack(color('#000').for(1), star(5, 16, 8).for(1))";
        let tl = script(&dir, src);
        let out = dir.join("out.mp4").to_string_lossy().to_string();
        render(&tl, &out, &Opts::default(), |_| {}).unwrap();
        let px = grays(&out);
        assert!(px[18 * 64 + 32] > 200 && px[0] < 50, "{} {}", px[18 * 64 + 32], px[0]);
    }

    // a video drawn smaller than its file is as bright as the file itself, in the preview at full and half size
    // and in the export, for ordinary 8-bit and for 10-bit video, whether it fills the frame or sits shrunk inside it
    #[test]
    fn resized_video_keeps_its_brightness() {
        let _tidy = TIDY.read();
        let dir = scratch("bright");
        let want = [42., 125., 208.].map(|y: f64| ((y - 16.) * 255. / 219.).round() as u8);
        let out = dir.join("out.mp4").to_string_lossy().to_string();
        for name in ["8.mp4", "10.mp4"] {
            fs::copy(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/grey").join(name), dir.join(name)).unwrap();
            for (size, more, x0) in [((160, 90), "", 0), ((320, 180), ".scale(0.5)", 80)] {
                let tl = script(
                    &dir,
                    &format!("settings({{ size: [{}, {}] }})\nvideo('{name}'){more}", size.0, size.1),
                );
                let spots = |w: usize, h: usize| [1, 3, 5].map(|n| h / 2 * w + (x0 + 160 * n / 6) * w / size.0);
                let shown = |w: usize, h: usize| {
                    let px = Preview::default().frame(&tl, 0.1, (w, h));
                    spots(w, h).map(|at| px[at * 4 + 1])
                };
                render(&tl, &out, &Opts::default(), |_| {}).unwrap();
                let px = grays(&out);
                let made = spots(size.0, size.1).map(|at| px[at]);
                for (seen, how) in [
                    (shown(size.0, size.1), "preview"),
                    (shown(size.0 / 2, size.1 / 2), "half preview"),
                    (made, "export"),
                ] {
                    let near = seen.iter().zip(want).all(|(a, b)| a.abs_diff(b) < 2);
                    assert!(near, "{name}{more} {how}: {seen:?} for {want:?}");
                }
            }
        }
    }

    // wrapped text has the same rows in the exported video as in the preview, also when exported larger
    #[test]
    fn wrapped_text_exports_its_rows() {
        let _tidy = TIDY.read();
        let dir = scratch("rows");
        let words = "text('norm van nurse moon cave some more wave room', { size: 24, width: 0.5 })";
        let tl = script(
            &dir,
            &format!("settings({{ size: [320, 180] }})\nstack(color('#000').for(1), {words}.for(1))"),
        );
        let bands = |px: &[u8], w: usize| {
            let inked: Vec<bool> = px.chunks(w).map(|row| row.iter().any(|v| *v > 128)).collect();
            inked.windows(2).filter(|p| !p[0] && p[1]).count()
        };
        let shown: Vec<u8> = Preview::default().frame(&tl, 0.5, (320, 180)).chunks(4).map(|p| p[1]).collect();
        let out = dir.join("out.mp4").to_string_lossy().to_string();
        for (height, w) in [(0, 320), (360, 640)] {
            let opts = Opts { height, ..Opts::default() };
            render(&tl, &out, &opts, |_| {}).unwrap();
            let made = &grays(&out)[..w * w * 9 / 16];
            assert!(bands(&shown, 320) > 2 && bands(made, w) == bands(&shown, 320), "{height}");
            let off = shown.iter().zip(made).filter(|(a, b)| a.abs_diff(**b) > 96).count();
            assert!(height > 0 || off < 320 * 180 / 200, "{off}");
        }
    }

    // av1 videos export, whole or as a time range, as bright as the preview shows them
    #[test]
    fn av1_exports_match_the_preview() {
        let _tidy = TIDY.read();
        let dir = scratch("av1-out");
        let out = dir.join("out.mp4").to_string_lossy().to_string();
        for name in ["8.mp4", "10.mp4", "8.mkv", "444.mp4"] {
            fs::copy(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/av1").join(name), dir.join(name)).unwrap();
            let (tl, mut pv) = (
                script(&dir, &format!("settings({{ size: [64, 80] }})\nvideo('{name}')")),
                Preview::default(),
            );
            let n = (tl.duration * 30.).round() as usize;
            let shown: Vec<u8> = (0..n).map(|k| pv.frame(&tl, k as f64 / 30., (64, 80))[(40 * 64 + 8) * 4]).collect();
            for (range, part) in [(None, &shown[..]), (Some((0.5, 1.)), &shown[15..30])] {
                let opts = Opts { range, ..Opts::default() };
                render(&tl, &out, &opts, |_| {}).unwrap();
                let px = grays(&out);
                let made: Vec<u8> = px.chunks(64 * 80).map(|f| f[40 * 64 + 8]).collect();
                assert_eq!(made.len(), part.len(), "{name}");
                assert!(
                    part.iter().zip(&made).all(|(a, b)| a.abs_diff(*b) < 24),
                    "{name}: {part:?} {made:?}"
                );
            }
        }
    }

    // an export never overwrites a file the script reads, however the path is spelled,
    // and never writes through a link sitting at the output path
    #[test]
    fn keeps_sources_safe() {
        let _tidy = TIDY.read();
        let dir = scratch("self");
        fs::create_dir_all(dir.join("sub")).unwrap();
        film(&dir.join("a.mp4"), "color=white:s=64x36:r=30:d=1", &[]);
        fs::write(dir.join("subs.srt"), "1\n00:00:00,000 --> 00:00:01,000\nhi\n").unwrap();
        std::os::unix::fs::symlink(dir.join("a.mp4"), dir.join("link.mp4")).unwrap();
        let tl = script(&dir, "text('a').for(1)\nvideo('a.mp4').trim(0, 1)\ncaptions('subs.srt')");
        let before = fs::read(dir.join("a.mp4")).unwrap();
        for (out, line) in [("A.MP4", 2), ("sub/../a.mp4", 2), ("link.mp4", 2), ("subs.srt", 3)] {
            let out = dir.join(out).to_string_lossy().to_string();
            let e = render(&tl, &out, &Opts::default(), |_| {}).unwrap_err().to_string();
            assert!(
                e.starts_with(&format!("export to {out} would overwrite ")) && e.contains(&format!("which line {line} reads")),
                "{e}"
            );
        }
        assert_eq!(fs::read(dir.join("a.mp4")).unwrap(), before);
        fs::write(dir.join("precious"), "keep").unwrap();
        std::os::unix::fs::symlink(dir.join("precious"), dir.join("planted.mp4")).unwrap();
        render(&tl, &dir.join("planted.mp4").to_string_lossy(), &Opts::default(), |_| {}).unwrap();
        assert!(fs::read_to_string(dir.join("precious")).unwrap() == "keep" && !dir.join("planted.mp4").is_symlink());
        assert!(status(Command::new("mkfifo").arg(dir.join("pipe.mp4"))).unwrap().success());
        render(&tl, &dir.join("pipe.mp4").to_string_lossy(), &Opts::default(), |_| {}).unwrap();
        assert!(fs::metadata(dir.join("pipe.mp4")).unwrap().is_file());
    }

    // shapes, lines and text far too large to draw stop the script with an error on their line
    // instead of eating memory
    #[test]
    fn refuses_huge_layers() {
        let dir = scratch("huge");
        for src in [
            "rect(1e9, 1e9).for(1)",
            "rect(100, 100).scale(1e8).for(1)",
            "rect(100, 100).for(1).scale(keys([0, 1], [1, 1e4]))",
            "text('hi').scale(1e6).for(1)",
            "text('hi', { size: 1e9 }).for(1)",
            "line(0, 0, 1, 1, { width: 1e9 }).for(1)",
        ] {
            fs::write(dir.join("edit.js"), format!("text('a')\nstack({src})")).unwrap();
            let e = origami_lang::eval(&dir.join("edit.js"), false, footprint).unwrap_err().to_string();
            assert!(e.starts_with("line 2: ") && e.contains("over 16384 on a side"), "{src}: {e}");
        }
    }

    // an export that stops making progress is cancelled with an error instead of running forever
    #[test]
    fn stops_a_stalled_export() {
        let _tidy = TIDY.read();
        let dir = scratch("stall");
        film(&dir.join("a.mp4"), "color=white:s=64x36:r=30:d=1", &[]);
        let mut tl = script(&dir, "video('a.mp4').trim(0, 1)");
        assert!(status(Command::new("mkfifo").arg(dir.join("never.mp4"))).unwrap().success());
        tl.clips[0].src = dir.join("never.mp4").to_string_lossy().to_string();
        let out = dir.join("out.mp4").to_string_lossy().to_string();
        let e = render(&tl, &out, &Opts::default(), |_| {}).unwrap_err().to_string();
        assert_eq!(e, format!("export of {out} stopped: ffmpeg made no progress for 5 seconds"));
    }

    // an export whose hardware encoder freezes comes out in software
    #[test]
    fn a_frozen_encoder_is_replaced() {
        let _tidy = TIDY.read();
        let dir = scratch("frozen");
        film(&dir.join("a.mp4"), "testsrc2=s=640x360:r=30:d=10", &["-c:v", "mpeg4", "-q:v", "2"]);
        let tl = script(&dir, "settings({ size: [640, 360] })\nvideo('a.mp4')");
        let out = dir.join("out.mp4").to_string_lossy().to_string();
        thread::scope(|s| {
            let made = s.spawn(|| render(&tl, &out, &Opts::default(), |_| {}));
            let hard = format!("{}.*h264_videotoolbox.*-q:v", dir.to_string_lossy());
            let freeze = || status(Command::new("pkill").args(["-STOP", "-f", &hard])).unwrap().success();
            until(|| made.is_finished() || freeze());
            made.join().unwrap().unwrap();
        });
        assert_eq!(told(&out, "codec_name,nb_frames"), "h264,300");
    }

    // an export stuck at one moment is cancelled with an error, while a slow but steady one finishes
    #[test]
    fn stops_an_export_stuck_at_one_moment() {
        let _tidy = TIDY.read();
        let dir = scratch("stuck");
        film(&dir.join("s.wav"), "sine=d=12", &["-ac", "2"]);
        let mut tl = script(
            &dir,
            "settings({ size: [64, 36] })\nstack(rect(64, 36).opacity(0.5).for(12), sound('s.wav'))",
        );
        let (fifo, wav) = (dir.join("late.wav"), fs::read(dir.join("s.wav")).unwrap());
        assert!(status(Command::new("mkfifo").arg(&fifo)).unwrap().success());
        tl.clips[1].src = fifo.to_string_lossy().to_string();
        let out = dir.join("out.mp4").to_string_lossy().to_string();
        let export = |seconds: usize| {
            let (wav, fifo, (hold, held)) = (wav.clone(), fifo.clone(), mpsc::channel::<()>());
            thread::spawn(move || {
                let mut f = fs::OpenOptions::new().write(true).open(fifo).unwrap();
                for (i, part) in wav.chunks(wav.len().div_ceil(12)).take(seconds).enumerate() {
                    thread::sleep(Duration::from_millis(if i < 7 { 0 } else { 1000 }));
                    let _ = f.write_all(part);
                }
                if seconds < 12 {
                    let _ = held.recv();
                }
            });
            let (tl, out, (tell, told)) = (tl.clone(), out.clone(), mpsc::channel());
            thread::spawn(move || tell.send(render(&tl, &out, &Opts::default(), |_| {}).map_err(|e| e.to_string())));
            let got = told.recv_timeout(Duration::from_secs(30));
            drop(hold);
            got
        };
        let stuck = format!("export of {out} stopped: ffmpeg made no progress for 5 seconds");
        assert_eq!(export(7), Ok(Err(stuck)));
        assert_eq!(export(12), Ok(Ok(vec![])));
    }

    // if the app is force quit during an export, the export stops and its half-written files are cleaned up
    #[test]
    fn dies_with_the_program() {
        let part = scratch("tether").join(".00ff.it's \"$HOME\" $(x).mp4");
        let dir = part.with_file_name("origami-1-2");
        fs::write(&part, "half").unwrap();
        fs::create_dir(&dir).unwrap();
        fs::write(dir.join("text-0.bgra"), "layer").unwrap();
        let args = ["-v", "error", "-re", "-f", "lavfi", "-i", "color=d=60", "-f", "null", "-"];
        let mut ff = start(ffmpeg().args(args)).unwrap();
        drop(tether(ff.id(), &part.to_string_lossy(), &dir));
        let gone = (0..500).any(|_| {
            thread::sleep(Duration::from_millis(10));
            ff.try_wait().unwrap().is_some() && !part.exists() && !dir.exists()
        });
        let _ = ff.kill();
        assert!(gone);
    }

    // quitting the app during an export leaves no half-written file or temporary folder behind
    #[test]
    fn halting_leaves_nothing() {
        let _tidy = TIDY.write();
        let dir = scratch("halt");
        let src = "settings({ size: [3840, 2160] })\ntext('hi').for(600).opacity(keys([0, 0], [600, 1]))";
        let tl = script(&dir, src);
        let out = dir.join("out.mp4").to_string_lossy().to_string();
        let mine = format!("origami-{}-", process::id());
        let left = || {
            let named = |at: &Path, start: &str| {
                let all = fs::read_dir(at).unwrap().flatten();
                all.filter(|e| e.file_name().to_string_lossy().starts_with(start)).count()
            };
            (named(&dir, "."), named(&env::temp_dir(), &mine))
        };
        thread::scope(|s| {
            let job = s.spawn(|| render(&tl, &out, &Opts::default(), |_| {}));
            until(|| left() == (1, 1));
            let before = left();
            halt();
            let after = left();
            assert!(job.join().unwrap().is_err());
            assert_eq!((before, after), ((1, 1), (0, 0)));
        });
    }

    // a sound placed late on the timeline plays at its time, with silence before it, in the export and in playback
    #[test]
    fn late_sounds_keep_their_silence() {
        let _tidy = TIDY.read();
        let dir = scratch("late");
        film(&dir.join("s.wav"), "sine=d=2", &[]);
        let src = "settings({ size: [64, 36] })\nstack(color('#203040').for(3), sound('s.wav').trim(0, 1).at(2))";
        let tl = script(&dir, src);
        let out = dir.join("late.mp4").to_string_lossy().to_string();
        render(&tl, &out, &Opts::default(), |_| {}).unwrap();
        let heard = |args: Vec<String>| {
            let pcm = origami_lang::output(ffmpeg().args(["-v", "error"]).args(args)).unwrap().stdout;
            let peak = |from: usize, to: usize| {
                let part = pcm.get(from * 3840..to * 3840).unwrap_or_default().chunks_exact(4);
                part.map(|s| f32::from_le_bytes(s.try_into().unwrap()).abs()).fold(0., f32::max)
            };
            ((pcm.len() + 19200) / 38400, peak(0, 190) < 0.01, peak(210, 290) > 0.05)
        };
        let made = heard(own(&["-i", &out, "-f", "f32le", "-ar", "48000", "-ac", "2", "-"]));
        let played = heard(audio_args(&tl, 0., 48000, 1.));
        assert_eq!((made, played), ((30, true, true), (30, true, true)));
    }

    // a film whose video starts after its sound begins at its first picture: the sound before that picture is cut off,
    // a sound at the first picture is heard at the clip's start in the export and in playback, used as a video or as a
    // sound, the clip is as long as the picture, and the drawn wave starts there too
    #[test]
    fn late_videos_start_at_their_picture() {
        let _tidy = TIDY.read();
        let dir = scratch("late-film");
        let [base, late, out] = ["base.mp4", "late.mp4", "out.mp4"].map(|f| dir.join(f).to_string_lossy().to_string());
        let src = "color=black:s=64x36:r=30:d=3,format=yuv420p,geq=lum='16+8*mod(N,25)':cb=128:cr=128";
        film(Path::new(&base), src, &["-c:v", "mpeg4", "-q:v", "2", "-g", "12"]);
        let beep = "sine=f=880:d=4,volume=volume='between(t,1,1.5)':eval=frame";
        let args = [
            "-v",
            "error",
            "-itsoffset",
            "1",
            "-i",
            &base,
            "-f",
            "lavfi",
            "-i",
            beep,
            "-c:v",
            "copy",
            &late,
        ];
        assert!(status(ffmpeg().args(args)).unwrap().success());
        let heard = |args: Vec<String>| {
            let pcm = origami_lang::output(ffmpeg().args(["-v", "error"]).args(args)).unwrap().stdout;
            let peak = |from: usize, to: usize| {
                let part = pcm.get(from * 3840..to * 3840).unwrap_or_default().chunks_exact(4);
                part.map(|s| f32::from_le_bytes(s.try_into().unwrap()).abs()).fold(0., f32::max)
            };
            ((pcm.len() + 19200) / 38400, peak(5, 40) > 0.05, peak(70, 290) < 0.01)
        };
        for clip in ["stack(color('#203040').for(3), sound('late.mp4'))", "video('late.mp4')"] {
            let tl = script(&dir, &format!("settings({{ size: [64, 36] }})\n{clip}"));
            render(&tl, &out, &Opts::default(), |_| {}).unwrap();
            let made = heard(own(&["-i", &out, "-f", "f32le", "-ar", "48000", "-ac", "2", "-"]));
            let played = heard(audio_args(&tl, 0., 48000, 1.));
            assert!((tl.duration - 3.).abs() < 0.05, "{clip} {}", tl.duration);
            assert_eq!((made, played), ((30, true, true), (30, true, true)), "{clip}");
        }
        let frame = |lum: u8| (lum as f64 * 219. / 255. / 8.).round() as i64;
        let seen: Vec<i64> = grays(&out).chunks(64 * 36).map(|f| frame(f[18 * 64 + 32])).collect();
        assert_eq!(((seen.len() + 5) / 10, seen[0], seen[30]), (9, 0, 5));
        let wave = crate::peaks(&late);
        let loud = |from: usize, to: usize| wave[from..to].iter().fold(0., |m: f32, p| m.max(*p));
        assert!(loud(1, 9) > 0.5 && loud(12, 58) < 0.1, "{:?}", &wave[..60]);
    }

    // a see-through prores 4444 film lets the colour under it show, and a see-through hevc film shows solid,
    // the same in the preview and in an export.
    #[test]
    fn see_through_films_match_the_preview() {
        let _tidy = TIDY.read();
        let dir = scratch("sheer");
        let src = "color=red@0.3:s=320x180:r=30:d=1,format=bgra";
        film(
            &dir.join("p.mov"),
            src,
            &["-c:v", "prores_ks", "-profile:v", "4", "-pix_fmt", "yuva444p10le"],
        );
        film(
            &dir.join("h.mov"),
            src,
            &["-c:v", "hevc_videotoolbox", "-alpha_quality", "0.75", "-tag:v", "hvc1"],
        );
        for (file, red, blue) in [("p.mov", 76, 178), ("h.mov", 235, 0)] {
            let tl = script(
                &dir,
                &format!("settings({{ size: [64, 36] }})\nstack(color('#00f').for(1), video('{file}'))"),
            );
            let out = dir.join("out.mp4").to_string_lossy().to_string();
            render(&tl, &out, &Opts::default(), |_| {}).unwrap();
            let args = ["-v", "error", "-i", &out, "-f", "rawvideo", "-pix_fmt", "bgra", "-"];
            let made = origami_lang::output(ffmpeg().args(args)).unwrap().stdout;
            let shown = Preview::default().frame(&tl, 0.5, (64, 36));
            let at = |px: &[u8]| [px[(18 * 64 + 32) * 4 + 2], px[(18 * 64 + 32) * 4], px[(18 * 64 + 32) * 4 + 3]];
            let near = |px: [u8; 3]| px[0].abs_diff(red) < 24 && px[1].abs_diff(blue) < 24 && px[2] == 255;
            let (made, shown) = (at(&made[15 * 64 * 36 * 4..]), at(&shown));
            assert!(near(made) && near(shown), "{file} {made:?} {shown:?}");
        }
    }

    // a mono sound is as loud in each ear as in its file, in an export and when played, and a stereo sound
    // is left alone.
    #[test]
    fn mono_sounds_keep_their_loudness() {
        let _tidy = TIDY.read();
        let dir = scratch("mono");
        for (file, ears) in [("m.wav", "1"), ("s.wav", "2")] {
            film(&dir.join(file), "sine=d=2", &["-ac", ears]);
        }
        let peak = |args: Vec<String>| {
            let pcm = origami_lang::output(ffmpeg().args(["-v", "error"]).args(args)).unwrap().stdout;
            let loud = pcm.chunks_exact(4).map(|s| f32::from_le_bytes(s.try_into().unwrap()).abs());
            (loud.fold(0., f32::max) * 1000.).round() as i32
        };
        for (file, kept) in [("m.wav", 125), ("s.wav", 88)] {
            let src = format!("settings({{ size: [64, 36] }})\nstack(color('#203040').for(1), sound('{file}').trim(0, 1))");
            let tl = script(&dir, &src);
            let out = dir.join("out.mp4").to_string_lossy().to_string();
            render(&tl, &out, &Opts::default(), |_| {}).unwrap();
            let made = peak(own(&["-i", &out, "-f", "f32le", "-"]));
            let played = peak(audio_args(&tl, 0., 48000, 1.));
            assert!((made - kept).abs() < 4 && (played - kept).abs() < 2, "{file} {made} {played}");
        }
    }

    // a layer placed on an odd pixel lands on exactly that pixel in the export, as in the preview
    #[test]
    fn odd_places_stay_put() {
        let _tidy = TIDY.read();
        let dir = scratch("odd-place");
        let src = "settings({ size: [64, 36] })\nstack(color('#000').for(1), rect(10, 10).for(1).pos(13 / 64, 15 / 36))";
        let tl = script(&dir, src);
        let out = dir.join("odd.mp4").to_string_lossy().to_string();
        render(&tl, &out, &Opts::default(), |_| {}).unwrap();
        let made = grays(&out);
        let shown = Preview::default().frame(&tl, 0., (64, 36));
        let lit = |x: usize, y: usize| (made[y * 64 + x] > 128, shown[(y * 64 + x) * 4] > 128);
        assert_eq!(
            [lit(12, 14), lit(13, 15), lit(22, 24), lit(23, 25)],
            [(false, false), (true, true), (true, true), (false, false)]
        );
    }

    // a montage of hundreds of cuts exports every frame
    #[test]
    fn many_cuts_export() {
        let _tidy = TIDY.read();
        let dir = scratch("cuts");
        film(&dir.join("a.mp4"), "testsrc=s=64x36:r=30:d=4", &[]);
        let src =
            "settings({ size: [64, 36] })\ncat(Array.from({ length: 300 }, (_, i) => video('a.mp4').trim(i % 30 / 10, i % 30 / 10 + 0.1)))";
        let out = dir.join("cuts.mp4").to_string_lossy().to_string();
        render(&script(&dir, src), &out, &Opts::default(), |_| {}).unwrap();
        assert_eq!(grays(&out).len(), 64 * 36 * 900);
    }

    // a long list of cuts is exported in pieces, with the same pictures and sound as exporting it in one go
    #[test]
    fn long_cut_lists_export_in_pieces() {
        let _tidy = TIDY.read();
        let dir = scratch("pieces");
        film(
            &dir.join("a.mp4"),
            "testsrc2=s=1920x1080:r=30:d=2",
            &["-f", "lavfi", "-i", "sine=d=2"],
        );
        let src = "const cuts = Array.from({ length: 14 }, (_, i) => video('a.mp4').trim(i / 10, i / 10 + 0.2).fade(i % 5 ? 0 : 0.1))
            stack(cat(cuts), text('whole').for(2.8), text('faded').pos(0.2, 0.2).at(0.25).for(0.9).fade(0.2), rect(90, 50).pos(0.6, 0.6).at(1.31).for(0.8))";
        let (tl, o) = (script(&dir, src), Opts::default());
        let (cuts, whole) = (parts(&tl), command(&tl, &dir.join("whole.mp4").to_string_lossy(), &o));
        let most = cuts.iter().map(|&cut| inputs(&piece(&tl, &o, &dir, cut))).max();
        assert!(cuts.len() == 3 && most <= Some(inputs(&whole) / 2), "{cuts:?} {most:?}");
        render(&tl, &dir.join("pieces.mp4").to_string_lossy(), &o, |_| {}).unwrap();
        assert!(origami_lang::status(ffmpeg().args(["-v", "error"]).args(&whole)).unwrap().success());
        let layers = whole.iter().find(|a| a.ends_with(".bgra")).unwrap();
        fs::remove_dir_all(Path::new(layers).parent().unwrap()).unwrap();
        let read = |name: &str, kind: &[&str]| {
            let file = dir.join(name).to_string_lossy().to_string();
            origami_lang::output(ffmpeg().args(["-v", "error", "-i", &file]).args(kind).arg("-"))
                .unwrap()
                .stdout
        };
        for kind in [&["-s", "480x270", "-f", "rawvideo", "-pix_fmt", "gray"][..], &["-f", "s16le"]] {
            let (pieces, whole) = (read("pieces.mp4", kind), read("whole.mp4", kind));
            assert!(pieces.len() > 84 * 270 && pieces == whole, "{kind:?}");
        }
    }

    // a slideshow of large pictures, crossfaded or not and under a faded title, is exported a picture or two at
    // a time, with the same pictures as exporting it in one go, while pictures that stay up together stay together
    #[test]
    fn slideshows_export_in_pieces() {
        let _tidy = TIDY.read();
        let dir = scratch("slides");
        for (i, src) in ["testsrc2", "testsrc", "color=orange"].iter().enumerate() {
            film(&dir.join(format!("{i}.jpg")), src, &["-frames:v", "1", "-s", "3000x3000"]);
        }
        film(&dir.join("s.png"), "color=red", &["-frames:v", "1", "-s", "200x200"]);
        let src = "settings({ size: [64, 36] })
            stack(...Array.from({ length: 6 }, (_, i) => image(`${i % 3}.jpg`).at(i * 0.4).for(i % 2 ? 0.4 : 0.6).fade(i % 2 ? 0 : 0.2)),
              image('2.jpg').for(2.4).fade(0.3), image('0.jpg').at(0.3).for(1.6), text('Title', { size: 12 }).for(2.4).fade(0.5))";
        let (tl, o) = (script(&dir, src), Opts::default());
        let (cuts, whole) = (parts(&tl), command(&tl, &dir.join("whole.mp4").to_string_lossy(), &o));
        let most = cuts.iter().map(|&cut| inputs(&piece(&tl, &o, &dir, cut))).max();
        assert!(cuts.len() == 3 && most == Some(5) && inputs(&whole) == 9, "{cuts:?} {most:?}");
        render(&tl, &dir.join("pieces.mp4").to_string_lossy(), &o, |_| {}).unwrap();
        assert!(status(ffmpeg().args(["-v", "error"]).args(&whole)).unwrap().success());
        let read = |name: &str| {
            let args = ["-f", "rawvideo", "-pix_fmt", "yuv420p", "-"];
            origami_lang::output(ffmpeg().args(["-v", "error", "-i"]).arg(dir.join(name)).args(args))
                .unwrap()
                .stdout
        };
        let (pieces, whole) = (read("pieces.mp4"), read("whole.mp4"));
        assert_eq!(
            told(&dir.join("pieces.mp4").to_string_lossy(), "color_range,color_space"),
            "tv,bt709"
        );
        assert!(pieces.len() == 64 * 36 * 3 / 2 * 72 && pieces == whole, "{}", pieces.len());
        let together = script(&dir, "stack(image('0.jpg'), image('1.jpg'), image('2.jpg'))");
        let pile = script(
            &dir,
            "stack(Array.from({ length: 6 }, (_, i) => image(`${i % 3}.jpg`).at(i * 0.2).for(2 - i * 0.2)))",
        );
        let leak = script(
            &dir,
            "stack(...Array.from({ length: 6 }, (_, i) => image(`${i % 3}.jpg`).at(i * 0.2).for(2 - i * 0.2)),
              ...Array.from({ length: 6 }, (_, i) => image('s.png').at(i * 0.2).for(0.1)))",
        );
        let all = [parts(&together), parts(&pile), parts(&leak)];
        assert!(all.iter().all(|p| p == &[(0, i64::MAX)]), "{all:?}");
    }

    // a montage of hundreds of cuts with sound exports with its sound
    #[test]
    fn many_sounding_cuts_export() {
        let _tidy = TIDY.read();
        let dir = scratch("loud-cuts");
        film(&dir.join("a.mp4"), "testsrc=s=64x36:r=30:d=4", &["-f", "lavfi", "-i", "sine=d=4"]);
        let src =
            "settings({ size: [64, 36] })\ncat(Array.from({ length: 300 }, (_, i) => video('a.mp4').trim(i % 30 / 10, i % 30 / 10 + 0.1)))";
        let out = dir.join("cuts.mp4").to_string_lossy().to_string();
        render(&script(&dir, src), &out, &Opts::default(), |_| {}).unwrap();
        let args = ["-v", "error", "-i", &out, "-f", "s16le", "-ac", "1", "-ar", "8000", "-"];
        let pcm = origami_lang::output(ffmpeg().args(args)).unwrap().stdout;
        assert!(pcm.len() > 8000 * 2 * 29 && pcm.chunks_exact(2).filter(|s| s[1] as i8 > 8).count() > 8000);
    }

    // a sound is heard at exactly its place on the timeline, to the millisecond, in the export and in playback,
    // and a video's sound that outlasts its picture is not moved when the trim starts after the last frame
    #[test]
    fn sounds_land_on_time() {
        let _tidy = TIDY.read();
        let dir = scratch("click");
        film(&dir.join("c.wav"), "aevalsrc='if(lt(mod(t,1),0.003),0.9,0)':s=48000:d=3", &[]);
        let src = "settings({ size: [64, 36] })\nstack(color('#000').for(3), sound('c.wav').trim(0.5).at(0.25))";
        let tl = script(&dir, src);
        let out = dir.join("click.mp4").to_string_lossy().to_string();
        render(&tl, &out, &Opts::default(), |_| {}).unwrap();
        let clicks = |args: Vec<String>| {
            let pcm = origami_lang::output(ffmpeg().args(["-v", "error"]).args(args)).unwrap().stdout;
            let samples = pcm.chunks_exact(8).map(|s| f32::from_le_bytes(s[..4].try_into().unwrap()));
            let loud: Vec<usize> = samples.enumerate().filter(|s| s.1.abs() > 0.3).map(|s| s.0).collect();
            let starts = loud.iter().enumerate().filter(|(j, i)| *j == 0 || **i - loud[j - 1] > 4800);
            starts.map(|(_, i)| (*i as f64 / 48.).round() as i64).collect::<Vec<_>>()
        };
        let made = clicks(own(&["-i", &out, "-f", "f32le", "-ar", "48000", "-ac", "2", "-"]));
        let played = clicks(audio_args(&tl, 0., 48000, 1.));
        assert_eq!((made, played), (vec![750, 1750], vec![750, 1750]));
        let sound = [
            "-f",
            "lavfi",
            "-i",
            "aevalsrc='if(between(t,2.2,2.203),0.9,0)':s=48000:d=2.6",
            "-c:a",
            "pcm_s16le",
        ];
        film(&dir.join("av.mov"), "color=gray:s=64x36:r=30:d=2", &sound);
        let tl = script(
            &dir,
            "settings({ size: [64, 36] })\nstack(color('#000').for(0.5), video('av.mov').trim(2.1, 2.5))",
        );
        let out = dir.join("tail.mp4").to_string_lossy().to_string();
        render(&tl, &out, &Opts::default(), |_| {}).unwrap();
        assert_eq!(
            clicks(own(&["-i", &out, "-f", "f32le", "-ar", "48000", "-ac", "2", "-"])),
            vec![100]
        );
    }

    // sound whose clock runs a little faster or slower than the file's plays on without a click, in the export and in playback
    #[test]
    fn drifting_sound_plays_on() {
        let _tidy = TIDY.read();
        let dir = scratch("sound-drift");
        for (name, pace) in [("even", 1.), ("slow", 1.001), ("fast", 0.999)] {
            let tone = format!("sine=r=48000:d=120,asetpts=PTS*{pace}");
            film(
                &dir.join(format!("{name}.mkv")),
                "color=gray:s=64x36:r=5:d=120",
                &["-f", "lavfi", "-i", &tone, "-c:a", "pcm_s16le"],
            );
        }
        let step = |args: Vec<String>| {
            let pcm = origami_lang::output(ffmpeg().args(["-v", "error"]).args(args)).unwrap().stdout;
            let samples: Vec<f32> = pcm
                .chunks_exact(8)
                .map(|s| f32::from_le_bytes(s[..4].try_into().unwrap()))
                .collect();
            let mid = &samples[4800..118 * 48000];
            mid.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0., f32::max)
        };
        let heard = |name: &str| {
            let tl = script(&dir, &format!("settings({{ size: [64, 36] }})\nvideo('{name}.mkv').trim(0, 119)"));
            let out = dir.join("out.mp4").to_string_lossy().to_string();
            render(&tl, &out, &Opts::default(), |_| {}).unwrap();
            let made = step(own(&["-i", &out, "-f", "f32le", "-ar", "48000", "-ac", "2", "-"]));
            (made, step(audio_args(&tl, 0., 48000, 1.)))
        };
        let even = heard("even");
        for name in ["slow", "fast"] {
            let (made, played) = heard(name);
            assert!(
                made < even.0 * 1.2 && played < even.1 * 1.2,
                "{name}: {made} {played}, even {even:?}"
            );
        }
    }

    // small gaps far apart in a file's sound do not add up: the sound stays within a tenth of a second of its picture
    #[test]
    fn small_sound_gaps_stay_in_step() {
        let _tidy = TIDY.read();
        let dir = scratch("sound-small-gaps");
        let tone = "aevalsrc='sin(2*PI*440*t)*gt(t,95)/2':s=48000:d=99,asetpts='PTS+floor(T/10)*0.015/TB'";
        let sound = ["-f", "lavfi", "-i", tone, "-c:a", "pcm_s16le"];
        film(&dir.join("gaps.mkv"), "color=gray:s=64x36:r=5:d=100", &sound);
        let tl = script(&dir, "settings({ size: [64, 36] })\nvideo('gaps.mkv')");
        let out = dir.join("out.mp4").to_string_lossy().to_string();
        render(&tl, &out, &Opts::default(), |_| {}).unwrap();
        let made = own(&["-i", &out, "-f", "f32le", "-ar", "48000", "-ac", "2", "-"]);
        for args in [made, audio_args(&tl, 0., 48000, 1.)] {
            let pcm = origami_lang::output(ffmpeg().args(["-v", "error"]).args(args)).unwrap().stdout;
            let loud = |s: &[u8]| f32::from_le_bytes(s[..4].try_into().unwrap()).abs() > 0.1;
            let heard = pcm.chunks_exact(8).position(loud).unwrap() as f64 / 48000.;
            assert!((heard - 95.135).abs() < 0.1, "{heard}");
        }
    }

    // sound after a gap inside a file, and sound that starts later than its picture, stays with the picture at
    // every speed in the export, in playback and in the drawn waveform
    #[test]
    fn sound_gaps_stay_in_step() {
        let _tidy = TIDY.read();
        let dir = scratch("sound-gap");
        film(&dir.join("tone.mov"), "sine=r=48000:d=1", &["-c:a", "pcm_s16le"]);
        fs::write(
            dir.join("list.txt"),
            "file tone.mov
duration 1.6
file tone.mov
",
        )
        .unwrap();
        let (list, path) = (dir.join("list.txt").to_string_lossy().to_string(), dir.join("gap.mkv"));
        let tones = ["-itsoffset", "0.3", "-f", "concat", "-i", &list, "-c:a", "copy"];
        film(&path, "color=gray:s=64x36:r=30:d=3", &tones);
        let edges = |loud: Vec<f64>| {
            let edge = |j: usize| j == 0 || loud[j] - loud[j - 1] > 0.1;
            let ends = (0..loud.len()).filter(|&j| edge(j) || j + 1 == loud.len() || edge(j + 1));
            ends.map(|j| loud[j]).collect::<Vec<_>>()
        };
        let heard = |args: Vec<String>| {
            let pcm = origami_lang::output(ffmpeg().args(["-v", "error"]).args(args)).unwrap().stdout;
            let samples = pcm.chunks_exact(8).map(|s| f32::from_le_bytes(s[..4].try_into().unwrap()));
            edges(
                samples
                    .enumerate()
                    .filter(|s| s.1.abs() > 0.03)
                    .map(|s| s.0 as f64 / 48000.)
                    .collect(),
            )
        };
        let near = |made: &[f64], want: &[f64]| made.len() == want.len() && made.iter().zip(want).all(|(a, b)| (a - b).abs() < 0.07);
        for (from, speed) in [(0., 1.), (0., 0.5), (0.1, 2.), (0.5, 4.), (1.5, 1.), (1.5, 2.)] {
            let tl = script(
                &dir,
                &format!("settings({{ size: [64, 36] }})\nvideo('gap.mkv').trim({from}, 3).speed({speed})"),
            );
            let out = dir.join("gap.mp4").to_string_lossy().to_string();
            render(&tl, &out, &Opts::default(), |_| {}).unwrap();
            let want: Vec<f64> = match from < 1.3 {
                true => vec![0.3f64.max(from), 1.3, 1.9, 2.9],
                false => vec![1.9, 2.9],
            };
            let want: Vec<f64> = want.iter().map(|t| (t - from) / speed).collect();
            let made = heard(own(&["-i", &out, "-f", "f32le", "-ar", "48000", "-ac", "2", "-"]));
            let played = heard(audio_args(&tl, 0., 48000, 1.));
            assert!(
                near(&made, &want) && near(&played, &want),
                "{from} {speed}: {want:?} {made:?} {played:?}"
            );
        }
        let drawn = crate::peaks(&path.to_string_lossy());
        let drawn = edges(drawn.iter().enumerate().filter(|p| *p.1 > 0.3).map(|p| p.0 as f64 / 20.).collect());
        assert!(near(&drawn, &[0.3, 1.25, 1.9, 2.85]), "{drawn:?}");
    }

    // a file with several sound tracks is heard on the one marked as the default, or the first if none is, in
    // the export, in playback and in the drawn waveform
    #[test]
    fn files_sound_their_default_track() {
        let _tidy = TIDY.read();
        let dir = scratch("two-sounds");
        let path = |name: &str| dir.join(name).to_string_lossy().to_string();
        film(&dir.join("quiet.m4a"), "anullsrc=r=48000:cl=stereo", &["-t", "1", "-c:a", "aac"]);
        film(&dir.join("loud.m4a"), "sine=r=48000:d=1", &["-c:a", "aac"]);
        for (name, first, second, loud) in [
            ("second.mp4", "0", "default", true),
            ("second.mkv", "0", "default", true),
            ("first.mp4", "default", "0", false),
            ("both.mkv", "default", "default", false),
            ("none.mkv", "0", "0", false),
        ] {
            let args = own(&[
                "-v",
                "error",
                "-i",
                &path("quiet.m4a"),
                "-i",
                &path("loud.m4a"),
                "-map",
                "0:a",
                "-map",
                "1:a",
            ]);
            let marks = ["-c", "copy", "-disposition:a:0", first, "-disposition:a:1", second, &path(name)];
            assert!(origami_lang::status(ffmpeg().args(args).args(marks)).unwrap().success());
            let tl = script(&dir, &format!("settings({{ size: [64, 36] }})\nsound('{name}')"));
            let out = path("out.mp4");
            render(&tl, &out, &Opts::default(), |_| {}).unwrap();
            let heard = |args: Vec<String>| {
                let pcm = origami_lang::output(ffmpeg().args(["-v", "error"]).args(args)).unwrap().stdout;
                pcm.chunks_exact(4).any(|s| f32::from_le_bytes(s.try_into().unwrap()).abs() > 0.03)
            };
            let made = heard(own(&["-i", &out, "-f", "f32le", "-"]));
            let drawn = crate::peaks(&path(name)).iter().any(|p| *p > 0.3);
            assert_eq!([made, heard(audio_args(&tl, 0., 48000, 1.)), drawn], [loud; 3], "{name}");
        }
    }

    // sound pieces that end before the last picture leave the export's sound as long as its picture every time
    #[test]
    fn sound_lasts_as_long_as_the_picture_every_time() {
        let _tidy = TIDY.read();
        let dir = scratch("steady-sound");
        let sine = ["-f", "lavfi", "-i", "sine=r=48000:d=4", "-c:a", "aac"];
        film(&dir.join("a.mov"), "testsrc=s=320x180:r=60:d=4", &sine);
        let cut = |i| {
            format!(
                "video('a.mov').trim({}, {}).speed(0.5).at({})",
                i as f64 / 9.,
                i as f64 / 9. + 0.1217,
                i as f64 / 7.
            )
        };
        let tl = script(
            &dir,
            &format!(
                "settings({{ size: [320, 180], fps: 50 }})\nstack({})",
                (0..27).map(cut).collect::<Vec<_>>().join(", ")
            ),
        );
        let long = &|k: usize| {
            let out = dir.join(format!("{k}.mp4")).to_string_lossy().to_string();
            let line = command(&tl, &out, &Opts::default());
            assert!(origami_lang::status(ffmpeg().args(["-v", "error"]).args(line)).unwrap().success());
            let args = ["-v", "error", "-i", &out, "-map", "0:a", "-f", "f32le", "-"];
            origami_lang::output(ffmpeg().args(args)).unwrap().stdout.len()
        };
        let all: Vec<usize> = thread::scope(|s| {
            let jobs: Vec<_> = (0..6)
                .map(|j| s.spawn(move || (0..4).map(|i| long(j * 4 + i)).collect::<Vec<_>>()))
                .collect();
            jobs.into_iter().flat_map(|j| j.join().unwrap()).collect()
        });
        assert!(all.iter().all(|n| *n == all[0]), "{all:?}");
    }

    // a very short piece of sound at a high speed exports and plays, also when its first block of sound is one sample
    #[test]
    fn short_fast_sounds_export() {
        let _tidy = TIDY.read();
        let dir = scratch("short-fast");
        film(
            &dir.join("a.mov"),
            "color=gray:s=64x36:r=30:d=4",
            &["-f", "lavfi", "-i", "sine=r=48000:d=4", "-c:a", "aac"],
        );
        for (speed, by) in [(1, 1), (4, 1), (8, 1), (8, 3), (16, 7)] {
            let from = (1024 * 150 - by) as f64 / 48000.;
            let src = format!("settings({{ size: [64, 36] }})\nvideo('a.mov').trim({from:.6}, 3.8).speed({speed})");
            let tl = script(&dir, &src);
            render(&tl, &dir.join("out.mp4").to_string_lossy(), &Opts::default(), |_| {}).unwrap();
            let played = origami_lang::output(ffmpeg().args(["-v", "error"]).args(audio_args(&tl, 0., 48000, 4.))).unwrap();
            assert!(played.status.success(), "{speed} {by}");
        }
    }

    // forty sounds that start out of order and overlap are heard at the same samples as when a quarter of them play at
    // a time, from the start and from the middle, and no mix waits on more than sixteen
    #[test]
    fn many_sounds_add_up() {
        let _tidy = TIDY.read();
        let dir = scratch("many-sounds");
        film(&dir.join("s.wav"), "sine=r=48000:d=2,aformat=channel_layouts=stereo", &[]);
        let sound = |i: usize| {
            let (from, at) = (i as f64 / 50., (i * 17 % 40) as f64 / 7.);
            format!("sound('s.wav').trim({from}, {}).at({at:.4})", from + 0.1 + (i % 9) as f64 / 7.)
        };
        let args = |of: &[usize], from: f64| {
            let all: Vec<_> = of.iter().map(|&i| sound(i)).collect();
            audio_args(
                &script(&dir, &format!("stack(color('#000').for(8), {})", all.join(", "))),
                from,
                48000,
                1.,
            )
        };
        let heard = |args: Vec<String>| {
            let pcm = origami_lang::output(ffmpeg().args(["-v", "error"]).args(args)).unwrap().stdout;
            pcm.chunks_exact(4)
                .map(|s| f32::from_le_bytes(s.try_into().unwrap()))
                .collect::<Vec<_>>()
        };
        let every: Vec<usize> = (0..40).collect();
        for from in [0., 2.9] {
            let whole = args(&every, from);
            let widest = whole
                .join("")
                .split("amix=inputs=")
                .skip(1)
                .map(|s| s[..s.find(':').unwrap()].parse().unwrap())
                .max();
            assert!(widest <= Some(16), "{widest:?}");
            let parts: Vec<_> = every.chunks(10).map(|of| heard(args(of, from))).collect();
            let whole = heard(whole);
            let at = |p: &Vec<f32>, j: usize| p.get(j).copied().unwrap_or(0.);
            let sums = (0..8 * 96000).map(|j| parts.iter().map(|p| at(p, j)).sum::<f32>());
            assert!(whole.iter().any(|v| v.abs() > 0.3), "{from}");
            assert!(sums.enumerate().all(|(j, sum)| at(&whole, j) == sum), "{from}");
        }
    }

    // an export of the sound alone holds the same sound as the video's, sample for sample, for the whole timeline and for a
    // part of it, with speed, fades, a reversed clip and a muted tail, and is not stopped by a picture too large to draw
    #[test]
    fn sound_alone_matches_the_video() {
        let _tidy = TIDY.write();
        let dir = scratch("sound-alone");
        let tone = ["-f", "lavfi", "-i", "sine=r=44100:d=4", "-c:a", "aac"];
        film(&dir.join("v.mp4"), "testsrc=s=64x36:r=30:d=4", &tone);
        film(&dir.join("m.wav"), "sine=f=700:d=3", &["-ac", "1"]);
        let path = |name: &str| dir.join(name).to_string_lossy().to_string();
        let heard = |name: &str| {
            let args = own(&["-v", "error", "-i", &path(name), "-map", "0:a", "-f", "f32le", "-"]);
            origami_lang::output(ffmpeg().args(args)).unwrap().stdout
        };
        let (fast, back) = ("video('v.mp4').trim(0.5, 3.5).speed(1.5)", "video('v.mp4').trim(1, 3).reverse()");
        for (clip, range, drawn) in [(fast, None, false), (back, None, true), (fast, Some((0.5, 1.7)), true)] {
            let tl = |more: &str| {
                let sounds = "sound('m.wav').trim(0, 1).at(1.1).volume(0.5).fade(0.3, 0.4), sound('m.wav').mute().at(1)";
                script(&dir, &format!("settings({{ size: [64, 36] }})\nstack({clip}{more}, {sounds})"))
            };
            let opts = |codec, height| Opts {
                codec,
                height,
                range,
                ..Opts::default()
            };
            let (plain, large) = (tl(""), tl(".scale(140)"));
            assert_eq!(piped(&plain, &opts(Codec::H264, 0)), drawn, "{clip}");
            render(&plain, &path("out.mp4"), &opts(Codec::H264, 0), |_| {}).unwrap();
            assert!(render(&large, &path("big.mp4"), &opts(Codec::H264, 72), |_| {}).is_err());
            render(&large, &path("out.m4a"), &opts(Codec::M4a, 72), |_| {}).unwrap();
            render(&plain, &path("out.wav"), &opts(Codec::Wav, 0), |_| {}).unwrap();
            let (film, sound, wave) = (heard("out.mp4"), heard("out.m4a"), heard("out.wav"));
            assert!(film == sound, "{clip} {range:?}: {} {}", film.len(), sound.len());
            let long = range.map_or(4., |(a, b)| b - a);
            assert_eq!(wave.len(), (long * 48000_f64).round() as usize * 8, "{clip} {range:?}");
            let level = |b: &[u8]| f32::from_le_bytes(b.try_into().unwrap());
            let off = wave
                .chunks_exact(4)
                .zip(sound.chunks_exact(4))
                .map(|(a, b)| (level(a) - level(b)).abs());
            let off = off.fold(0., f32::max);
            assert!(
                off < 0.03 && wave.chunks_exact(4).any(|b| level(b) > 0.05),
                "{clip} {range:?}: {off}"
            );
            assert_eq!([told(&path("out.m4a"), "index"), told(&path("out.wav"), "index")], ["", ""]);
        }
    }

    // a file name ending in .m4a, .wav or .mp3 asks for the sound alone, in capitals too, and any other ending for a video;
    // a timeline with nothing to hear has no sound to export, and an ffmpeg without an MP3 encoder says so
    #[test]
    fn names_ask_for_sound() {
        let dir = scratch("sound-names");
        film(&dir.join("s.wav"), "sine=d=1", &[]);
        let named = ["a.m4a", "a.WAV", "my.mix.mp3", "a.mp4", "mp3"].map(|out| Opts::named(out).codec);
        assert_eq!(named, [Codec::M4a, Codec::Wav, Codec::Mp3, Codec::H264, Codec::H264]);
        let tl = script(&dir, "stack(color('#fff').for(1), sound('s.wav'))");
        let line = command(&tl, "out.mp3", &Opts::named("out.mp3")).join(" ");
        assert!(
            line.ends_with("-map [a] -c:a libmp3lame -b:a 256k -t 1 -y out.mp3") && !line.contains("color="),
            "{line}"
        );
        let fails = |tl: &Timeline, name: &str| {
            let out = dir.join(name).to_string_lossy().to_string();
            render(tl, &out, &Opts::named(name), |_| {}).err().map(|e| e.to_string())
        };
        let quiet = script(&dir, "stack(color('#fff').for(1), sound('s.wav').mute())");
        assert_eq!(fails(&quiet, "q.wav").as_deref(), Some(SILENT));
        let want = (!mp3()).then_some("this ffmpeg cannot make MP3: export M4A or WAV");
        assert_eq!(fails(&tl, "out.mp3").as_deref(), want);
    }

    // a looped sound cut short by a later .for(), and a trimmed sound given a longer .for(), stop at the same
    // moment in the export and in playback
    #[test]
    fn cut_loops_and_trims_fall_silent_on_time() {
        let _tidy = TIDY.read();
        let dir = scratch("cut-sound");
        film(&dir.join("t.wav"), "sine=f=440:d=3", &[]);
        let src = "settings({ size: [64, 36] })\nconst t = sound('t.wav')\nstack(color('#000').for(5), t.trim(0, 0.5).loop(4).for(1.75).at(1), t.trim(1, 2).for(9).at(3))";
        let tl = script(&dir, src);
        let out = dir.join("cut.mp4").to_string_lossy().to_string();
        render(&tl, &out, &Opts::default(), |_| {}).unwrap();
        let heard = |args: Vec<String>| {
            let pcm = origami_lang::output(ffmpeg().args(["-v", "error"]).args(args)).unwrap().stdout;
            let samples = pcm.chunks_exact(8).map(|s| f32::from_le_bytes(s[..4].try_into().unwrap()));
            let loud: Vec<usize> = samples.enumerate().filter(|s| s.1.abs() > 0.03).map(|s| s.0).collect();
            let edge = |j: usize| j == 0 || loud[j] - loud[j - 1] > 4800;
            let tenth = |i: usize| (i as f64 / 4800.).round() as i64;
            let ends = (0..loud.len()).filter(|j| edge(*j) || *j + 1 == loud.len() || edge(*j + 1));
            ends.map(|j| tenth(loud[j])).collect::<Vec<_>>()
        };
        let made = heard(own(&["-i", &out, "-f", "f32le", "-ar", "48000", "-ac", "2", "-"]));
        let played = heard(audio_args(&tl, 0., 48000, 1.));
        assert_eq!((made, played, tl.duration), (vec![10, 27, 30, 40], vec![10, 27, 30, 40], 5.));
    }

    // the command printed by --dry-run works when run later,
    // and a dry run that needs no temporary files leaves none
    #[test]
    fn dry_runs_keep_only_what_they_name() {
        let _tidy = TIDY.write();
        let dir = scratch("dry");
        film(&dir.join("a.mp4"), "color=white:s=64x36:r=30:d=1", &[]);
        let tl = |src: &str| script(&dir, src);
        let mine = format!("origami-{}-", process::id());
        let rooms = || {
            let all = fs::read_dir(env::temp_dir()).unwrap().flatten();
            all.filter(|e| e.file_name().to_string_lossy().starts_with(&mine)).count()
        };
        for src in ["video('a.mp4')", "text('hi').for(1).opacity(0.5)"] {
            command(&tl(src), "out.mp4", &Opts::default());
        }
        let bare = rooms();
        let line = command(&tl("text('hi').for(1)"), "out.mp4", &Opts::default());
        let layer = Path::new(line.iter().find(|a| a.ends_with("text-0.bgra")).unwrap());
        let kept = (rooms(), layer.exists());
        fs::remove_dir_all(layer.parent().unwrap()).unwrap();
        assert_eq!((bare, kept), (0, (1, true)));
    }

    // each export's temporary folder is brand new and private, never one that someone else planted
    #[test]
    fn rooms_are_private_and_new() {
        use std::os::unix::fs::PermissionsExt;
        let _tidy = TIDY.write();
        let taken = env::temp_dir().join(format!("origami-{}-{}", process::id(), ROOMS.load(Relaxed)));
        let away = scratch("room");
        std::os::unix::fs::symlink(&away, &taken).unwrap();
        let dir = room();
        let mode = fs::symlink_metadata(&dir).unwrap().permissions().mode() & 0o777;
        let kept = (taken.is_symlink(), fs::read_dir(&away).unwrap().count());
        fs::remove_file(&taken).unwrap();
        fs::remove_dir(&dir).unwrap();
        assert_eq!((dir != taken, mode, kept), (true, 0o700, (true, 0)));
    }

    // a video that became unreadable makes its export fail quickly with an error instead of hanging
    #[test]
    fn unreadable_video_fails_at_once() {
        let _tidy = TIDY.read();
        let dir = scratch("noisy");
        film(
            &dir.join("good.mp4"),
            "testsrc=s=64x36:r=60:d=10",
            &["-pix_fmt", "yuv420p", "-movflags", "+faststart"],
        );
        let mut data = fs::read(dir.join("good.mp4")).unwrap();
        let at = data.windows(4).position(|w| w == b"mdat").unwrap() + 4;
        data[at..].fill(0xff);
        fs::write(dir.join("bad.mp4"), data).unwrap();
        let mut tl = script(&dir, "settings({ size: [64, 36], fps: 60 })\nvideo('good.mp4')");
        tl.clips[0].src = dir.join("bad.mp4").to_string_lossy().to_string();
        let out = dir.join("out.mp4").to_string_lossy().to_string();
        let ((done, ended), job) = (mpsc::channel(), (tl, out.clone()));
        thread::spawn(move || done.send(render(&job.0, &job.1, &Opts::default(), |_| {}).unwrap_err().to_string()));
        let e = ended.recv_timeout(Duration::from_secs(60)).unwrap();
        assert!(e.starts_with(&format!("export of {out} failed: ")), "{e}");
    }

    // a film cut short part way exports with one note naming the file and the second it stops at, unless only
    // the part before that is used, also when it is rotated, and a whole film whose picture ends before its sound gives none
    #[test]
    fn films_that_stop_early_are_noted() {
        let _tidy = TIDY.read();
        let dir = scratch("torn");
        let sound = ["-f", "lavfi", "-i", "sine=d=8", "-c:a", "aac", "-movflags", "+faststart"];
        film(&dir.join("whole.mp4"), "testsrc=s=64x36:r=30:d=8", &sound);
        film(&dir.join("short.mp4"), "testsrc=s=64x36:r=30:d=3", &sound);
        film(&dir.join("whole.mkv"), "testsrc=s=64x36:r=30:d=8", &sound[..6]);
        let turn = ["-v", "error", "-display_rotation", "90", "-i"];
        let mut copy = ffmpeg();
        copy.args(turn)
            .arg(dir.join("whole.mkv"))
            .args(["-c", "copy"])
            .arg(dir.join("whole.turned.mkv"));
        assert!(status(&mut copy).unwrap().success());
        for kind in ["mp4", "mkv", "turned.mkv"] {
            let data = fs::read(dir.join(format!("whole.{kind}"))).unwrap();
            fs::write(dir.join(format!("cut.{kind}")), &data[..data.len() * 3 / 5]).unwrap();
        }
        let out = dir.join("out.mp4").to_string_lossy().to_string();
        let notes = |src: &str| {
            render(
                &script(&dir, &format!("settings({{ size: [64, 36] }})\n{src}")),
                &out,
                &Opts::default(),
                |_| {},
            )
            .unwrap()
        };
        for kind in ["mp4", "mkv", "turned.mkv"] {
            let said = notes(&format!("cat(video('cut.{kind}').trim(0, 8), video('cut.{kind}').trim(6, 7))"));
            assert!(
                said.len() == 1 && said[0].starts_with(&format!("line 2: cut.{kind} stops at ")) && said[0].contains(" s of 8.0 s: "),
                "{said:?}"
            );
            assert_eq!(notes(&format!("video('cut.{kind}').trim(0, 1)")), [""; 0]);
        }
        let fine = "stack(cat(video('whole.mp4'), video('short.mp4'), video('whole.mkv'), video('whole.turned.mkv')), video('whole.mp4').trim(7, 7.5).loop(3))";
        assert_eq!(notes(fine), [""; 0]);
    }

    // a film removed or replaced by a cut one while it exports is not called damaged, then or later
    #[test]
    fn films_changed_during_export_are_not_noted() {
        let _tidy = TIDY.read();
        let dir = scratch("swapped");
        let (film_at, whole, cut) = (dir.join("a.mp4"), dir.join("whole.mp4"), dir.join("cut.mp4"));
        film(&whole, "testsrc=s=64x36:r=30:d=8", &["-movflags", "+faststart"]);
        let data = fs::read(&whole).unwrap();
        fs::write(&cut, &data[..data.len() * 3 / 5]).unwrap();
        let out = dir.join("out.mp4").to_string_lossy().to_string();
        for swap in [None, Some(&cut)] {
            fs::copy(&whole, &film_at).unwrap();
            let (tl, mut left) = (script(&dir, "settings({ size: [64, 36] })\nvideo('a.mp4')"), Some(()));
            let notes = render(&tl, &out, &Opts::default(), |p| {
                if p > 0.5 && left.take().is_some() {
                    fs::remove_file(&film_at).unwrap();
                    swap.map(|s| fs::copy(s, &film_at).unwrap());
                }
            });
            assert_eq!((notes.unwrap(), left), (vec![], None));
            fs::copy(&whole, &film_at).unwrap();
            assert_eq!(render(&tl, &out, &Opts::default(), |_| {}).unwrap(), [""; 0]);
        }
    }

    // a reversed video shows its frames in the exact opposite order, in the preview and in an export alike: for
    // 24, 30 and 60 frames a second footage in a 30 frames a second project, trimmed and sped up, and in every repeat
    // of a loop; with fps its steps still count from the clip's start, and two reverses change nothing; a clip
    // cut short by for or by its group shows the start of the whole backwards play; a file with B-frames played
    // back from its last frame, one with uneven frame times and a trim past the file's end mirror too, and a clip
    // that starts between two project frames is turned round in time: it ends as far into a frame as its mirror starts
    #[test]
    fn reversed_videos_mirror_their_frames() {
        let _tidy = TIDY.read();
        let dir = scratch("reverse");
        for rate in [24, 30, 60] {
            let lum = "16+8*if(lt(X,32),mod(N,12),floor(N/12))";
            let src = format!("color=black:s=64x36:r={rate}:d=2,format=yuv420p,geq=lum='{lum}':cb=128:cr=128");
            film(&dir.join(format!("c{rate}.mp4")), &src, &["-c:v", "mpeg4", "-q:v", "2", "-g", "12"]);
        }
        let read = |px: &[u8], by: usize| {
            let digit = |x: usize| (px[(18 * 64 + x) * by] as f64 * 219. / 255. / 8.).round() as i64;
            digit(16) + 12 * digit(48)
        };
        let out = dir.join("out.mp4").to_string_lossy().to_string();
        let frames = |clip: &str| {
            let tl = script(&dir, &format!("settings({{ size: [64, 36], fps: 30 }})\n{clip}"));
            let (n, mut pv) = ((tl.duration * 30.).round() as usize, Preview::default());
            let shown: Vec<i64> = (0..n).map(|k| read(&pv.frame(&tl, k as f64 / 30., (64, 36)), 4)).collect();
            render(&tl, &out, &Opts::default(), |_| {}).unwrap();
            let made: Vec<i64> = grays(&out).chunks(64 * 36).map(|f| read(f, 1)).collect();
            assert_eq!(shown, made, "{clip}");
            shown
        };
        let turned = |clip: &str| {
            let (mut plain, back) = (frames(clip), frames(&format!("{clip}.reverse()")));
            plain.reverse();
            assert_eq!(plain, back, "{clip}");
            back
        };
        let slow = turned("video('c24.mp4')");
        assert_eq!((&slow[..6], slow[59]), (&[47, 46, 45, 44, 44, 43][..], 0));
        assert_eq!(turned("video('c60.mp4')")[..4], [118, 116, 114, 112]);
        turned("video('c60.mp4').trim(0.5, 1.5).speed(2)");
        turned("video('c24.mp4').trim(0.25, 1.75).speed(0.5)");
        let twice = frames("video('c24.mp4').trim(0, 1).reverse().loop(2)");
        assert_eq!(twice[..30], twice[30..]);
        assert_eq!(frames("video('c24.mp4').reverse().reverse()"), frames("video('c24.mp4')"));
        let stepped = frames("video('c60.mp4').trim(0, 1).fps(10).reverse()");
        assert_eq!(stepped[..7], [58, 58, 58, 52, 52, 52, 46]);
        assert_eq!(frames("video('c24.mp4').reverse().for(1)"), slow[..30]);
        assert_eq!(frames("stack(video('c24.mp4').reverse()).for(1)"), slow[..30]);
        let cut = frames("video('c24.mp4').trim(0, 1).reverse().loop(2).for(1.5)");
        assert_eq!((&cut[..30], &cut[30..]), (&twice[..30], &twice[..15]));
        let lum = "16+8*if(lt(X,32),mod(N,12),floor(N/12))";
        let src = format!("color=black:s=64x36:r=24:d=2,format=yuv420p,geq=lum='{lum}':cb=128:cr=128");
        let hard = ["-c:v", "h264_videotoolbox", "-allow_sw", "1", "-b:v", "4M", "-bf", "3", "-g", "24"];
        film(&dir.join("b24.mp4"), &src, &hard);
        let deep = turned("video('b24.mp4')");
        assert_eq!((deep[0], deep[59]), (47, 0));
        let uneven = format!("{},setpts='10*N+4*mod(N,3)'", src.replace("r=24:d=2", "r=240:d=0.2"));
        film(
            &dir.join("u24.mp4"),
            &uneven,
            &["-c:v", "mpeg4", "-q:v", "2", "-g", "12", "-fps_mode", "passthrough"],
        );
        turned("video('u24.mp4').trim(0, 1.9)");
        turned("video('c24.mp4').trim(1, 2.5)");
        film(
            &dir.join("f24.mp4"),
            &uneven.replace("4*mod", "mod"),
            &["-c:v", "mpeg4", "-q:v", "2", "-g", "12", "-fps_mode", "passthrough"],
        );
        let fits = ["c24", "f24", "u24"].map(|f| probe(&dir.join(format!("{f}.mp4")).to_string_lossy()).8.1.is_some());
        assert_eq!(fits, [false, true, false]);
        for file in ["c24", "c30", "f24", "u24"] {
            let starts = [("0", 0.), ("0.5", 0.5), ("0.316333", 0.317)];
            let all: Vec<_> = [0.5, 1., 2.]
                .into_iter()
                .flat_map(|v| starts.map(|(from, at)| (v, from, at)))
                .collect();
            let row = |back: bool| {
                let clip = |&(speed, from, at): &(f64, &str, f64)| {
                    let turn = if back {
                        format!(".reverse().at({at})")
                    } else {
                        format!(".at({from})")
                    };
                    format!("stack(color('#000').for(3), video('{file}.mp4').trim(0.5, 1.5).speed({speed}){turn})")
                };
                frames(&format!("cat({})", all.iter().map(clip).collect::<Vec<_>>().join(", ")))
            };
            let (mut plain, back) = (row(false), row(true));
            assert_eq!((plain.len(), back.len()), (810, 810));
            for ((speed, _, at), (plain, back)) in all.iter().zip(plain.chunks_mut(90).zip(back.chunks(90))) {
                let from = (at * 30_f64).ceil() as usize;
                plain[from..from + (30. / speed) as usize].reverse();
                assert_eq!(plain, back, "{file} {speed} {at}");
            }
        }
        let offset = |clip: &str| frames(&format!("stack(color('#000').for(2.1), video('c24.mp4'){clip})"));
        let (mut plain, back) = (offset(".at(0.016333)"), offset(".reverse().at(0.017)"));
        plain[1..61].reverse();
        assert_eq!(plain, back);
    }

    // a muted sound that goes on after the picture makes the export as long as the timeline, black and silent to the end; an
    // export of one clip keeps that clip's length, and a muted sound shorter than the picture changes nothing
    #[test]
    fn muted_sounds_keep_the_length() {
        let _tidy = TIDY.read();
        let dir = scratch("hushed-end");
        film(&dir.join("s.wav"), "sine=d=3", &[]);
        let cut = |more: &str| script(&dir, &format!("settings({{ size: [64, 36] }})\nstack(color('#fff').for(1){more})"));
        let out = dir.join("out.mp4").to_string_lossy().to_string();
        for sound in [", sound('s.wav').mute()", ", sound('s.wav').volume(0).fade(0.5, 1)"] {
            for (range, shown) in [(None, 90), (Some((0., 1.)), 30)] {
                render(&cut(sound), &out, &Opts { range, ..Opts::default() }, |_| {}).unwrap();
                let seen: Vec<bool> = grays(&out).chunks(64 * 36).map(|f| f[18 * 64 + 32] > 128).collect();
                assert_eq!(seen, (0..shown).map(|i| i < 30).collect::<Vec<_>>(), "{sound}");
                let heard = ffmpeg()
                    .args(["-v", "error", "-i", &out, "-f", "s16le", "-ar", "48000", "-ac", "1", "-"])
                    .output();
                let heard = heard.unwrap().stdout;
                assert!(
                    heard.iter().all(|b| *b == 0) && heard.len().abs_diff(shown * 3200) < 9600,
                    "{sound} {}",
                    heard.len()
                );
            }
        }
        let line = |more: &str| shell(&cut(more), &out, &Opts::default());
        assert_eq!(line(", sound('s.wav').trim(0, 0.5).mute()"), line(""));
    }

    // a reversed sound, and the sound of a reversed video, is heard backwards in the export and in playback, also
    // when playback starts inside the clip: a click 0.2 seconds into a 2 second clip lands 0.2 seconds before its
    // end, at half that with speed 2, and a clip cut short keeps the start of the backwards play; a muted
    // reversed sound is never turned round, and the others are turned round once however often they play; in
    // playback a sound whose file broke is silent and the others are heard
    #[test]
    fn reversed_sound_plays_backwards() {
        let _tidy = TIDY.write();
        let dir = scratch("reverse-sound");
        let sound = |e: &fs::DirEntry| e.path().extension().is_some_and(|x| x == "pcm");
        let held = || {
            fs::read_dir(crate::memo::backs())
                .into_iter()
                .flatten()
                .flatten()
                .filter(sound)
                .count()
        };
        let were = held();
        let kept = || held() - were;
        let click = "aevalsrc='if(between(t,0.2,0.203),0.9,0)':s=48000:d=2";
        film(&dir.join("c.wav"), click, &[]);
        film(
            &dir.join("b.wav"),
            "aevalsrc='if(between(t,0.2,0.22),0.9*sin(6283*t),0)':s=48000:d=2",
            &[],
        );
        let sound = ["-f", "lavfi", "-i", click, "-c:a", "pcm_s16le"];
        film(&dir.join("av.mov"), "color=gray:s=64x36:r=30:d=2", &sound);
        let clicks = |args: Vec<String>| {
            let pcm = origami_lang::output(ffmpeg().args(["-v", "error"]).args(args)).unwrap().stdout;
            let samples = pcm.chunks_exact(8).map(|s| f32::from_le_bytes(s[..4].try_into().unwrap()));
            let loud: Vec<usize> = samples.enumerate().filter(|s| s.1.abs() > 0.3).map(|s| s.0).collect();
            let starts = loud.iter().enumerate().filter(|(j, i)| *j == 0 || **i - loud[j - 1] > 4800);
            starts.map(|(_, i)| (*i as f64 / 48.).round() as i64).collect::<Vec<_>>()
        };
        let out = dir.join("out.mp4").to_string_lossy().to_string();
        let muted = "sound('c.wav').trim(0.5, 2).reverse().loop(2).volume(0), sound('c.wav').reverse()";
        for (clip, at, slack) in [
            ("sound('c.wav').reverse()", 1797, 1),
            ("video('av.mov').reverse()", 1797, 1),
            ("sound('c.wav').trim(0.1, 1.1).reverse().at(0.5)", 1397, 1),
            ("sound('c.wav').reverse().reverse()", 200, 1),
            ("sound('b.wav').speed(2).reverse()", 890, 10),
            ("sound('c.wav').reverse().for(1.9)", 1797, 1),
            ("stack(sound('c.wav').reverse()).for(1.9)", 1797, 1),
            (muted, 1797, 1),
        ] {
            let tl = script(
                &dir,
                &format!("settings({{ size: [64, 36] }})\nstack(color('#000').for(2), {clip})"),
            );
            render(&tl, &out, &Opts::default(), |_| {}).unwrap();
            let made = clicks(own(&["-i", &out, "-f", "f32le", "-ar", "48000", "-ac", "2", "-"]));
            let played = clicks(audio_args(&tl, 0., 48000, 1.));
            let late = clicks(audio_args(&tl, 1., 48000, 1.));
            let near = |heard: &[i64], want: i64| heard.len() == 1 && (heard[0] - want).abs() <= slack;
            assert!(
                near(&made, at) && near(&played, at) && (at < 1000 || near(&late, at - 1000)),
                "{clip}: {made:?} {played:?} {late:?}"
            );
        }
        assert_eq!(kept(), 5);
        let both = "sound('c.wav').trim(0, 1).reverse().loop(2), sound('c.wav').reverse().at(0.15)";
        let tl = script(&dir, &format!("stack(color('#000').for(2.1), {both})"));
        assert_eq!(clicks(audio_args(&tl, 0., 48000, 1.)), [797, 1797, 1947]);
        assert_eq!(clicks(audio_args(&tl, 0., 48000, 1.)), [797, 1797, 1947]);
        assert_eq!(kept(), 6);
        fs::copy(dir.join("c.wav"), dir.join("lost.wav")).unwrap();
        let tl = script(&dir, "stack(sound('lost.wav').reverse(), sound('c.wav').reverse())");
        fs::write(dir.join("lost.wav"), "").unwrap();
        assert_eq!(clicks(audio_args(&tl, 0., 48000, 1.)), [1797]);
        assert_eq!(clicks(audio_args(&tl, 1., 48000, 1.)), [797]);
    }

    // the sound of a reversed video beside a dissolve borrows from the other end of its trim, in the export and in
    // playback: a click lands where it does without the dissolve or in the spare sound, also in a file whose picture
    // starts after its sound, played as a video or as a sound, and in one that plays its second track, and where the file
    // has no more sound it fades out before the silence and in after it
    #[test]
    fn reversed_sound_dissolves_from_its_other_end() {
        let _tidy = TIDY.read();
        let dir = scratch("reverse-mix-sound");
        let click = |at: f64| format!("aevalsrc='if(between(t,{at},{at}+0.003),0.9,0)':s=48000:d=4");
        let gray = "color=gray:s=64x36:r=30:d=2";
        film(
            &dir.join("av.mov"),
            gray,
            &["-f", "lavfi", "-i", &click(0.2), "-t", "2", "-c:a", "pcm_s16le"],
        );
        let base = dir.join("av.mov").to_string_lossy().to_string();
        let made = |name: &str, args: &[&str]| {
            let out = dir.join(name).to_string_lossy().to_string();
            let args = [&["-v", "error"], args, &["-c:v", "copy", "-c:a", "pcm_s16le", "-y", &out]].concat();
            assert!(status(ffmpeg().args(args)).unwrap().success());
        };
        let map = ["-map", "0:v", "-map", "1:a"];
        let late = ["-itsoffset", "0.7", "-i", &base, "-f", "lavfi", "-t", "2.7", "-i", &click(0.9)];
        made("late.mov", &[&late[..], &map].concat());
        let two = [
            "-i", &base, "-f", "lavfi", "-t", "2", "-i", "sine", "-map", "0:v", "-map", "1:a", "-map", "0:a",
        ];
        made(
            "two.mov",
            &[&two[..], &["-disposition:a:0", "0", "-disposition:a:1", "default"]].concat(),
        );
        let hum = ["-i", &base, "-f", "lavfi", "-t", "2", "-i", "aevalsrc=0.5*cos(2764.6*t):s=48000"];
        made("hum.mov", &[&hum[..], &map].concat());
        let heard = |args: Vec<String>| -> Vec<f32> {
            let pcm = origami_lang::output(ffmpeg().args(["-v", "error"]).args(args)).unwrap().stdout;
            pcm.chunks_exact(8)
                .map(|s| f32::from_le_bytes(s[..4].try_into().unwrap()))
                .collect()
        };
        let tl = |src: &str| script(&dir, &format!("settings({{ size: [64, 36] }})\n{src}"));
        let out = dir.join("out.mp4").to_string_lossy().to_string();
        let clicks = |all: Vec<f32>| {
            let loud: Vec<usize> = all.iter().enumerate().filter(|s| s.1.abs() > 0.3).map(|s| s.0).collect();
            let starts = loud.iter().enumerate().filter(|(j, i)| *j == 0 || **i - loud[j - 1] > 4800);
            starts.map(|(_, i)| (*i as f64 / 48.).round() as i64).collect::<Vec<_>>()
        };
        for file in ["av.mov", "late.mov", "two.mov"] {
            for (scene, at) in [
                ("cat(V.trim(0.1, 1.1).reverse(), dissolve(0.5), color('#000').for(2))", 897),
                ("cat(V.trim(0.25, 1.25).reverse(), dissolve(0.5), color('#000').for(2))", 1047),
                ("cat(color('#000').for(1), dissolve(0.5), V.trim(0.15, 1.15).reverse())", 1947),
                ("cat(color('#000').for(1), dissolve(0.5), V.trim(0.1, 1.9).reverse())", 2697),
                (
                    "cat(color('#000').for(1), dissolve(0.5), V.trim(0.2, 1.8).speed(2).reverse())",
                    1799,
                ),
                (
                    "cat(V.trim(0.05, 1.9).speed(2).reverse(), dissolve(0.3), color('#000').for(2))",
                    849,
                ),
            ] {
                let tl = tl(&scene.replace('V', &format!("video('{file}')")));
                render(&tl, &out, &Opts::default(), |_| {}).unwrap();
                let made = clicks(heard(own(&["-i", &out, "-f", "f32le", "-ar", "48000", "-ac", "2", "-"])));
                let played = clicks(heard(audio_args(&tl, 0., 48000, 1.)));
                let late = clicks(heard(audio_args(&tl, 0.8, 48000, 1.)));
                let slack = if scene.contains("speed") { 25 } else { 1 };
                let near = |heard: &[i64], want: i64| heard.len() == 1 && (heard[0] - want).abs() <= slack;
                assert!(
                    near(&made, at) && near(&played, at) && near(&late, at - 800),
                    "{file} {scene}: {made:?} {played:?} {late:?}"
                );
            }
        }
        let over = "stack(cat(V.trim(0.1, 1.1).reverse(), dissolve(0.5), color('#000').for(2)), V.at(1.05))";
        let over = tl(&over.replace('V', "video('av.mov')"));
        render(&over, &out, &Opts::default(), |_| {}).unwrap();
        let mut runs = vec![(
            heard(own(&["-i", &out, "-f", "f32le", "-ar", "48000", "-ac", "2", "-"])),
            vec![897, 1250],
        )];
        for (from, at) in [(0., vec![897, 1250]), (1.15, vec![100]), (1.2, vec![50])] {
            runs.push((heard(audio_args(&over, from, 48000, 1.)), at));
        }
        for (run, at) in runs {
            let heard = clicks(run);
            let near = heard.iter().zip(&at).all(|(h, a)| (h - a).abs() <= 1);
            assert!(heard.len() == at.len() && near, "{at:?}: {heard:?}");
        }
        let sound = tl("stack(color('#000').for(2), sound('late.mov').reverse())");
        render(&sound, &out, &Opts::default(), |_| {}).unwrap();
        let made = clicks(heard(own(&["-i", &out, "-f", "f32le", "-ar", "48000", "-ac", "2", "-"])));
        assert_eq!((made, clicks(heard(audio_args(&sound, 0., 48000, 1.)))), (vec![1797], vec![1797]));
        let step = |all: &[f32]| all.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0f32, f32::max);
        let hum = heard(audio_args(&tl("video('hum.mov').reverse()"), 0., 48000, 1.));
        let tone = step(&hum[4800..91200]);
        for (scene, on, off) in [
            ("cat(V.trim(0.1, 1.1).reverse(), dissolve(0.5), color('#000').for(2))", 9600, 52800),
            ("cat(color('#000').for(1), dissolve(0.5), V.trim(0.9, 1.9).reverse())", 43200, 91200),
        ] {
            let all = heard(audio_args(&tl(&scene.replace('V', "video('hum.mov')")), 0., 48000, 1.));
            let loud = all.iter().map(|s| s.abs()).fold(0f32, f32::max);
            assert!(
                loud > 0.4 && step(&all[9600..91200]) <= tone * 1.05,
                "{scene}: {} {tone}",
                step(&all[9600..91200])
            );
            let quiet = if on > 9600 { &all[..on - 48] } else { &all[off + 48..] };
            assert!(quiet.iter().all(|s| s.abs() < 1e-3), "{scene}");
        }
    }

    // a rotated HEVC video, as phones record portrait, exports upright and at its turned size, cut, resized and graded:
    // the white top left quarter it was recorded with ends in the corner the rotation brings it to
    #[test]
    fn rotated_hevc_exports_upright() {
        let _tidy = TIDY.read();
        let dir = scratch("rotated");
        let quarter = "color=black:s=640x360:r=30:d=1,geq=lum='if(lt(X,320)*lt(Y,180),235,16)':cb=128:cr=128";
        film(
            &dir.join("flat.mp4"),
            quarter,
            &["-c:v", "hevc_videotoolbox", "-allow_sw", "1", "-tag:v", "hvc1"],
        );
        let same = "LUT_3D_SIZE 2\n0 0 0\n1 0 0\n0 1 0\n1 1 0\n0 0 1\n1 0 1\n0 1 1\n1 1 1\n";
        fs::write(dir.join("same.cube"), same).unwrap();
        let out = dir.join("out.mp4").to_string_lossy().to_string();
        for (turn, (w, h), want) in [
            ("90", (360, 640), [false, false, true, false]),
            ("180", (640, 360), [false, false, false, true]),
            ("270", (360, 640), [false, true, false, false]),
        ] {
            let copy = ["-v", "error", "-y", "-display_rotation", turn, "-i"];
            let made = status(
                ffmpeg()
                    .args(copy)
                    .arg(dir.join("flat.mp4"))
                    .args(["-c", "copy"])
                    .arg(dir.join(format!("{turn}.mov"))),
            );
            assert!(made.unwrap().success());
            for clip in [
                "cat(film.trim(0, 0.3), film.trim(0.6, 0.9))",
                "film.scale(0.98)",
                "film.inputLut('same.cube')",
            ] {
                let tl = script(
                    &dir,
                    &format!("settings({{ size: [{w}, {h}] }})\nconst film = video('{turn}.mov')\n{clip}"),
                );
                render(&tl, &out, &Opts::default(), |_| {}).unwrap();
                let told = origami_lang::output(origami_lang::ffprobe().args([
                    "-v",
                    "error",
                    "-select_streams",
                    "v:0",
                    "-show_entries",
                    "stream=width,height",
                    "-of",
                    "csv=p=0",
                    &out,
                ]));
                assert_eq!(
                    String::from_utf8_lossy(&told.unwrap().stdout).trim(),
                    format!("{w},{h}"),
                    "{turn} {clip}"
                );
                let px = grays(&out);
                let frames = (tl.duration * 30.).round() as usize;
                assert_eq!(px.len(), w * h * frames, "{turn} {clip}");
                for f in px.chunks(w * h) {
                    let lit = [(1, 1), (3, 1), (1, 3), (3, 3)].map(|(x, y)| f[h * y / 4 * w + w * x / 4] > 128);
                    assert_eq!(lit, want, "{turn} {clip}");
                }
            }
        }
    }

    // an image named like a%d.png shows that very file in the export, the preview and the thumbnail
    #[test]
    fn numbered_names_show_their_own_picture() {
        let _tidy = TIDY.read();
        let dir = scratch("numbered");
        film(&dir.join("w.png"), "color=white:s=16x16", &["-frames:v", "1"]);
        film(&dir.join("a1.png"), "color=black:s=8x8", &["-frames:v", "1"]);
        fs::rename(dir.join("w.png"), dir.join("a%d.png")).unwrap();
        let tl = script(&dir, "settings({ size: [16, 16] })\nimage('a%d.png').for(1)");
        let [src, out] = ["a%d.png", "out.mp4"].map(|f| dir.join(f).to_string_lossy().to_string());
        render(&tl, &out, &Opts::default(), |_| {}).unwrap();
        let made = grays(&out);
        let shown = Preview::default().frame(&tl, 0.5, (16, 16));
        let thumb = crate::thumb(&src, 0., 16, 16, false).unwrap();
        let white = [made[8 * 16 + 8], shown[(8 * 16 + 8) * 4], thumb[(8 * 16 + 8) * 4]].map(|v| v > 200);
        assert_eq!((tl.clips[0].w, white), (16, [true; 3]));
    }
}
