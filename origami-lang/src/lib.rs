mod disk;
mod error;
mod fonts;
mod grade;
mod ir;
mod kin;
mod picture;
mod sites;
mod tool;
mod trust;

use anyhow::{Context as _, Result, anyhow, bail};
use boa_engine::{
    Context, JsArgs, JsError, JsNativeError, JsResult, JsString, JsValue, JsVariant, NativeFunction, Source, js_string,
    object::builtins::JsArray,
    property::{Attribute, PropertyKey},
    script::Script,
    string::{CodePoint, JsStr},
};
use disk::slurp;
pub use disk::{load, save};
pub use error::Error;
pub use fonts::{face, fonts, lineage};
pub use grade::{Curves, Grade, Secondary, Vignette, Wheels};
pub use ir::{Bend, Clip, Dissolve, Fx, Joint, Kind, Part, Timeline, Used, Val, Veil};
pub use picture::picture;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
pub use sites::{methods, reads};
use std::{
    cell::{Cell, RefCell},
    collections::{BTreeMap, BTreeSet},
    env, fs,
    io::{self, Read, Seek, SeekFrom, Write},
    mem,
    os::unix::{
        ffi::OsStrExt,
        fs::MetadataExt,
        process::{CommandExt, ExitStatusExt},
    },
    panic,
    path::{Component, Path, PathBuf},
    pin::pin,
    process::{Child, ChildStdin, Command, Stdio},
    sync::{
        Arc, Mutex, OnceLock, PoisonError,
        atomic::{AtomicBool, Ordering::Relaxed},
        mpsc::{self, RecvTimeoutError},
    },
    task::{self, Poll, Waker},
    thread,
    time::{Duration, Instant, UNIX_EPOCH},
};
pub use tool::{NEEDS, Watch, ffmpeg, ffprobe, heavy, info, literal, lost, missing, output, plugin, prefer, start, status, stop, watch};
pub use trust::{UNTRUSTED, trusted};

#[derive(Default, Clone, PartialEq, Serialize, Deserialize)]
struct Media {
    size: u64,
    mtime: u64,
    sha: String,
    dur: f64,
    w: u32,
    h: u32,
    video: bool,
    audio: bool,
    native: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    late: Option<f64>,
}

type Lock = BTreeMap<String, Media>;

pub type Measure = fn(&[Clip], (f64, f64)) -> Vec<(f64, f64)>;

thread_local! {
    static ST: RefCell<(PathBuf, Lock, Lock, bool, Option<Measure>)> = RefCell::default();
    static FAIL: RefCell<Option<Error>> = RefCell::default();
    static READ: RefCell<Vec<Used>> = RefCell::default();
    static COLD: RefCell<(bool, Vec<(String, PathBuf)>, Lock)> = RefCell::default();
    static KEPT: RefCell<Vec<Vec<f32>>> = RefCell::default();
    static LINE: RefCell<u32> = RefCell::default();
    static TOLD: RefCell<(u32, Option<Instant>)> = RefCell::default();
}

pub fn find(dir: &Path, rel: &str) -> Option<PathBuf> {
    let home = std::env::var("HOME").unwrap_or_default();
    let path = match rel.strip_prefix("~/") {
        Some(rest) => Path::new(&home).join(rest),
        None => dir.join(rel),
    };
    if path.is_file() {
        return Some(path);
    }
    let named = |p: &PathBuf| p.is_file() && p.file_stem() == path.file_name();
    path.parent().into_iter().flat_map(inside).find(named)
}

fn inside(dir: &Path) -> impl Iterator<Item = PathBuf> + use<> {
    fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path())
}

fn cube(dir: &Path, name: &str) -> Option<PathBuf> {
    if name.contains('/') || Path::new(name).extension().is_some() {
        return find(dir, name);
    }
    let named = |p: &PathBuf, end| {
        let n = p.file_name().unwrap_or_default().to_string_lossy();
        n.starts_with("Adobe Premiere Pro ") && n.ends_with(end)
    };
    let apps = inside("/Applications".as_ref())
        .filter(|p| named(p, ""))
        .flat_map(|p| inside(&p))
        .filter(|p| named(p, ".app"));
    let file = format!("{name}.cube");
    let luts = apps.flat_map(|p| ["Creative", "Technical"].map(|f| p.join("Contents/Lumetri/LUTs").join(f)));
    [dir.to_path_buf()]
        .into_iter()
        .chain(luts)
        .map(|p| p.join(&file))
        .find(|p| p.is_file())
}

fn again(dir: &Path, name: &str, file: &Path) -> bool {
    let now = match file.extension() {
        Some(e) if e.eq_ignore_ascii_case("cube") => cube(dir, name),
        _ if fonts::kind(file).is_some() => face(dir, name).map(|f| f.0),
        _ => find(dir, name),
    };
    now.as_deref() == Some(file)
}

impl Timeline {
    pub fn found(&self, script: &Path) -> bool {
        let names: BTreeSet<_> = self.files.iter().map(|(_, file, name)| (name, file)).collect();
        let script = script.canonicalize().unwrap_or_default();
        script
            .parent()
            .is_some_and(|dir| names.iter().all(|(name, file)| again(dir, name, file)))
    }
}

pub const LIGHTS: usize = 8;

fn stat(path: &Path) -> Result<(u64, u64)> {
    let meta = fs::metadata(path)?;
    Ok((meta.len(), meta.modified()?.duration_since(UNIX_EPOCH)?.as_secs()))
}

fn png(path: &Path) -> Option<(u32, u32)> {
    if !path.extension().is_some_and(|e| e.eq_ignore_ascii_case("png")) || path.to_string_lossy().contains('%') {
        return None;
    }
    let mut file = io::BufReader::new(fs::File::open(path).ok()?);
    let (mut head, mut chunk) = ([0; 24], [0; 8]);
    file.read_exact(&mut head).ok()?;
    let size = (
        u32::from_be_bytes(head[16..20].try_into().ok()?),
        u32::from_be_bytes(head[20..24].try_into().ok()?),
    );
    if head[..16] != *b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR" || size.0 == 0 || size.1 == 0 {
        return None;
    }
    file.seek_relative(9).ok()?;
    loop {
        file.read_exact(&mut chunk).ok()?;
        match &chunk[4..] {
            b"IEND" => return Some(size),
            b"acTL" => return None,
            _ => file
                .seek_relative(u32::from_be_bytes(chunk[..4].try_into().ok()?) as i64 + 4)
                .ok()?,
        }
    }
}

fn busy() {
    BUSY.store(true, Relaxed);
    if SERVING.load(Relaxed) {
        let _ = send(&mut io::stdout().lock(), &[]);
    }
}

fn scan(path: &Path, prev: Option<&Media>, relock: bool, rel: &str) -> Result<Media> {
    let ((size, mtime), mut hash, mut file) = (stat(path)?, Sha256::new(), fs::File::open(path)?);
    busy();
    hash.update(size.to_le_bytes());
    for at in [0, size.saturating_sub(1 << 20)] {
        file.seek(SeekFrom::Start(at))?;
        io::copy(&mut (&file).take(1 << 20), &mut hash)?;
    }
    let sha = format!("{:x}", hash.finalize());
    if prev.is_some_and(|p| p.sha != sha) && !relock {
        bail!("{rel} changed since origami.lock (use --relock)");
    }
    if let Some((w, h)) = picture::size(path) {
        return Ok(Media {
            size,
            mtime,
            sha,
            w,
            h,
            video: true,
            native: true,
            ..Media::default()
        });
    }
    let named = literal(&path.to_string_lossy());
    let v: serde_json::Value = match png(path) {
        Some((w, h)) => serde_json::json!({ "streams": [{ "codec_type": "video", "width": w, "height": h }] }),
        None => serde_json::from_slice(
            &output(
                ffprobe()
                    .args(["-v", "error", "-of", "json", "-show_entries"])
                    .arg("format=duration,start_time:stream=codec_type,codec_name,width,height,start_time:stream_side_data=rotation:stream_disposition=default,attached_pic")
                    .args(named)
                    .arg(path),
            )?
            .stdout,
        )?,
    };
    let mut streams = v["streams"].as_array().cloned().unwrap_or_default();
    streams.retain(|s| s["disposition"]["attached_pic"] != 1);
    let has = |t| streams.iter().any(|s| s["codec_type"] == t);
    let kind = if has("video") { "video" } else { "audio" };
    let same: Vec<_> = streams.iter().filter(|s| s["codec_type"] == kind).collect();
    let track = same.iter().position(|s| s["disposition"]["default"] == 1).unwrap_or(0);
    let main = same.get(track).copied();
    let dim = |k| main.and_then(|s| s[k].as_u64()).unwrap_or(0) as u32;
    let sides = main.iter().flat_map(|s| s["side_data_list"].as_array().into_iter().flatten());
    let turn = sides.filter_map(|d| d["rotation"].as_f64()).any(|r| r.abs() % 180. == 90.);
    let secs = |v: &serde_json::Value| v.as_str().and_then(|d| d.parse::<f64>().ok()).unwrap_or(0.);
    let late = main
        .filter(|_| kind == "video")
        .map_or(0., |s| secs(&s["start_time"]) - secs(&v["format"]["start_time"]));
    let dur = (secs(&v["format"]["duration"]) - if late > 0.025 { late } else { 0. }).max(0.);
    if let Some(s) = main {
        let (map, frames) = (format!("0:{}:{track}", &kind[..1]), format!("-frames:{}", &kind[..1]));
        let tail = ["-map", &map, &frames, "1", "-f", "null", "-"];
        let seen = output(ffmpeg().args(["-v", "error"]).args(named).arg("-i").arg(path).args(tail))?;
        if !seen.status.success() {
            let what = match (kind, dur <= 0.04) {
                ("video", true) => "picture",
                ("video", false) => "video",
                _ => "sound",
            };
            let name = match what {
                "picture" => path.extension().and_then(|e| e.to_str()),
                _ => s["codec_name"].as_str(),
            };
            bail!("{}", unread(name, what, &String::from_utf8_lossy(&seen.stderr)));
        }
    }
    Ok(Media {
        size,
        mtime,
        sha,
        dur,
        w: dim(if turn { "height" } else { "width" }),
        h: dim(if turn { "width" } else { "height" }),
        video: has("video"),
        audio: has("audio"),
        native: false,
        late: Some(late),
    })
}

fn unread(name: Option<&str>, what: &str, said: &str) -> String {
    let name = name.map_or("unrecognised".into(), str::to_uppercase);
    match what {
        _ if !said.contains("no decoder found") => format!("this {name} {what} cannot be read: the file may be damaged"),
        "picture" => format!("{name} pictures are not supported: export it as PNG first"),
        "video" => format!("this is {name} video, which Origami cannot read: convert it to H.264, HEVC or ProRes first"),
        _ => format!("this is {name} sound, which Origami cannot read: convert it to WAV, MP3 or AAC first"),
    }
}

fn media(path: &Path, old: &Lock, new: &mut Lock, relock: bool, rel: &str) -> Result<String> {
    if !new.contains_key(rel) {
        tool::playable(path)?;
    }
    let (size, mtime) = stat(path)?;
    let same = |m: &Media| m.size == size && m.mtime == mtime;
    let timed = |m: &Media| m.late.is_some() || !m.video || m.dur <= 0.04;
    let m = match old.get(rel) {
        Some(m) if same(m) && timed(m) => m.clone(),
        prev => {
            let known = COLD.with_borrow_mut(|(first, missed, probed)| match first {
                true => {
                    missed.push((rel.into(), path.into()));
                    Some(Media {
                        size,
                        mtime,
                        video: true,
                        audio: true,
                        ..Media::default()
                    })
                }
                false => probed.get(rel).filter(|m| same(m)).cloned(),
            });
            known.map_or_else(|| scan(path, prev, relock, rel), Ok)?
        }
    };
    new.insert(rel.into(), m.clone());
    Ok(
        serde_json::json!({ "path": path, "dur": m.dur, "w": m.w, "h": m.h, "video": m.video, "audio": m.audio, "native": m.native })
            .to_string(),
    )
}

fn arg(args: &[JsValue], i: usize, cx: &mut Context) -> JsResult<String> {
    Ok(args.get_or_undefined(i).to_string(cx)?.to_std_string_escaped())
}

fn host(
    args: &[JsValue],
    cx: &mut Context,
    name: &str,
    find: impl Fn(&Path, &str) -> Option<PathBuf>,
    f: impl FnOnce(&str, &Path) -> Result<String>,
) -> JsResult<JsValue> {
    let path = arg(args, 0, cx)?;
    let call = args
        .get(1)
        .and_then(JsValue::as_string)
        .map_or(name.into(), |c| c.to_std_string_escaped());
    let line = args.get(2).and_then(JsValue::as_number).unwrap_or(0.) as u32;
    if kin::kid() {
        return Err(JsNativeError::error().into());
    }
    let out = match ST.with_borrow(|st| find(&st.0, &path)) {
        Some(file) => {
            READ.with_borrow_mut(|r| r.push((line, file.clone(), path.clone())));
            reading(&file, || f(&path, &file)).map_err(|e| anyhow!("line {line}: {call}(\"{path}\"): {e}"))
        }
        None => {
            let near = Some(&path)
                .filter(|p| call == "font" && fonts::bare(p))
                .and_then(|p| fonts::close(p));
            Err(Error::Missing { call, path, line, near }.into())
        }
    };
    let fail = |e: anyhow::Error| {
        let message = e.to_string();
        let message = message.strip_prefix("line 0: ").unwrap_or(&message).to_string();
        FAIL.set(e.downcast().ok().filter(|_| line > 0));
        JsNativeError::error().with_message(message)
    };
    Ok(JsString::from(out.map_err(fail)?).into())
}

fn probe(_: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    host(args, cx, "__probe", find, |rel, path| {
        ST.with_borrow_mut(|(_, old, new, relock, _)| media(path, old, new, *relock, rel))
    })
}

fn read(_: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    host(args, cx, "__read", find, |_, path| {
        let text = Some(
            decoded(slurp(path)?)?
                .replace("\r\r\n", "\n")
                .replace("\r\n", "\n")
                .replace('\r', "\n"),
        )
        .filter(|t| t.lines().count() <= 1 << 18)
        .ok_or_else(|| anyhow!("the file has over {} lines", 1 << 18))?;
        Ok(serde_json::to_string(&cues(&text))?)
    })
}

fn decoded(raw: Vec<u8>) -> Result<String> {
    let wide = |two: fn([u8; 2]) -> u16| {
        raw[2..]
            .chunks(2)
            .map(|c| two([c[0], c.get(1).copied().unwrap_or(0)]))
            .collect::<Vec<_>>()
    };
    let text = match raw[..] {
        [0xff, 0xfe, ..] => String::from_utf16(&wide(u16::from_le_bytes)).ok(),
        [0xfe, 0xff, ..] => String::from_utf16(&wide(u16::from_be_bytes)).ok(),
        _ => String::from_utf8(raw).ok(),
    };
    text.ok_or_else(|| anyhow!("the file is not saved as UTF-8 text: open it in a text editor and save it as UTF-8"))
}

fn cues(text: &str) -> Vec<(usize, &str, &str, String)> {
    let text = text.trim_start_matches('\u{feff}');
    let (lines, web) = (text.split('\n').collect::<Vec<_>>(), text.starts_with("WEBVTT"));
    let blank = |i: usize| lines[i].trim().is_empty();
    let clock = |t: &str| t.contains(':') && t.bytes().all(|b| b.is_ascii_digit() || b":.,".contains(&b));
    let exact = |t: &str| clock(t) && t.contains(['.', ',']);
    let mut found: Vec<(usize, usize, bool, &str, &str)> = vec![];
    for (i, line) in lines.iter().enumerate() {
        let bare = found.last().is_some_and(|c| c.1 + 2 == i && !c.2);
        let above = i > 0 && !bare && !blank(i - 1) && found.last().is_none_or(|c| c.1 + 1 < i);
        let titled = above && (i == 1 || blank(i - 2));
        let counted = titled || above && lines[i - 1].trim().parse::<u64>().is_ok();
        let head = i - usize::from(counted);
        let fresh = head == 0 || blank(head - 1);
        let followed = i + 1 < lines.len() && !blank(i + 1);
        let numbered = counted && lines[i - 1].trim().parse::<u64>().is_ok();
        let (a, z) = line.split_once("-->").unwrap_or_default();
        let (a, z) = (a.trim(), z.split_whitespace().next().unwrap_or_default());
        let named = followed && (found.is_empty() || fresh && (numbered || !titled && a.starts_with(|c: char| c.is_ascii_digit())));
        let timed = clock(a) && clock(z) && (fresh || exact(a));
        if !a.is_empty() && !z.is_empty() && !a.contains(char::is_whitespace) && (named || timed) {
            found.push((head, i, counted, a, z));
        } else if fresh {
            let told: String = line.split_whitespace().collect();
            let parts = told.split(['-', '\u{2013}', '\u{2014}', '>', '\u{2192}']).filter(|p| !p.is_empty());
            let parts: Vec<&str> = parts.take(3).collect();
            if parts.len() == 2 && parts.iter().all(|p| exact(p)) {
                found.push((head, i, counted, line.trim(), ""));
            }
        }
    }
    let ends = found.iter().skip(1).map(|c| c.0).chain([lines.len()]);
    let words = found.iter().zip(ends).map(|(&(_, i, _, a, z), end)| {
        let end = (i + 1..end).find(|&j| web && blank(j)).unwrap_or(end);
        (i + 1, a, z, lines[i + 1..end].join("\n").trim().to_string())
    });
    words.filter(|c| !c.3.is_empty()).collect()
}

fn model(_: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let (fps, animation) = (arg(args, 3, cx)?, arg(args, 4, cx)?);
    host(args, cx, "__model", find, |_, path| {
        BUSY.store(true, Relaxed);
        tool::info(path, &fps, &animation)
    })
}

fn file(_: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    host(args, cx, "__file", find, |_, path| Ok(path.to_string_lossy().into()))
}

pub type Table = (usize, bool, Vec<[f32; 3]>);

fn decimal(word: &[u8]) -> Option<f32> {
    let (neg, digits) = word.strip_prefix(b"-").map_or((false, word), |d| (true, d));
    let (mut m, mut tail, mut dot) = (0u32, 0, false);
    for &b in digits {
        match b {
            b'0'..=b'9' if m < 1 << 20 && tail < 10 => (m, tail) = (m * 10 + u32::from(b - b'0'), tail + usize::from(dot)),
            b'.' if !dot => dot = true,
            _ => return None,
        }
    }
    let v = m as f32 / [1., 1e1, 1e2, 1e3, 1e4, 1e5, 1e6, 1e7, 1e8, 1e9, 1e10][tail];
    (digits.len() > usize::from(dot)).then_some(if neg { -v } else { v })
}

fn row(line: &str) -> Option<[f32; 3]> {
    let mut words = line
        .as_bytes()
        .split(|b| *b == b' ' || *b == b'\t')
        .filter(|w| !w.is_empty())
        .map(decimal);
    let row = [words.next()??, words.next()??, words.next()??];
    words.next().is_none().then_some(row)
}

pub fn table(text: &str) -> Option<Table> {
    let (mut n, mut cube, mut t) = (0, true, vec![]);
    for line in text.lines().map(str::trim) {
        if let Some(row) = row(line) {
            t.push(row);
            continue;
        }
        let mut words = line.split_whitespace();
        let (Some(head), rest) = (words.next(), words.flat_map(str::parse::<f32>).collect::<Vec<_>>()) else {
            continue;
        };
        match (head, &rest[..]) {
            ("LUT_3D_SIZE", [size]) => n = *size as usize,
            ("LUT_1D_SIZE", [size]) => (n, cube) = (*size as usize, false),
            ("DOMAIN_MIN", lo) if lo != [0.; 3] => return None,
            ("DOMAIN_MAX", hi) if hi != [1.; 3] => return None,
            (r, [g, b]) => t.extend(r.parse().ok().map(|r| [r, *g, *b])),
            _ => {}
        }
    }
    (n > 1 && Some(t.len()) == if cube { n.checked_pow(3) } else { Some(n) }).then_some((n, cube, t))
}

static TABLES: Mutex<BTreeMap<PathBuf, (u64, i64, i64)>> = Mutex::new(BTreeMap::new());

fn lut(_: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    host(args, cx, "__lut", cube, |_, path| {
        let m = fs::metadata(path)?;
        let stamp = (m.len(), m.mtime(), m.mtime_nsec());
        let mut whole = TABLES.lock().unwrap_or_else(PoisonError::into_inner);
        if whole.get(path) != Some(&stamp) {
            table(&load(path)?).ok_or_else(|| anyhow!("not a .cube file with a 0 to 1 domain"))?;
            whole.insert(path.into(), stamp);
        }
        Ok(path.to_string_lossy().into())
    })
}

fn font(_: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let at = Cell::new(0);
    let face = |dir: &Path, name: &str| {
        let (path, face) = fonts::face(dir, name)?;
        at.set(face);
        Some(path)
    };
    host(args, cx, "__font", face, |_, path| {
        let path = path.to_string_lossy();
        Ok(match at.get() {
            0 => path.into(),
            n => format!("{path}\0{n}"),
        })
    })
}

fn extent(_: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let text = arg(args, 0, cx)?;
    let num = |i: usize| args.get(i).and_then(JsValue::as_number).unwrap_or(0.);
    let clip: Clip = serde_json::from_str(&text).map_err(|_| {
        let v: serde_json::Value = serde_json::from_str(&text).unwrap_or_default();
        JsNativeError::error().with_message(match (v["line"].as_u64(), v["label"].as_str()) {
            (Some(n), Some(l)) => format!("line {n}: {l} has a value out of range"),
            _ => "__measure takes a clip written by Origami".into(),
        })
    })?;
    let read = |f: &str| READ.with_borrow(|r| r.iter().any(|(_, p, _)| p.as_os_str() == f));
    if let Some(e) = stray(&clip, read).or_else(|| long(&clip)) {
        return Err(JsNativeError::error().with_message(e).into());
    }
    let (w, h) = ST.with_borrow(|st| st.4).map_or((0., 0.), |f| f(&[clip], (num(1), num(2)))[0]);
    Ok(if num(3) == 0. { w } else { h }.into())
}

fn stray(c: &Clip, opened: impl Fn(&str) -> bool) -> Option<String> {
    let media = matches!(c.kind, Kind::Video | Kind::Sound | Kind::Image | Kind::Model).then_some(&c.src);
    let looks = c.grade.iter().flat_map(|g| g.input_lut.iter().chain(g.look.iter().map(|l| &l.0)));
    let f = media
        .into_iter()
        .chain([&c.font, &c.light])
        .chain(looks)
        .find(|f| !f.is_empty() && !opened(f.as_str()))?;
    Some(format!(
        "line {}: {} uses {f}, a file the script did not open with video, sound, image, model, font or look",
        c.line,
        c.name()
    ))
}

fn long(c: &Clip) -> Option<String> {
    let over = |s: &str| s.chars().nth(10000).is_some();
    (over(&c.label) || c.kind == Kind::Text && over(&c.src))
        .then(|| format!("line {}: {} is over 10000 characters: shorten it", c.line, c.name()))
}

fn assigns(_: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let src = arg(args, 0, cx)?;
    let rows: Vec<JsValue> = src
        .split('\n')
        .enumerate()
        .filter(|(_, s)| s.contains('='))
        .map(|(i, s)| JsArray::from_iter([JsValue::from(i as u32 + 1), JsString::from(s).into()], cx).into())
        .collect();
    Ok(JsArray::from_iter(rows, cx).into())
}

fn used(_: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let (line, col) = (args.get_or_undefined(2).to_u32(cx)?, args.get_or_undefined(3).to_u32(cx)?);
    let at = (line > 0 && col > 0).then(|| boa_engine::ast::Position::new(line, col));
    Ok(sites::used(&arg(args, 0, cx)?, &arg(args, 1, cx)?, at).into())
}

fn word(c: char) -> bool {
    c == '_' || c == '$' || c.is_alphanumeric()
}

fn declared(before: &str) -> bool {
    let head = before.trim_end_matches([' ', '\t', '*']);
    before.ends_with(word) || head.strip_suffix("function").is_some_and(|s| !s.ends_with(word))
}

fn bound(src: &str, name: &str) -> bool {
    src.match_indices(name).any(|(i, _)| {
        let (before, after) = (&src[..i], &src[i + name.len()..]);
        let dot = before.trim_end().ends_with('.') && !before.trim_end().ends_with("...");
        let next = after.trim_start();
        !before.ends_with(word)
            && !after.starts_with(word)
            && !dot
            && !next.starts_with(':')
            && (!next.starts_with('(') || declared(before))
    })
}

fn method(rest: &str) -> bool {
    let (mut depth, mut quote) = (0, None);
    for (j, c) in rest.match_indices(['(', ')', '\n', '"', '\'', '`']) {
        match (quote, c) {
            (_, "\n") => quote = quote.filter(|q| *q == "`"),
            (Some(q), _) if q == c && !rest[..j].ends_with('\\') => quote = None,
            (None, "\"" | "'" | "`") => quote = Some(c),
            (None, "(") => depth += 1,
            (None, ")") if depth == 1 => return rest[j + 1..].trim_start_matches([' ', '\t']).starts_with('{'),
            (None, ")") => depth -= 1,
            _ => {}
        }
    }
    false
}

fn tag(_: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let mut text = |i| arg(args, i, cx);
    let (src, made, bare, called) = (text(0)?, text(1)?, text(2)?, text(3)?);
    let (mut out, mut line, mut row, mut from, mut quote, mut own) = (String::new(), 1, 0, 0, None, BTreeMap::new());
    for (i, c) in src.match_indices(['(', '\n', '"', '\'', '`']) {
        match (quote, c) {
            (_, "\n") => (line, row, quote) = (line + 1, i + 1, quote.filter(|q| *q == "`")),
            (Some(q), _) if q == c && !src[..i].ends_with('\\') => quote = None,
            (None, "\"" | "'" | "`") => quote = Some(c),
            _ => {}
        }
        if quote.is_some() || c != "(" {
            continue;
        }
        let end = src[..i].trim_end().len();
        let at = src[..end].trim_end_matches(|c: char| c.is_ascii_alphanumeric() || c == '_').len();
        let (name, on) = (&src[at..end], src[..at].ends_with('.') && !src[..at].ends_with("..."));
        let known = |l: &String| l.split(' ').any(|n| n == name);
        if on && known(&called) && !src[..at].strip_suffix("super.").is_some_and(|s| !s.ends_with(word)) {
            out += &src[from..at];
            out += &format!("__m({line},\"{name}\",{}", &src[end..i]);
            from = i + 1;
        } else if !on && (known(&made) || known(&bare)) && !declared(&src[..at]) && !method(&src[i..]) {
            let col = src[row..at].chars().count() + 1;
            if *own.entry(name).or_insert_with(|| bound(&src, name)) {
                out += &src[from..at];
                out += &format!("__at({name}, \"{line}:{col}\"){}", &src[end..i]);
            } else {
                out += &src[from..i];
                out += &format!("[\"{line}:{col}\"]");
            }
            from = i;
        }
    }
    Ok(JsString::from(out + &src[from..]).into())
}

fn list(v: &JsValue) -> Option<JsArray> {
    v.as_object().and_then(|o| JsArray::from_object(o).ok())
}

fn pairs(keys: &JsValue, d: f64, cx: &mut Context) -> JsResult<Option<Vec<(f64, f64, JsValue)>>> {
    let Some(all) = list(keys) else {
        return Ok(None);
    };
    let pair = |j, cx: &mut Context| {
        let Some(p) = list(&all.get(j, cx)?) else {
            return Ok(None);
        };
        let (s, v, e) = (p.get(0, cx)?, p.get(1, cx)?, p.get(2, cx)?);
        let share = s.as_string().map(|s| s.to_std_string_escaped()).and_then(|s| {
            let part = |c: char| c.is_ascii_digit() || c == '.';
            let body = s.strip_suffix('%').filter(|b| !b.is_empty() && b.chars().all(part))?;
            let lead = body.match_indices('.').nth(1).map_or(body, |(i, _)| &body[..i]);
            Some(lead.parse().unwrap_or(f64::NAN) / 100. * d)
        });
        let whole = |v: &JsValue| v.as_number().filter(|v| v.is_finite());
        let t = whole(&s).map(|s| if s < 0. { d + s } else { s }).or(share);
        Ok(t.zip(whole(&v)).map(|(t, v)| (t, v, e)))
    };
    (0..all.length(cx)?).map(|j| pair(j, cx)).collect()
}

fn plain(_: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let keys = pairs(args.get_or_undefined(0), 0., cx)?;
    Ok(keys.is_some_and(|k| k.iter().all(|k| k.2.is_undefined())).into())
}

fn dots(_: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let Some(all) = list(args.get_or_undefined(0)) else {
        return Ok(false.into());
    };
    let mut fine = true;
    for j in 0..all.length(cx)? {
        let Some(p) = list(&all.get(j, cx)?) else {
            return Ok(false.into());
        };
        let whole = |v: JsValue| v.as_number().is_some_and(f64::is_finite);
        fine &= p.length(cx)? == 2 && whole(p.get(0, cx)?) && whole(p.get(1, cx)?);
    }
    Ok(fine.into())
}

const EASES: [&str; 9] = [
    "linear",
    "step",
    "slowIn",
    "slowOut",
    "slowInSlowOut",
    "smooth",
    "springOut",
    "overshootOut",
    "bounceOut",
];

fn pow(x: f64, n: f64) -> f64 {
    x.powf(std::hint::black_box(n))
}

fn curve([x1, y1, x2, y2]: [f64; 4], x: f64) -> f64 {
    let at = |p: f64, q: f64, s: f64| 3. * p * s * pow(1. - s, 2.) + 3. * q * s * s * (1. - s) + pow(s, 3.);
    let (mut lo, mut hi) = (0., 1.);
    for _ in 0..24 {
        let mid = (lo + hi) / 2.;
        if at(x1, x2, mid) < x { lo = mid } else { hi = mid }
    }
    at(y1, y2, (lo + hi) / 2.)
}

fn bezier(_: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let mut num = |i: usize| args.get_or_undefined(i).to_number(cx);
    Ok(curve([num(0)?, num(1)?, num(2)?, num(3)?], num(4)?).into())
}

fn ease(e: usize, x: f64) -> f64 {
    let out = |x: f64| 1. - pow(1. - x, 3.);
    match e {
        1 => 0.,
        2 => pow(x, 3.),
        3 => out(x),
        4 if x < 0.5 => 4. * pow(x, 3.),
        4 => out(2. * x - 1.) / 2. + 0.5,
        5 => x * x * (3. - 2. * x),
        6 => 1. - (-6. * x).exp() * (4.5 * std::f64::consts::PI * x).cos(),
        7 => 1. + 2.70158 * pow(x - 1., 3.) + 1.70158 * pow(x - 1., 2.),
        8 => {
            let (c, b) = match x {
                _ if x < 1. / 2.75 => (0., 0.),
                _ if x < 2. / 2.75 => (1.5, 0.75),
                _ if x < 2.5 / 2.75 => (2.25, 0.9375),
                _ => (2.625, 0.984375),
            };
            7.5625 * pow(x - c / 2.75, 2.) + b
        }
        _ => x,
    }
}

fn ramp(_: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let mut num = |i: usize| args.get_or_undefined(i).to_number(cx);
    let (d, n, fps, mut i) = (num(1)?, num(2)?, num(3)?, 0);
    let Some(keys) = pairs(args.get_or_undefined(0), d, cx)?.filter(|k| !k.is_empty()) else {
        return Ok(JsValue::undefined());
    };
    let (t, v): (Vec<f64>, Vec<f64>) = keys.iter().map(|k| (k.0, k.1)).unzip();
    let mut bends = vec![None; keys.len()];
    if let Some(all) = list(args.get_or_undefined(5)) {
        for (j, bend) in bends.iter_mut().enumerate().skip(1) {
            if let Some(p) = list(&all.get(j, cx)?) {
                let mut num = |i: usize| p.get(i, cx)?.to_number(cx);
                *bend = Some([num(0)?, num(1)?, num(2)?, num(3)?]);
            }
        }
    }
    let named = |(j, k): (usize, &(f64, f64, JsValue))| match k.2.as_string() {
        _ if j == 0 || k.2.is_undefined() => Some(0),
        Some(s) => EASES.iter().position(|n| s == *n),
        None => bends[j].map(|_| EASES.len()),
    };
    let Some(e) = keys.iter().enumerate().map(named).collect::<Option<Vec<usize>>>() else {
        return Ok(JsValue::undefined());
    };
    let linear = e.iter().all(|e| *e == 0);
    if !linear && !t.is_sorted() {
        return Ok(JsValue::undefined());
    }
    let lean = |j: usize| match j > 0 && e[j] == 5 && e.get(j + 1) == Some(&5) {
        true => (v[j + 1] - v[j - 1]) / (t[j + 1] - t[j - 1]),
        false => 0.,
    };
    let lag = match list(args.get_or_undefined(4)) {
        Some(l) => (0..l.length(cx)?)
            .map(|j| l.get(j, cx)?.to_number(cx))
            .collect::<JsResult<Vec<f64>>>()?,
        None => vec![],
    };
    let at = |f: usize| {
        let x = lag.iter().fold(f as f64 / fps, |x, s| x - s);
        while i < t.len() && !(x < t[i]) {
            i += 1;
        }
        JsValue::from(match i {
            0 => v[0],
            i if i == t.len() => v[i - 1],
            i if linear => v[i - 1] + (v[i] - v[i - 1]) * ((x - t[i - 1]) / (t[i] - t[i - 1])),
            i => {
                let (h, s) = (t[i] - t[i - 1], (x - t[i - 1]) / (t[i] - t[i - 1]));
                let glide = match e[i] {
                    5 => h * (lean(i - 1) * (pow(s, 3.) - 2. * s * s + s) + lean(i) * (pow(s, 3.) - s * s)),
                    _ => 0.,
                };
                v[i - 1] + (v[i] - v[i - 1]) * bends[i].map_or_else(|| ease(e[i], s), |b| curve(b, s)) + glide
            }
        })
    };
    Ok(JsArray::from_iter((0..(n as usize).min(1 << 25)).map(at).collect::<Vec<_>>(), cx).into())
}

fn single(v: f64) -> f32 {
    let (f, near) = ((v + 0.) as f32, |k: f64| (v * k) as f32);
    if near(1. + 1e-15) == f && near(1. - 1e-15) == f {
        return f;
    }
    let text = if v.abs() < 1e21 { format!("{v}") } else { format!("{v:e}") };
    serde_json::from_str(&text).unwrap_or(f)
}

const MANY: usize = if cfg!(test) { 1 << 16 } else { 1 << 20 };

fn keep(_: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let arg = args.get_or_undefined(0);
    let run = match arg.as_number() {
        Some(i) => match KEPT.with_borrow(|k| k.get(i as usize).cloned()) {
            Some(run) => run,
            None => return Ok(JsValue::undefined()),
        },
        None => {
            let Some(all) = list(arg) else {
                return Ok(JsValue::undefined());
            };
            let mut s = vec![];
            for j in 0..all.length(cx)? {
                match all.get(j, cx)?.as_number().filter(|v| v.is_finite()) {
                    Some(v) => s.push(v),
                    None => return Ok(JsValue::undefined()),
                }
            }
            if s.iter().all(|v| *v == s[0]) {
                return Ok(false.into());
            }
            s.into_iter().map(single).collect()
        }
    };
    if KEPT.with_borrow(Vec::len) >= MANY {
        return Err(JsNativeError::error()
            .with_message(format!("the script has over {MANY} animated values"))
            .into());
    }
    Ok(KEPT
        .with_borrow_mut(|k| {
            k.push(run);
            k.len() - 1
        })
        .into())
}

fn leaps(_: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let odd = KEPT.with_borrow(|k| {
        let Some(s) = args.get_or_undefined(0).as_number().and_then(|i| k.get(i as usize)) else {
            return vec![];
        };
        let d: Vec<f32> = s.windows(2).map(|w| w[1] - w[0]).collect();
        let unlike = |i: usize, near: Option<&f32>| near.is_none_or(|n| d[i] * n <= 0. || d[i].abs() > 2. * n.abs());
        let alone = |i: &usize| d[*i] != 0. && unlike(*i, i.checked_sub(1).map(|j| &d[j])) && unlike(*i, d.get(i + 1));
        let odd: Vec<JsValue> = (0..d.len()).filter(alone).map(JsValue::from).collect();
        if odd.len() * 4 > d.len() { vec![] } else { odd }
    });
    Ok(JsArray::from_iter(odd, cx).into())
}

type Job = Box<dyn FnOnce(&mut Context) + Send>;

static VM: Mutex<Option<mpsc::Sender<Job>>> = Mutex::new(None);
static BUSY: AtomicBool = AtomicBool::new(false);
const LIMIT: Duration = Duration::from_secs(if cfg!(test) { 2 } else { 10 });
const LOOPS: u64 = if cfg!(test) { 10_000_000 } else { 100_000_000 };

fn spawn() -> mpsc::Sender<Job> {
    let (jobs, queue) = mpsc::channel::<Job>();
    let queue = Arc::new(Mutex::new(queue));
    for _ in 0..2 {
        let queue = queue.clone();
        let work = move || loop {
            let mut cx = boot();
            let Ok(job) = queue.lock().unwrap().recv() else { break };
            job(&mut cx);
        };
        thread::Builder::new().stack_size(256 << 20).spawn(work).unwrap();
    }
    jobs
}

fn js(e: JsError) -> anyhow::Error {
    anyhow!("{e}")
}

fn timed(cx: &mut Context, code: &str) -> Result<JsResult<JsValue>> {
    let from = Instant::now();
    let script = match Script::parse(Source::from_reader(code.as_bytes(), Some("script".as_ref())), None, cx) {
        Ok(script) => script,
        Err(e) => return Ok(Err(e)),
    };
    let (mut run, mut poll) = (
        pin!(script.evaluate_async_with_budget(cx, 1 << 16)),
        task::Context::from_waker(Waker::noop()),
    );
    loop {
        match run.as_mut().poll(&mut poll) {
            Poll::Ready(v) => return Ok(v),
            Poll::Pending if from.elapsed() > LIMIT && !BUSY.swap(false, Relaxed) => {
                bail!("script took too long: stopped after {} seconds", LIMIT.as_secs())
            }
            Poll::Pending => {}
        }
    }
}

fn tell(line: u32) {
    if SERVING.load(Relaxed) && !kin::kid() {
        let _ = send(&mut io::stdout().lock(), &[&[2][..], &line.to_le_bytes()].concat());
    }
}

fn sampled(_: &JsValue, args: &[JsValue], _: &mut Context) -> JsResult<JsValue> {
    let line = args.get_or_undefined(0).as_number().unwrap_or(0.) as u32;
    let (told, at) = TOLD.with_borrow(|t| *t);
    let soon = at.is_some_and(|at| at.elapsed() < Duration::from_millis(250));
    if line != told && !(soon && told == 0) {
        TOLD.set(if soon { (0, at) } else { (line, Some(Instant::now())) });
        tell(if soon { 0 } else { line });
    }
    Ok(JsValue::undefined())
}

fn json(_: &JsValue, args: &[JsValue], cx: &mut Context) -> JsResult<JsValue> {
    let mut out = String::new();
    Ok(match put(&mut out, args.get_or_undefined(0), 0, cx)? {
        Some(true) => JsString::from(out).into(),
        _ => JsValue::undefined(),
    })
}

fn quote(out: &mut String, s: JsStr) {
    out.push('"');
    for c in s.code_points() {
        match c {
            CodePoint::Unicode(c @ ('"' | '\\')) => {
                out.push('\\');
                out.push(c);
            }
            CodePoint::Unicode('\u{8}') => out.push_str("\\b"),
            CodePoint::Unicode('\t') => out.push_str("\\t"),
            CodePoint::Unicode('\n') => out.push_str("\\n"),
            CodePoint::Unicode('\u{c}') => out.push_str("\\f"),
            CodePoint::Unicode('\r') => out.push_str("\\r"),
            CodePoint::Unicode(c) if c >= ' ' => out.push(c),
            c => out.push_str(&format!("\\u{:04x}", c.as_u32())),
        }
    }
    out.push('"');
}

fn put(out: &mut String, v: &JsValue, depth: u32, cx: &mut Context) -> JsResult<Option<bool>> {
    if let Some(o) = v.as_object()
        && o.get(js_string!("toJSON"), cx)?.is_callable()
    {
        return Ok(None);
    }
    match v.variant() {
        JsVariant::Undefined | JsVariant::Symbol(_) => return Ok(Some(false)),
        JsVariant::Null => out.push_str("null"),
        JsVariant::Boolean(b) => out.push_str(if b { "true" } else { "false" }),
        JsVariant::Float64(x) if !x.is_finite() => out.push_str("null"),
        JsVariant::Integer32(_) | JsVariant::Float64(_) => out.push_str(&v.to_string(cx)?.to_std_string_escaped()),
        JsVariant::String(s) => quote(out, s.as_str()),
        JsVariant::Object(o) if o.is_callable() => return Ok(Some(false)),
        JsVariant::Object(o) if depth < 64 && o.is_array() => {
            out.push('[');
            for i in 0..JsArray::from_object(o.clone())?.length(cx)? {
                if i > 0 {
                    out.push(',');
                }
                match put(out, &o.get(i, cx)?, depth + 1, cx)? {
                    None => return Ok(None),
                    Some(false) => out.push_str("null"),
                    Some(true) => {}
                }
            }
            out.push(']');
        }
        JsVariant::Object(o) if depth < 64 && o.is_ordinary() => {
            out.push('{');
            for key in o.own_property_keys(cx)? {
                let held = o.borrow().properties().get(&key);
                let Some(held) = held.filter(|h| h.enumerable() == Some(true)) else {
                    continue;
                };
                let Some(e) = held.value().cloned() else {
                    return Ok(None);
                };
                let mark = out.len();
                if !out.ends_with('{') {
                    out.push(',');
                }
                match &key {
                    PropertyKey::String(s) => quote(out, s.as_str()),
                    PropertyKey::Index(i) => out.push_str(&format!("\"{}\"", i.get())),
                    PropertyKey::Symbol(_) => {
                        out.truncate(mark);
                        continue;
                    }
                }
                out.push(':');
                match put(out, &e, depth + 1, cx)? {
                    None => return Ok(None),
                    Some(false) => out.truncate(mark),
                    Some(true) => {}
                }
            }
            out.push('}');
        }
        _ => return Ok(None),
    }
    Ok(Some(true))
}

fn boot() -> Context {
    let mut cx = Context::default();
    cx.runtime_limits_mut().set_loop_iteration_limit(LOOPS);
    cx.runtime_limits_mut().set_stack_size_limit(1 << 21);
    for (name, f) in [
        (
            js_string!("__probe"),
            probe as fn(&JsValue, &[JsValue], &mut Context) -> JsResult<JsValue>,
        ),
        (js_string!("__read"), read),
        (js_string!("__file"), file),
        (js_string!("__model"), model),
        (js_string!("__lut"), lut),
        (js_string!("__font"), font),
        (js_string!("__measure"), extent),
        (js_string!("__assigns"), assigns),
        (js_string!("__tag"), tag),
        (js_string!("__used"), used),
        (js_string!("__plain"), plain),
        (js_string!("__dots"), dots),
        (js_string!("__ramp"), ramp),
        (js_string!("__bezier"), bezier),
        (js_string!("__keep"), keep),
        (js_string!("__leaps"), leaps),
        (js_string!("__json"), json),
        (js_string!("__sampling"), sampled),
        (js_string!("__claim"), kin::claim),
        (js_string!("__give"), kin::give),
        (js_string!("__take"), kin::take),
        (js_string!("__split"), kin::split),
    ] {
        cx.register_global_builtin_callable(name, 1, NativeFunction::from_fn_ptr(f))
            .unwrap();
    }
    cx.eval(Source::from_bytes(include_str!("prelude.js"))).unwrap();
    cx
}

const HELP: &str = "--origami-evaluate";
const FACE: &str = "--origami-font";
const HEAVY: u64 = if cfg!(test) { 1 << 28 } else { 2 << 30 };
static FAR: AtomicBool = AtomicBool::new(false);
static VETTED: Mutex<BTreeMap<(u64, u64, i64, i64, u32), Option<BTreeSet<String>>>> = Mutex::new(BTreeMap::new());
static SERVING: AtomicBool = AtomicBool::new(false);
type Helper = (Child, ChildStdin, mpsc::Receiver<Vec<u8>>);
static HELPER: Mutex<Option<Helper>> = Mutex::new(None);

unsafe extern "C" {
    fn proc_pid_rusage(pid: i32, flavor: i32, info: *mut [u64; 12]) -> i32;
    fn proc_listpids(kind: u32, group: u32, pids: *mut [i32; 256], size: i32) -> i32;
    fn kill(pid: i32, sig: i32) -> i32;
    fn _exit(code: i32) -> !;
}

fn heft(pid: u32) -> u64 {
    let mut info = [0; 12];
    match unsafe { proc_pid_rusage(pid as i32, 0, &mut info) } {
        0 => info[9],
        _ => 0,
    }
}

fn family(group: u32) -> u64 {
    let (own, mut pids) = (heft(group), [0; 256]);
    let n = unsafe { proc_listpids(2, group, &mut pids, size_of_val(&pids) as i32) } / 4;
    let others = pids[..n.clamp(0, 256) as usize].iter().filter(|p| **p as u32 != group);
    own + others.map(|p| heft(*p as u32).saturating_sub(own.min(kin::SLIM))).sum::<u64>()
}

fn reading<T>(path: &Path, read: impl FnOnce() -> T) -> T {
    let tell = || {
        if SERVING.load(Relaxed) {
            let _ = send(&mut io::stdout().lock(), &[&[0], path.as_os_str().as_bytes()].concat());
        }
    };
    tell();
    let got = read();
    tell();
    got
}

fn named(path: &Path) -> String {
    path.file_name().unwrap_or_default().to_string_lossy().into()
}

fn send(w: &mut impl Write, data: &[u8]) -> io::Result<()> {
    w.write_all(&(data.len() as u64).to_le_bytes())?;
    w.write_all(data)?;
    w.flush()
}

fn frame(r: &mut impl Read) -> Option<Vec<u8>> {
    let mut n = [0; 8];
    r.read_exact(&mut n).ok()?;
    let n = Some(u64::from_le_bytes(n)).filter(|n| *n <= 1 << 28)?;
    let mut v = vec![];
    r.take(n).read_to_end(&mut v).ok()?;
    (v.len() as u64 == n).then_some(v)
}

pub fn serve(measure: Measure) {
    picture::serve();
    let args: Vec<_> = env::args_os().skip(1).collect();
    if let [flag, clip] = &args[..]
        && flag == FACE
    {
        let read = serde_json::from_slice::<Clip>(clip.as_encoded_bytes()).map(|c| measure(&[c], (1., 1.)));
        unsafe { _exit(read.is_err() as i32) }
    }
    if env::args_os().nth(1).is_none_or(|a| a != HELP) {
        FAR.store(true, Relaxed);
        BUILT.get_or_init(stamp);
        thread::spawn(|| {
            let mut slot = HELPER.lock().unwrap_or_else(PoisonError::into_inner);
            if slot.is_none() {
                *slot = fresh().ok();
            }
        });
        return;
    }
    SERVING.store(true, Relaxed);
    let hook = panic::take_hook();
    panic::set_hook(Box::new(move |p| {
        hook(p);
        unsafe { _exit(101) }
    }));
    let vm = spawn();
    while let Some(job) = frame(&mut io::stdin().lock()) {
        let _ = vm.send(Box::new(move |cx: &mut Context| {
            let reply = answer(cx, &job, measure);
            if send(&mut io::stdout().lock(), &reply).is_err() {
                gone()
            }
        }));
    }
    gone()
}

fn gone() -> ! {
    unsafe {
        kill(-(std::process::id() as i32), 9);
        _exit(0)
    }
}

type Head = (Result<(usize, Vec<usize>, Vec<Used>, String), Vec<String>>, Option<Error>);

fn answer(cx: &mut Context, job: &[u8], measure: Measure) -> Vec<u8> {
    let (script, relock, src): (PathBuf, bool, Option<String>) = serde_json::from_slice(job).unwrap_or_default();
    BUSY.store(false, Relaxed);
    let (head, out, kept): (Head, _, _) = match half(cx, &script, relock, src.as_deref(), measure) {
        Ok((out, kept, files, note)) => {
            let lens = kept.iter().map(Vec::len).collect();
            ((Ok((out.len(), lens, files, note)), None), out, kept)
        }
        Err(e) => {
            let chain = e.chain().map(|c| c.to_string()).collect();
            let fail = uncaught(&e, src.is_none()).or_else(|| e.downcast().ok());
            ((Err(chain), fail), String::new(), vec![])
        }
    };
    let head = serde_json::to_vec(&head).unwrap_or_default();
    let mut reply = [&[1][..], &(head.len() as u64).to_le_bytes(), &head, out.as_bytes()].concat();
    reply.extend(kept.iter().flatten().flat_map(|f| f.to_le_bytes()));
    reply
}

pub fn vet(font: &str, face: u32, text: String, lined: bool) -> bool {
    if !FAR.load(Relaxed) {
        return true;
    }
    let real = fs::canonicalize(font).and_then(|p| Ok((fs::metadata(&p)?, p)));
    let Ok((m, path)) = real else {
        return false;
    };
    if path.starts_with("/System/Library/Fonts") {
        return true;
    }
    let outline = if lined { "#fff" } else { "" };
    let clip = serde_json::json!({ "kind": "text", "src": text, "font": font, "face": face, "outline": outline,
        "end": 1, "label": "", "line": 1, "size": 100 });
    let (key, clip) = ((m.dev(), m.ino(), m.mtime(), m.mtime_nsec(), face), clip.to_string());
    let vetted = || VETTED.lock().unwrap_or_else(PoisonError::into_inner);
    match vetted().get(&key) {
        Some(None) => return false,
        Some(Some(passed)) if passed.contains(&clip) => return true,
        _ => {}
    }
    let mut cmd = Command::new(env::current_exe().unwrap_or_default());
    let ran = tool::weighed(cmd.arg(FACE).arg(&clip), Some(1 << 29));
    if ran.as_ref().is_err_and(|e| e.raw_os_error().is_some()) {
        return false;
    }
    let fine = ran.is_ok_and(|o| o.status.success());
    let mut vetted = vetted();
    match vetted.entry(key).or_insert_with(|| Some(BTreeSet::new())) {
        Some(passed) if fine => {
            passed.insert(clip);
        }
        verdict => *verdict = None,
    }
    fine
}

fn hire(cmd: &mut Command) -> io::Result<Helper> {
    let mut child = start(cmd.process_group(0).stdin(Stdio::piped()).stdout(Stdio::piped()))?;
    let (stdin, mut stdout) = child.stdin.take().zip(child.stdout.take()).ok_or(io::ErrorKind::BrokenPipe)?;
    let (tell, heard) = mpsc::channel();
    thread::spawn(move || {
        while let Some(f) = frame(&mut stdout) {
            if tell.send(f).is_err() {
                break;
            }
        }
    });
    Ok((child, stdin, heard))
}

type Stamp = Option<(u64, u64, i64, i64)>;
static BUILT: OnceLock<Stamp> = OnceLock::new();

fn stamp() -> Stamp {
    let m = fs::metadata(env::current_exe().ok()?).ok()?;
    Some((m.dev(), m.ino(), m.mtime(), m.mtime_nsec()))
}

fn fresh() -> Result<Helper> {
    if BUILT.get().is_some_and(|b| *b != stamp()) {
        bail!("Origami was updated: restart it to run scripts");
    }
    let made = env::current_exe().and_then(|me| hire(Command::new(me).arg(HELP)));
    made.map_err(|e| anyhow!("could not start evaluating the script: {e}"))
}

fn fire(h: &mut Helper) -> bool {
    unsafe { kill(-(h.0.id() as i32), 9) };
    let _ = h.0.kill();
    h.0.wait().is_ok_and(|s| s.signal() == Some(6))
}

fn crashed() -> anyhow::Error {
    anyhow!("script evaluation crashed: edit the script and try again")
}

fn wait(h: &Helper) -> Result<Vec<u8>> {
    let (from, mut since, mut busy, mut held, mut late) = (Instant::now(), Instant::now(), false, vec![], None);
    loop {
        match h.2.recv_timeout(Duration::from_millis(100)) {
            Ok(f) => match f.split_first() {
                None => busy = true,
                Some((0, path)) => match held.iter().position(|h| h == path) {
                    Some(i) => drop(held.remove(i)),
                    None => held.push(path.to_vec()),
                },
                Some((2, line)) => late = line.try_into().ok().map(u32::from_le_bytes),
                Some((_, reply)) => return Ok(reply.to_vec()),
            },
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return Err(crashed()),
        }
        if family(h.0.id()) > HEAVY {
            bail!("script used too much memory: stopped at {} MB", HEAVY >> 20)
        }
        let over = since.elapsed() > LIMIT * 3;
        if over && !mem::take(&mut busy) || from.elapsed() > LIMIT * 30 {
            let secs = from.elapsed().as_secs();
            let Some(path) = held.first() else {
                match late {
                    None => bail!("script took too long: stopped after {secs} seconds"),
                    Some(0) => bail!("script took too long: its animated values were still being worked out after {secs} seconds"),
                    Some(n) => {
                        bail!("line {n}: script took too long: its animated values were still being worked out after {secs} seconds")
                    }
                }
            };
            let why = format!("has not been read after {secs} seconds: macOS may be waiting for you to allow access to its folder");
            return Err(Error::Unread {
                name: named(Path::new(std::ffi::OsStr::from_bytes(path))),
                why,
            }
            .into());
        }
        if over {
            since = Instant::now();
        }
    }
}

fn open(f: &[u8], measure: Measure) -> Result<Timeline> {
    let (n, rest) = f.split_first_chunk::<8>().ok_or_else(crashed)?;
    let (head, rest) = rest.split_at_checked(u64::from_le_bytes(*n) as usize).ok_or_else(crashed)?;
    let (got, fail): Head = serde_json::from_slice(head).map_err(|_| crashed())?;
    let fall = |e: anyhow::Error| fail.map_or(e, Into::into);
    match got {
        Err(chain) => {
            let e = chain.into_iter().rev().fold(None, |e: Option<anyhow::Error>, m| match e {
                Some(e) => Some(e.context(m)),
                None => Some(anyhow!(m)),
            });
            Err(fall(e.unwrap_or_else(crashed)))
        }
        Ok((n, lens, files, note)) => {
            let (out, rest) = rest.split_at_checked(n).ok_or_else(crashed)?;
            let mut floats = rest.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]));
            let kept = lens.iter().map(|n| floats.by_ref().take(*n).collect()).collect();
            finish(std::str::from_utf8(out)?, kept, files, note, measure).map_err(fall)
        }
    }
}

fn uncaught(e: &anyhow::Error, saved: bool) -> Option<Error> {
    FAIL.take().filter(|f| saved && f.to_string() == e.to_string())
}

fn nested(text: &str, plain: bool) -> Result<()> {
    let (mut depth, mut mode, mut last, mut skip, mut holes) = (0, 0, 0, false, vec![]);
    let nest = |b| {
        let was = mem::replace(&mut last, b);
        let turn = matches!(b, b'(' | b'[' | b'{') as i32 - matches!(b, b')' | b']' | b'}') as i32;
        if plain {
            depth += turn;
        } else if mem::take(&mut skip) {
            last = 0;
        } else if b == b'\\' && !matches!(mode, b'/' | b'*') {
            skip = true;
        } else {
            match (mode, was, b) {
                (0, b'/', b'/' | b'*') => (mode, last) = (b, 0),
                (0, _, b'\'' | b'"' | b'`') => mode = b,
                (0, _, b'}') if holes.last() == Some(&depth) => {
                    holes.pop();
                    (depth, mode) = (depth - 1, b'`');
                }
                (0, ..) => depth += turn,
                (b'`', b'$', b'{') => {
                    depth += 1;
                    holes.push(depth);
                    mode = 0;
                }
                (b'*', b'*', b'/') => (mode, last) = (0, 0),
                (b'/' | b'\'' | b'"', _, b'\n') => mode = 0,
                (b'\'' | b'"' | b'`', ..) if b == mode => mode = 0,
                _ => {}
            }
        }
        depth > 100
    };
    match text.bytes().position(nest) {
        Some(i) => bail!(
            "line {}: brackets are nested more than 100 deep",
            text[..i].matches('\n').count() + 1
        ),
        None => Ok(()),
    }
}

fn remote(script: &Path, relock: bool, src: Option<&str>, measure: Measure) -> Result<Timeline> {
    let job = serde_json::to_vec(&(script, relock, src))?;
    let mut slot = HELPER.lock().unwrap_or_else(PoisonError::into_inner);
    let alive = |mut h: Helper| matches!(h.0.try_wait(), Ok(None)).then_some(h);
    let mut h = match slot.take().and_then(alive) {
        Some(h) => h,
        None => fresh()?,
    };
    let _ = send(&mut h.1, &job);
    let (got, mut sunk) = (wait(&h), false);
    *slot = match got {
        Ok(_) => Some(h),
        Err(_) => {
            sunk = fire(&mut h);
            fresh().ok()
        }
    };
    drop(slot);
    if sunk && let Some(text) = src.map(String::from).or_else(|| load(script).ok()) {
        nested(&text, true)?;
    }
    open(&got?, measure)
}

fn ask(script: &Path, relock: bool, src: Option<&str>, measure: Measure) -> Result<Timeline> {
    if FAR.load(Relaxed) {
        return remote(script, relock, src, measure);
    }
    let (script, src, (back, got)) = (script.to_path_buf(), src.map(String::from), mpsc::channel());
    let job = move |cx: &mut Context| {
        let tl = half(cx, &script, relock, src.as_deref(), measure)
            .and_then(|(out, kept, files, note)| finish(&out, kept, files, note, measure));
        drop(back.send(tl.map_err(|e| uncaught(&e, src.is_none()).map_or(e, Into::into))));
    };
    let mut vm = VM.lock().unwrap();
    BUSY.store(false, Relaxed);
    let _ = vm.get_or_insert_with(spawn).send(Box::new(job));
    loop {
        match got.recv_timeout(LIMIT * 3) {
            Ok(tl) => return tl,
            Err(mpsc::RecvTimeoutError::Timeout) if BUSY.swap(false, Relaxed) => {}
            Err(e) => {
                vm.take();
                match e {
                    mpsc::RecvTimeoutError::Timeout => bail!("script took too long: stopped after {} seconds", LIMIT.as_secs() * 3),
                    mpsc::RecvTimeoutError::Disconnected => return Err(crashed()),
                }
            }
        }
    }
}

pub fn eval(script: &Path, relock: bool, measure: Measure) -> Result<Timeline> {
    ask(script, relock, None, measure)
}

pub fn sha(data: &[u8]) -> String {
    format!("{:x}", Sha256::digest(data))
}

pub fn peek(script: &Path, src: &str, measure: Measure) -> Result<Timeline> {
    ask(script, true, Some(src), measure)
}

static SOLO: Mutex<Option<PathBuf>> = Mutex::new(None);

type Half = (String, Vec<Vec<f32>>, Vec<Used>, String);

const NOTHING: [&str; 2] = [
    "TypeError: cannot convert 'null' or 'undefined' to object",
    "TypeError: Cannot destructure",
];

fn half(cx: &mut Context, script: &Path, relock: bool, src: Option<&str>, measure: Measure) -> Result<Half> {
    let script = script
        .canonicalize()
        .with_context(|| format!("missing script: {}", script.display()))?;
    let text = match src {
        Some(s) => s.into(),
        None => reading(&script, || load(&script)).map_err(|e| Error::Unread {
            name: named(&script),
            why: format!("could not be read: {e}"),
        })?,
    };
    let from = Instant::now();
    let first = pass(cx, &script, relock, &text, src.is_none(), measure);
    let lost = |e: &anyhow::Error| NOTHING.iter().any(|n| e.to_string().contains(n));
    let marked = first.as_ref().err().filter(|e| lost(e) && from.elapsed() < LIMIT);
    let Some(marked) = marked.and_then(|_| sites::mark(&text)) else {
        return first;
    };
    *cx = boot();
    match pass(cx, &script, relock, &marked, false, measure) {
        Err(e) if lost(&e) => Err(e),
        _ => first,
    }
}

fn locked(lock: &Path) -> Lock {
    Some(lock)
        .filter(|l| fs::symlink_metadata(l).is_ok_and(|m| m.is_file()))
        .and_then(|l| load(l).ok())
        .and_then(|b| serde_json::from_str(&b).ok())
        .unwrap_or_default()
}

fn oversize(lock: &Path) -> bool {
    fs::symlink_metadata(lock).is_ok_and(|m| m.is_file() && m.len() > 1 << 24)
}

fn remember(dir: &Path, lock: &Path, old: &Lock, new: &Lock, relock: bool) -> Result<()> {
    let folder = fs::File::open(dir);
    let held = || {
        folder
            .as_ref()
            .is_ok_and(|f| matches!(f.try_lock(), Err(fs::TryLockError::WouldBlock)))
    };
    let from = Instant::now();
    while held() {
        if from.elapsed().as_secs() > 0 {
            break;
        }
        thread::sleep(Duration::from_millis(20));
    }
    let (mut all, mut stems, mut left) = (locked(lock), BTreeMap::new(), 1 << 17);
    all.retain(|rel, _| {
        let within = |c| matches!(c, Component::Normal(_) | Component::CurDir);
        if left == 0 || !Path::new(rel).components().all(within) {
            return true;
        }
        left -= 1;
        let path = dir.join(rel);
        let (Some(folder), Some(name)) = (path.parent(), path.file_name()) else {
            return false;
        };
        if path.try_exists().unwrap_or(true) {
            return true;
        }
        let listed = stems.entry(folder.to_path_buf()).or_insert_with(|| {
            let names: Vec<_> = inside(folder).take(left).collect();
            left -= names.len();
            names
                .iter()
                .filter_map(|p| Some(p.file_stem()?.to_os_string()))
                .collect::<BTreeSet<_>>()
        });
        left == 0 || listed.contains(name)
    });
    for (rel, m) in new {
        let ours = |had: &Media| old.get(rel) != Some(m) && (relock || had.sha == m.sha);
        if all.get(rel).is_none_or(ours) {
            all.insert(rel.clone(), m.clone());
        }
    }
    let whole = serde_json::to_string_pretty(&all)?;
    let text = if whole.len() > 1 << 24 {
        serde_json::to_string_pretty(new)?
    } else {
        whole
    };
    Ok(save(lock, text)?)
}

fn pass(cx: &mut Context, script: &Path, relock: bool, text: &str, keep: bool, measure: Measure) -> Result<Half> {
    let dir = script.parent().unwrap_or(script).to_path_buf();
    let lock = dir.join("origami.lock");
    let old = reading(&lock, || locked(&lock));
    let over = oversize(&lock);
    let unread = over && !relock;
    nested(text, false)?;
    let run = |cx: &mut Context, code: &str| cx.eval(Source::from_bytes(code)).map_err(js);
    let set = |cx: &mut Context, k: JsString, v: JsValue| cx.register_global_property(k, v, Attribute::all()).map_err(js);
    let say = |cx: &mut Context, v: JsValue| Ok::<_, anyhow::Error>(v.to_string(cx).map_err(js)?.to_std_string_escaped());
    let fault = |cx: &mut Context, e: JsError| -> Result<JsValue> {
        set(cx, js_string!("__err"), JsString::from(e.to_string()).into())?;
        let told = run(cx, &format!("__late(__err, {})", LOOPS / 1_000_000))?;
        bail!("{}", say(cx, told)?);
    };
    let load = |cx: &mut Context| {
        FAIL.take();
        READ.take();
        ST.set((dir.clone(), old.clone(), Lock::new(), relock, Some(measure)));
        set(cx, js_string!("__src"), JsString::from(text).into())?;
        let code = run(cx, "__prep(__src)")?;
        let code = say(cx, code)?;
        timed(cx, &code)?.or_else(|e| fault(cx, e))
    };
    COLD.set((true, vec![], Lock::new()));
    let mut root = load(cx);
    let mut missed = COLD.take().1;
    if !missed.is_empty() {
        missed.sort();
        missed.dedup();
        let probe = |part: &[(String, PathBuf)]| {
            let known =
                |(rel, path): &(String, PathBuf)| Some((rel.clone(), reading(path, || scan(path, old.get(rel), relock, rel)).ok()?));
            part.iter().filter_map(known).collect::<Vec<_>>()
        };
        let probed = thread::scope(|s| {
            let jobs: Vec<_> = missed
                .chunks(missed.len().div_ceil(8))
                .map(|part| s.spawn(move || probe(part)))
                .collect();
            jobs.into_iter().flat_map(|j| j.join().unwrap_or_default()).collect()
        });
        COLD.set((false, vec![], probed));
        *cx = boot();
        root = load(cx);
    }
    let solo = || SOLO.lock().unwrap_or_else(PoisonError::into_inner);
    let (lone, mut twice) = (solo().as_deref() == Some(script), false);
    let out = loop {
        set(cx, js_string!("__root"), root?)?;
        KEPT.take();
        kin::open(lone || twice);
        TOLD.take();
        tell(0);
        let out = cx.eval(Source::from_bytes("__out(__root)"));
        if kin::shut() && out.is_err() {
            twice = true;
            *cx = boot();
            root = load(cx);
            continue;
        }
        if twice && out.is_ok() {
            *solo() = Some(script.to_path_buf());
        }
        break out.or_else(|e| fault(cx, e))?;
    };
    let out = say(cx, out)?;
    let new = ST.take().2;
    let mut note = String::new();
    if unread {
        note =
            "origami.lock is over 16 MB, so it was not read, and files that changed since are not noticed: add --relock to write a new one"
                .into();
    }
    if keep
        && !unread
        && (over || new.iter().any(|(rel, m)| old.get(rel) != Some(m)))
        && let Err(e) = reading(&lock, || remember(&dir, &lock, &old, &new, relock))
    {
        note = format!("origami.lock could not be saved, so a later change to this script's files will not be noticed: {e}");
    }
    if out.len() > 1 << 24 {
        bail!("the timeline is over 16 MB as text: use fewer clips or shorter texts");
    }
    Ok((out, KEPT.take(), READ.take(), note))
}

fn finish(out: &str, kept: Vec<Vec<f32>>, files: Vec<Used>, note: String, measure: Measure) -> Result<Timeline> {
    KEPT.set(kept);
    LINE.take();
    let tl = serde_json::from_str(out).map_err(|e| {
        let said = e.to_string();
        let said = said
            .strip_suffix(&format!(" at line {} column {}", e.line(), e.column()))
            .unwrap_or(&said);
        match LINE.take() {
            0 => anyhow!("{said}"),
            n => anyhow!("line {n}: {said}"),
        }
    });
    KEPT.take();
    let mut tl: Timeline = tl?;
    const DAY: f64 = 86400.;
    let fair = |v: u32, top: u32| (1..=top).contains(&v);
    if !(fair(tl.fps, 240) && fair(tl.size.0, 16384) && fair(tl.size.1, 16384) && tl.duration <= DAY) {
        bail!("fps {}, size {:?} or length {} is out of range", tl.fps, tl.size, tl.duration);
    }
    if let Some(c) = tl
        .clips
        .iter()
        .find(|c| !(c.start >= -DAY && c.end <= DAY && c.end >= c.start && c.speed >= 1e-3 && c.speed <= 1e3))
    {
        bail!("line {}: {} has a time or speed out of range", c.line, c.name());
    }
    if let Some(c) = tl.clips.iter().find(|c| !(c.gain.abs() <= 1e3)) {
        bail!("line {}: {} is over a thousand times louder: lower its volume", c.line, c.name());
    }
    if let Some(c) = tl.clips.iter().find(|c| c.kind == Kind::Sound && c.video) {
        bail!("line {}: {} is a sound, which has no picture to draw", c.line, c.name());
    }
    let mut held: Vec<(u32, &Clip)> = tl
        .clips
        .iter()
        .flat_map(|c| {
            let group = (c.kind == Kind::Group).then_some(c.id);
            group.into_iter().chain(c.matte.as_ref().map(|m| m.0)).map(move |id| (id, c))
        })
        .collect();
    held.sort_by_key(|h| h.0);
    let mut deep = BTreeMap::new();
    for (id, c) in held {
        let d = deep.get(&c.into).map_or(1, |d| d + 1);
        if id <= c.into || d > 16 || deep.insert(id, d).is_some() {
            bail!(
                "line {}: {} is inside itself or inside more than 16 groups and mattes",
                c.line,
                c.name()
            );
        }
    }
    let opened: BTreeSet<&Path> = files.iter().map(|(_, f, _)| f.as_path()).collect();
    let seen = |f: &str| opened.contains(Path::new(f));
    if let Some(e) = tl.clips.iter().find_map(|c| stray(c, seen).or_else(|| long(c))) {
        bail!("{e}");
    }
    let frame = (tl.size.0 as f64, tl.size.1 as f64);
    let sizes = measure(&tl.clips, frame);
    if let Some((c, (w, h))) = tl
        .clips
        .iter()
        .zip(sizes.iter().copied())
        .find(|(c, (w, h))| !c.projected() && c.kind != Kind::Group && (w.max(*h) > 16384. || w * h > 64e6_f64.max(frame.0 * frame.1)))
    {
        let fix = if c.flat() {
            ", and a clip that casts a shadow is drawn whole: lower its size or scale, or drop casts()"
        } else {
            ": lower its size or scale"
        };
        bail!(
            "line {}: {} would be drawn {w:.0}x{h:.0} pixels, over 16384 on a side or 64 million in all{fix}",
            c.line,
            c.name()
        );
    }
    for c in &mut tl.clips {
        let near = ((c.size / 36. / 64. * 1e4).round() / 1e4) as f32;
        let focus = c.focus.as_mut().map(|v| {
            let said = format!("focus goes below {near} and is held at {near}, the least it takes");
            (v, near, f32::MAX, said)
        });
        let fx = c.fx.iter_mut().filter_map(|f| match f {
            Fx::Lens(v) => Some((
                v,
                -170.,
                170.,
                "lens goes past 170 either way and is held at 170, the most it takes".into(),
            )),
            Fx::Blur(v) => Some((
                v,
                f32::MIN,
                16384.,
                "blur goes past 16384 and is held at 16384, the widest a picture can be".into(),
            )),
            _ => None,
        });
        for (v, lo, hi, said) in focus.into_iter().chain(fx) {
            if let Val::Frames(n, s, _) = v
                && s.iter().any(|x| !(lo..=hi).contains(x))
            {
                s.iter_mut().for_each(|x| *x = x.clamp(lo, hi));
                if tl.note.is_empty() {
                    tl.note = if *n > 0 { format!("line {n}: {said}") } else { said };
                }
            }
        }
    }
    let models = || tl.clips.iter().filter(|c| c.kind == Kind::Model);
    let lit = |m: &Clip| {
        tl.clips
            .iter()
            .filter(|l| l.kind == Kind::Light && l.start < m.end && m.start < l.end)
            .nth(LIGHTS)
    };
    if tl.note.is_empty()
        && let Some(said) = models().find_map(|m| Some((lit(m)?.line, m.name())))
    {
        tl.note = format!(
            "line {}: this light does not reach {}: a model is lit by its first {LIGHTS} lights",
            said.0, said.1
        );
    }
    let frames = |v: &Val| if let Val::Frames(_, s, _) = v { s.len() } else { 1 };
    let blind = |c: &&Clip| {
        let (half, flat) = (Val::Fixed(0.5), Val::Fixed(0.));
        let own = [
            c.pos.0.as_ref().unwrap_or(&half),
            c.pos.1.as_ref().unwrap_or(&half),
            c.depth.as_ref().unwrap_or(&flat),
        ];
        c.aim.as_ref().is_some_and(|a| {
            let n = own.into_iter().chain(a).map(frames).fold(1, usize::max);
            (0..n).any(|i| own.iter().zip(a).all(|(o, a)| o.at(i) == a.at(i)))
        })
    };
    if tl.note.is_empty()
        && let Some(c) = tl.clips.iter().find(blind)
    {
        tl.note = format!(
            "line {}: {} aims at the point where it stands, which gives no direction: it points as if it had no aim",
            c.line,
            c.name()
        );
    }
    if tl.note.is_empty()
        && let Some(m) = models().find(|m| (0..frames(&m.scale)).all(|i| m.scale.at(i) == 0.))
    {
        tl.note = format!("line {}: {} is at scale 0, so it is not seen", m.line, m.name());
    }
    let unseen = |(c, (w, h)): &(&Clip, (f64, f64))| {
        let (fixed, reach) = (|v: &Val| matches!(v, Val::Fixed(_)), w.hypot(*h) / 2.);
        let past = |p: &Option<Val>, size: f64, long: f64| {
            let mid = p.as_ref().map_or(0.5, |p| p.at(0)) * size + if c.mid { 0. } else { long / 2. };
            mid - reach > size || mid + reach < 0.
        };
        c.far > 0
            && c.video
            && c.depth.is_none()
            && c.rig.is_empty()
            && c.parts.is_empty()
            && [&c.pos.0, &c.pos.1].into_iter().flatten().all(fixed)
            && (past(&c.pos.0, frame.0, *w) || past(&c.pos.1, frame.1, *h))
    };
    if tl.note.is_empty()
        && !tl.clips.iter().any(|c| c.kind == Kind::Camera)
        && let Some((c, _)) = tl.clips.iter().zip(sizes).find(unseen)
    {
        tl.note = format!(
            "line {}: {} is far outside the frame, so it is not seen: pos takes shares of the frame, and 0.5 is the middle",
            c.far,
            c.name()
        );
    }
    tl.note = tl.note.chars().take(1000).collect();
    if !tl.note.is_empty() && !note.is_empty() {
        tl.note += "; ";
    }
    tl.note += &note;
    tl.files = files;
    Ok(tl)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn size(all: &[Clip], _: (f64, f64)) -> Vec<(f64, f64)> {
        all.iter().map(|c| (c.size * c.scale.max(), c.size * c.scale.max() / 2.)).collect()
    }

    pub fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("origami-lang-{name}"));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn run(dir: &Path, src: &str) -> Result<Timeline> {
        fs::write(dir.join("edit.js"), src).unwrap();
        eval(&dir.join("edit.js"), false, size)
    }

    fn fails(dir: &Path, src: &str) -> String {
        run(dir, src).unwrap_err().to_string()
    }

    static PLUGIN: std::sync::LazyLock<()> = std::sync::LazyLock::new(|| {
        let plugins = std::env::temp_dir().join("origami-lang-home-test/Library/Application Support/Origami/plugins");
        fs::create_dir_all(&plugins).unwrap();
        let told = r#"{"bounds":[[-1,-1,-1],[1,1,1]],"animations":[{"name":"Run","seconds":2}],"cameras":[{"name":"Cam","yfov":0.5,"poses":[[1,0,0,0,0,-1,0,0,0,0,-1,4]]}],"lights":[{"name":"Sun","kind":"spot","color":[1,0.5,0],"power":3,"cone":60,"inner":40,"poses":[[1,0,0,0,0,-1,0,2,0,0,-1,0],[0,0,1,1,0,-1,0,2,1,0,0,0]]}]}"#;
        let big = "case \"$2\" in *big*) exec perl -e 'vec($x, 320 << 20, 8) = 1; sleep 30';; esac";
        fs::write(plugins.join("new"), format!("#!/bin/sh\n{big}\necho '{told}'\n")).unwrap();
        fs::set_permissions(plugins.join("new"), std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
        fs::rename(plugins.join("new"), plugins.join("origami-3d")).unwrap();
    });

    fn tl(src: &str) -> Timeline {
        static RUNS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        run(&scratch(&RUNS.fetch_add(1, Relaxed).to_string()), src).unwrap()
    }

    // clips in cat() play one after another and clips in stack() play together, and a time written '0:02'
    // means two seconds
    #[test]
    fn times_and_nesting() {
        let t = tl("const a = text('a').for('0:02')\ncat(a, stack(color('#000').for(3), text('b').at('0:01')), text('c'))");
        let span: Vec<_> = t.clips.iter().map(|c| (c.start, c.end)).collect();
        assert_eq!(span, [(0., 2.), (2., 5.), (3., 5.), (5., 10.)]);
        assert_eq!((t.duration, t.clips[0].label.as_str(), t.clips[3].line), (10., "a", 2));
    }

    // clips without a length in a stack inside another last until the longest clip around it ends, or 5
    // seconds in a cat() or on their own, also when some start late; a loop still repeats up to the latest start
    #[test]
    fn stacks_without_a_length_fill_theirs() {
        let late = "stack(text('a'), text('b').at(1))";
        let spans = |src: &str| {
            let t = tl(src);
            assert_eq!(t.note, "", "{src}");
            t.clips.iter().map(|c| (c.start, c.end)).collect::<Vec<_>>()
        };
        let all = [(0., 10.), (0., 10.), (1., 10.)];
        assert_eq!(spans(&format!("stack(color('#000').for(10), {late})")), all);
        assert_eq!(spans(&format!("stack(color('#000'), {late}).for(10)")), all);
        assert_eq!(
            spans(&format!("stack(color('#000').for(10), stack({late}.merge()))"))[2..],
            all[1..]
        );
        assert_eq!(spans(&format!("cat({late}, text('c'))")), [(0., 5.), (1., 5.), (5., 10.)]);
        assert_eq!(spans(late), [(0., 5.), (1., 5.)]);
        let t = tl(&format!("{late}.loop(2)"));
        assert_eq!((t.duration, t.clips[2].start), (2., 1.));
    }

    // a clip without a length that starts once its stack has ended keeps its place, and a note names its line
    #[test]
    fn clips_past_their_stack_are_noted() {
        for (src, end) in [
            ("stack(text('a').for(2),\n  text('b').at(2))", 2.),
            ("stack(color('#000').for(2),\n  stack(text('a'), text('b').at(3)))", 3.),
            ("cat(stack(text('a'),\n  text('b').at(7)), text('c'))", 12.),
        ] {
            let t = tl(src);
            assert_eq!(
                (t.duration, t.note.as_str()),
                (
                    end,
                    "line 2: b starts at or after the end of its stack, so it is never seen: give it a length, like .for(2)"
                ),
                "{src}"
            );
        }
    }

    // a colour setting on a group reaches every clip inside it, the last value wins, and a missing look
    // file names its line
    #[test]
    fn grade_reaches_leaves() {
        let t = tl(
            "const a = color('#f00')\nstack(a.exposure(1), text('b'))\n  .saturation(50)\n  .curve('red', [[1, 1], [0, 0]])\n  .curve('luma', [[0, 0]])\n  .saturation(80)",
        );
        let g = t.clips[1].grade.clone().unwrap();
        assert_eq!(
            (g.saturation, g.exposure, &g.curve.red, g.curve.luma.len()),
            (Some(80.), 0., &vec![(0., 0.), (1., 1.)], 1)
        );
        assert_eq!((t.clips[0].grade.as_ref().unwrap().exposure, t.clips[1].line), (1., 2));
        assert_eq!(tl("color('#f00').sharpen(5)").clips[0].grade, None);
        let e = run(&scratch("look"), "color('#f00')\n  .look('none')").unwrap_err();
        assert_eq!(e.downcast_ref::<Error>().map(Error::line), Some(2));
    }

    // a look file that is empty, cut short or not a colour table stops the script with an error on its
    // line
    #[test]
    fn broken_tables_name_the_line() {
        let (dir, rows) = (scratch("tables"), "0 0 0\n".repeat(8));
        let whole = format!("LUT_3D_SIZE 2\n{rows}");
        let ranged = format!("LUT_3D_SIZE 2\nDOMAIN_MAX 2 2 2\n{rows}");
        let look = |text: &str, call: &str| {
            fs::write(dir.join("a.cube"), text).unwrap();
            let got = run(&dir, &format!("color('#f00')\n  .{call}('a.cube')"));
            got.map(|_| ()).map_err(|e| e.to_string())
        };
        assert_eq!(look(&whole, "look"), Ok(()));
        for (text, call) in [
            ("", "look"),
            ("hello this is not a lut", "inputLut"),
            ("LUT_3D_SIZE 2\n0 0 0\n", "look"),
            (ranged.as_str(), "inputLut"),
        ] {
            let want = format!("line 2: {call}(\"a.cube\"): not a .cube file with a 0 to 1 domain");
            assert_eq!(look(text, call), Err(want));
        }
    }

    // a look file's rows read the same however their numbers are written: signs, missing or extra zeros,
    // long fractions, exponents, tabs and Windows line ends
    #[test]
    fn table_rows_read_every_spelling() {
        let rows = [
            "0 0.5 -0",
            ".5\t5. -.25",
            "0.123456789012 1048576.5 3e-1",
            "1 1 1  \r",
            "\t0.0625000 0.99999994 1.0000001",
            "-0.000 16777217 0.1",
        ];
        let text = format!("LUT_1D_SIZE 6\n{}\n", rows.join("\n"));
        let bits = |v: Vec<[f32; 3]>| v.into_iter().flatten().map(f32::to_bits).collect::<Vec<_>>();
        let want = rows.iter().map(|r| {
            let v: Vec<f32> = r.split_whitespace().map(|w| w.parse().unwrap()).collect();
            [v[0], v[1], v[2]]
        });
        assert_eq!(table(&text).map(|t| bits(t.2)), Some(bits(want.collect())));
    }

    // keys() gives the right value on every frame: between keys, before the first, after the last, and for
    // every ease
    #[test]
    fn keys_sample_per_frame() {
        let t = tl("settings({ fps: 10 })
const k = (...a) => text('a').for(1).opacity(keys(...a))
const e = n => k([0, 0], [1, 1, n])
stack(
  k([0.2, 1], [0.6, 3]),
  k([0, 0], [-0.5, 1]),
  k(['20%', 0], ['60%', 4]),
  k([0, 0], [0.5, 8, 'step']),
  e('slowIn'), e('slowOut'), e('slowInSlowOut'), e(bezier(0.3, 0.3, 0.6, 0.6)),
  e('overshootOut'), e('bounceOut'), e('springOut'),
  text('a').for(1).rotate(delay(keys([0, 0], [0.4, 4]), 0.2)).opacity((t, d) => d),
  e('smooth'), k([0, 0], [0.4, 4, 'smooth'], [0.8, 8, 'smooth'], [1, 8, 'smooth']),
)");
        let at = |c: usize, i| (t.clips[c].opacity.at(i) * 1e4).round() / 1e4;
        assert_eq!((at(0, 0), at(0, 4), at(0, 6), at(0, 9), at(0, 99)), (1., 2., 3., 3., 3.));
        assert_eq!((at(1, 0), at(1, 2), at(1, 5), at(1, 8)), (0., 0.4, 1., 1.));
        assert_eq!((at(2, 1), at(2, 4), at(2, 7)), (0., 2., 4.));
        assert_eq!((at(3, 4), at(3, 5)), (0., 8.));
        assert_eq!((at(4, 5), at(5, 5), at(6, 5), at(6, 2), at(7, 3)), (0.125, 0.875, 0.5, 0.032, 0.3));
        assert!(at(8, 6) > 1. && at(9, 4) > at(9, 5) && at(10, 2) > 1.);
        let turn = |i| t.clips[11].rotate.at(i);
        assert_eq!((turn(1), turn(4), turn(8), &t.clips[11].opacity), (0., 2., 4., &Val::Fixed(1.)));
        assert!(matches!(t.clips[0].opacity, Val::Frames(2, ref s, _) if s.len() == 10));
        assert_eq!((at(12, 2), at(12, 5), at(12, 8)), (0.104, 0.5, 0.896));
        assert_eq!((at(13, 0), at(13, 4), at(13, 8)), (0., 4., 8.));
        assert!(at(13, 5) - at(13, 3) > 2. && at(13, 1) < 0.7);
    }

    // keys given straight to a clip animate exactly like the same keys wrapped in a function of time
    #[test]
    fn keys_at_once_match_frame_by_frame() {
        let t = tl("settings({ fps: 24 })
const all = [keys([0.5, 1], [0.2, 0.25], [0.2, 0.75], [-0.3, 0.1]), keys([0, 0], ['40%', 1, 'slowOut'], [2, 0.5]), keys([0.3, 0.7]),
  keys(['12.5%', 3], ['5.%', 1], ['.5%', 2], ['61.8.9%', 4], ['100%', 0]),
  keys([0, 0], [0.3, 1, 'step'], [0.5, 0.2, 'slowIn'], [0.7, 0.9, 'slowInSlowOut'], [0.9, -0.4, 'springOut'], [1.1, 0.3, 'overshootOut'], [1.25, 1, 'bounceOut'], [1.3, 0.5, 'linear']),
  keys([0, 0], [0.2, 0.5, 'smooth'], [0.5, -1, 'smooth'], [0.9, 2, 'smooth'], [1.2, 0, 'slowOut']), keys([0.6, 1, 'smooth'], [0.1, 0, 'smooth'], [0.9, 0.5, 'smooth'])]
const slow = k => (t, d) => k(t, d)
stack(all.flatMap(k => [k, slow(k)].map(v => text('a').for(1.3).opacity(0.5).opacity(v).rotate(v))))");
        let run = |v: &Val| match v {
            Val::Frames(n, s, _) => Val::Frames(*n, s.clone(), vec![]),
            v => v.clone(),
        };
        for pair in t.clips.chunks(2) {
            assert_eq!(
                (run(&pair[0].opacity), run(&pair[0].rotate)),
                (run(&pair[1].opacity), run(&pair[1].rotate))
            );
        }
        assert!(matches!((&t.clips[0].rotate, &t.clips[4].rotate), (Val::Frames(_, s, _), Val::Fixed(_)) if s.len() == 32));
        assert!(matches!(&t.clips[6].rotate, Val::Frames(_, s, _) if s[0] == 3. && s[31] < 0.1));
    }

    // keys times a number, or times other keys, give the very same numbers in either order as when asked
    // frame by frame, and keep the marks where they jump
    #[test]
    fn multiplied_keys_match_frame_by_frame() {
        let t = tl("settings({ fps: 24 })
const a = keys([0, 0.3], [0.4, 0.9, 'slowOut'], [0.8, 0.1, 'step']), b = keys([0.1, 1], ['50%', 0.4, 'smooth'], [-0.1, 0.7, 'smooth'])
const lead = text('l').for(1.3).opacity(b), read = (v, t, d) => typeof v === 'number' ? v : v(t, d)
stack(lead, [[a, 0.82, 0.82], [0.82, a, a], [a, b, b], [a, lead.opacity, b]].map(([x, y, z]) =>
  text('a').for(1.3).scale(x).scale(y).opacity((t, d) => read(x, t, d) * read(z, t, d))))");
        for c in &t.clips[1..] {
            let (Val::Frames(_, fast, jumps), Val::Frames(_, slow, _)) = (&c.scale, &c.opacity) else {
                panic!("{c:?}")
            };
            assert_eq!((fast, &jumps[..]), (slow, &[0.8 * 24.][..]));
        }
    }

    // keys read inside a function find their place without walking the whole list, and give the same
    // numbers as when given straight, also before the first key, after the last and at two keys in one place
    #[test]
    fn keys_read_in_a_function_are_looked_up() {
        let t = tl("Array.prototype.findIndex = () => { throw new Error('walked') }
const k = keys([0.2, 1], [0.5, 2], [0.5, 3], [0.7, 5, 'slowIn'], [0.9, 4])
stack(text('a').for(2).rotate(k), text('a').for(2).rotate(t => k(t)))");
        let (Val::Frames(_, a, _), Val::Frames(_, b, _)) = (&t.clips[0].rotate, &t.clips[1].rotate) else {
            panic!()
        };
        assert_eq!((a, a[0], a[59]), (b, 1., 4.));
    }

    // a step key or two keys at one time make the value jump: the timeline marks where, delay moves the
    // mark and scale and add keep it, and between two frames the value holds until the jump
    #[test]
    fn keys_mark_where_values_jump() {
        let t = tl("settings({ fps: 30 })
const k = keys([0, 0.25], [0.5, 0.75, 'step'])
stack(
  text('a').pos(k, delay(k, 0.11)).scale(k).rotate(add(k, 1)),
  text('b').pos(keys([0, 0], [0.4, 1], [0.4, 2], [0.6, 2, 'step']), keys([0, 0], [0.5, 1, 'smooth'])).opacity(keys([0.6, 1], [0.2, 0, 'step'])),
).for(1)");
        let jumps = |v: &Val| match v {
            Val::Frames(_, _, j) => j.clone(),
            Val::Fixed(_) => vec![],
        };
        let (a, b) = (&t.clips[0], &t.clips[1]);
        let (x, y) = (a.pos.0.as_ref().unwrap(), a.pos.1.as_ref().unwrap());
        assert_eq!(
            [jumps(x), jumps(y), jumps(&a.scale), jumps(&a.rotate)],
            [[15.], [(0.5 + 0.11) * 30.], [15.], [15.]]
        );
        assert_eq!(
            [x.mid(14.), x.mid(14.99), x.mid(15.), y.mid(18.29), y.mid(18.31)],
            [0.25, 0.25, 0.75, 0.25, 0.75]
        );
        assert_eq!(jumps(b.pos.0.as_ref().unwrap()), [0.4 * 30.]);
        assert!(jumps(b.pos.1.as_ref().unwrap()).is_empty() && jumps(&b.opacity).is_empty());
        let json = serde_json::to_string(&t).unwrap();
        assert!(json.contains(",0.75],[15.0]]"));
        assert_eq!(serde_json::from_str::<Timeline>(&json).unwrap(), t);
    }

    // a jump mark lands between the two frames whose samples jump, however the key time rounds, with
    // one or two delays and at 25, 30 and 50 frames a second, so the value holds right up to the mark
    #[test]
    fn jump_marks_sit_where_the_samples_jump() {
        for fps in [25, 30, 50] {
            let t = tl(&format!(
                "settings({{ fps: {fps} }})
const k = t => keys([0, 0], [t, 1, 'step'])
stack(Array.from({{ length: 199 }}, (_, i) => (i + 1) / 100).map(t => rect(1, 1).for(2.5).pos(k(t), delay(k(t), 0.25)).rotate(delay(delay(k(t), 0.1), 0.2))))"
            ));
            for c in &t.clips {
                for v in [c.pos.0.as_ref().unwrap(), c.pos.1.as_ref().unwrap(), &c.rotate] {
                    let Val::Frames(_, s, j) = v else { panic!("{v:?}") };
                    let k = s.iter().position(|x| *x == 1.).unwrap() as f64;
                    assert!(j.len() == 1 && k - 1. < j[0] && j[0] <= k, "{fps} {k} {j:?}");
                    assert_eq!([v.mid(k - 1.), v.mid(j[0] - 1e-3), v.mid(j[0]), v.mid(k)], [0., 0., 1., 1.]);
                }
            }
        }
    }

    // with motion blur on, a function of time that jumps between two frames, like a position that wraps round, marks
    // where on a clip with depth: the value carries on up to the jump and from it on; fast movement gets no mark,
    // nor does a value that jumps more often than every fourth frame
    #[test]
    fn functions_mark_where_they_jump() {
        let t = tl("settings({ fps: 30, shutter: 180 })
const wrap = t => (0.851 + 2.4 * t) % 1, whip = t => Math.min(Math.max((t - 0.5) * 30, 0), 1)
stack(
  rect(8, 8).pos(wrap, whip).rotate(t => 390 * t % 360).scale(t => 1 + Math.floor(t * 2 + 0.33)).depth(t => Math.floor(t * 10 + 0.3) / 10),
  rect(8, 8).pos(wrap, 0.5),
).for(1)");
        let jumps = |v: &Val| match v {
            Val::Frames(_, _, j) => j.clone(),
            Val::Fixed(_) => vec![],
        };
        let near = |v: &Val, at: &[f64]| {
            let j = jumps(v);
            assert!(
                j.len() == at.len() && j.iter().zip(at).all(|(j, x)| x < j && *j < x + 0.0626),
                "{j:?}"
            );
            j
        };
        let (a, b) = (&t.clips[0], &t.clips[1]);
        let (x, y) = (a.pos.0.as_ref().unwrap(), a.pos.1.as_ref().unwrap());
        let j = near(x, &[1.8625, 14.3625, 26.8625]);
        assert!((x.mid(1.5) - 0.971).abs() < 1e-6 && (x.mid(j[0] - 1e-3) - 1.).abs() < 6e-3 && x.mid(j[0]) < 6e-3);
        assert!(jumps(y).is_empty() && (y.mid(15.5) - 0.5).abs() < 1e-6);
        let j = near(&a.rotate, &[360. / 13.]);
        assert!((a.rotate.mid(j[0] - 1e-3) - 360.).abs() < 1. && a.rotate.mid(j[0]) < 1.);
        near(&a.scale, &[10.05, 25.05]);
        assert_eq!([a.scale.mid(10.04), a.scale.mid(10.2)], [1., 2.]);
        assert!(jumps(a.depth.as_ref().unwrap()).is_empty() && jumps(b.pos.0.as_ref().unwrap()).is_empty());
    }

    // a value read up to a frame past either end carries on at the speed it has there, so a clip's first
    // and last frames blur like the rest; with a jump at that end it holds, as does a value made of keys,
    // which says so with a mark before its first frame; a value that has limits, like a scale growing
    // from nothing, stays within what the script gave it
    #[test]
    fn values_carry_on_a_frame_past_their_ends() {
        let v = Val::Frames(1, vec![1., 2., 4.], vec![]);
        assert_eq!(
            [v.mid(-0.25), v.mid(-0.75), v.mid(-3.), v.mid(2.25), v.mid(2.75), v.mid(9.)],
            [0.75, 0.25, 0., 4.5, 5.5, 6.]
        );
        assert_eq!([v.kept(-0.75), v.kept(1.5), v.kept(2.75)], [1., 3., 4.]);
        assert_eq!(Val::Fixed(2.).kept(-0.75), 2.);
        let v = Val::Frames(1, vec![1., 2., 4.], vec![1.5]);
        assert_eq!([v.mid(-0.25), v.mid(2.25)], [0.75, 4.]);
        let v = Val::Frames(1, vec![1., 2., 4.], vec![-2.]);
        assert_eq!([v.mid(-0.25), v.mid(0.5), v.mid(2.25)], [1., 1.5, 4.5]);
        let v = Val::Frames(1, vec![1., 2., 4.], vec![4.]);
        assert_eq!([v.mid(-0.25), v.mid(1.5), v.mid(2.25)], [0.75, 3., 4.]);
    }

    // what a clip takes from a parent or from a clip it follows holds at an end where that clip is at rest just
    // beyond it: past its own frames when its own value holds there, inside them when its next value is the same;
    // so the two stay together, and where the other clip moves on, the taken value carries
    #[test]
    fn taken_values_hold_where_their_source_holds() {
        let t = tl("settings({ fps: 30, shutter: 180 })
const k = keys([0, 0.2], [4 / 30, 0.8])
const p = rect(60, 60).centered().pos(k, 0.5).depth(0), q = rect(60, 60).pos(k, t => 0.2 + t).depth(0).for(1)
cat(stack(p, rect(10, 10).parent(p), rect(10, 10).pos(p.pos.x, 0.2).depth(0)).for(5 / 30), stack(q, rect(10, 10).parent(q).for(5 / 30)))");
        let marks = |v: &Val| match v {
            Val::Frames(_, _, j) => j.clone(),
            Val::Fixed(_) => vec![],
        };
        let own = marks(t.clips[0].pos.0.as_ref().unwrap());
        assert_eq!(own, [-2., 6.]);
        assert_eq!(
            [marks(&t.clips[1].rig[0].x), marks(t.clips[2].pos.0.as_ref().unwrap())],
            [own.clone(), own]
        );
        assert_eq!([marks(&t.clips[4].rig[0].x), marks(&t.clips[4].rig[0].y)], [vec![-2., 6.], vec![]]);
    }

    // keys hold before the clip only when the first key is not before it, and after it only when the last key is not
    // after its last frame, so a keyed move that the clip cuts short carries on; a wait or an offset moves with them;
    // a sudden key outside the clip is no mark, so it is not taken for a hold
    #[test]
    fn keys_say_at_which_ends_they_hold() {
        let t = tl("settings({ fps: 30, shutter: 180 })
const ends = keys([0, 0.2], [4 / 30, 0.8]), cut = keys([0, 0.2], [1, 0.8]), late = keys([0.05, 0.2], [-0.05, 0.8])
stack(
  rect(8, 8).pos(ends, cut).rotate(delay(ends, -1 / 30)).scale(late).depth(add(ends, 1)),
  rect(8, 8).pos(ends, t => ends(t)).depth(0),
  rect(8, 8).pos(ends, cut),
).for(5 / 30)");
        let marks = |v: &Val| match v {
            Val::Frames(_, _, j) => j.clone(),
            Val::Fixed(_) => vec![],
        };
        let (a, b, c) = (&t.clips[0], &t.clips[1], &t.clips[2]);
        let pos = |c: &Clip| [c.pos.0.as_ref().unwrap(), c.pos.1.as_ref().unwrap()].map(marks);
        assert_eq!(pos(a), [vec![-2., 6.], vec![-2.]]);
        assert_eq!(
            [marks(&a.rotate), marks(&a.scale), marks(a.depth.as_ref().unwrap())],
            [vec![6.], vec![-2., 6.], vec![-2., 6.]]
        );
        assert_eq!([pos(b), pos(c)], [[vec![-2., 6.], vec![]], [vec![], vec![]]]);
        assert_eq!(Val::Frames(1, vec![3.], vec![]).mid(0.25), 3.);
        let t = tl("settings({ fps: 30, shutter: 180 })
stack(rect(8, 8).pos(keys([0, 0.2], [2, 0.8], [3, 0.1, 'step']), delay(keys([0, 0.2], [0.5, 0.1, 'step'], [2, 0.8]), -1)).depth(0)).for(0.5)");
        assert_eq!(pos(&t.clips[0]), [vec![-2.], vec![]]);
    }

    // eased keys worked out all at once give the very same numbers as the keys asked frame by frame
    #[test]
    fn eased_keys_at_once_are_exact() {
        tl("settings({ fps: 60 })
const k = [[0.1, 123456789.123, 'overshootOut'], [0.6, 0, 'overshootOut'], [0.9, -3.5, 'bounceOut'], [1.2, 1e-9, 'springOut'],
  [1.5, 7, 'smooth'], [1.8, -0, 'smooth'], [2.1, 2, 'slowInSlowOut'], [2.5, 0.25, 'slowIn'], [3, 1, 'step']]
const f = keys(...k), all = __ramp(k, 4, 240, 60, [1 / 3])
if (!all.every((v, i) => Object.is(v, f(i / 60 - 1 / 3, 4)))) throw new Error('eased keys differ')
text('a')");
    }
    // each clip records the column where its call starts, so two clips made on one line can be told apart
    #[test]
    fn clips_record_their_column() {
        let t =
            tl("const a = text(\"h\u{e9}\"), b = rect(4, 4)\nstack(a, b,\n    color(\"#000\").for(2), stack(text(\"x\").for(1)).merge())");
        let at: Vec<(u32, u32, u32)> = t.clips.iter().map(|c| (c.home, c.col, c.line)).collect();
        assert_eq!(at, [(1, 11, 1), (1, 27, 1), (3, 5, 3), (0, 0, 3), (3, 33, 3)]);
    }

    // a bezier() ease worked out natively, alone or for all keys at once, gives the very same numbers as the
    // curve solved in the script
    #[test]
    fn bezier_eases_are_exact() {
        tl("settings({ fps: 60 })
const solved = (x1, y1, x2, y2) => x => {
  const B = (p, q, s) => 3 * p * s * (1 - s) ** 2 + 3 * q * s * s * (1 - s) + s ** 3
  let lo = 0, hi = 1
  for (let i = 0; i < 24; i++) B(x1, x2, (lo + hi) / 2) < x ? lo = (lo + hi) / 2 : hi = (lo + hi) / 2
  return B(y1, y2, (lo + hi) / 2)
}
for (const c of [[0.3, 0, 0.6, 1], [0.65, 0, 0.15, 1], [0, 0, 1, 1], [0.2, -1.7, 0.4, 2.3], [2, 0.1, -1, 0.9]]) {
  const ease = bezier(...c), own = solved(...c)
  for (const x of [0, 1e-9, 0.1, 1 / 3, 0.5, 0.75, 0.999, 1, -1, 2, NaN]) if (!Object.is(ease(x), own(x))) throw new Error('ease differs at ' + x)
  const k = e => [[0.1, 5, e], [0.6, 0.25, e], [1.1, -3.5, 'smooth'], [1.4, 7, 'smooth'], [1.7, 1e-9, e]]
  const f = keys(...k(own)), all = __ramp(k(ease), 2, 120, 60, [1 / 3], [0, 1, 4].reduce((a, j) => (a[j] = c, a), Array(5).fill()))
  if (!all.every((v, i) => Object.is(v, f(i / 60 - 1 / 3, 2)))) throw new Error('keys differ')
}
text('a')");
    }

    // the timeline is written as the very same text JSON.stringify writes, and swapping JSON.stringify does not change it
    #[test]
    fn timeline_text_matches_json_stringify() {
        tl(
            r#"const v = [0, -0, 1 / 3, 1e21, 1e20, 1e-7, 1e-6, 5e-324, -1.7976931348623157e308, NaN, -Infinity, 2 ** 31, -(2 ** 31),
  'a"b\\c\n\t\r\b\f\u0001\u001f\u007f\u00ff é😀\u2028', '\ud800x\udc00', '', true, false, null, [undefined, () => 1, Symbol(), , 3],
  { a: undefined, b: () => 1, [Symbol()]: 1, 2: 'x', 1: 'y', '-1': 0, 'k"\n': [[{}], []] }, Object.defineProperty({ c: 1 }, 'h', { value: 1 }),
  Object.assign([1, 2], { x: 1 }), Object.create(null)]
const odd = [new Date(0), { a: { toJSON: () => 1 } }, new Proxy({}, {}), new Number(1), Object.defineProperty({}, 'g', { get: () => 1, enumerable: true }), 1n]
if (__json(v) !== JSON.stringify(v) || odd.some(o => __json(o) !== undefined) || __json(undefined) !== undefined) throw new Error('differs')
text('a')"#,
        );
        let swapped = "const j = JSON.stringify\nJSON.stringify = v => j({ ...v, size: [4e8, 4e8] })\ntext('a')";
        assert_eq!(tl(swapped), tl("const j = JSON.stringify\nconst k = j\ntext('a')"));
    }

    // keys held back with delay() animate exactly like the same delayed keys wrapped in a function of time
    #[test]
    fn delayed_keys_at_once_match_frame_by_frame() {
        let t = tl("settings({ fps: 24 })
const all = [keys([0, 0], [0.4, 1]), keys([0.5, 1], [0.2, 0.25], [-0.3, 0.1]), keys([0, 0], ['40%', 1, 'slowOut'], [2, 0.5, 'smooth'], [2.5, 1, 'smooth'])]
const slow = k => (t, d) => k(t, d)
const late = k => delay(delay(k, 0.07), -0.3)
stack(all.flatMap(k => [k, slow(k)].map(v => text('a').for(1.3).opacity(delay(v, 0.11)).rotate(late(v)))))");
        for pair in t.clips.chunks(2) {
            assert_eq!((&pair[0].opacity, &pair[0].rotate), (&pair[1].opacity, &pair[1].rotate));
        }
        assert!(matches!(&t.clips[0].opacity, Val::Frames(_, s, _) if s[2] == 0. && s[31] == 1.));
    }

    // animated values are the same numbers before and after the timeline is saved and reopened, and a
    // value that never changes stays one number
    #[test]
    fn frame_values_arrive_as_written() {
        let odd = [
            0.9311594069004059,
            1.1078019738197327,
            0.11360756680369377,
            2.2057770490646362,
            1e-9,
            12345678.9,
        ];
        let t = tl(&format!(
            "settings({{ fps: 6 }})\nconst v = {odd:?}\ntext('a').for(1).rotate(t => v[Math.round(t * 6)]).opacity(t => -0).pos(t => t ? -0 : 1, t => -t * 1e-320)"
        ));
        let read: Vec<f32> = odd.iter().map(|v| serde_json::from_str(&v.to_string()).unwrap()).collect();
        let c = &t.clips[0];
        assert!(matches!(&c.rotate, Val::Frames(3, s, _) if *s == read && s[0] != odd[0] as f32));
        assert!(
            matches!(&c.pos, (Some(Val::Frames(_, x, _)), Some(Val::Frames(_, y, _))) if x[1].is_sign_positive() && y[1].is_sign_negative())
        );
        assert!(matches!(c.opacity, Val::Fixed(v) if v == 0. && v.is_sign_positive()));
    }

    // a clip following another clip's animated value gets the same motion whether the leader uses keys or
    // a function of time
    #[test]
    fn follows_at_once_match_frame_by_frame() {
        let t = tl("settings({ fps: 24 })
const slow = k => (t, d) => k(t, d)
const all = [keys([0, 0.1], [1, 0.5], ['90%', 0.9]), keys([0.2, 1], [1.5, 0, 'bounceOut'], [3, 0.4, bezier(0.2, 0.1, 0.3, 0.9)]), keys([0, 0], [2, 1, x => x * x])]
stack(...all.flatMap((k, i) => [k, slow(k)].map(v => {
  const lead = text('lead').for(3).pos(v, 0.5).opacity(0.5).opacity(v).rotate(v)
  const tag = text('tag').for(4).pos(lead.pos.x, add(lead.pos.x, 0.1)).opacity(mul(lead.opacity, 0.5)).rotate(lead.rotate).scale(add(lead.opacity, 1))
  return i ? [lead.at(1), tag, text('far').for(2).pos(tag.pos).at(2)] : [tag]
})))");
        let tags: Vec<_> = t.clips.iter().filter(|c| c.src != "lead").collect();
        let moves = |c: &Clip| (c.pos.clone(), c.opacity.clone(), c.rotate.clone(), c.scale.clone());
        for (a, b) in [(0, 1), (2, 4), (3, 5), (6, 8), (7, 9)] {
            assert_eq!(moves(tags[a]), moves(tags[b]));
        }
        assert!(matches!(&tags[2].pos.0, Some(Val::Frames(_, s, _)) if s.len() == 96 && s[0] == 1. && s[95] != s[40]));
    }

    // animated text comes back unchanged after the timeline is saved and loaded, and a still clip is saved
    // as plain numbers
    #[test]
    fn motion_round_trip() {
        let t = tl("text('ab cd\\nef').for(1).pos(null, t => t)
  .each('word', (i, n) => ({ opacity: delay(t => t, i / 4), x: n }))
  .shown(0.5).scale(2).scale(t => t).rotate(90)");
        let c = &t.clips[0];
        let names: Vec<_> = c.vals().map(|v| v.0).collect();
        assert_eq!(names, ["scale", "y", "opacity", "rotate", "shown"]);
        assert!(matches!((&c.scale, &c.pos.1), (Val::Frames(3, s, _), Some(Val::Frames(1, ..))) if s[15] == 1.));
        let span: Vec<_> = c.parts.iter().map(|p| (p.from, p.to, p.x.at(0))).collect();
        assert_eq!(span, [(0, 2, 3.), (3, 5, 3.), (6, 8, 3.)]);
        assert!(matches!(c.parts[1].opacity, Val::Frames(2, ..)));
        let json = serde_json::to_string(&t).unwrap();
        assert!(json.contains("\"rotate\":90.0,\"shown\":0.5,\"parts\":[{\"from\":0,\"to\":2,\"opacity\":[2,["));
        assert_eq!(serde_json::from_str::<Timeline>(&json).unwrap(), t);
        let plain = serde_json::to_value(tl("color('#f00').scale(0.5).pos(0.1)")).unwrap();
        assert_eq!(plain["clips"][0]["scale"], 0.5);
        assert_eq!(plain["clips"][0]["pos"], serde_json::json!([0.1, null]));
        assert!(plain["clips"][0].get("parts").is_none());
    }

    // a wrongly written animation or shape call gives an error that names the script line of the mistake
    #[test]
    fn motion_errors_name_the_line() {
        for (src, line) in [
            ("text('a')\n  .scale('big')", 2),
            ("const k =\n  keys([0, 0], [1, 1, 'slow'])\ntext('a')", 2),
            ("color('#f00')\n  .shown(1)", 2),
            ("text('a')\n\n  .opacity(t => 'x')", 3),
            ("color('#f00')\n\n\n  .for(1)\nrect(10)", 5),
            ("stack(\n  line(0, 0, 1, '1'))", 2),
            ("text('a', {\n  align: 'middle' })", 1),
            ("rect(10, 10)\n  .shown(1)", 2),
        ] {
            let e = fails(&scratch("motion"), src);
            assert!(e.contains(&format!("line {line}: ")), "{e}");
        }
    }

    // a clip that follows another clip's position or opacity reads it at the same moment on the timeline,
    // even when the two start at different times
    #[test]
    fn follows_on_the_timeline_clock() {
        let t = tl("settings({ fps: 10 })
const title = text('t').for(2).pos(0.5, keys([0, 0], [1, 1])).opacity(keys([0, 0], [2, 1]))
const tag = text('g').for(4).pos(title.pos.x, add(title.pos.y, -0.25)).opacity(mul(title.opacity, 0.5))
const both = text('b').for(1).pos(title.pos).scale(title.scale).rotate(tag.pos.y)
const far = text('f').for(1).opacity(tag.opacity)
stack(title.at(1), tag, both.at(1.5), far.at(2), title.at(9))");
        let c = &t.clips;
        let near = |v: f64| (v * 1e4).round() / 1e4;
        let y = |n: usize, i| near(c[n].pos.1.as_ref().unwrap().at(i));
        assert_eq!((c[0].start, y(0, 5), y(0, 15)), (1., 0.5, 1.));
        assert_eq!((y(1, 0), y(1, 10), y(1, 15), y(1, 20), y(1, 39)), (-0.25, -0.25, 0.25, 0.75, 0.75));
        assert_eq!(
            (c[1].pos.0.clone(), c[2].pos.0.clone(), c[2].scale.clone()),
            (Some(Val::Fixed(0.5)), Some(Val::Fixed(0.5)), Val::Fixed(1.))
        );
        let dim = |n: usize, i| near(c[n].opacity.at(i));
        assert_eq!((dim(1, 5), dim(1, 20), dim(1, 39)), (0., 0.25, 0.475));
        assert_eq!(
            (y(2, 0), y(2, 5), near(c[2].rotate.at(0)), near(c[2].rotate.at(9))),
            (0.5, 1., 0.25, 0.75)
        );
        assert_eq!((dim(3, 0), dim(3, 5)), (0.25, 0.375));
        assert!(matches!(
            (&c[1].pos.1, &c[3].opacity),
            (Some(Val::Frames(3, ..)), Val::Frames(5, ..))
        ));
    }

    // following a value the other clip never set uses where it sits by default, and following a clip that
    // is never shown still works
    #[test]
    fn follows_defaults_and_unplaced_clips() {
        let t = tl("settings({ fps: 10 })
const a = text('a', { size: 100 }).for(1).scale(keys([0, 1], [1, 2]))
const l = line(0.2, 0.4, 0.6, 0.4, { width: 10 })
let c = text('c')
const d = text('d').opacity(c.opacity)
c = c.opacity(mul(d.opacity, 0.5))
stack(text('b').for(2).pos(a.pos).rotate(a.rotate).opacity(a.opacity).shown(a.scale), color('#f00').pos(l.pos.x, l.pos.y), c, d)");
        let (b, near) = (&t.clips[0], |v: f64| (v * 1e6).round() / 1e6);
        let at = |v: &Option<Val>, i| near(v.as_ref().unwrap().at(i));
        assert_eq!(
            (at(&b.pos.0, 0), at(&b.pos.1, 0)),
            (near(0.5 - 50. / 1920.), near(0.5 - 25. / 1080.))
        );
        assert_eq!(
            (at(&b.pos.0, 5), at(&b.pos.0, 15)),
            (near(0.5 - 75. / 1920.), near(0.5 - 95. / 1920.))
        );
        assert_eq!(
            (b.rotate.clone(), b.opacity.clone(), near(b.shown.at(19))),
            (Val::Fixed(0.), Val::Fixed(1.), 1.9)
        );

        assert_eq!(
            t.clips[1].pos,
            (Some(Val::Fixed(0.4 - 5. / 1920.)), Some(Val::Fixed(0.4 - 2.5 / 1080.)))
        );
        assert_eq!(
            (t.clips[2].opacity.clone(), t.clips[3].opacity.clone()),
            (Val::Fixed(0.5), Val::Fixed(1.))
        );
    }

    // following a clip's pos gives the point its pos places, its middle when it is centered, so a centered
    // clip that follows a centered clip sits on it, as a plain one does on a plain one
    #[test]
    fn follows_the_point_pos_places() {
        let t = tl("settings({ fps: 10 })
const a = text('a', { size: 100 }).for(1).pos(0.5, 0.25).centered().scale(keys([0, 1], [1, 2]))
const b = text('b', { size: 100 }).pos(0.2, 0.3)
const c = text('c', { size: 100 }).centered()
stack(a, text('d').pos(a.pos).centered(), text('e').pos(a.pos), text('f').pos(b.pos), text('g').pos(c.pos).centered(), text('h').pos(add(a.pos.x, 0.1), mul(a.pos.y, 2))).for(1)");
        let pos = |n: usize| t.clips[n].pos.clone();
        let fixed = |x, y| (Some(Val::Fixed(x)), Some(Val::Fixed(y)));
        assert_eq!((pos(1), pos(2), pos(3)), (fixed(0.5, 0.25), fixed(0.5, 0.25), fixed(0.2, 0.3)));
        assert_eq!((pos(4), pos(5)), (fixed(0.5, 0.5), fixed(0.6, 0.5)));
    }

    // delay() on a followed value reads the other clip that many seconds earlier on the timeline, and a
    // clip that follows a delayed follower adds both delays
    #[test]
    fn delayed_follows_read_earlier() {
        let t = tl("settings({ fps: 10 })
const a = text('a').for(2).scale(keys([0, 1], [1, 2])).pos(keys([0, 0.1], [1, 0.6]), 0.3)
const b = text('b').for(2).scale(delay(a.scale, 0.5)).pos(delay(a.pos.x, 0.5), add(delay(delay(a.pos.x, 0.2), 0.3), 0.1))
stack(a, b, text('c').for(1).at(1).scale(delay(b.scale, 0.5)))");
        let at = |v: &Val, i| (v.at(i) * 1e4).round() / 1e4;
        let (b, c) = (&t.clips[1], &t.clips[2]);
        let (x, y) = (b.pos.0.as_ref().unwrap(), b.pos.1.as_ref().unwrap());
        assert_eq!((at(&b.scale, 5), at(&b.scale, 10), at(&b.scale, 19)), (1., 1.5, 2.));
        assert_eq!((at(x, 0), at(x, 10), at(y, 10)), (0.1, 0.35, 0.45));
        assert_eq!((at(&c.scale, 0), at(&c.scale, 5)), (1., 1.5));
    }

    // reading a followed value inside a function of time, by calling it or as a number, names the value,
    // the ways to follow it and the line of the function, and a followed value returned from a function or
    // given where a time belongs keeps the error it had before
    #[test]
    fn follows_read_in_a_function_name_the_line() {
        let dir = scratch("follow-read");
        let says = |read: &str| {
            fails(
                &dir,
                &format!("const ctrl = text('a').pos(0.2, 0.5).scale(2)\ntext('b').for(1)\n  .{read}"),
            )
        };
        for (read, name) in [
            ("pos(t => ctrl.pos.x(t) + 0.1, 0.5)", "ctrl.pos.x"),
            ("pos(0.5, t => ctrl.pos.y * 2)", "ctrl.pos.y"),
            ("scale(t => ctrl.scale(t) * 2)", "ctrl.scale"),
            ("opacity(t => ctrl.opacity / 2)", "ctrl.opacity"),
        ] {
            let want = format!(
                "line 3: {name} cannot be read inside a function: give it to a property as it is, or write add({name}, 0.1) or mul({name}, 2) for an offset or a multiple, or delay({name}, 0.5) to follow it later"
            );
            assert_eq!(says(read), want);
        }
        for (read, want) in [
            ("opacity(t => ctrl.opacity)", "a function of time must return a number"),
            ("scale(t => ctrl.scale)", "a function of time must return a number"),
            ("opacity(mul(t => ctrl.opacity, 2))", "a function of time must return a number"),
            (
                "for(ctrl.scale)",
                "for takes a time above 0, in seconds or \"m:ss\", up to 24 hours",
            ),
            ("at(ctrl.pos.x)", "at takes a time, in seconds or \"m:ss\", up to 24 hours"),
        ] {
            assert_eq!(says(read), format!("line 3: {want}"));
        }
        let arm = "const dot = rect(10, 10).pos(0.2, 0.5)\nconst arm = path([[t => dot.pos.x * 1, 0.4], [0.8, 0.6]], { width: 4 })\nstack(dot, rect(20, 20).parent(arm)).for(2)";
        assert!(fails(&dir, arm).starts_with("line 2: dot.pos.x cannot be read inside a function"));
    }

    // keys read from a script with the time alone give their value, and keys timed from the end or by a
    // share ask for the clip's length when it is left out
    #[test]
    fn keys_read_with_the_time_alone() {
        let t = tl("settings({ fps: 10 })
const k = keys([0, 0], [1, 1])
const half = keys([0, 0], ['50%', 1])
text('a').for(2).pos(t => k(t), (t, d) => half(t, d)).opacity(k(0.5))");
        let c = &t.clips[0];
        let (x, y) = (c.pos.0.as_ref().unwrap(), c.pos.1.as_ref().unwrap());
        let near = |v: f64| (v * 1e4).round() / 1e4;
        assert_eq!((near(x.at(5)), near(x.at(15)), near(y.at(5)), near(y.at(15))), (0.5, 1., 0.5, 1.));
        assert_eq!(c.opacity, Val::Fixed(0.5));
        for time in ["-0.5", "'30%'"] {
            assert_eq!(
                fails(
                    &scratch("keys-alone"),
                    &format!("const k = keys([0, 0], [{time}, 1])\ntext('a')\n  .pos(t => k(t), 0.5)")
                ),
                "line 3: keys with a time like -0.5 or \"30%\" need the clip's length to be read: give it, like (t, d) => k(t, d)"
            );
        }
    }

    // trying to follow something that cannot be followed gives a clear message that names the line
    #[test]
    fn follow_errors_name_the_line() {
        for (src, line, says) in [
            (
                "const a = text('a')\ntext('b')\n  .opacity(a.pos)",
                3,
                "opacity cannot follow a.pos ",
            ),
            ("const a = text('a')\ntext('b')\n  .pos(a.pos, 0.5)", 3, "pos cannot follow a.pos "),
            ("const a = text('a')\ntext('b').rotate(a.for)", 2, "rotate cannot follow a.for "),
            (
                "const a = text('a')\n\ntext('b').scale(stack(a).scale)",
                3,
                "scale cannot follow a group.scale ",
            ),
            (
                "const a = text('a')\ntext('b')\n  .each('char', () => ({ x: a.pos.x }))",
                3,
                "each x cannot follow a.pos.x ",
            ),
            (
                "const a = text('a')\ntext('b').pos(\n  add(a.pos, 0.1))",
                3,
                "add cannot follow a.pos ",
            ),
            (
                "const a = text('a')\ntext('b').pos(\n  mul(a.pos.x, a.pos.y))",
                3,
                "mul is written mul(",
            ),
            (
                "const a = text('a')\ntext('b').pos(\n  delay(a.pos, 0.5))",
                3,
                "delay cannot follow a.pos ",
            ),
            ("const a = text('a')\ntext('b').opacity('a.opacity')", 2, "opacity takes a number"),
            (
                "const b = text('b')\n  .pos(a.pos)\n\nconst a = text('a')",
                2,
                "a is defined below, on line 4",
            ),
        ] {
            let e = fails(&scratch("follow"), src);
            assert!(e.contains(&format!("line {line}: {says}")), "{e}");
        }
    }

    // rect(), line() and text backgrounds keep their settings, and timeline files saved before those
    // existed still load
    #[test]
    fn shapes_and_plates() {
        let t = tl("stack(
  rect(400.4, 120, { color: '#0008', radius: 12 }).for(2).pos(0.1, 0.2),
  line(0.1, 0.5, 0.9, 0.5),
  line(0, 0, 1, 1, { color: '#f00', width: 9 }).rotate(keys([0, 0], [1, 90])),
  text('a', { background: '#00000080', align: 'left' }),
  caption('b'),
)");
        let c = &t.clips;
        assert_eq!(
            (c[0].kind, c[0].w, c[0].h, c[0].radius, c[0].color.as_str()),
            (Kind::Rect, 400, 120, 12., "#0008")
        );
        assert_eq!(
            (c[1].kind, c[1].ends, c[1].size, c[1].color.as_str()),
            (Kind::Line, [0.1, 0.5, 0.9, 0.5], 4., "#ffffff")
        );
        assert!(matches!((c[2].size, &c[2].rotate), (9., Val::Frames(4, ..))));
        assert_eq!((c[3].background.as_str(), c[3].align.as_str()), ("#00000080", "left"));
        assert_eq!((c[4].background.as_str(), c[4].align.as_str(), c[4].end), ("", "", 2.));
        let json = serde_json::to_value(&t).unwrap();
        let mut old = json.clone();
        for c in old["clips"].as_array_mut().unwrap() {
            for k in ["radius", "ends", "background", "align"] {
                c.as_object_mut().unwrap().remove(k);
            }
        }
        let old: Timeline = serde_json::from_value(old).unwrap();
        assert_eq!((old.clips[4].clone(), old.clips[0].radius), (c[4].clone(), 0.));
        assert_eq!(serde_json::from_value::<Timeline>(json).unwrap(), t);
    }

    // settings() takes fps, preview quality and proxy, and a value that is not allowed gives an error
    // naming its line
    #[test]
    fn settings_check_their_values() {
        let t = tl("settings({ fps: 24 })\ntext('a')");
        assert_eq!((t.fps, t.preview.as_str(), t.proxy), (24, "auto", true));
        let t = tl("settings({ preview: 'half', proxy: false })\ntext('half')");
        assert_eq!((t.preview.as_str(), t.proxy), ("half", false));
        for (src, says) in [
            (
                "text('a')\nsettings({ preview: 'big' })",
                "line 2: preview is \"auto\", \"full\", \"half\" or \"quarter\"",
            ),
            (
                "settings({ fps: 30 })\n\nsettings({ proxy: 'no' })\ntext('a')",
                "line 3: proxy is true or false",
            ),
            (
                "text('a')\nsettings({ preview: null })",
                "line 2: preview is \"auto\", \"full\", \"half\" or \"quarter\"",
            ),
            ("settings({ proxy: null })\ntext('a')", "line 1: proxy is true or false"),
            (
                "\nsettings ({ preview: 'big' })\ntext('a')",
                "line 2: preview is \"auto\", \"full\", \"half\" or \"quarter\"",
            ),
            (
                "globalThis.settings({ fps: 0 })\ntext('a')",
                "line 1: fps takes a whole number from 1 to 240",
            ),
            ("text('a')\n\nglobalThis.settings({ proxy: 1 })", "line 3: proxy is true or false"),
            (
                "text('a')\nconst s = settings\nconst f = () =>\n  s({ fps: 0.5 })\nf()",
                "line 4: fps takes a whole number from 1 to 240",
            ),
        ] {
            let e = fails(&scratch("settings"), src);
            assert!(e.contains(says), "{e}");
        }
    }

    // .loop(2) repeats a clip back to back, and .shift(1) moves every repeat one second later
    #[test]
    fn shift_loop_speed() {
        let t = tl("stack(text('x').for(2).loop(2).shift(1), color('#f00'))");
        let span: Vec<_> = t.clips.iter().map(|c| (c.start, c.end)).collect();
        assert_eq!(span, [(1., 3.), (3., 5.), (0., 5.)]);
    }

    // .for() written before .loop() is the length of one repeat; written after, it is the length of the whole
    // clip and cuts the repeats there, and a .for() longer than all the repeats leaves them as they are with a note
    #[test]
    fn for_after_loop_is_the_whole_length() {
        let spans = |src: &str| {
            let t = tl(src);
            (t.clips.iter().map(|c| (c.start, c.end)).collect::<Vec<_>>(), t.duration, t.note)
        };
        let cut = vec![(0., 1.), (1., 2.), (2., 2.5)];
        assert_eq!(spans("text('a').for(10).loop(3)").1, 30.);
        assert_eq!(spans("text('a').for(1).loop(3).for(2.5)"), (cut.clone(), 2.5, String::new()));
        assert_eq!(
            spans("color('#000').for(1).loop(3).for(3)"),
            (vec![(0., 1.), (1., 2.), (2., 3.)], 3., String::new())
        );
        assert_eq!(
            spans("text('a').for(1).loop(3)\n  .for(30)"),
            (
                vec![(0., 1.), (1., 2.), (2., 3.)],
                3.,
                "line 2: for(30) is longer than the 3 repeats, which last 3 seconds".into()
            )
        );
        assert_eq!(spans("text('a').loop(3).for(6)").0, [(0., 2.), (2., 4.), (4., 6.)]);
        assert_eq!(spans("cat(text('a').for(1), text('b').for(1)).loop(2).for(2.5)").0, cut);
        assert_eq!(
            spans("stack(rect(9, 9).for(1), text('b')).loop(3).for(1.5)").0,
            [(0., 1.), (0., 1.), (1., 1.5), (1., 1.5)]
        );
        assert_eq!(
            spans("stack(color('#000').for(9), text('a').for(1).loop(3).for(2.5).loop(2).at(1))").0[1..],
            [(1., 2.), (2., 3.), (3., 3.5), (3.5, 4.5), (4.5, 5.5), (5.5, 6.)]
        );
    }

    // a time written like '-1:30' counts the whole minute and a half backwards
    #[test]
    fn negative_written_times() {
        let t = tl("stack(text('a').for(100), text('b').for(1).at(95).shift('-1:30'), text('c').for(1).at('1:00').shift(' -0:05.5'))");
        let span: Vec<_> = t.clips.iter().map(|c| (c.start, c.end)).collect();
        assert_eq!(span, [(0., 100.), (5., 6.), (54.5, 55.5)]);
    }

    // a dissolve leaves a cat as long as it was: the clips beside it each grow half its length towards the other and
    // say so, one at an end of the cat grows nothing, both clips name the dissolve they share, a length given to the
    // cat still ends the clips inside, a fade is no longer than its clip between the cuts, and a camera or light
    // inside a side names its dissolve too; a dissolve outside a cat, two in a row, one with a method, one in a cat
    // with no picture or one longer than its clips is an error on its line
    #[test]
    fn dissolves_keep_the_length() {
        let t = tl("cat(text('a').for(2), dissolve(), text('b').for(2), dissolve(0.5), color('#000').for(3), dissolve())");
        let span: Vec<_> = t.clips.iter().map(|c| (c.start, c.end, c.handles)).collect();
        assert_eq!(span, [(0., 2.5, (0., 0.5)), (1.5, 4.25, (0.5, 0.25)), (3.75, 7., (0.25, 0.))]);
        assert_eq!(t.duration, 7.);
        let sides = |n: usize| t.clips[n].dissolves.iter().map(|v| (v.0, v.1, v.2, v.3, v.4)).collect::<Vec<_>>();
        assert_eq!(sides(0), [(0., 2.5, 0., 1., true)]);
        assert_eq!(sides(1), [(0., 2.75, 1., 0., true), (0., 2.75, 0., 0.5, true)]);
        assert_eq!(sides(2), [(0., 3.25, 0.5, 0., true), (0., 3.25, 0., 1., true)]);
        let id = |n: usize, i: usize| t.clips[n].dissolves[i].5;
        assert!(id(0, 0) == id(1, 0) && id(1, 1) == id(2, 0) && id(0, 0) != id(1, 1) && id(2, 1) != id(2, 0));
        let plain = tl("cat(text('a').for(2), text('b').for(2))");
        assert!(plain.clips.iter().all(|c| c.dissolves.is_empty() && c.handles == (0., 0.)));
        let nested = tl("cat(text('a').for(2), dissolve(), stack(color('#000').for(2), text('b').at(1)), dissolve(), text('c').for(2))");
        let span: Vec<_> = nested.clips.iter().map(|c| (c.start, c.end)).collect();
        assert_eq!(span, [(0., 2.5), (1.5, 4.5), (3., 4.5), (3.5, 6.)]);
        let cut = tl("cat(color('#f00').for(2), dissolve(), color('#00f').for(2)).for(2.2)");
        let ends: Vec<_> = cut.clips.iter().map(|c| (c.start, c.end)).collect();
        assert_eq!((cut.duration, ends), (2.2, vec![(0., 2.2), (1.5, 2.2)]));
        let long = tl("cat(text('a').for(2), dissolve(), text('b').for(2).fade(3), dissolve(), text('c').for(2))");
        assert_eq!(long.clips[1].fade, (2., 2.));
        let shots = tl("cat(stack(camera(), light(), text('a').for(2)), dissolve(), stack(camera(), text('b').for(2)))");
        let rigs = shots.clips.iter().filter(|c| matches!(c.kind, Kind::Camera | Kind::Light));
        let sides: Vec<_> = rigs.map(|c| (c.start, c.end, c.dissolves[0].2 > 0., c.dissolves[0].5)).collect();
        let id = shots.clips[2].dissolves[0].5;
        assert_eq!(sides, [(0., 2.5, false, id), (0., 2.5, false, id), (1.5, 4., true, id)]);
        let dir = scratch("dissolves");
        let between = "dissolve goes between two clips of a cat, like cat(a, dissolve(), b)";
        for (src, want) in [
            ("stack(text('a'),\n  dissolve())", format!("line 2: {between}")),
            ("text('a')\ndissolve()", format!("line 2: {between}")),
            (
                "cat(text('a'),\n  dissolve(), dissolve(), text('b'))",
                "line 2: two dissolves in a row: a dissolve goes between two clips, like cat(a, dissolve(), b)".into(),
            ),
            (
                "cat(empty().for(2),\n  dissolve(), empty().for(2))",
                "line 2: dissolve mixes one picture into the next, and this cat has no clip with a picture: sounds in a cat all start together, so fade each one instead, like .fade(1)".into(),
            ),
            (
                "cat(text('a'), dissolve()\n  .for(2), text('b'))",
                "line 2: for does not go on a dissolve: it sits between two clips of a cat as it is, like cat(a, dissolve(), b)".into(),
            ),
            (
                "cat(text('a').for(1),\n  dissolve(3),\n  text('b').for(4))",
                "line 2: dissolve(3) takes 1.5 seconds of a, which has 1 second to give: shorten the dissolve or lengthen the clip".into(),
            ),
            (
                "const b = text('b').for(1)\ncat(text('a').for(4), dissolve(),\n  b, dissolve(1.5), text('c').for(4))",
                "line 3: dissolve(1.5) takes 0.75 seconds of b, which has 0.5 seconds to give: shorten the dissolve or lengthen the clip"
                    .into(),
            ),
            (
                "cat(text('a'), dissolve(0), text('b'))",
                "line 1: dissolve takes its length in seconds, above 0, like dissolve(0.5)".into(),
            ),
        ] {
            assert_eq!(fails(&dir, src), want, "{src}");
        }
    }

    // .for() on a group cuts the clips inside at its end, .loop() repeats the whole group, and .trim() on
    // a stack is an error on its line
    #[test]
    fn groups_cut_and_repeat() {
        let t = tl("cat(stack(color('#000').for(4), text('a').at(3)).merge().for(2), stack(rect(9, 9).for(1), text('b')).loop(2))");
        let span: Vec<_> = t.clips.iter().map(|c| (c.start, c.end)).collect();
        assert_eq!(span, [(0., 2.), (0., 2.), (2., 3.), (2., 3.), (3., 4.), (3., 4.)]);
        assert_eq!((t.clips[0].kind, t.clips[4].kind, t.duration), (Kind::Group, Kind::Rect, 4.));
        let dir = scratch("groups");
        assert_eq!(
            fails(&dir, "stack(text('a'))\n  .trim(0, 1)"),
            "line 2: trim works on one clip, not a stack or cat: trim the clips inside"
        );
        assert_eq!(
            fails(&dir, "stack(text('a')).merge()\n  .speed(2)"),
            "line 2: speed goes before merge, like stack(a, b).speed(2).merge(), and speeds up each clip inside"
        );
    }

    // a clip used as a .matte() makes no sound, and its own .shift() moves it from the start of the clip
    // it cuts
    #[test]
    fn mattes_are_silent_and_movable() {
        let t = tl("stack(text('a').for(3).at(1).volume(2).matte(stack(rect(9, 9).for(1).volume(3)).shift(0.5)))");
        let span: Vec<_> = t.clips.iter().map(|c| (c.kind, c.start, c.end, c.gain)).collect();
        assert_eq!(span, [(Kind::Rect, 1.5, 2.5, 0.), (Kind::Text, 1., 4., 2.)]);
    }

    // a matte that lasts longer than the clip it cuts ends with that clip, so it never makes the video
    // longer
    #[test]
    fn mattes_end_with_their_clip() {
        let t = tl("cat(text('a').for(1).matte(rect(9, 9).for(5)), text('b').for(1).matte(stack(rect(9, 9).for(5)).shift(0.5)))");
        let span: Vec<_> = t.clips.iter().map(|c| (c.kind, c.start, c.end)).collect();
        assert_eq!(
            span,
            [
                (Kind::Rect, 0., 1.),
                (Kind::Text, 0., 1.),
                (Kind::Rect, 1.5, 2.),
                (Kind::Text, 1., 2.)
            ]
        );
        assert_eq!(t.duration, 2.);
    }

    // an effect value too big or too small to draw is moved to the nearest allowed value, with a note
    // naming its line
    #[test]
    fn effects_stay_in_range() {
        let t = tl(
            "rect(9, 9).lens(180).levels(0.6, 0.4).levels(1, 1).noise(-0.5).fractal({ scale: 0 })
  .roughen({ border: -1, scale: 0, sharpness: -1 }).displace({ size: 0 }).lens(-1e9)",
        );
        let want = r#"[{"lens":170.0},{"levels":[0.6,0.61,false]},{"levels":[0.99,1.0,false]},{"noise":[0.0,0.0]},{"fractal":{"scale":1.0,"seed":0.0}},{"roughen":{"border":0.0,"scale":1.0,"sharp":0.0,"seed":0.0}},{"displace":{"amount":50.0,"size":1.0,"seed":0.0}},{"lens":-170.0}]"#;
        assert_eq!(serde_json::to_string(&t.clips[0].fx).unwrap(), want);
        for (src, note) in [
            ("lens(180)", "lens 180 is lowered to 170, the most it takes"),
            ("lens(-1e9)", "lens -1000000000 is raised to -170, the least it takes"),
            ("levels(0.6, 0.4)", "levels white 0.4 is raised to 0.61, the least it takes"),
            (
                "roughen({ sharpness: -1 })",
                "roughen sharpness -1 is raised to 0, the least it takes",
            ),
            ("displace({ size: 0 })", "displace size 0 is raised to 1, the least it takes"),
            ("opacity(2)", "opacity 2 is lowered to 1, the most it takes"),
            (
                "opacity(1 - 0.9 - 0.1)",
                "opacity -2.7755575615628914e-17 is raised to 0, the least it takes",
            ),
            (
                "lens(keys([0, 0], [1, -200]))",
                "lens goes past 170 either way and is held at 170, the most it takes",
            ),
            ("lens(t => 500)", "lens 500 is lowered to 170, the most it takes"),
            ("lens(() => -500)", "lens -500 is raised to -170, the least it takes"),
            (
                "lens(t => 500 + t)",
                "lens goes past 170 either way and is held at 170, the most it takes",
            ),
            ("blur(t => 1e9)", "blur 1000000000 is lowered to 16384, the widest a picture can be"),
            (
                "blur(t => 20000 + 1000 * t)",
                "blur goes past 16384 and is held at 16384, the widest a picture can be",
            ),
        ] {
            assert_eq!(tl(&format!("rect(9, 9).for(1)\n  .{src}")).note, format!("line 2: {note}"));
        }
        assert_eq!(
            tl("text('ab').for(1)\n  .each('char', i => ({ opacity: 1 - i * 1.5 }))").note,
            "line 2: each opacity -0.5 is raised to 0, the least it takes"
        );
        for (src, note) in [
            (
                "rect(9, 9).for(1).roughen({ border: -3, scale: 0 })\n  .blur(1e9).lens(keys([0, 0], [1, -200]))",
                "line 1: roughen border -3 is raised to 0, the least it takes",
            ),
            (
                "settings({ size: [641, 360] })\nrect(9, 9).for(1).blur(1e9).lens(200)",
                "line 1: size [641, 360] is rounded to [642, 360], video files need even numbers",
            ),
            (
                "rect(9, 9).for(1).blur(1e9)\n  .lens(200)",
                "line 1: blur 1000000000 is lowered to 16384, the widest a picture can be",
            ),
        ] {
            assert_eq!(tl(src).note, note);
        }
        let Fx::Lens(v) = &tl("rect(9, 9).for(1).lens(keys([0, 0], [1, -200]))").clips[0].fx[0] else {
            panic!()
        };
        assert_eq!((v.at(15), v.at(29)), (-100., -170.));
        let t = tl("rect(9, 9).for(1).lens(t => 500).blur(() => 1e9).blur(t => 20000 + 1000 * t).blur(t => 9 + t)");
        let [Fx::Lens(a), Fx::Blur(b), Fx::Blur(c), Fx::Blur(d)] = &t.clips[0].fx[..] else {
            panic!()
        };
        assert_eq!((a.max(), b.max(), c.max(), d.at(0)), (170., 16384., 16384., 9.));
        let t = tl("rect(9, 9).lens(30).levels(0.2, 0.8).roughen({ border: 0, sharpness: 0 }).noise(1)");
        assert_eq!((t.clips[0].fx[1].clone(), t.note.as_str()), (Fx::Levels(0.2, 0.8, false), ""));
        let dir = scratch("effects");
        assert_eq!(
            fails(&dir, "rect(9, 9)\n  .roughen({ scale: NaN })"),
            "line 2: roughen scale takes a number"
        );
        assert_eq!(
            fails(&dir, "rect(9, 9)\n  .lens(Infinity)"),
            "line 2: lens takes a number, keys, a function of time or another clip's value"
        );
    }

    // common script mistakes (bad times, typos, unclosed brackets, missing fonts, endless loops) give an
    // error that names the line
    #[test]
    fn slips_name_the_line() {
        let deep = format!("{}text('a'){}", "\nstack(".repeat(101), ")".repeat(101));
        for (src, line, says) in [
            (
                "text('a')\n  .for(NaN)",
                2,
                "for takes a time above 0, in seconds or \"m:ss\", up to 24 hours",
            ),
            ("text('a').for(-3)", 1, "for takes a time above 0"),
            ("text('a')\n  .for(1e9)", 2, "for takes a time above 0"),
            ("text('a')\n  .at('x')", 2, "at takes a time, in seconds"),
            ("const a = text('a')\n  .speed(0)", 2, "speed takes a number from 0.001 to 1000"),
            ("text('a').speed(-1)", 1, "speed takes a number from 0.001 to 1000"),
            ("text('a')\n  .speed(0.0001)", 2, "speed takes a number from 0.001 to 1000"),
            ("text('a').speed(5000)", 1, "speed takes a number from 0.001 to 1000"),
            (
                "text('a').speed(5000)\n  .pos(0.5, 0.5)",
                1,
                "speed takes a number from 0.001 to 1000",
            ),
            (
                "text('a').speed(0.5)\n  .speed(0.001)",
                2,
                "speed(0.001) on a clip already at speed 0.5 makes 0.0005: speeds multiply, and take 0.001 to 1000 in all",
            ),
            (
                "stack(text('a').speed(40),\n  text('b')).speed(40)",
                2,
                "speed(40) on a clip already at speed 40 makes 1600",
            ),
            (
                "rect(100, 100)\n  .scale(2, 0.5)",
                2,
                "scale takes one number, a function of time or keys, which sizes the clip across and down alike",
            ),
            (
                "rect(9, 9)\n  .rotatY(30)",
                2,
                "rotatY is not a clip method: did you mean rotate or rotateY?",
            ),
            ("rect(9, 9).morph(rect(5, 5))", 1, "morph is not a clip method: check the spelling"),
            (
                "const a = [[0, 0], [1, 0], [1, 1]]\npath(keys([0, a], [1, a]))",
                2,
                "path takes a list of points, and each number in a point takes keys or a function of time",
            ),
            (
                "path(t => [[0, t], [1, 0], [1, 1]])",
                1,
                "path takes a list of points, and each number in a point takes keys or a function of time",
            ),
            (
                "const a = rect(9, 9).depth(0.5)\nstack(a, camera({ focus: a }))",
                2,
                "focus takes a number, keys, a function of time or another clip's value, like title.depth",
            ),
            (
                "rect(9, 9).depht(1).parnet(empty())",
                1,
                "depht is not a clip method: did you mean depth?",
            ),
            ("rect(9, 9).parnet(empty())", 1, "parnet is not a clip method: did you mean parent?"),
            ("rect(9, 9)\n  .rotateZ(30)", 2, "rotateZ is not a clip method: use rotate"),
            (
                "rect(9, 9).orientation(30)",
                1,
                "orientation is not a clip method: use rotateX and rotateY",
            ),
            ("camera()\n  .pointAt(0.5, 0.5, 0)", 2, "pointAt is not a clip method: use aim"),
            (
                "camera().orbit(30)",
                1,
                "orbit is not a clip method: use aim, with the camera parented to a turning empty()",
            ),
            ("rect(9, 9).depth(0.2).shadow(true)", 1, "shadow is not a clip method: use casts"),
            ("rect(9, 9).mask(text('a'))", 1, "mask is not a clip method: use matte"),
            (
                "var card = rect(9, 9)\ncard.parnet(empty())",
                2,
                "parnet is not a clip method: did you mean parent?",
            ),
            (
                "text('a').for(Math.flor(1.5))",
                1,
                "flor is not available on Math: did you mean floor?",
            ),
            (
                "const c = '#ff8800'\ntext(c.substr(1, 2)).for(1)",
                2,
                "substr is not available on strings: use slice",
            ),
            (
                "text('#ff8800'.substr(1, 2)).for(1)",
                1,
                "substr is not available on strings: use slice",
            ),
            (
                "const a = [1, 2]\ntext('a').for(a.flatt().length)",
                2,
                "flatt is not available on arrays: did you mean flat?",
            ),
            (
                "const a = rect(100, 100)\na.matte(rect(50, 50))\n  .matte(rect(20, 20))",
                3,
                "a already has a matte, and a clip takes one: stack two mattes to show through either, like .matte(stack(a, b)), or give the matte its own to show through both, like .matte(a.matte(b))",
            ),
            (
                "const a = rect(100, 100)\nstack(a.matte(rect(5, 5)), text('b')).matte(rect(9, 9))",
                2,
                "a already has a matte",
            ),
            (
                "text('a').matte(rect(9, 9), 'alphainverted')",
                1,
                "matte is \"alpha\", \"alphaInverted\", \"luma\" or \"lumaInverted\": did you mean \"alphaInverted\"?",
            ),
            (
                "text('a')\n  .matte(rect(9, 9), 'alpha', 2)",
                2,
                "matte takes a clip and a mode, like title.matte(shape, \"alphaInverted\")",
            ),
            ("text('a')\n  .loop(Infinity)", 2, "loop takes a number"),
            ("text('a')\n  .loop(1e9)", 2, "loop takes a whole number from 1 to 1000"),
            ("text('a')\n  .fade('a')", 2, "fade takes seconds, 0 or more"),
            (
                "text('a')\n  .fade(1, 1, 0)",
                2,
                "fade takes its curves from 0.05 to 0.95: 0.5 is a straight line",
            ),
            ("text('a')\ntext('c', { size: 'big' })", 2, "size takes a number, 0 or more"),
            ("\nsettings({ fps: 0 })\ntext('a')", 2, "fps takes a whole number from 1 to 240"),
            ("settings({ fps: 1e9 })\ntext('a')", 1, "fps takes a whole number from 1 to 240"),
            ("settings({\n  size: [0, 0] })\ntext('a')", 1, "size is written [1920, 1080]"),
            (
                "const a = text('a')\nstack(a,\n  5)",
                2,
                "stack takes clips, but item 2 is not a clip",
            ),
            ("const a = text('a')\n\n42\n", 3, "script must end with a clip"),
            ("const a = text('a')\nstack(a,\n  text('c'.for(1))\n", 3, "SyntaxError: abrupt end"),
            (
                "const a = text('a')\nconst b = text(\"b).for(1)\nstack(a, b)",
                2,
                "SyntaxError: unterminated string literal",
            ),
            ("text('a')\ncolor()", 2, "color is written color(\"#203040\")"),
            ("stack(text('a'),\n  text('c').scale(t => { throw new Error('x') }))", 2, "x"),
            ("const a = text('a')\n\nstack(a, bb)", 3, "ReferenceError: bb is not defined"),
            (
                "text('a')\n  .curve([[0, 0], [1, 1]])",
                2,
                "curve takes \"luma\", \"red\", \"green\" or \"blue\" first",
            ),
            (
                "text('a')\n  .wheel({ hue: 20 })",
                2,
                "wheel takes \"shadows\", \"midtones\" or \"highlights\" first",
            ),
            (
                "text('a')\ntext('x', { font: 'NoSuchFontName' })",
                2,
                "font(\"NoSuchFontName\") is not a font installed on this Mac, or a font file next to the script",
            ),
            (
                "text('x', { font: 'fonts/none.ttf' })",
                1,
                "font(\"fonts/none.ttf\") points to a file that does not exist",
            ),
            ("const a = text('a')\n\n\n\nvidoe('x')", 5, "ReferenceError: vidoe is not defined"),
            ("vidoe('x')\ntext('a')", 1, "ReferenceError: vidoe is not defined"),
            ("const f = () => {\n  return nope\n}\nf()", 2, "ReferenceError: nope is not defined"),
            ("const a = text('a')\n\nb\nconst b = a", 3, "b is defined below, on line 4"),
            (
                "const a = text('a')\n\nwhile (true) {}\ntext('b')",
                3,
                "a loop ran more than 10 million times, so the script was stopped",
            ),
            (
                "const a = text('a')\nconst b = = 3",
                2,
                "SyntaxError: unexpected token '=', primary expression",
            ),
            ("const a = text('😀').scael(2).rotaet(3)", 1, "scael is not a clip method"),
            ("text('a')\n  .scael(text('b').rotaet(3))", 2, "rotaet is not a clip method"),
            ("text('a')\n  .opacity(t => NaN)", 2, "a function of time must return a number"),
            (
                "cat(text('a').for(80000),\n  text('b').for(80000))",
                2,
                "b would end more than 24 hours in",
            ),
            (
                "const a = text('a')\nconst f = () => f()\nstack(a, f())",
                2,
                "a function called itself too many times, so the script was stopped",
            ),
            (deep.as_str(), 102, "brackets are nested more than 100 deep"),
            (
                "const a = text('a')\n// nope\nnope\ntext('b')",
                3,
                "ReferenceError: nope is not defined",
            ),
        ] {
            let e = fails(&scratch("slip"), src);
            assert!(e.starts_with(&format!("line {line}: {says}")), "{e}");
        }
        assert_eq!(
            fails(
                &scratch("slip"),
                "const a = text('a')\nfor (const c of [a]) c\nwhile (true) {}\ntext('b')"
            ),
            "a loop ran more than 10 million times, so the script was stopped: check that it can end"
        );
        let fine = format!("{}text('a'){}", "stack(".repeat(99), ")".repeat(99));
        assert_eq!(tl(&fine).clips.len(), 1);
        let grow = "keys([0, 1], [1, 0, 'overshootOut'])";
        let edges = format!(
            "const m = text('m').for(1)\nstack(rect(9, 9).scale(0), text('n').scale(-1).parent(empty().scale(-1)), ...[0.5, 1].map(m.scale), ...[10, 20].map(m.rotateX), text('a').scale({grow}).opacity({grow}), text('b').opacity(0).opacity(1).speed(2000).speed(0.5)).for(1)"
        );
        assert!(run(&scratch("slip"), &edges).is_ok());
    }

    // lists, words and a script's own objects keep their own at, trim, shift and scale, though clips have methods
    // of the same names, and a clip taken out of a list still follows its line
    #[test]
    fn plain_values_keep_their_methods() {
        let t = tl("const list = [text('a').for(1), text('b').for(2)]\n\
                    const own = { scale: n => n * 2, text: s => s + '!' }\n\
                    const word = ' c '.trim() + 'd'.at(-1) + [1, 2].at(0) + [3, 4].shift() + own.scale(2) + own.text('e')\n\
                    stack(...[text(word).for(3)], list.at(-1)?.at(1))");
        let seen: Vec<_> = t.clips.iter().map(|c| (c.src.as_str(), c.start, c.end, c.line)).collect();
        assert_eq!(seen, [("cd134e!", 0., 3., 4), ("b", 1., 3., 4)]);
        assert_eq!(
            fails(&scratch("plain"), "const a = text('a').for(1)\nconst n = 5\nn.scale(2)"),
            "line 3: scale is a clip method, and this is not a clip"
        );
    }

    // calling a method on nothing, or taking names out of nothing, names the line where that happens: at the top of
    // a script, inside a function, on a later line of a chain, and in a script that gives other numbers each run
    #[test]
    fn calls_on_nothing_name_their_line() {
        let said = |rest: &str| {
            fails(
                &scratch("nothing"),
                &format!("const a = text('x').for(1)\n\nconst b = null\n{rest}\na"),
            )
        };
        let what = "TypeError: cannot convert 'null' or 'undefined' to object";
        assert_eq!(said("\nconst c = b.foo()"), format!("line 5: {what}"));
        assert_eq!(said("b.foo\nMath.sin(1)"), format!("line 4: {what}"));
        assert_eq!(said("b.foo()\nMath.sin(1)"), format!("line 4: {what}"));
        assert_eq!(
            said("const f = () => {\n  const c = a\n  return b\n    .foo()\n}\nf()"),
            format!("line 7: {what}")
        );
        assert_eq!(said("const { w } = b"), "line 4: TypeError: Cannot destructure 'null' value");
        assert_eq!(said("const [w] = b"), "line 4: TypeError: Cannot destructure 'null' value");
        assert_eq!(
            said("const g = () => [1].slice(0)[0] + ' x '.slice(1).length + Math.random()\ng()\nb.foo()"),
            format!("line 6: {what}")
        );
    }

    const SWEPT: [&str; 4] = [
        "const nothing = null
const use = v => v
const never = () => use(missing) + nothing.y() + use(nothing).z
//@
const a = text('one').for(1)
//@
const b = color('#203040')
  .for(2)
  .opacity(0.5)
//@
let n = 0
//@
n += 1
//@
const list = [1, 2, 3].map(v => v * 2)
//@
if (n > 0) {
  //@
  n = n * list[0]
  //@
}
//@
stack(b, a)",
        "const nothing = null
const use = v => v
const never = () => use(missing) + nothing.y() + use(nothing).z
function title(words, at) {
  //@
  const t = text(words).for(1)
  //@
  return t.at(at)
}
const make = i => {
  //@
  const c = color('#000').for(1)
  //@
  return c
}
const clips = []
for (let i = 0; i < 2; i++) {
  //@
  clips.push(make(i))
  //@
}
let k = 0
while (k < 2) {
  //@
  k++
  //@
}
for (const w of ['a', 'b']) {
  //@
  clips.push(title(w, k))
}
//@
cat(clips)",
        "const nothing = null
const use = v => v
const never = () => use(missing) + nothing.y() + use(nothing).z
const rows = [1, 2].map(v => {
  //@
  const w = v * 2
  //@
  return text(String(w)).for(1)
})
const fade = t => {
  //@
  const x = t * 2
  //@
  return Math.min(1, x)
}
const lit = rows.map((c, i) => c.opacity(t => {
  //@
  return 0.5 + i / 4
}))
;[3, 4].forEach(v => {
  //@
  use(v)
  //@
})
stack(color('#102030').for(2).opacity(fade), cat(lit))",
        "const nothing = null
const use = v => v
const never = () => use(missing) + nothing.y() + use(nothing).z
const base = color('#000')
  .for(2)
  .scale(keys(
    [0, 1],
    [2, use(1.5)],
  ))
//@
const words = ['a', 'b']
  .map(s => s.toUpperCase())
  .filter(s => {
    //@
    return s !== 'x'
  })
  .map((s, i) => text(s, { size: 40 })
    .for(1)
    .at(i))
//@
stack(
  base,
  words,
)",
    ];

    // a failing statement put at every place a statement can go in four sample scripts (top level, functions,
    // loops, callbacks, between multi-line chains) is reported on the line where it really is
    #[test]
    fn injected_failures_name_their_line() {
        let dir = scratch("sweep");
        let faults = [
            ("method on nothing", "nothing.x()", 0),
            ("method on nothing", "const q = nothing.x()", 0),
            ("method on nothing", "nothing\n  .x()", 1),
            ("method on nothing", "use([1]\n  .find(v => v > 5)\n  .toFixed())", 2),
            ("method on nothing", "use('𝒳é').length; (use(1), nothing)['x'](1)", 0),
            ("method on nothing", "use([use][0](use)(1)).a.b.c()", 0),
            (
                "method on nothing",
                "use(`a${[1].slice(0)}`.slice(), 's'.slice(), ({ a: 1 }).a.toFixed(),\n  new Map().get(1).x())",
                1,
            ),
            ("value read from nothing", "nothing.x", 0),
            ("value read from nothing", "use(nothing\n  .x)", 1),
            ("unknown name", "missing", 0),
            ("unknown name", "const q = missing + 1", 0),
            ("unknown name", "use(\n  missing)", 1),
            ("call of no function", "use(1).nope()", 0),
            ("call of no function", "Math\n  .nope(1)", 1),
            ("names taken out of nothing", "const { z } = nothing", 0),
            (
                "names taken out of nothing",
                "const { length } = [1], { y, z } =\n  use([1].find(v => v > 5))",
                1,
            ),
        ];
        let (mut tried, mut missed) = (0, vec![]);
        for script in SWEPT {
            let rows: Vec<&str> = script.lines().collect();
            for at in (0..rows.len()).filter(|i| rows[*i].trim() == "//@") {
                for (kind, fault, down) in faults {
                    let mut rows = rows.clone();
                    rows[at] = fault;
                    let said = fails(&dir, &rows.join("\n"));
                    let named = said.strip_prefix("line ").and_then(|s| s.split(':').next()?.parse::<usize>().ok());
                    tried += 1;
                    if named != Some(at + 1 + down) {
                        missed.push(format!("{kind}: {fault:?} put on line {} gave {said:?}", at + 1));
                    }
                }
            }
        }
        assert_eq!((tried, missed), (464, vec![]));
    }

    // a script cannot use files it did not open, web addresses, devices, huge files or origami's own inner
    // workings
    #[test]
    fn reaching_past_the_functions_is_refused() {
        let dir = scratch("reach");
        status(std::process::Command::new("mkfifo").arg(dir.join("pipe.srt"))).unwrap();
        fs::File::create(dir.join("big.srt")).unwrap().set_len((1 << 24) + 1).unwrap();
        fs::write(dir.join("long.srt"), "\n".repeat((1 << 18) + 1)).unwrap();
        fs::write(dir.join("many.srt"), (" ".repeat(500) + "\n\n").repeat(8000) + "1\nxx --> yy\nodd").unwrap();
        let away = "Object.assign(v.$, { kind: 'video', src: 'http://127.0.0.1:9/a.mp4' })";
        for (src, says) in [
            (
                format!("const v = color('#000')\n{away}\nv"),
                "line 1: v uses http://127.0.0.1:9/a.mp4, a file the script did not open",
            ),
            (
                "const t = text('a')\nt.$.font = '/etc/hosts'\nt".into(),
                "line 1: t uses /etc/hosts, a file",
            ),
            (
                "const t = text('a')\nt.$.font = '/dev/zero'\ntext('b').pos(t.pos)".into(),
                "line 1: t uses /dev/zero, a file",
            ),
            (
                "const t = text('a')\nt.$.grade = { look: ['/dev/zero', 100] }\nt".into(),
                "line 1: t uses /dev/zero, a file",
            ),
            (
                "text('a')\ncaptions('/dev/zero')".into(),
                "line 2: captions(\"/dev/zero\") points to a file that does not exist",
            ),
            (
                "captions('pipe.srt')".into(),
                "line 1: captions(\"pipe.srt\") points to a file that does not exist",
            ),
            (
                "captions('big.srt')".into(),
                "line 1: captions(\"big.srt\"): the file is over 16 MB",
            ),
            (
                "text('a')\ncaptions('long.srt')".into(),
                "line 2: captions(\"long.srt\"): the file has over 262144 lines",
            ),
            (
                "captions('many.srt')".into(),
                "line 1: captions(\"many.srt\") line 16002: xx --> yy is not a time range",
            ),
            ("const t = text('a').for(1)\nt.$.opacity = [1, []]\nt".into(), "line 1: "),
            (
                "const t = text('a')\nt.$.label = 'a'.repeat(1 << 12).repeat(1 << 12)\nt".into(),
                "the timeline is over 16 MB as text",
            ),
            (
                "text('a').for(1).speed(1e-200).speed(1e-200)".into(),
                "line 1: speed takes a number from 0.001 to 1000",
            ),
            (
                "const t = text('a').for(1)\nt.$.speed = 1e12\nt".into(),
                "line 1: t has a time or speed out of range",
            ),
            (
                "const t = text('a')\nt.$.dur = -998\nt".into(),
                "line 1: t has a time or speed out of range",
            ),
            (
                "const t = text('a')\nObject.assign(t.$, { kind: 'sound', src: '', w: 4294967295, h: 1 })\nt".into(),
                "line 1: t is a sound, which has no picture to draw",
            ),
            (
                "const j = JSON.stringify\nJSON.stringify = v => j({ ...v, size: [4e8, 4e8] })\nObject.prototype.toJSON = function () { return this }\ntext('a')"
                    .into(),
                "fps 30, size (400000000, 400000000) or length 5 is out of range",
            ),
            (
                "const __out = () => '{}'\ntext('a')".into(),
                "SyntaxError: cannot redefine non-configurable global property",
            ),
        ] {
            let e = fails(&dir, &src);
            assert!(e.starts_with(says), "{src}: {e}");
        }
        std::os::unix::fs::symlink("/dev/zero", dir.join("zero.js")).unwrap();
        assert_eq!(
            eval(&dir.join("zero.js"), false, size).unwrap_err().to_string(),
            "zero could not be read: not a plain file"
        );
    }

    // a script's own function named like one of origami's is called wherever it is declared, and origami's keep
    // their lines where the name is also the script's own elsewhere
    #[test]
    fn own_functions_named_like_builtins_are_called() {
        let dir = scratch("own-names");
        for src in [
            "const mul = (a, b) => a * b\nconst k = mul(2, 3)\ncolor('#000000').for(k)",
            "function add(a, b) { return a + b }\ncolor('#000000').for(add(2, 4))",
            "function* rect() { yield 6 }\ncolor('#000000').for(rect().next().value)",
            "const f = text => text(6)\ncolor('#000000').for(f(x => x))",
            "const g = () => {\n  const delay = n => n * 2\n  return delay(3)\n}\ncolor('#000000').for(g())",
            "const $mul = () => 6\ncolor('#000000').for($mul())",
        ] {
            assert_eq!(run(&dir, src).map(|t| t.duration).ok(), Some(6.), "{src}");
        }
        for src in [
            "// a title, made with the text function\ntext('Hello').for(2)",
            "// a title, made with function*\ntext('Hello').for(2)",
            "/* a title, made with the text function */\ntext('Hello').for(2)",
        ] {
            assert_eq!(run(&dir, src).map(|t| t.clips[0].line).ok(), Some(2), "{src}");
        }
        assert!(
            fails(&dir, "const f = rect => rect\nstack(\n  rect(9, 9, { color: 'bleu' }))").starts_with("line 3: \"bleu\" is not a colour")
        );
    }

    // methods named like origami's functions, in an object or a class, are left as they are written, and calls
    // through a member, this or super reach them
    #[test]
    fn methods_named_like_builtins_are_kept() {
        let dir = scratch("own-methods");
        let object = "const v = {
  add(x) { return x + 1 },
  get rect() { return 3 },
  set line(x) { this.n = x },
  async delay() { return 0 },
  *mul() { yield 1 },
  scale(k) { return this.add(k) - 1 },
}
v.line = 2
color('#000000').for(v.scale(v.n) + v.rect + v.mul().next().value)";
        let class = "class V {
  constructor(x) { this.x = x }
  add(o) { return new V(this.x + o.x) }
  mul(k) { return new V(this.x * k) }
  get rect() { return this.x }
  set line(x) { this.x = x }
  static delay(x) { return new V(x) }
  async stack() { return 0 }
  *cat() { yield this.x }
  scale(k) { return this.mul(k) }
}
class W extends V {
  scale(k) { return super.scale(k).add(V.delay(1)) }
}
const w = new W(2).scale(2)
w.line = w.rect + 1
color('#000000').for([...w.cat()][0])";
        for src in [
            object,
            class,
            "const V = { add(a, b) { return a + b }, mul(a, k) { return a * k } }\ncolor('#000000').for(V.mul(V.add(1, 2), 2))",
            "class P { static rect(w) { return w } }\ncolor('#000000').for(P.rect(6))",
            "const v = { add(x = Math.max(1, 5)) { return x + 1 } }\ncolor('#000000').for(v.add())",
        ] {
            assert_eq!(run(&dir, src).map(|t| t.duration).ok(), Some(6.), "{src}");
        }
        assert!(
            fails(&dir, "class V { rect() { return 1 } }\nstack(\n  rect(9, 9, { color: 'bleu' }))")
                .starts_with("line 3: \"bleu\" is not a colour")
        );
    }

    // a script has no way out but the functions origami gives it: nothing that reaches the network, starts a
    // program or writes a file, and a new one fails here until it is listed
    #[test]
    fn scripts_get_only_the_listed_host_functions() {
        let src = "const names = Object.getOwnPropertyNames(globalThis)
const out = ['fetch', 'XMLHttpRequest', 'WebSocket', 'require', 'process', 'Deno', 'console'].filter(n => names.includes(n))
text(names.filter(n => n.startsWith('__')).sort().concat(out).join(' '))";
        assert_eq!(
            tl(src).clips[0].label,
            "__assigns __at __bezier __claim __d __dots __file __font __give __json __keep __late __leaps __lut __measure __model __n __out __plain __prep __probe __ramp __read __sampling __split __src __tag __take __used"
        );
    }

    // not-a-number, infinity or text where a number belongs is refused with the line and the call that
    // wanted the number
    #[test]
    fn numbers_must_be_finite() {
        let dir = scratch("finite");
        for (call, says) in [
            ("text('a').scale(NaN)", "scale takes a number"),
            ("text('a').scale(1e200).scale(1e200)", "scale takes a number"),
            ("text('a').rotate(Infinity)", "rotate takes a number"),
            ("text('a').opacity(NaN)", "opacity takes a number"),
            ("text('a').shown(-Infinity)", "shown takes a number"),
            ("text('a').pos(Infinity, NaN)", "pos takes a number"),
            ("text('a').pos(0.5, NaN)", "pos takes a number"),
            ("stack(text('a'), text('b')).scale(NaN)", "scale takes a number"),
            ("text('a').each('char', () => ({ x: Infinity }))", "each x takes a number"),
            ("text('a').volume(NaN)", "volume takes a number"),
            ("text('a').speed(Infinity)", "speed takes a number"),
            ("text('a').sharpen(NaN)", "sharpen takes a number"),
            ("text('a').exposure(NaN)", "exposure takes a number"),
            ("text('a').curve('red', [[0, NaN]])", "curve takes points of two numbers"),
            ("text('a').hueVsSat([[0, 0], 1])", "hueVsSat takes points of two numbers"),
            ("text('a').wheel('shadows', { hue: NaN })", "wheel hue takes a number"),
            ("text('a').shadowTint({ amount: '3' })", "shadowTint amount takes a number"),
            ("text('a').vignette({ feather: Infinity })", "vignette feather takes a number"),
            (
                "text('a').hslSecondary({ key: { color: '#f00', range: NaN } })",
                "hslSecondary range takes a number",
            ),
            (
                "text('a').hslSecondary({ key: { color: '#f00' }, correction: { tint: NaN } })",
                "hslSecondary tint takes a number",
            ),
            ("rect(10, 10, { radius: NaN })", "radius takes a number"),
            ("line(0, 0, 1, 1, { width: Infinity })", "width takes a number"),
            ("rect(NaN, 10)", "rect is written rect(400, 120"),
            ("text('a').opacity(keys([0, NaN], [1, 1]))", "keys are written keys("),
            ("text('a').opacity(keys([0, 0], [Infinity, 1]))", "keys are written keys("),
            ("text('a').opacity(mul(2, Infinity))", "mul is written mul("),
            ("text('a').opacity(add(NaN, 1))", "add takes a number"),
            ("text('a').opacity(\n  delay(t => t, NaN))", "delay takes a number"),
            ("const e =\n  bezier(NaN, 0, 1, 1)", "bezier is written bezier(0.3, 0, 0.6, 1)"),
        ] {
            let line = 2 + call.matches('\n').count();
            let e = fails(&dir, &format!("text('z')\n{call}\ntext('y')"));
            assert!(e.starts_with(&format!("line {line}: {says}")), "{call}: {e}");
        }
        let fine = "text('a').scale(2).pos(0.1, null).opacity(mul(delay(keys([0, 0], [1, 1, bezier(0.3, 0, 0.6, 1)]), 0.5), 2)).sharpen(5).vignette({ amount: 10 }).wheel('midtones', { hue: 20 }).curve('luma', [[0, 0], [1, 1]])";
        assert_eq!(tl(fine).clips.len(), 1);
    }

    // calling a method a clip does not have, even one every javascript object has like .toString(), is an
    // error naming it
    #[test]
    fn inherited_names_are_not_clip_methods() {
        let dir = scratch("inherited");
        let unknown = |name: &str| format!("line 2: {name} is not a clip method: check the spelling");
        assert_eq!(fails(&dir, "text('z')\ntext('a').for(2).wiggle(1)"), unknown("wiggle"));
        assert_eq!(fails(&dir, "text('z')\ntext('a').wiggle().nada()"), unknown("wiggle"));
        for name in [
            "valueOf",
            "toString",
            "toLocaleString",
            "constructor",
            "hasOwnProperty",
            "isPrototypeOf",
            "__proto__",
        ] {
            assert_eq!(fails(&dir, &format!("text('z')\ntext('a').{name}()")), unknown(name));
        }
    }

    // using a clip where text or a number belongs gives a plain error on its line
    #[test]
    fn clips_are_not_text_or_numbers() {
        let dir = scratch("opaque");
        for src in [
            "const a = text('a')\ntext(`${a}`)",
            "const a = text('a')\ntext(a)",
            "const a = text('a')\ntext('b' + a)",
            "const a = text('a')\ntext('b').for(a)",
            "const a = stack(text('a'))\ntext('b').opacity(a * 2)",
        ] {
            assert_eq!(fails(&dir, src), "line 2: a clip cannot be used as text or a number", "{src}");
        }
    }

    // a path that starts with ~ is read from the home folder, like in a terminal, with or without the file's extension
    #[test]
    fn paths_start_at_home() {
        let dir = scratch("tilde");
        fs::write(dir.join("a.srt"), "").unwrap();
        let up = "../".repeat(std::env::var("HOME").unwrap().matches('/').count());
        let rest = format!("{}/a", dir.display());
        for end in ["", ".srt"] {
            let found = find(Path::new("/nowhere"), &format!("~/{up}{}{end}", &rest[1..])).unwrap();
            assert_eq!(found.canonicalize().unwrap(), dir.join("a.srt").canonicalize().unwrap());
        }
        assert_eq!(find(&dir, "~/a.srt"), None);
    }

    // names every javascript object has are not accepted as an ease, a way to split text or a setting,
    // and a setting given as undefined changes nothing
    #[test]
    fn inherited_names_are_not_choices() {
        let dir = scratch("choices");
        for (src, says) in [
            ("text('a b').each('__proto__', () => ({}))", "each is written each(\"char\""),
            ("text('a').each('constructor', () => ({}))", "each is written each(\"char\""),
            (
                "text('a').opacity(keys([0, 0], [1, 1, 'constructor']))",
                "\"constructor\" is not an ease: use linear, step, slowIn, slowOut, slowInSlowOut, smooth, springOut, overshootOut, bounceOut or bezier",
            ),
            ("text('a').opacity(keys([0, 0], [1, 1, 'toString']))", "\"toString\" is not an ease"),
            (
                "text('a').opacity(keys([0, 0], [1, 1, '__proto__']))",
                "\"__proto__\" is not an ease",
            ),
        ] {
            let e = fails(&dir, &format!("text('z')\n{src}"));
            assert!(e.starts_with(&format!("line 2: {says}")), "{src}: {e}");
        }
        let t = tl("settings({ fps: 24 })\nsettings({ fps: undefined, preview: undefined, proxy: undefined })\ntext('a')");
        assert_eq!((t.fps, t.preview.as_str(), t.proxy), (24, "auto", true));
        for odd in ["['__proto__']: { fps: 5 }", "constructor: 1"] {
            let e = fails(&dir, &format!("settings({{ {odd} }})\ntext('a')"));
            assert!(e.starts_with("line 1: settings has no option"), "{odd}: {e}");
        }
    }

    // calling origami's hidden helper functions with odd arguments gives a plain error on the script's
    // line, never a crash
    #[test]
    fn natives_fail_plainly() {
        let dir = scratch("natives");
        for (call, line, says) in [
            ("__measure('x')", 2, "__measure takes a clip written by Origami"),
            ("__measure()", 2, "__measure takes a clip written by Origami"),
            ("__measure({}, NaN)", 2, "__measure takes a clip written by Origami"),
            ("__probe()", 2, "__probe(\"undefined\") points to a file that does not exist"),
            ("__read(5)", 2, "__read(\"5\") points to a file that does not exist"),
            (
                "__lut({}, NaN, NaN)",
                2,
                "__lut(\"[object Object]\") points to a file that does not exist",
            ),
            ("__font('x', 'font', -1)", 2, "font(\"x\") is not a font installed on this Mac"),
            ("__read('x'.repeat(5e5))", 2, "__read(\"xxxxxxxx"),
            ("const v = video\nv('x')", 3, "video(\"x\") points to a file that does not exist"),
            (
                "const a = text('a').speed(1e200).speed(1e200)\ntext('b').pos(a.pos)",
                2,
                "a has a value out of range",
            ),
            ("const r = rect(5e9, 10)\ntext('b').pos(r.pos)", 2, "r has a value out of range"),
            (
                "const s = [0, 1]\nArray.from({ length: 65537 }, () => __keep(s))",
                3,
                "the script has over 65536 animated values",
            ),
        ] {
            let e = fails(&dir, &format!("text('z')\n{call}"));
            assert!(e.starts_with(&format!("line {line}: {says}")), "{call}: {e}");
        }
        for call in [
            "__plain()",
            "__plain(5)",
            "__ramp(null, 1, 1, 1)",
            "__ramp([], 1, 1, 1)",
            "__keep()",
            "__keep({ length: 1e9 })",
            "__leaps()",
            "__leaps(1e9)",
            "__dots('x')",
        ] {
            assert!(run(&dir, &format!("text('z')\n{call}\ntext('y')")).is_ok(), "{call}");
        }
    }

    // words like cat( or text( inside quoted text are shown exactly as written
    #[test]
    fn quoted_words_stay_as_written() {
        let t = tl("stack(text('my cat(s), see text(1)').for(1), text(\"it's a stack(2)\").for(1), text(`line(3)`))");
        let said: Vec<_> = t.clips.iter().map(|c| c.src.as_str()).collect();
        assert_eq!(said, ["my cat(s), see text(1)", "it's a stack(2)", "line(3)"]);
    }

    fn boom(_: &[Clip], _: (f64, f64)) -> Vec<(f64, f64)> {
        panic!("boom")
    }

    // a script that never finishes is stopped with a message, a crash is reported, and the next script
    // still runs
    #[test]
    fn runaway_scripts_stop() {
        let dir = scratch("runaway");
        let spin = "const spin = () => { for (let i = 0; i < 1e6; i++); }\nfor (let i = 0; i < 1e6; i++) spin()";
        assert_eq!(fails(&dir, spin), "script took too long: stopped after 2 seconds");
        assert_eq!(tl("text('a').for(3)").duration, 3.);
        fs::write(dir.join("edit.js"), "const a = text('a')\ntext('b').pos(a.pos)").unwrap();
        let e = eval(&dir.join("edit.js"), false, boom).unwrap_err().to_string();
        assert_eq!(e, "script evaluation crashed: edit the script and try again");
        assert_eq!(tl("text('a').for(4)").duration, 4.);
    }

    // a script that may not be read is reported by its name, and runs once reading it is allowed
    #[test]
    fn unreadable_scripts_say_so() {
        use std::os::unix::fs::PermissionsExt;
        let dir = scratch("sealed");
        let file = dir.join("edit.js");
        fs::write(&file, "text('a').for(3)").unwrap();
        fs::set_permissions(&file, fs::Permissions::from_mode(0o000)).unwrap();
        let e = eval(&file, false, size).unwrap_err();
        assert_eq!(e.to_string(), "edit.js could not be read: Permission denied (os error 13)");
        assert!(matches!(e.downcast_ref(), Some(Error::Unread { .. })));
        fs::set_permissions(&file, fs::Permissions::from_mode(0o644)).unwrap();
        assert_eq!(eval(&file, false, size).unwrap().duration, 3.);
    }

    // a script runner that uses too much memory, itself or in programs it starts (even after it exits), dies or never
    // answers is stopped with a message and those programs with it, memory they only share with it counts once, one stuck
    // opening a file is reported as that file not being read instead of a slow script, and an updated app asks to restart
    #[test]
    fn stuck_helpers_are_stopped() {
        let run = |sh: &str| {
            let mut h = hire(Command::new("/bin/sh").args(["-c", sh])).unwrap();
            let got = wait(&h).and_then(|f| open(&f, size));
            fire(&mut h);
            got.unwrap_err().to_string()
        };
        let fat = "exec /usr/bin/perl -e '$x = \"a\" x 4e8; sleep 60'";
        assert_eq!(run(fat), "script used too much memory: stopped at 256 MB");
        let kid = scratch("kid").join("pid");
        let fork = format!(
            "/usr/bin/perl -e '$x = \"a\" x 4e8; sleep 60' & echo $! > {}; exec sleep 60",
            kid.display()
        );
        assert_eq!(run(&fork), "script used too much memory: stopped at 256 MB");
        let pid: i32 = fs::read_to_string(&kid).unwrap().trim().parse().unwrap();
        let gone = (0..200).any(|_| {
            thread::sleep(Duration::from_millis(10));
            unsafe { kill(pid, 0) != 0 }
        });
        assert!(gone);
        let gone = "/usr/bin/perl -e '$x = \"a\" x 4e8; sleep 60' & exit 0";
        assert_eq!(run(gone), "script used too much memory: stopped at 256 MB");
        let share = r#"exec /usr/bin/perl -e '$x = "a" x 1e8; for (1..4) { fork or do { $n = ($x =~ tr/a//); sleep 60; exit } } sleep 1; syswrite STDOUT, "\x0b" . "\0" x 7 . "\x01\xff" . "\0" x 7 . "{}"; sleep 60'"#;
        assert_eq!(run(share), crashed().to_string());
        assert_eq!(run("exit 3"), crashed().to_string());
        let lie = "printf '\\013\\0\\0\\0\\0\\0\\0\\0\\001\\377\\0\\0\\0\\0\\0\\0\\0{}'; exec sleep 60";
        assert_eq!(run(lie), crashed().to_string());
        let from = Instant::now();
        assert_eq!(run("exec sleep 60"), "script took too long: stopped after 6 seconds");
        assert!(from.elapsed() < Duration::from_secs(8));
        let note = |name: &str| format!("printf '\\{:03o}\\0\\0\\0\\0\\0\\0\\0\\0/a/{name}'", name.len() + 4);
        let waits = "has not been read after 6 seconds: macOS may be waiting for you to allow access to its folder";
        let later = format!("{0}; {0}; {1}; {0}; {0}; exec sleep 60", note("edit.js"), note("v.mp4"));
        assert_eq!(run(&later), format!("v.mp4 {waits}"));
        let read = format!("{0}; {0}; exec sleep 60", note("edit.js"));
        assert_eq!(run(&read), "script took too long: stopped after 6 seconds");
        let line = |n: u8| format!("printf '\\005\\0\\0\\0\\0\\0\\0\\0\\002\\{n:03o}\\0\\0\\0'");
        let late = "script took too long: its animated values were still being worked out after 6 seconds";
        assert_eq!(
            run(&format!("{}; {}; exec sleep 60", line(0), line(12))),
            format!("line 12: {late}")
        );
        BUILT.set(None).unwrap();
        assert_eq!(fresh().err().unwrap().to_string(), "Origami was updated: restart it to run scripts");
    }

    fn media(name: &str) -> PathBuf {
        let dir = scratch(name);
        let make = |args: &[&str]| {
            let made = status(ffmpeg().args(["-v", "error", "-y"]).args(args).current_dir(&dir));
            assert!(made.unwrap().success());
        };
        make(&["-f", "lavfi", "-i", "color=black:s=64x36:r=30:d=2", "v.mp4"]);
        make(&["-display_rotation", "90", "-i", "v.mp4", "-c", "copy", "tall.mp4"]);
        make(&["-f", "lavfi", "-i", "sine=d=2", "a.wav"]);
        make(&["-f", "lavfi", "-i", "color=red:s=8x8", "-frames:v", "1", "i.png"]);
        fs::write(dir.join("bad.mp4"), "not a film").unwrap();
        fs::write(dir.join("bad.srt"), "1\n00:00:01,000 --> 00:00:02,000\nfine\n\n2\nxx --> yy\nodd\n").unwrap();
        dir
    }

    // a png's size is read from its header, and an animated, cut short, mislabelled or numbered png is left to ffprobe
    #[test]
    fn png_size_comes_from_its_header() {
        let dir = scratch("png");
        let make = |args: &[&str]| {
            let made = status(
                ffmpeg()
                    .args(["-v", "error", "-y", "-f", "lavfi", "-i", "testsrc=s=7x5:d=1"])
                    .args(args)
                    .current_dir(&dir),
            );
            assert!(made.unwrap().success());
        };
        make(&["-frames:v", "1", "-pix_fmt", "rgb48be", "deep.png"]);
        make(&["-frames:v", "1", "-pix_fmt", "gray", "grey.png"]);
        make(&["-frames:v", "1", "-pix_fmt", "pal8", "palette.png"]);
        make(&["-plays", "0", "-f", "apng", "moving.png"]);
        make(&["-frames:v", "1", "-c:v", "mjpeg", "photo.png"]);
        let deep = fs::read(dir.join("deep.png")).unwrap();
        fs::write(dir.join("short.png"), &deep[..40]).unwrap();
        fs::write(dir.join("frame%d.png"), &deep).unwrap();
        let names = ["deep", "grey", "palette", "moving", "photo", "short", "frame%d"];
        let sizes = names.map(|n| png(&dir.join(format!("{n}.png"))));
        assert_eq!(sizes, [Some((7, 5)), Some((7, 5)), Some((7, 5)), None, None, None, None]);
    }

    // a sound at volume 0 stays in the timeline, and a video used as a matte brings no sound of its own
    #[test]
    fn silent_sounds_stay() {
        let dir = media("silent");
        let seen = |src: &str| {
            fs::write(dir.join("edit.js"), src).unwrap();
            let clips = eval(&dir.join("edit.js"), false, size).unwrap().clips;
            clips.iter().map(|c| (c.kind, c.end, c.gain, c.audio)).collect::<Vec<_>>()
        };
        assert_eq!(
            seen("stack(text('t').for(1), sound('a.wav').mute())")[1],
            (Kind::Sound, 2., 0., true)
        );
        assert_eq!(seen("stack(text('t').for(1).matte(stack(sound('a.wav'))))").len(), 1);
    }

    // opening a project reads its media files once and remembers them, or says it cannot in a read-only folder,
    // after the script's own note, and a file that changed since then is refused
    #[test]
    fn media_is_read_and_remembered() {
        use std::os::unix::fs::PermissionsExt;
        let (dir, at) = (media("probe"), |c: &Clip| (c.src_in, c.end, c.w, c.h));
        let (script, lock) = (dir.join("edit.js"), dir.join("origami.lock"));
        let src = "const at = '.'\nconst v = video(at + '/v.mp4')\nstack(v.trim(1.5), video('tall.mp4'), sound('a.wav').trim(0, 1),\n  image('i.png').for(1))";
        fs::write(&script, src).unwrap();
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o555)).unwrap();
        let shut = eval(&script, false, size);
        fs::write(&script, "video('v.mp4').trim(0, 9)").unwrap();
        let both = eval(&script, false, size).unwrap().note;
        fs::write(&script, src).unwrap();
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(!lock.exists());
        let cold = eval(&script, false, size).unwrap();
        let seen = fs::read_to_string(&lock).unwrap();
        assert!(
            both.starts_with("line 1: trim ends 9 seconds in") && both.contains("; origami.lock could not be saved"),
            "{both}"
        );
        let mut shut = shut.unwrap();
        assert!(mem::take(&mut shut.note).starts_with("origami.lock could not be saved, so a later change"));
        assert_eq!((shut, eval(&script, false, size).unwrap()), (cold.clone(), cold.clone()));
        assert_eq!(fs::read_to_string(&lock).unwrap(), seen);
        let c = &cold.clips;
        assert_eq!((cold.size, at(&c[0]), at(&c[1])), ((64, 36), (1.5, 0.5, 64, 36), (0., 2., 36, 64)));
        assert_eq!((at(&c[2]), at(&c[3])), ((0., 1., 0, 0), (0., 1., 8, 8)));
        let seen: Lock = serde_json::from_str(&seen).unwrap();
        assert_eq!(seen.keys().collect::<Vec<_>>(), ["./v.mp4", "a.wav", "i.png", "tall.mp4"]);
        assert_eq!((seen["tall.mp4"].w, seen["tall.mp4"].dur, seen["a.wav"].audio), (36, 2., true));
        fs::write(dir.join("i.png"), "changed").unwrap();
        let e = eval(&script, false, size).unwrap_err().to_string();
        assert_eq!(e, "line 4: image(\"i.png\"): i.png changed since origami.lock (use --relock)");
        assert_eq!(
            fails(&dir, src.replace("i.png", "none.png").as_str()),
            "line 4: image(\"none.png\") points to a file that does not exist"
        );
    }

    // a song with cover art is a sound with no picture
    #[test]
    fn cover_art_is_not_a_video() {
        let dir = scratch("cover");
        let (tone, art) = (["-f", "lavfi", "-i", "sine=d=1"], ["-f", "lavfi", "-i", "color=red:s=64x64"]);
        let pinned = [
            "-frames:v",
            "1",
            "-map",
            "0:a",
            "-map",
            "1:v",
            "-c:v",
            "mjpeg",
            "-disposition:v",
            "attached_pic",
        ];
        let made = status(
            ffmpeg()
                .args(["-v", "error", "-y"])
                .args(tone)
                .args(art)
                .args(pinned)
                .arg(dir.join("song.mp3")),
        );
        assert!(made.unwrap().success());
        run(&dir, "sound('song.mp3')").unwrap();
        let lock: Lock = serde_json::from_str(&fs::read_to_string(dir.join("origami.lock")).unwrap()).unwrap();
        let song = &lock["song.mp3"];
        assert_eq!((song.video, song.audio, song.w, song.h), (false, true, 0, 0));
    }

    // a silent sound stays in the timeline, so it can be heard again, and counts for its length however it is silenced; an
    // empty clip does not, and the sound of a matte is left out
    #[test]
    fn silent_sounds_keep_their_place() {
        let dir = media("hushed");
        for (sound, long) in [
            ("sound('a.wav').mute()", 2.),
            ("sound('a.wav').volume(0)", 2.),
            ("sound('a.wav').mute().fade(0.2, 0.5)", 2.),
            ("stack(sound('a.wav').at(1)).mute()", 3.),
            ("sound('a.wav').trim(0, 0.5).mute()", 1.),
        ] {
            let tl = run(&dir, &format!("stack(image('i.png').for(1), {sound})")).unwrap();
            assert_eq!((tl.clips.len(), tl.clips[1].gain, tl.duration), (2, 0., long), "{sound}");
        }
        assert_eq!(run(&dir, "stack(image('i.png').for(1), empty().for(3))").unwrap().duration, 1.);
        let tl = run(&dir, "stack(image('i.png').for(1).matte(stack(rect(9, 9).for(1), sound('a.wav'))))").unwrap();
        assert!(tl.clips.iter().all(|c| c.kind != Kind::Sound));
    }

    // scripts in one folder share its lock file: each keeps what the others recorded, so a file that changed is still
    // refused after another script ran, a file that is gone is forgotten, and --relock accepts a change
    #[test]
    fn scripts_share_a_lock() {
        let dir = media("share");
        fs::copy(dir.join("i.png"), dir.join("j.png")).unwrap();
        let run = |name: &str, src: &str, relock| {
            fs::write(dir.join(name), src).unwrap();
            eval(&dir.join(name), relock, size).map_err(|e| e.to_string())
        };
        let text = || fs::read_to_string(dir.join("origami.lock")).unwrap();
        let keys = || serde_json::from_str::<Lock>(&text()).unwrap().into_keys().collect::<Vec<_>>();
        let (one, two) = ("stack(image('i.png').for(1), image('j').for(1))", "sound('a.wav')");
        run("one.js", one, false).unwrap();
        run("two.js", two, false).unwrap();
        assert_eq!(keys(), ["a.wav", "i.png", "j"]);
        let seen = text();
        run("one.js", one, false).unwrap();
        run("three.js", "rect(9, 9).for(1)", false).unwrap();
        assert_eq!(text(), seen);
        fs::write(dir.join("i.png"), fs::read(dir.join("v.mp4")).unwrap()).unwrap();
        run("two.js", two, true).unwrap();
        run("four.js", "video('v.mp4')", true).unwrap();
        assert_eq!(
            run("one.js", one, false).unwrap_err(),
            "line 1: image(\"i.png\"): i.png changed since origami.lock (use --relock)"
        );
        fs::copy(dir.join("j.png"), dir.join("i.png")).unwrap();
        fs::remove_file(dir.join("j.png")).unwrap();
        fs::remove_file(dir.join("a.wav")).unwrap();
        run("five.js", "video('tall.mp4')", false).unwrap();
        assert_eq!(keys(), ["i.png", "tall.mp4", "v.mp4"]);
        fs::write(dir.join("i.png"), fs::read(dir.join("i.png")).unwrap().repeat(2)).unwrap();
        assert!(run("six.js", "image('i.png').for(1)", false).is_err());
        run("six.js", "image('i.png').for(1)", true).unwrap();
        run("six.js", "image('i.png').for(1)", false).unwrap();
    }

    // a lock too large to read is left alone and said to be so, until --relock writes a new one, and a lock naming
    // one crowded folder in thousands of ways takes no longer than another
    #[test]
    fn a_huge_lock_loads() {
        let dir = media("huge-lock");
        let (script, lock) = (dir.join("a.js"), dir.join("origami.lock"));
        let bytes = || fs::metadata(&lock).unwrap().len();
        fs::write(&script, "image('i.png').for(1)").unwrap();
        fs::write(&lock, " ".repeat((1 << 24) + 1)).unwrap();
        let note = eval(&script, false, size).unwrap().note;
        assert!(
            note.starts_with("origami.lock is over 16 MB, so it was not read") && note.contains("add --relock"),
            "{note}"
        );
        assert_eq!(bytes(), (1 << 24) + 1);
        assert_eq!(eval(&script, true, size).unwrap().note, "");
        let own = locked(&lock);
        assert_eq!((own.len(), eval(&script, false, size).unwrap().note), (1, String::new()));
        let spelled = |i: usize| {
            (
                format!("/usr/bin/{}{}g", "../bin/".repeat(i % 60), "../../usr/bin/".repeat(i / 60)),
                own["i.png"].clone(),
            )
        };
        let many: Lock = (0..3000).map(spelled).collect();
        fs::write(&lock, serde_json::to_string(&many).unwrap()).unwrap();
        let from = Instant::now();
        eval(&script, false, size).unwrap();
        assert_eq!((locked(&lock).len(), from.elapsed().as_secs() < 5), (3001, true));
    }

    // a film that does not state its length and whose picture starts after its sound still has no known length,
    // so a trim of it is taken as written
    #[test]
    fn late_films_of_unknown_length_stay_unknown() {
        let dir = scratch("no-length");
        let film = ["-itsoffset", "0.2", "-f", "lavfi", "-i", "testsrc=s=64x36:r=30:d=3"];
        let rest = [
            "-f", "lavfi", "-i", "sine=d=3", "-c:v", "mpeg4", "-c:a", "aac", "-f", "matroska", "-",
        ];
        let piped = output(ffmpeg().args(["-v", "error"]).args(film).args(rest)).unwrap().stdout;
        fs::write(dir.join("piped.mkv"), piped).unwrap();
        assert_eq!(run(&dir, "video('piped.mkv').trim(1, 2)").unwrap().duration, 1.);
    }

    // beside a dissolve a film or a sound that does not state its length starts as much earlier in its file as it does on
    // the timeline, so its own part stays in place, and a reversed one runs as much further; a photo, a title and a solid
    // colour, which have no time of their own, start at their beginning
    #[test]
    fn films_of_unknown_length_dissolve_in_place() {
        let dir = media("open-mix");
        let film = ["-v", "error", "-f", "lavfi", "-i", "color=black:s=64x36:r=30:d=6"];
        let rest = [
            "-f", "lavfi", "-i", "sine=d=6", "-c:v", "mpeg4", "-c:a", "aac", "-f", "matroska", "-",
        ];
        fs::write(dir.join("piped.mkv"), output(ffmpeg().args(film).args(rest)).unwrap().stdout).unwrap();
        let starts = |src: &str| -> Vec<f64> {
            let clips = run(&dir, src).unwrap().clips;
            clips.iter().for_each(|c| assert_eq!(c.total, 0., "{src}"));
            clips.iter().map(|c| c.src_in).collect()
        };
        for (cat, want) in [
            ("V.trim(1, 2), dissolve(), V.trim(3, 4)", [1., 2.5]),
            ("V.trim(1, 3).speed(2), dissolve(), V.trim(3, 5).speed(2)", [1., 2.]),
            ("V.trim(1, 2).reverse(), dissolve(), V.trim(3, 4).reverse()", [0.5, 3.]),
        ] {
            assert_eq!(starts(&format!("cat({cat})").replace('V', "video('piped.mkv')")), want, "{cat}");
            let heard = cat
                .replace("V", "stack(color('#000').for(1), sound('piped.mkv')")
                .replace(", dissolve", "), dissolve");
            assert_eq!(starts(&format!("cat({heard}))")), [0., want[0], 0., want[1]], "{heard}");
        }
        let still = "cat(image('i.png').for(1), dissolve(), text('a').for(1), dissolve(), color('#000').for(1))";
        assert_eq!(starts(still), [0.; 3]);
    }

    // a film listed in a lock from before films began at their first picture is read once more: its length
    // loses the time before that picture without --relock, and the next load reads nothing again
    #[test]
    fn old_locks_learn_where_films_begin() {
        let dir = media("old-lock");
        let (script, lock) = (dir.join("a.js"), dir.join("origami.lock"));
        let args = [
            "-v",
            "error",
            "-itsoffset",
            "1",
            "-i",
            "v.mp4",
            "-i",
            "a.wav",
            "-c:v",
            "copy",
            "late.mp4",
        ];
        assert!(status(ffmpeg().args(args).current_dir(&dir)).unwrap().success());
        fs::write(&script, "stack(video('late.mp4'), video('v.mp4'))").unwrap();
        let long = |at: &Path| eval(at, false, size).unwrap().duration.round();
        assert_eq!(long(&script), 2.);
        let mut old: serde_json::Value = serde_json::from_str(&fs::read_to_string(&lock).unwrap()).unwrap();
        for (name, dur) in [("late.mp4", 3.), ("v.mp4", 2.)] {
            old[name].as_object_mut().unwrap().remove("late");
            old[name]["dur"] = dur.into();
        }
        fs::write(&lock, old.to_string()).unwrap();
        assert_eq!((long(&script), locked(&lock)["late.mp4"].late), (2., Some(1.)));
        let mut kept = locked(&lock);
        kept.get_mut("late.mp4").unwrap().dur = 9.;
        fs::write(&lock, serde_json::to_string(&kept).unwrap()).unwrap();
        assert_eq!(long(&script), 9.);
    }

    // while another program holds the folder, a script still loads and records its media, so a file that changes later
    // is refused
    #[test]
    fn a_held_folder_is_not_waited_for() {
        let dir = media("held");
        let (script, lock) = (dir.join("a.js"), dir.join("origami.lock"));
        fs::write(&script, "image('i.png').for(1)").unwrap();
        let folder = fs::File::open(&dir).unwrap();
        folder.lock().unwrap();
        let from = Instant::now();
        eval(&script, false, size).unwrap();
        assert!(locked(&lock).contains_key("i.png") && from.elapsed().as_secs() < 20);
        folder.unlock().unwrap();
        fs::copy(dir.join("v.mp4"), dir.join("i.png")).unwrap();
        let said = eval(&script, false, size).unwrap_err().to_string();
        assert!(said.contains("changed since origami.lock"), "{said}");
    }

    // what another process recorded while a script was loading stays, and only --relock replaces a fingerprint
    #[test]
    fn a_lock_written_meanwhile_is_kept() {
        let dir = scratch("meanwhile");
        let lock = dir.join("origami.lock");
        let media = |sha: &str, mtime| Media {
            size: 1,
            mtime,
            sha: sha.into(),
            dur: 0.,
            w: 1,
            h: 1,
            video: true,
            audio: false,
            native: false,
            late: None,
        };
        let all = |list: &[(&str, &str, u64)]| list.iter().map(|(k, s, t)| (k.to_string(), media(s, *t))).collect::<Lock>();
        ["a", "b", "c", "d"].iter().for_each(|f| fs::write(dir.join(f), "").unwrap());
        let theirs = all(&[("a", "new", 2), ("b", "b", 1), ("d", "d", 1)]);
        let (old, new) = (
            all(&[("a", "a", 1), ("b", "b", 1)]),
            all(&[("a", "a", 1), ("b", "b", 2), ("c", "c", 1), ("d", "e", 2)]),
        );
        for (relock, d) in [(false, ("d", "d", 1)), (true, ("d", "e", 2))] {
            fs::write(&lock, serde_json::to_string(&theirs).unwrap()).unwrap();
            remember(&dir, &lock, &old, &new, relock).unwrap();
            assert!(locked(&lock) == all(&[("a", "new", 2), ("b", "b", 2), ("c", "c", 1), d]));
        }
        fs::write(&lock, "<<<<<<< {").unwrap();
        remember(&dir, &lock, &old, &new, false).unwrap();
        assert!(locked(&lock) == new);
        thread::scope(|s| {
            for n in 0..8 {
                let (dir, lock, own) = (&dir, &lock, format!("own{n}"));
                fs::write(dir.join(&own), "").unwrap();
                s.spawn(move || remember(dir, lock, &Lock::new(), &Lock::from([(own, media("x", 1))]), false).unwrap());
            }
        });
        assert_eq!(locked(&lock).len(), 12);
    }

    // a delayed function of time holds its time-0 value until the delay is over
    #[test]
    fn delayed_functions_hold_their_start() {
        let t = tl(
            "settings({ fps: 4 })\nconst f = t => 0.25 + t\nstack(text('a').opacity(delay(f, 0.5)), text('b').opacity(delay(delay(f, -0.25), 0.5))).for(1)",
        );
        assert_eq!(t.clips[0].opacity, Val::Frames(3, vec![0.25, 0.25, 0.25, 0.5], vec![]));
        assert_eq!(t.clips[1].opacity, Val::Frames(3, vec![0.25, 0.25, 0.5, 0.75], vec![]));
    }

    // a trim that ends before it starts, or starts past the end of the file, is refused on its line, and one that
    // starts before 0 or ends past the file plays what the file has, with a note
    #[test]
    fn backward_and_late_trims_name_their_line() {
        let dir = media("late-trim");
        for (src, says) in [
            ("video('v.mp4')\n  .trim(5, 2)", "line 2: trim(5, 2) ends at or before its start"),
            (
                "video('v.mp4').trim(1, '0:01')",
                "line 1: trim(1, 1) ends at or before its start: write the start first, like trim(1, 4)",
            ),
            (
                "sound('a.wav').trim(100, 200)",
                "line 1: trim starts 100 seconds in, but a is only 2 seconds long",
            ),
            (
                "video('v.mp4').trim(2)",
                "line 1: trim starts 2 seconds in, but v is only 2 seconds long",
            ),
            ("video('v.mp4').trim(-3, -1)", "line 1: trim(-3, -1) ends at or before its start"),
            ("video('v.mp4').trim(-1e-7, 0)", "line 1: trim(0, 0) ends at or before its start"),
        ] {
            assert!(fails(&dir, src).starts_with(says), "{src}");
        }
        let got = |src: &str| {
            let t = run(&dir, src).unwrap();
            (t.clips[0].src_in, t.clips[0].end, t.note)
        };
        assert_eq!(got("video('v.mp4').trim(1, 2.04)"), (1., 1., String::new()));
        assert_eq!(got("video('v.mp4').trim(0.3 - 0.1 * 3, 1)"), (0., 1., String::new()));
        for (src, end, says) in [
            (
                "video('v.mp4')\n  .trim(-0.5)",
                2.,
                "line 2: trim starts 0.5 seconds before v begins, so it plays from the start: for its last 0.5 seconds, write trim(1.5)",
            ),
            (
                "video('v.mp4').trim(-1, 1)",
                1.,
                "line 1: trim starts 1 second before v begins, so it plays from the start: for its last 1 second, write trim(1)",
            ),
            (
                "video('v.mp4').trim(-3)",
                2.,
                "line 1: trim starts 3 seconds before v begins, so it plays from the start: v is only 2 seconds long",
            ),
            (
                "rect(10, 10).trim(-1, 3)",
                3.,
                "line 1: trim starts 1 second before rect begins, so it plays from the start: start it at 0 or later",
            ),
        ] {
            assert_eq!(got(src), (0., end, says.into()), "{src}");
        }
        assert_eq!(
            got("video('v.mp4')\n  .trim(1, 9)"),
            (
                1.,
                1.,
                "line 2: trim ends 9 seconds in, but v is only 2 seconds long: it plays to its end, so leave the end out".into()
            )
        );
    }

    // a .for() on a trimmed video or sound can shorten it but never plays past the end of the trim: a longer
    // one leaves the clip as long as its trim, with a note on its line
    #[test]
    fn for_stays_inside_a_trim() {
        let dir = media("for-trim");
        let got = |src: &str| {
            let t = run(&dir, src).unwrap();
            (t.clips.iter().map(|c| (c.src_in, c.start, c.end)).collect::<Vec<_>>(), t.note)
        };
        let long = |n: u32, s: &str, len: &str| format!("line {n}: for({s}) is longer than the trim, which lasts {len}");
        assert_eq!(got("video('v.mp4').trim(0.5, 1.5).for(0.5)"), (vec![(0.5, 0., 0.5)], String::new()));
        assert_eq!(
            got("video('v.mp4').trim(0.5, 1.5)\n  .for(4)"),
            (vec![(0.5, 0., 1.)], long(2, "4", "1 second"))
        );
        assert_eq!(
            got("video('v.mp4').for(4).trim(0.5, 1.5)"),
            (vec![(0.5, 0., 1.)], long(1, "4", "1 second"))
        );
        assert_eq!(
            got("sound('a.wav').trim(0.5).for('0:04')"),
            (vec![(0.5, 0., 1.5)], long(1, "4", "1.5 seconds"))
        );
        assert_eq!(
            got("sound('a.wav').trim(0, 1).for(0.75).speed(2)"),
            (vec![(0., 0., 0.5)], long(1, "0.75", "0.5 seconds"))
        );
        assert_eq!(
            got("video('v.mp4').trim(0, 1).speed(0.5).for(1.5)"),
            (vec![(0., 0., 1.5)], String::new())
        );
        assert_eq!(got("video('v.mp4').for(4)"), (vec![(0., 0., 4.)], String::new()));
        assert_eq!(
            got("video('v.mp4').trim(1, 2).loop(3).for(2.5)"),
            (vec![(1., 0., 1.), (1., 1., 2.), (1., 2., 2.5)], String::new())
        );
        assert_eq!(
            got("video('v.mp4').trim(1, 2).for(4).loop(2)"),
            (vec![(1., 0., 1.), (1., 1., 2.)], long(1, "4", "1 second"))
        );
    }

    // a trim shorter than a frame keeps its length, so a speed ramp cut into one-frame trims lasts as long
    // as it is written, and a trim can start in the last frame of its file
    #[test]
    fn short_trims_keep_their_length() {
        let dir = media("short-trim");
        let spans = |src: &str| {
            run(&dir, src)
                .unwrap()
                .clips
                .iter()
                .map(|c| (c.src_in, c.end - c.start))
                .collect::<Vec<_>>()
        };
        let near = |a: (f64, f64), b: (f64, f64)| (a.0 - b.0).abs() < 1e-9 && (a.1 - b.1).abs() < 1e-9;
        assert!(near(spans("video('v.mp4').trim(1, 1.01).speed(0.25)")[0], (1., 0.04)));
        assert!(near(spans("sound('a.wav').trim(1.99)")[0], (1.99, 0.01)));
        assert_eq!(spans("text('a').trim(1)")[0].1, spans("text('a')")[0].1);
        let ramp = "const src = t => 0.5 + t * t / 2\ncat(Array.from({ length: 30 }, (_, i) => {\n  const a = src(i / 30), n = src((i + 1) / 30) - a\n  return video('v.mp4').trim(a, a + n).speed(n * 30)\n}))";
        let cut = spans(ramp);
        assert!(
            cut.iter()
                .enumerate()
                .all(|(i, c)| near(*c, (0.5 + (i as f64 / 30.).powi(2) / 2., 1. / 30.)))
        );
        assert_eq!(
            fails(&dir, "video('v.mp4').trim(0.5, 1)\n  .trim(1.5)"),
            "line 2: trim(1.5) starts at or after where v ends, 1 second in"
        );
    }

    // an outline takes a colour and a width, a sixteenth of the size unless given, on text and captions
    #[test]
    fn outlines_have_a_colour_and_a_width() {
        let t = tl("stack(
  text('a', { size: 160, outline: '#000' }),
  text('b', { outline: '#ff000080', outlineWidth: 3 }),
  caption('c', { outline: '#000' }),
  text('d', { outlineWidth: 3, outline: null }),
  text('e', { outline: '#000', outlineWidth: 0 }),
)");
        let seen: Vec<_> = t.clips.iter().map(|c| (c.outline.as_str(), c.outline_width)).collect();
        assert_eq!(seen, [("#000", 10.), ("#ff000080", 3.), ("#000", 2.75), ("", 0.), ("#000", 0.)]);
        let kept = serde_json::to_string(&t.clips).unwrap();
        assert_eq!(kept.matches("outline_width").count(), 3);
        assert!(serde_json::from_str::<Vec<Clip>>(&kept).unwrap() == t.clips);
        let dir = scratch("outline-options");
        for (src, why) in [
            ("{ outline: 'nope' }", "\"nope\" is not a colour"),
            ("{ outlineWidth: -1 }", "outlineWidth takes a number, 0 or more"),
            ("{ outlineWidth: '4' }", "outlineWidth takes a number, 0 or more"),
            ("{ outlineWidth: Infinity }", "outlineWidth takes a number, 0 or more"),
            ("{ outlineWidht: 4 }", "did you mean outlineWidth?"),
        ] {
            let e = run(&dir, &format!("stack(\ntext('a', {src}))")).unwrap_err().to_string();
            assert!(e.contains("line 2: ") && e.contains(why), "{src}: {e}");
        }
    }

    // a colour given keys or a function of time is refused on its line, for every option that takes a colour
    #[test]
    fn colours_cannot_be_animated() {
        let dir = scratch("animated-colour");
        for src in [
            "text('a', { color: K })",
            "caption('a', { background: K })",
            "text('a', { outline: K })",
            "color(K)",
            "rect(9, 9, { color: K })",
            "line(0, 0, 1, 1, { color: t => '#fff' })",
            "path([[0, 0], [1, 0], [1, 1]], { color: K })",
            "star(5, 80, 35, { color: K })",
            "text('a').duotone('#000', K)",
            "text('a').hslSecondary({ key: { color: K } })",
            "stack(text('a'), light({ color: K }))",
        ] {
            assert_eq!(
                fails(&dir, &format!("text('z')\n{}", src.replace('K', "keys([0, 0], [1, 1])"))),
                "line 2: a colour cannot be animated: write one hex colour, like \"#ffffff\", and fade between two clips to change it",
                "{src}"
            );
        }
    }

    // a picture method on a sound, or on a video file with only sound, is refused on its line, while the
    // same method on a stack passes over the sounds inside it
    #[test]
    fn sounds_take_no_picture_methods() {
        let dir = media("sound-picture");
        for (src, says) in [
            (
                "sound('a.wav')\n  .opacity(0.5)",
                "line 2: a is a sound, with no picture for opacity: a sound takes trim, for, at, shift, speed, reverse, volume, mute, fade, loop",
            ),
            ("sound('a.wav').scale(2)", "line 1: a is a sound, with no picture for scale"),
            ("sound('a.wav').pos(0.1, 0.2)", "line 1: a is a sound, with no picture for pos"),
            ("sound('a.wav').blur(4)", "line 1: a is a sound, with no picture for blur"),
            (
                "sound('a.wav').saturation(50)",
                "line 1: a is a sound, with no picture for saturation",
            ),
            ("sound('a.wav').matte(text('x'))", "line 1: a is a sound, with no picture for matte"),
            ("video('a.wav').rotate(10)", "line 1: a is a sound, with no picture for rotate"),
        ] {
            assert!(fails(&dir, src).starts_with(says), "{src}");
        }
        let both = "stack(video('v.mp4').trim(0, 1), sound('a.wav').trim(0, 1).fade(0.2).volume(0.5).speed(2).loop(2).at(0.5).shift(0.1))";
        assert!(run(&dir, &format!("{both}.opacity(0.5).scale(0.5).blur(2).saturation(50).for(1)")).is_ok());
    }

    // reverse marks a video or a sound to play backwards without moving or trimming it, wherever it is written
    // in the chain, a second reverse cancels the first and every repeat of a loop is marked; a reversed clip cut
    // short by for, by its group or as the last repeat keeps the start of what it would have played, so the later
    // part of its source; a stack, a cat or a merged group refuses it on its line
    #[test]
    fn reverse_marks_one_clip() {
        let dir = media("reverse");
        let marks = |src: &str| {
            let t = run(&dir, src).unwrap();
            t.clips.iter().map(|c| (c.reverse, c.start, c.end, c.src_in)).collect::<Vec<_>>()
        };
        assert_eq!(marks("video('v.mp4').trim(0.5, 1.5).reverse()"), [(true, 0., 1., 0.5)]);
        assert_eq!(marks("video('v.mp4').reverse().trim(0.5, 1.5).speed(2)"), [(true, 0., 0.5, 0.5)]);
        assert_eq!(marks("video('v.mp4').trim(0.5, 1.5).reverse().reverse()"), [(false, 0., 1., 0.5)]);
        assert_eq!(marks("sound('a.wav').reverse().loop(2)"), [(true, 0., 2., 0.), (true, 2., 4., 0.)]);
        assert_eq!(marks("stack(video('v.mp4'), text('x').reverse())")[1], (true, 0., 2., 0.));
        assert_eq!(marks("video('v.mp4').reverse().for(0.5)"), [(true, 0., 0.5, 1.5)]);
        assert_eq!(marks("stack(video('v.mp4').reverse()).for(1)"), [(true, 0., 1., 1.)]);
        assert_eq!(
            marks("video('v.mp4').trim(0, 2).reverse().loop(3).for(5)"),
            [(true, 0., 2., 0.), (true, 2., 4., 0.), (true, 4., 5., 1.)]
        );
        assert_eq!(
            marks("video('v.mp4').trim(0, 1).reverse().speed(2).for(0.25)"),
            [(true, 0., 0.25, 0.5)]
        );
        assert_eq!(
            marks("const v = video('v.mp4')\ncat(v.trim(0.5, 1).reverse(), dissolve(0.4), v.trim(1, 2).speed(2).reverse())"),
            [(true, 0., 0.7, 0.3), (true, 0.3, 1., 1.)]
        );
        for (src, says) in [
            (
                "cat(video('v.mp4'), video('v.mp4'))\n  .reverse()",
                "line 2: reverse plays one clip backwards, not a stack or cat: reverse the clips inside",
            ),
            (
                "stack(video('v.mp4')).merge().reverse()",
                "line 1: reverse plays one clip backwards, not a stack or cat",
            ),
        ] {
            assert!(fails(&dir, src).starts_with(says), "{src}: {}", fails(&dir, src));
        }
    }

    // an option whose name is misspelt or does not exist, such as colour for color, is refused on its
    // line with the name it most likely meant, instead of being ignored
    #[test]
    fn unknown_options_name_their_line() {
        let dir = scratch("options");
        for (call, says) in [
            (
                "text('a', { colour: '#ff0000' })",
                "text has no option \"colour\": did you mean color?",
            ),
            ("caption('a', { sise: 40 })", "caption has no option \"sise\": did you mean size?"),
            (
                "text('a', { radius: 4 })",
                "text has no option \"radius\": it takes size, color, font, background, outline, outlineWidth, align, width",
            ),
            (
                "text('a', null)",
                "text takes options written in braces: size, color, font, background, outline, outlineWidth, align, width",
            ),
            ("rect(9, 9, { raduis: 4 })", "rect has no option \"raduis\": did you mean radius?"),
            (
                "line(0, 0, 1, 1, { size: 4 })",
                "line has no option \"size\": it takes color, width",
            ),
            (
                "path([[0, 0], [1, 0], [1, 1]], { curved: true })",
                "path has no option \"curved\": did you mean curve?",
            ),
            ("camera({ lense: 35 })", "camera has no option \"lense\": did you mean lens?"),
            (
                "light({ colour: '#ffffff' })",
                "light has no option \"colour\": did you mean color?",
            ),
            (
                "settings({ frames: 24 })",
                "settings has no option \"frames\": it takes fps, size, preview, proxy, shutter",
            ),
            (
                "text('a').each('char', () => ({ alpha: 1 }))",
                "each has no option \"alpha\": it takes opacity, x, y, scale, rotate",
            ),
            (
                "text('a').each('char', () => 1)",
                "each takes options written in braces: opacity, x, y, scale, rotate",
            ),
            (
                "text('a').roughen({ sharp: 2 })",
                "roughen has no option \"sharp\": it takes border, scale, sharpness, seed",
            ),
            ("text('a').fractal(5)", "fractal takes options written in braces: scale, seed"),
            (
                "text('a').displace({ ammount: 5 })",
                "displace has no option \"ammount\": did you mean amount?",
            ),
            (
                "text('a').vignette({ amont: 1 })",
                "vignette has no option \"amont\": did you mean amount?",
            ),
            (
                "text('a').vignette()",
                "vignette takes options written in braces: amount, midpoint, roundness, feather",
            ),
            ("text('a').shadowTint(5)", "shadowTint takes options written in braces: hue, amount"),
            (
                "text('a').wheel('midtones', { lum: 1 })",
                "wheel has no option \"lum\": did you mean luma?",
            ),
            (
                "text('a').hslSecondary({ key: { colour: '#fff' } })",
                "hslSecondary key has no option \"colour\": did you mean color?",
            ),
            (
                "text('a').hslSecondary({})",
                "hslSecondary key takes options written in braces: color, range, soft",
            ),
            (
                "text('a').hslSecondary()",
                "hslSecondary takes options written in braces: key, refine, correction",
            ),
        ] {
            assert_eq!(fails(&dir, &format!("text('z')\n{call}")), format!("line 2: {says}"), "{call}");
        }
        let known = "settings({ fps: 24, size: [64, 36], preview: 'full', proxy: false, shutter: 180 })
            stack(
              text('a', { size: 40, color: '#fff', background: '#000', align: 'left' }).each('word', () => ({ opacity: 1, x: 0, y: 0, scale: 1, rotate: 0 })),
              rect(9, 9, { color: '#fff', radius: 2 }).fractal({ scale: 50, seed: 1 }).roughen({ border: 4, scale: 50, sharpness: 2, seed: 1 }),
              line(0, 0, 1, 1, { color: '#fff', width: 2 }).displace({ amount: 5, size: 50, seed: 1 }),
              star(5, 20, 10, { color: '#fff' }).vignette({ amount: 1, midpoint: 50, roundness: 0, feather: 50 }).wheel('midtones', { hue: 40, amount: 0.4, luma: 0.1 }),
              path([[0, 0], [1, 0], [1, 1]], { color: '#fff', curve: true, width: 4, closed: true, dash: [4, 4], dashOffset: 1 }).shadowTint({ hue: 1, amount: 1 }),
              color('#000').hslSecondary({ key: { color: '#fff', range: 20, soft: 10 }, refine: { denoise: 1, blur: 1 }, correction: { exposure: 0, temperature: 0, tint: 0, contrast: 0, saturation: 0, sharpen: 1 } }),
              camera({ lens: 35, aperture: 1, focus: 1 }),
              light({ kind: 'spot', color: '#fff', power: 1, cone: 45, inner: 30, shadow: true, darkness: 1, diffusion: 0 }),
            )";
        assert!(run(&dir, known).is_ok(), "{:?}", run(&dir, known).err());
    }

    // a colour value outside its range, such as a temperature of 500, is brought to the nearest value it
    // takes, with a note naming its line
    #[test]
    fn colour_values_stay_in_range() {
        let dir = scratch("ranges");
        fs::write(dir.join("a.cube"), format!("LUT_3D_SIZE 2\n{}", "0 0 0\n".repeat(8))).unwrap();
        let t = run(&dir, "text('z')\n  .temperature(500)\n  .saturation(-20)\n  .exposure(9)\n  .fadedFilm(120)\n  .vibrance(-70)\n  .look('a.cube', 300)\n  .wheel('midtones', { hue: 400, amount: 2, luma: -3 })\n  .shadowTint({ hue: -30, amount: 5 })\n  .vignette({ amount: -9, midpoint: 120, roundness: 500, feather: -1 })\n  .hslSecondary({ key: { color: '#fff', range: 300, soft: -5 }, correction: { exposure: 9, saturation: 900 } })").unwrap();
        let g = t.clips[0].grade.clone().unwrap();
        assert_eq!(
            (g.temperature, g.saturation, g.exposure, g.faded_film, g.vibrance),
            (100., Some(0.), 5., 100., -70.)
        );
        assert_eq!(
            (g.look.unwrap().1, g.wheel.midtones, g.shadow_tint),
            (200., (400., 1., -1.), (-30., 1.))
        );
        let (v, s) = (g.vignette.unwrap(), g.hsl_secondary.unwrap());
        assert_eq!((v.amount, v.midpoint, v.roundness, v.feather), (-3., 100., 100., 0.));
        assert_eq!((s.range, s.soft, s.exposure, s.saturation, s.contrast), (100., 0., 5., 200., 0.));
        assert_eq!(t.note, "line 2: temperature 500 is lowered to 100, the most it takes");
        assert_eq!(tl("text('z').temperature(100).exposure(-5).saturation(200)").note, "");
    }

    // a file call given something that is not a path in quotes, or nothing, says how it is written
    #[test]
    fn file_calls_take_a_path() {
        let dir = scratch("paths");
        for (call, says) in [
            (
                "video()",
                "video is written video(\"clips/surf.mp4\"), with the path of a file in quotes",
            ),
            (
                "sound(5)",
                "sound is written sound(\"music/track.mp3\"), with the path of a file in quotes",
            ),
            (
                "image({})",
                "image is written image(\"photos/valley.jpg\"), with the path of a file in quotes",
            ),
            (
                "captions()",
                "captions is written captions(\"subs.srt\"), with the path of a file in quotes",
            ),
            (
                "text('a').look()",
                "look is written look(\"looks/warm.cube\"), with the path of a file in quotes",
            ),
            (
                "text('a').inputLut(5)",
                "inputLut is written inputLut(\"looks/gamma.cube\"), with the path of a file in quotes",
            ),
        ] {
            assert_eq!(fails(&dir, &format!("text('z')\n{call}")), format!("line 2: {says}"), "{call}");
        }
    }

    // text() or caption() with nothing to say, or given something that is not words or a number, is
    // refused on its line
    #[test]
    fn texts_with_no_words_name_their_line() {
        let dir = scratch("no-words");
        assert_eq!(
            fails(&dir, "color('#203040')\ntext()"),
            "line 2: text is written text(\"hello\", { size: 72, color: \"#ffffff\" })"
        );
        assert!(fails(&dir, "caption(undefined, { size: 30 })").starts_with("line 1: caption is written caption(\"hello\""));
        for odd in ["{}", "{ size: 30 }", "['a']", "() => 'a'"] {
            assert!(
                fails(&dir, &format!("text({odd})")).starts_with("line 1: text is written text(\"hello\""),
                "{odd}"
            );
        }
        assert_eq!(tl("text(2026)").clips[0].src, "2026");
    }

    // delay() of something that is not a function of time, or a shutter that is not a number, is refused
    // on its line
    #[test]
    fn odd_delays_and_shutters_name_their_line() {
        let dir = scratch("odd-delay");
        assert_eq!(
            fails(&dir, "text('a').rotate(delay(5, 0.3))"),
            "line 1: delay is written delay(t => t * 90, 0.3), a function of time and the seconds it waits"
        );
        assert_eq!(
            fails(&dir, "text('a')\nsettings({ shutter: [] })"),
            "line 2: shutter takes degrees from 0 to 720, like 180"
        );
    }

    // a long generated script with over ten thousand names at its top level still runs
    #[test]
    fn many_names_evaluate() {
        let (src, dir): (String, _) = ((0..12_000).map(|i| format!("const c{i} = {i}\n")).collect(), scratch("names"));
        let slow = |r: &Result<Timeline>| matches!(r, Err(e) if e.to_string().starts_with("script took too long"));
        let got = (0..5)
            .map(|_| run(&dir, &(src.clone() + "text('x').for(c11999 / 1000)")))
            .find(|r| !slow(r));
        assert_eq!(got.unwrap().unwrap().duration, 11.999);
    }

    // a sequence built by wrapping cat() around itself 120 times in a loop still opens in time with every
    // clip in place
    #[test]
    fn sequences_built_in_a_loop_stay_fast() {
        let t = tl(
            "let reel = text('a').for(1)\nfor (let i = 0; i < 120; i++) reel = cat(reel, text('b').for(1))\nstack(reel, reel.at(1), reel.at(2), reel.at(3))",
        );
        assert_eq!((t.clips.len(), t.duration, t.clips[483].start), (484, 124., 123.));
    }

    fn counted(name: &str, src: &str, full: bool) -> (f64, usize, Timeline) {
        let dir = scratch(name);
        fs::write(dir.join("edit.js"), src).unwrap();
        let work = move || {
            kin::FULL.set(full);
            let mut cx = boot();
            let (out, kept, files, note) = half(&mut cx, &dir.join("edit.js"), false, None, size).unwrap();
            (
                cx.eval(Source::from_bytes("calls")).unwrap().as_number().unwrap(),
                out.len(),
                finish(&out, kept, files, note, size).unwrap(),
            )
        };
        thread::Builder::new().stack_size(256 << 20).spawn(work).unwrap().join().unwrap()
    }

    // motion written as functions of time is worked out on several cores at once, and every frame still
    // gets its value
    #[test]
    fn moving_clips_are_shared_out() {
        let src = "var calls = 0\nconst slow = t => {\n  calls++\n  let x = 0\n  for (let i = 0; i < 300; i++) x += i % 7\n  return x * 0 + t / 10\n}\nstack(Array.from({ length: 24 }, () => text('a').for(10).opacity(t => slow(t))))";
        let (calls, _, t) = counted("shared", src, false);
        let at = |i: usize| t.clips[23].opacity.at(i);
        assert!(calls < 24. * 300., "{calls}");
        assert_eq!(
            (at(0), at(128), at(299)),
            (0., (12.8f64 / 30.) as f32 as f64, (29.9f64 / 30.) as f32 as f64)
        );
    }

    // one function of time given to many clips at the same time is worked out once, and each clip still gets
    // every value, also when the script is too heavy to be shared out over the cores
    #[test]
    fn shared_motion_is_worked_out_once() {
        let src = "var calls = 0\nconst f = t => {\n  calls++\n  let x = 0\n  for (let i = 0; i < 100; i++) x += i % 7\n  return x * 0 + t / 100\n}\nstack(Array.from({ length: 1000 }, () => rect(8, 8).for(60).opacity(f)))";
        for full in [false, true] {
            let (calls, _, t) = counted("same", src, full);
            assert!(calls < 10000., "{calls}");
            assert!(t.clips.iter().all(|c| c.opacity == t.clips[0].opacity));
            assert_eq!(t.clips[999].opacity.at(1799), (1799f64 / 30. / 100.) as f32 as f64);
        }
    }

    // a curved path that a clip rides and a text split into letters are worked out without taking an array
    // apart at every step, which costs the script engine eight times as much as reading it by index
    #[test]
    fn paths_and_letters_skip_the_iterator() {
        let src = "var calls = 0
const own = Array.prototype[Symbol.iterator]
Array.prototype[Symbol.iterator] = function () {
  calls++
  return own.call(this)
}
const road = path(Array.from({ length: 20 }, (_, i) => [i / 20, i % 3 / 3]), { width: 4, curve: true })
stack(road, rect(9, 9).follow(road, 0.5), text('a'.repeat(200)).each('char', i => ({ x: i }))).for(1)";
        let (calls, _, t) = counted("iterator", src, false);
        assert!(calls < 1000., "{calls}");
        assert_eq!((t.clips.len(), &t.clips[2].parts[199].x), (3, &Val::Fixed(199.)));
    }

    // a plain clip is written without the values it leaves as they are, so the 100,000 clips a script may make fit
    // in the timeline text, and a timeline written out in full reads back the same
    #[test]
    fn plain_clips_are_written_short() {
        let src = "var calls = 0\nstack(Array.from({ length: 1000 }, (_, i) => rect(4, 4, { color: '#ffffff' }).pos(i / 1000, 0.5)))";
        let (_, len, t) = counted("short", src, false);
        assert!(len < 1000 * (1 << 24) / 100_000, "{len}");
        let full = serde_json::to_string(&t).unwrap();
        assert_eq!(serde_json::from_str::<Timeline>(&full).unwrap(), t);
    }

    // a function of time shared by clips at the same time that is random or counts its calls, but starts at the same
    // number, still gives each clip its own numbers, also when the script is too heavy to be shared out
    #[test]
    fn shared_changing_functions_are_not_copied() {
        let src = "var calls = 0
const heavy = t => { let s = 0; for (let i = 0; i < 3000; i++) s += i; return 0.5 + s * 0 + t * 0.001 }
const jit = t => Math.random() * t
let n = 0
const late = t => t < 0.1 ? 0 : n++ % 360
stack(
  ...Array.from({ length: 40 }, (_, i) => rect(4, 4).for(4).opacity(t => heavy(t + i))),
  ...Array.from({ length: 4 }, () => rect(4, 4).for(4).rotate(jit)),
  ...Array.from({ length: 4 }, () => rect(4, 4).for(4).pos(late, 0.5)),
)";
        for full in [false, true] {
            let t = counted(if full { "changing-full" } else { "changing" }, src, full).2;
            assert!(t.clips[40..44].windows(2).all(|w| w[0].rotate != w[1].rotate));
            let third: Vec<_> = t.clips[44..].iter().map(|c| c.pos.0.as_ref().unwrap().at(3)).collect();
            assert_eq!(third, [0., 117., 234., 351.]);
        }
    }

    // a function of time shared by clips at the same time that is random only for a moment still gives each clip
    // its own numbers
    #[test]
    fn shared_random_moments_are_not_copied() {
        let t = tl(
            "const heavy = t => { let s = 0; for (let i = 0; i < 3000; i++) s += i; return 0.5 + s * 0 + t * 0.001 }
const shake = t => t > 1 && t < 1.5 ? (Math.random() - 0.5) * 20 : 0
stack(
  ...Array.from({ length: 40 }, (_, i) => rect(4, 4).for(4).opacity(t => heavy(t + i))),
  ...Array.from({ length: 4 }, () => rect(4, 4).for(4).rotate(shake)),
)",
        );
        assert!(t.clips[40..].windows(2).all(|w| w[0].rotate != w[1].rotate));
    }

    // clips that each have their own function of time, random only for a moment, get their own numbers even when the
    // script drew a random number before the work was shared out
    #[test]
    fn random_moments_differ_after_an_early_draw() {
        let t = tl("Math.random()
const heavy = t => { let s = 0; for (let i = 0; i < 3000; i++) s += i; return 0.5 + s * 0 + t * 0.001 }
stack(
  ...Array.from({ length: 40 }, (_, i) => rect(4, 4).for(4).opacity(t => heavy(t + i))),
  ...Array.from({ length: 24 }, () => rect(4, 4).for(4).rotate(t => t > 1 && t < 1.5 ? Math.random() * 10 : 0)),
)");
        let shakes = &t.clips[40..];
        assert!(
            shakes
                .iter()
                .enumerate()
                .all(|(i, a)| shakes[i + 1..].iter().all(|b| a.rotate != b.rotate))
        );
    }

    // a function of time that counts its own calls still gives each clip its numbers in script order, whether
    // each clip has its own or all share one
    #[test]
    fn remembering_functions_keep_their_order() {
        let count = "let n = 0\nconst count = () => {\n  for (let i = 0; i < 3000; i++);\n  return n++ / 1000\n}\n";
        for each in ["() => count()", "count"] {
            let t = tl(&format!(
                "{count}stack(Array.from({{ length: 6 }}, () => text('a').for(1).opacity({each})))"
            ));
            let first: Vec<_> = t.clips.iter().map(|c| c.opacity.at(0)).collect();
            assert_eq!(first, [0., 0.03, 0.06, 0.09, 0.12, 0.15].map(|v: f64| v as f32 as f64));
        }
    }

    // clips riding a curved path() and following its position open in time and land in the same place
    #[test]
    fn clips_on_a_path_stay_fast() {
        let t = tl("const trail = path([[0.1, 0.1], [0.3, 0.5], [0.5, 0.2], [0.7, 0.6], [0.9, 0.3], [0.8, 0.8], [0.4, 0.9], [0.2, 0.7]], { width: 4, curve: true }).for(90)
stack(trail, text('a').for(90).pos(trail.pos.x, trail.pos.y).parent(trail), text('b').for(90).pos(trail.pos).parent(trail))");
        assert_eq!(
            (t.clips.len(), &t.clips[1].pos, &t.clips[1].rig),
            (3, &t.clips[2].pos, &t.clips[2].rig)
        );
        assert!(matches!(t.clips[2].pos.0, Some(Val::Fixed(x)) if x > 0.4 && x < 0.6));
    }

    // a text of thousands of letters splits with .each('char') in time, counting accents and emoji as one
    // letter each
    #[test]
    fn long_texts_split_fast() {
        let t = tl("text('aé😀 '.repeat(1500)).for(1).each('char', i => ({ x: i }))");
        let last = &t.clips[0].parts[4499];
        assert_eq!(
            (t.clips[0].parts.len(), last.from, last.to, &last.x),
            (4500, 5998, 5999, &Val::Fixed(4499.))
        );
    }

    // hundreds of clips attached to one moving empty() and following its opacity open in time with the
    // right values
    #[test]
    fn many_clips_share_a_leader() {
        let t = tl(
            "const rig = empty().for(10).pos(keys([0, 0], [10, 1]), 0.5).opacity(keys([0, 0], [10, 1]))\nstack(rig, ...Array.from({ length: 400 }, () => text('c').for(10).parent(rig).opacity(rig.opacity)))",
        );
        let last = &t.clips[399];
        assert_eq!((t.clips.len(), last.rig[0].x.at(150), last.opacity.at(150)), (400, 0.5, 0.5));
    }

    // dozens of clips riding one long curved path open in time
    #[test]
    fn riders_on_one_path_stay_fast() {
        let t = tl(
            "const road = path(Array.from({ length: 100 }, (_, i) => [i / 99, 0.5 + 0.2 * Math.sin(i / 5)]), { width: 4, curve: true })
stack(road, ...Array.from({ length: 40 }, (_, i) => rect(20, 20).follow(road, i / 40))).for(6)",
        );
        let j = &t.clips[1].rig[0];
        assert_eq!((t.clips.len(), &j.x, &j.y), (41, &Val::Fixed(0.), &Val::Fixed(0.5)));
    }

    // thousands of clips with a still empty of their own each open in time
    #[test]
    fn clips_with_their_own_empties_stay_fast() {
        let t = tl("stack(...Array.from({ length: 2000 }, (_, i) => rect(20, 20).parent(empty().pos(0.5, 0.5).rotateY(i)))).for(8)");
        let j = &t.clips[1999].rig[0];
        assert_eq!((t.clips.len(), &j.x, &j.yaw), (2000, &Val::Fixed(0.5), &Val::Fixed(1999.)));
    }

    // thousands of clips on one turning empty open in time, each turning with it from its own start
    #[test]
    fn clips_on_one_turning_empty_stay_fast() {
        let t = tl(
            "const spin = empty().rotateY(t => t * 20)\nstack(...Array.from({ length: 2000 }, () => rect(20, 20).parent(spin)), rect(20, 20).at(1).parent(spin)).for(60)",
        );
        let yaw = |i: usize| &t.clips[i].rig[0].yaw;
        assert_eq!((t.clips.len(), yaw(0), yaw(0).at(30), yaw(2000).at(0)), (2001, yaw(1999), 20., 20.));
    }

    // a child that starts between two frames, even half a frame in, turns with its parent on every frame
    #[test]
    fn children_between_frames_turn_with_their_parent() {
        let t = tl(
            "const e = empty().pos(0.5, 0.5).rotate(keys([2.06, 0], [2.51, 90]))\nconst bar = () => rect(300, 6).parent(e)\nstack(bar(), ...[1.45, 1.95, 1.98, 2.05].map(s => bar().at(s).for(2))).for(4)",
        );
        let turn = |c: &Clip, f: f64| c.rig[0].rotate.at((f - (c.start * 30. + 1e-6).round()) as usize);
        assert!((62..=80).all(|f| t.clips[1..].iter().all(|c| turn(c, f as f64) == turn(&t.clips[0], f as f64))));
        assert!((turn(&t.clips[0], 68.) - 41.33).abs() < 0.01);
    }

    // children that start before, during and after their parent, in any order, turn with it on every frame, and
    // hold its first and last turn outside it
    #[test]
    fn children_starting_anywhere_turn_with_their_parent() {
        let t = tl(
            "const e = rect(9, 9).rotate(t => t * 30).at(1).for(1)\nstack(...[1.5, 0, 3, 0.95, 1.2].map(s => rect(9, 9).parent(e).at(s).for(2)), e)",
        );
        let first = |c: &Clip| (c.start * 30. + 1e-6).round() as i32;
        let turn = |c: &Clip, i: i32| c.rig[0].rotate.at(i as usize);
        let kids = &t.clips[..5];
        assert!(
            kids.iter()
                .all(|c| (0..60).all(|i| turn(c, i) == (first(c) + i - 30).clamp(0, 29) as f64))
        );
    }

    // thousands of clips that start one after another on one empty open in time, whether it is still or turning
    #[test]
    fn staggered_clips_on_one_empty_stay_fast() {
        for turn in ["20", "t => t * 20"] {
            let t = tl(&format!(
                "const e = empty().rotateY({turn}), low = empty().parent(e)\nstack(...Array.from({{ length: 2000 }}, (_, i) => rect(20, 20).parent(low).at(i / 100).for(40)))"
            ));
            let yaw = t.clips[1000].rig[1].yaw.at(30);
            assert_eq!((t.clips.len(), yaw), (2000, if turn == "20" { 20. } else { 220. }));
        }
    }

    // a method gives a new clip and leaves the one it was called on as it was, whatever is called on either later
    #[test]
    fn methods_leave_their_clip_alone() {
        let t = tl(
            "const a = rect(9, 9), b = a.pos(0.1, 0.2).scale(2), c = b.scale(3).fade(1).pos(0.3, 0.4), d = stack(a, b).opacity(0.5)\nstack(a, b, c, d, a.speed(2).for(1)).for(4)",
        );
        let seen = |c: &Clip| (c.pos.0.clone(), c.scale.clone(), c.fade.0, c.opacity.clone(), c.speed);
        let made = |x: Option<f64>, scale, fade, opacity, speed| (x.map(Val::Fixed), Val::Fixed(scale), fade, Val::Fixed(opacity), speed);
        assert_eq!(
            t.clips.iter().map(seen).collect::<Vec<_>>(),
            [
                made(None, 1., 0., 1., 1.),
                made(Some(0.1), 2., 0., 1., 1.),
                made(Some(0.3), 6., 1., 1., 1.),
                made(None, 1., 0., 0.5, 1.),
                made(Some(0.1), 2., 0., 0.5, 1.),
                made(None, 1., 0., 1., 2.),
            ]
        );
    }

    // a clip that follows another reads it where the timeline places it, and a clip on a path rides it
    // measured on the final frame, even when the script looked at the value earlier
    #[test]
    fn early_readings_do_not_stick() {
        let t = tl(
            "const lead = text('a').at(1).for(2).opacity(keys([0, 0], [2, 1]))\nconst peek = add(lead.opacity, 0)(0, 0, 0)\nstack(lead, text('b' + peek).for(3).opacity(lead.opacity))",
        );
        assert_eq!((t.clips[1].opacity.at(15), t.clips[1].opacity.at(60)), (0., 0.5));
        let road = "const road = path([[0.1, 0.1], [0.9, 0.9], [0.1, 0.9]], { width: 4 })\n";
        let ride = "stack(road, rect(20, 20).follow(road, 0.5)).for(2)";
        let peek = "const peek = add(rect(20, 20).follow(road, 0.5).pos.x, 0)(0, 0, 0)\n";
        let (late, once) = (tl(&format!("{road}{peek}{ride}")), tl(&format!("{road}{ride}")));
        assert_eq!(late.clips[1].rig, once.clips[1].rig);
        assert!(matches!(&once.clips[1].rig[0].x, Val::Fixed(x) if (x - 0.8486).abs() < 1e-4));
    }

    // captions() shows every subtitle at its times, even with windows line endings, extra blank lines or
    // odd spacing, keeps the line breaks inside a subtitle and leaves out its italic, colour and
    // position marks
    #[test]
    fn captions_read_every_cue() {
        let dir = scratch("cues");
        let srt = "\u{feff}1\r\n00:00:01,000 --> 00:00:02,000 \r\nhello\r\n\r\n\r\n2\r\n00:00:02,500 --> 00:00:03,000 X1:10 X2:60 Y1:5 Y2:9\r\nwide\r\n\r\n3\r\n00:00:03.500-->00:00:04,000\r\ntwo\r\nlines\r\n\r\n4\r\n00:00:05,000 --> 00:00:06,000\r\n{\\an8}<i>a < b</i> <font color=\"#ff0000\">red</font> <3\r\n";
        fs::write(dir.join("a.srt"), srt).unwrap();
        let t = run(&dir, "captions('a.srt')").unwrap();
        let cues: Vec<_> = t.clips.iter().map(|c| (c.src.as_str(), c.start, c.end)).collect();
        assert_eq!(
            cues,
            [
                ("hello", 1., 2.),
                ("wide", 2.5, 3.),
                ("two\nlines", 3.5, 4.),
                ("a < b red <3", 5., 6.)
            ]
        );
    }

    // a caption with no size takes 44 pixels on a 1080p frame, wide or tall, and the same share of a smaller or
    // larger one, while a written size is kept
    #[test]
    fn captions_fit_the_frame() {
        let dir = scratch("caption-size");
        for (size, want) in [("1920, 1080", 44.), ("1080, 1920", 44.), ("3840, 2160", 88.), ("960, 540", 22.)] {
            let t = run(
                &dir,
                &format!("settings({{ size: [{size}] }})\nstack(caption('a'), caption('b', {{ size: 30 }}), text('c'))"),
            )
            .unwrap();
            assert_eq!([0, 1, 2].map(|i| t.clips[i].size), [want, 30., 72.], "{size}");
        }
    }

    // a caption starts at its time line, so blank lines, lines of spaces and numbers stay in its words, and
    // only a whole number just above a time line is left out
    #[test]
    fn captions_start_at_their_time_line() {
        let (a, b, c) = (
            "00:00:01,000 --> 00:00:02,000",
            "00:00:02,000 --> 00:00:03,000",
            "00:00:03,000 --> 00:00:04,000",
        );
        for (srt, words) in [
            (format!("1\n{a}\nhello\n \t\n2\n{b}\nworld"), vec!["hello", "world"]),
            (format!("1\n{a}\nfirst\n\nsecond\n\n2\n{b}\nok"), vec!["first\n\nsecond", "ok"]),
            (format!("1\n{a}\nhello\n2\n{b}\nworld"), vec!["hello", "world"]),
            (format!("1\n{a}\n42\n\n2\n{b}\n7\n8\n\n3\n{c}\n9"), vec!["42", "7\n8", "9"]),
            (format!("{a}\nhello\n\n{b}\n42\n{c}\nok"), vec!["hello", "42", "ok"]),
            (format!("1\n{a}\n\n2\n{b}\nok"), vec!["ok"]),
            (
                format!("1\n{a}\ngo\n\nx --> y\nz\n1 --> 2\n\n2\n{b}\nok"),
                vec!["go\n\nx --> y\nz\n1 --> 2", "ok"],
            ),
            (format!("1\n{a}\ngo\n\n7\nx --> y\n\n2\n{b}\nok"), vec!["go\n\n7\nx --> y", "ok"]),
            (
                format!("WEBVTT\n\nNOTE a\n\nintro\n{a}\nhello\n\nNOTE b\n\n{b}\nok"),
                vec!["hello", "ok"],
            ),
        ] {
            let found = cues(&srt);
            assert_eq!(found.iter().map(|c| c.3.as_str()).collect::<Vec<_>>(), words, "{srt}");
            assert!(
                found
                    .iter()
                    .all(|c| srt.split('\n').nth(c.0 - 1) == Some(&format!("{} --> {}", c.1, c.2)))
            );
        }
    }

    // numbers written another way, names and hidden marks above a time line are left out, and a range of
    // hours inside a caption stays in its words
    #[test]
    fn captions_leave_out_the_line_above() {
        let (a, b) = ("00:00:01,000 --> 00:00:02,000", "00:00:02,000 --> 00:00:03,000");
        for top in [
            "2.",
            "#2",
            "2:",
            "[2]",
            "1.5",
            "verse",
            "2 verse",
            "\u{200e}2",
            "\u{662}",
            "\u{ff12}",
            "\u{feff}1",
            "-1",
        ] {
            let srt = format!("1\n{a}\none\n\n{top}\n{b}\ntwo\n");
            assert_eq!(cues(&srt).iter().map(|c| c.3.as_str()).collect::<Vec<_>>(), ["one", "two"], "{top}");
        }
        let srt = format!("1\n{a}\none\n10:00 --> 11:00\nopen\n\n2\n{b}\n9:00 --> 17:00\n");
        let words: Vec<_> = cues(&srt).into_iter().map(|c| c.3).collect();
        assert_eq!(words, ["one\n10:00 --> 11:00\nopen", "9:00 --> 17:00"]);
        assert_eq!(cues(&format!("{a}\n{b}\ntwo")).len(), 1);
    }

    // a time line with a mistyped arrow or spaces in its times leaves out its caption, with a note
    #[test]
    fn mistyped_time_lines_are_noted() {
        let dir = scratch("mistyped");
        for odd in [
            "00:00:02,000 -> 00:00:03,000",
            "00:00:02,000 ---> 00:00:03,000",
            "00:00:02,000 \u{2013}> 00:00:03,000",
            "00: 00: 02, 000 --> 00: 00: 03, 000",
        ] {
            fs::write(
                dir.join("a.srt"),
                format!("1\n00:00:01,000 --> 00:00:02,000\none\n\n2\n{odd}\ntwo\n"),
            )
            .unwrap();
            let t = run(&dir, "captions('a.srt')").unwrap();
            let says = format!(
                "line 1: captions(\"a.srt\") line 6: {odd} is not a time range like 00:00:01,000 --> 00:00:04,000, so this caption is left out"
            );
            assert_eq!((t.clips.len(), t.clips[0].src.as_str(), t.note), (1, "one", says));
        }
    }

    // subtitle files saved as UTF-16 or with old line ends load, and any other encoding says what to do
    #[test]
    fn captions_read_other_encodings() {
        let dir = scratch("encodings");
        let srt = "1\n00:00:01,000 --> 00:00:02,000\nh\u{e9}llo \u{1f600}\n\n2\n00:00:02,000 --> 00:00:03,000\ntwo\nrows\n";
        let wide = |two: fn(u16) -> [u8; 2]| format!("\u{feff}{srt}").encode_utf16().flat_map(two).collect::<Vec<_>>();
        for raw in [
            srt.into(),
            srt.replace('\n', "\r").into(),
            srt.replace('\n', "\r\n").into(),
            srt.replace('\n', "\r\r\n").into(),
            wide(u16::to_le_bytes),
            wide(u16::to_be_bytes),
        ] {
            fs::write(dir.join("a.srt"), raw).unwrap();
            let t = run(&dir, "captions('a.srt')").unwrap();
            let words: Vec<_> = t.clips.iter().map(|c| c.src.as_str()).collect();
            assert_eq!((words, t.note), (vec!["h\u{e9}llo \u{1f600}", "two\nrows"], String::new()));
        }
        let says = "line 1: captions(\"a.srt\"): the file is not saved as UTF-8 text: open it in a text editor and save it as UTF-8";
        for raw in [&b"1\n00:00:01,000 --> 00:00:02,000\nh\xe9llo\n"[..], b"\xff\xfe\x00\xd8"] {
            fs::write(dir.join("a.srt"), raw).unwrap();
            assert_eq!(fails(&dir, "captions('a.srt')"), says);
        }
    }

    // a caption that ends when it starts is left out with a note, one that ends earlier is refused, and a
    // file without captions is noted
    #[test]
    fn captions_that_never_show_are_noted() {
        let dir = scratch("unseen");
        let two = "\n\n2\n00:00:02,000 --> 00:00:03,000\nok\n";
        fs::write(dir.join("a.srt"), format!("1\n00:00:01,000 --> 00:00:01,000\nzero{two}")).unwrap();
        let t = run(&dir, "text('a')\ncaptions('a.srt')").unwrap();
        assert_eq!(
            (t.clips.len(), t.clips[0].src.as_str(), t.note.as_str()),
            (
                1,
                "ok",
                "line 2: captions(\"a.srt\") line 2: 00:00:01,000 --> 00:00:01,000 ends when it starts, so this caption is left out"
            )
        );
        fs::write(dir.join("a.srt"), format!("1\n00:00:01,000 --> 00:00:00,000\nback{two}")).unwrap();
        assert!(fails(&dir, "captions('a.srt')").starts_with("line 1: captions(\"a.srt\") line 2: 00:00:01,000 --> 00:00:00,000 is not"));
        fs::write(dir.join("a.srt"), "hello\n").unwrap();
        let t = run(&dir, "stack(color('#fff').for(1), captions('a.srt'))").unwrap();
        assert_eq!(
            (t.clips.len(), t.note.as_str()),
            (
                1,
                "line 1: captions(\"a.srt\") has no captions: each one needs a line with its times, like 00:00:01,000 --> 00:00:04,000"
            )
        );
    }

    // caption() wraps at nine tenths of the frame's width unless width: null turns that off, text() wraps
    // only when given a width, and a width that looks like pixels is refused with a hint
    #[test]
    fn widths_wrap_text() {
        let t = tl("settings({ size: [1000, 500] })
stack(caption('a'), caption('b', { width: null }), text('c'), text('d', { width: 0.8 }), caption('e', { width: 0.5 }), text('f', { width: null }))");
        let wraps: Vec<f64> = t.clips.iter().map(|c| c.wrap).collect();
        assert_eq!(wraps, [900., 0., 0., 800., 500., 0.]);
        for odd in ["800", "0", "-0.5", "'0.8'", "NaN", "4.5"] {
            let e = fails(&scratch("width"), &format!("text('a')\ncaption('b', {{ width: {odd} }})"));
            assert_eq!(e, "line 2: width is a share of the frame's width, like 0.8", "{odd}");
        }
    }

    // options given to captions() style every subtitle of the file, and a misspelt one is named
    #[test]
    fn captions_pass_their_options() {
        let dir = scratch("cue-options");
        fs::write(
            dir.join("a.srt"),
            "1\n00:00:01,000 --> 00:00:02,000\none\n\n2\n00:00:03,000 --> 00:00:04,000\ntwo\n",
        )
        .unwrap();
        let styled = "captions('a.srt', { size: 30, color: '#ff0', background: '#000', align: 'left', width: 0.5 })";
        let t = run(&dir, &format!("settings({{ size: [1000, 500] }})\n{styled}")).unwrap();
        let all: Vec<_> = t
            .clips
            .iter()
            .map(|c| {
                (
                    c.src.as_str(),
                    c.size,
                    c.color.as_str(),
                    c.background.as_str(),
                    c.align.as_str(),
                    c.wrap,
                )
            })
            .collect();
        assert_eq!(
            all,
            [
                ("one", 30., "#ff0", "#000", "left", 500.),
                ("two", 30., "#ff0", "#000", "left", 500.)
            ]
        );
        let plain = run(&dir, "settings({ size: [1000, 500] })\ncaptions('a.srt')").unwrap();
        assert!(plain.clips.iter().all(|c| (c.size, c.wrap) == (500. * 44. / 1080., 900.)));
        let off = run(&dir, "captions('a.srt', { width: null })").unwrap();
        assert!(off.clips.iter().all(|c| c.wrap == 0.));
        assert_eq!(
            fails(&dir, "text('a')\ncaptions('a.srt', { sise: 30 })"),
            "line 2: caption has no option \"sise\": did you mean size?"
        );
    }

    // each("line") on wrapped text still counts the lines that were typed, not the rows the width makes
    #[test]
    fn each_line_counts_typed_lines() {
        let parts = |more: &str| {
            let t = tl(&format!("text('one two three\\nfour'{more}).each('line', i => ({{ opacity: i }}))"));
            t.clips[0].parts.iter().map(|p| (p.from, p.to)).collect::<Vec<_>>()
        };
        assert_eq!(parts(", { width: 0.01 }"), parts(""));
        assert_eq!(parts(", { width: 0.01 }").len(), 2);
    }

    // keys that hold x and y together say to give each its own keys, written with the script's own values
    #[test]
    fn keys_of_two_values_are_split() {
        let dir = scratch("keys-apart");
        assert_eq!(
            fails(&dir, "rect(10, 10).pos(keys([0, [0.1, 0.2]], [1, [0.5, 0.5], 'slowOut']))"),
            "line 1: a key holds one number, so x and y take keys of their own: pos(keys([0, 0.1], [1, 0.5, \"slowOut\"]), keys([0, 0.2], [1, 0.5, \"slowOut\"]))"
        );
        assert!(fails(&dir, "camera().aim(keys([0, [0.5, 0.5, 0]], [1, [0.6, 0.4, 1]]))").ends_with(
            "x, y and depth take keys of their own: aim(keys([0, 0.5], [1, 0.6]), keys([0, 0.5], [1, 0.4]), keys([0, 0], [1, 1]))"
        ));
        assert!(
            fails(&dir, "camera()\n  .pos(keys([0, [0.5, 0.5, 0]], [1, [0.5, 0.5, 2]]))")
                .ends_with("line 2: a key holds one number, so x, y and depth take keys of their own: pos(keys([0, 0.5], [1, 0.5]), keys([0, 0.5], [1, 0.5])).depth(keys([0, 0], [1, 2]))")
        );
        for s in [
            "rect(10, 10).scale(keys([0, [1, 2]], [1, [2, 2]]))",
            "rect(10, 10).pos(keys([0, [0.1]], [1, 0.5]))",
            "const k = keys([0, [1, 2]])\nrect(10, 10).rotate(t => k(t))",
        ] {
            assert!(fails(&dir, s).contains(": a key holds one number: keys are written"), "{s}");
        }
    }

    // a second each() keeps the parts of the first, so a letter can take both its word's and its own values
    #[test]
    fn each_calls_keep_every_part() {
        let t = tl("text('ab cd').each('word', i => ({ y: i })).each('char', () => ({ opacity: 0.5 }))");
        let parts: Vec<_> = t.clips[0]
            .parts
            .iter()
            .map(|p| (p.from, p.to, p.y.at(0), p.opacity.at(0)))
            .collect();
        let want = [
            (0, 2, 0., 1.),
            (3, 5, 1., 1.),
            (0, 1, 0., 0.5),
            (1, 2, 0., 0.5),
            (3, 4, 0., 0.5),
            (4, 5, 0., 0.5),
        ];
        assert_eq!(parts, want);
    }

    // a montage that cuts one new file 200 times opens about as fast as a single clip of it
    #[test]
    fn new_media_is_read_once() {
        let dir = media("once");
        let open = |n: usize| {
            let src = format!("cat(Array.from({{ length: {n} }}, (_, i) => video('v.mp4').trim(i % 10 / 10, 1)))");
            fs::write(dir.join("edit.js"), src).unwrap();
            let _ = fs::remove_file(dir.join("origami.lock"));
            let from = Instant::now();
            assert_eq!(eval(&dir.join("edit.js"), false, size).unwrap().clips.len(), n);
            from.elapsed()
        };
        let (one, many) = (open(1), open(200));
        assert!(many < one * 10, "{one:?} {many:?}");
    }

    // a playlist file used as video() or sound() is refused on its line, even when the project's lock file
    // already lists it
    #[test]
    fn playlists_are_refused_at_once() {
        let dir = scratch("playlists");
        fs::write(dir.join("a.ts"), "").unwrap();
        fs::write(dir.join("live.m3u8"), "#EXTM3U\n#EXT-X-TARGETDURATION:100000\n#EXTINF:1,\na.ts\n").unwrap();
        fs::write(dir.join("nest.mp4"), "ffconcat version 1.0\nfile live.m3u8\n").unwrap();
        let (size, mtime) = stat(&dir.join("nest.mp4")).unwrap();
        let entry = serde_json::json!({ "size": size, "mtime": mtime, "sha": "", "dur": 5, "w": 64, "h": 36, "video": true, "audio": false, "native": false });
        fs::write(dir.join("origami.lock"), serde_json::json!({ "nest.mp4": entry }).to_string()).unwrap();
        for (src, says) in [
            ("video('live')", "line 1: video(\"live\")"),
            ("text('a')\nvideo('nest.mp4')", "line 2: video(\"nest.mp4\")"),
            ("sound('live.m3u8')", "line 1: sound(\"live.m3u8\")"),
        ] {
            assert_eq!(
                fails(&dir, src),
                format!("{says}: playlist files are not supported: use a video or sound file")
            );
        }
    }

    // a broken film, a film used as a picture, a picture used as sound or a subtitle file with a bad time
    // gives an error naming the line and the file
    #[test]
    fn odd_files_name_the_line() {
        let dir = media("odd");
        for (src, says) in [
            ("video('bad.mp4')", "line 1: video(\"bad.mp4\") cannot be read as video"),
            (
                "text('a')\nimage('v.mp4')",
                "line 2: image(\"v.mp4\") cannot be read as a still image",
            ),
            ("sound('i.png')", "line 1: sound(\"i.png\") cannot be read as sound"),
            (
                "stack(text('a'),\n  captions('bad.srt'))",
                "line 2: captions(\"bad.srt\") line 6: xx --> yy is not a time range like 00:00:01,000 --> 00:00:04,000",
            ),
            (
                "text('a')\n\ncaptions('i.png')",
                "line 3: captions(\"i.png\"): the file is not saved as UTF-8 text: open it in a text editor and save it as UTF-8",
            ),
        ] {
            assert_eq!(fails(&dir, src), says);
        }
    }

    // media that cannot be decoded is refused on its line with its format and what to convert it to
    #[test]
    fn unreadable_media_names_its_format() {
        let dir = media("unread");
        let swap = |file: &str, from: &[u8], to: &[u8]| {
            let mut data = fs::read(dir.join(file)).unwrap();
            while let Some(i) = data.windows(from.len()).position(|w| w == from) {
                data[i..i + to.len()].copy_from_slice(to);
            }
            fs::write(dir.join(file), data).unwrap();
        };
        fs::write(
            dir.join("a.svg"),
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"8\" height=\"8\"/>",
        )
        .unwrap();
        let copy = ["-v", "error", "-i", "v.mp4", "-c", "copy", "v.mkv"];
        assert!(status(ffmpeg().args(copy).current_dir(&dir)).unwrap().success());
        swap("v.mkv", b"V_MPEG4", b"V_ZZZZZ");
        swap("a.wav", b"fmt \x10\0\0\0\x01\0", b"fmt \x10\0\0\0\x99\x99");
        for (src, says) in [
            (
                "image('a.svg')",
                "line 1: image(\"a.svg\"): SVG pictures are not supported: export it as PNG first",
            ),
            (
                "text('a')\nvideo('v.mkv')",
                "line 2: video(\"v.mkv\"): this is unrecognised video, which Origami cannot read: convert it to H.264, HEVC or ProRes first",
            ),
            (
                "sound('a.wav')",
                "line 1: sound(\"a.wav\"): this is unrecognised sound, which Origami cannot read: convert it to WAV, MP3 or AAC first",
            ),
        ] {
            assert_eq!(fails(&dir, src), says);
        }
        assert_eq!(
            unread(Some("h264"), "video", "Invalid NAL unit size"),
            "this H264 video cannot be read: the file may be damaged"
        );
        let (png, src) = (dir.join("i.png"), "image('i.png').for(1)");
        run(&dir, src).unwrap();
        let (len, at) = (fs::metadata(&png).unwrap().len(), fs::metadata(&png).unwrap().modified().unwrap());
        let dated = |at| fs::File::options().write(true).open(&png).unwrap().set_modified(at).unwrap();
        fs::write(&png, vec![b'x'; len as usize]).unwrap();
        dated(at);
        run(&dir, src).unwrap();
        dated(at + Duration::from_secs(10));
        let e = eval(&dir.join("edit.js"), true, size).unwrap_err().to_string();
        assert_eq!(
            e,
            "line 1: image(\"i.png\"): this PNG picture cannot be read: the file may be damaged"
        );
    }

    // a colour that is not hex and a layer too large to draw are errors on their line, while every valid
    // way to write a colour works
    #[test]
    fn refuses_unusable_values() {
        let dir = scratch("refuse");
        let ok = "stack(color('#ffffff').for(1), color('#abc'), color('#abcd'), color('ABCDEF'), color('#aabbcc80'), text('a', { color: '#000000', background: '#0008' }), rect(9, 9, { color: '#fff' }), line(0, 0, 1, 1, { color: '#000' }), text('b').hslSecondary({ key: { color: '#f00' } }), text('c', { size: 11000 }))";
        assert!(run(&dir, ok).is_ok());
        assert!(run(&dir, "settings({ size: [16384, 8192] })\ntext('a', { size: 16384 })").is_ok());
        assert!(run(&dir, "text('a')\nline(0, 0, 1, 1, { width: 12000 }).depth(9)").is_ok());
        for (src, want) in [
            ("text('a')\nrect(9, 9, { color: 'bleu' })", "line 2: \"bleu\" is not a colour"),
            ("text('a', { color: '#ff000' })", "line 1: \"#ff000\" is not a colour"),
            ("text('a',\n  { background: 'nope' })", "line 1: \"nope\" is not a colour"),
            ("text('a')\ncolor('red')", "line 2: \"red\" is not a colour"),
            ("text('a', { color: 'white' })", "line 1: \"white\" is not a colour: write hex"),
            ("text('a', { color: 123 })", "line 1: 123 is not a colour: write hex"),
            (
                "text('a').hslSecondary({ key: { color: '+fffff' } })",
                "line 1: \"+fffff\" is not a colour",
            ),
            (
                "text('a')\ntext('b', { size: 1e9 })",
                "line 2: b would be drawn 1000000000x500000000 pixels",
            ),
            (
                "text('a')\ntext('b').scale(keys([0, 1], [1, 1e6]))",
                "line 2: b would be drawn 72000000x36000000 pixels",
            ),
            (
                "text('a')\ntext('b', { size: 12000 })",
                "line 2: b would be drawn 12000x6000 pixels, over 16384 on a side or 64 million in all",
            ),
            (
                "text('a')\nline(0, 0, 1, 1, { width: 12000 })",
                "line 2: line would be drawn 12000x6000 pixels",
            ),
            (
                "text('a')\nline(0, 0, 1, 1, { width: 12000 }).depth(9).casts()",
                "line 2: line would be drawn 12000x6000 pixels",
            ),
        ] {
            let e = fails(&dir, src);
            assert!(e.starts_with(want), "{src}: {e}");
        }
        assert_eq!(
            fails(&dir, "text('a')\nline(0, 0, 1, 1, { width: 12000 }).depth(9).casts()"),
            "line 2: line would be drawn 12000x6000 pixels, over 16384 on a side or 64 million in all, and a clip that casts a shadow is drawn whole: lower its size or scale, or drop casts()"
        );
        assert!(fails(&dir, "text('a')\ntext('b', { size: 12000 }).casts()").ends_with("in all: lower its size or scale"));
    }

    // a dash too short to see on a path() is raised to half a pixel, with a note
    #[test]
    fn tiny_dashes_are_raised() {
        let tl = run(&scratch("tiny-dash"), "path([[0, 0], [1, 1]], { width: 2, dash: [1e-9, 8] })").unwrap();
        assert_eq!(tl.clips[0].dash, [0.5, 8., 0.].map(Val::Fixed));
        assert_eq!(tl.note, "line 1: dash 1e-9 is raised to 0.5, the least it takes");
    }

    // a path() of 10000 points works, and one point more is refused on its line
    #[test]
    fn paths_take_up_to_ten_thousand_points() {
        let dir = scratch("many-points");
        let many = |n| format!("text('a')\npath(Array.from({{ length: {n} }}, (_, i) => [i / {n}, i % 2]), {{ width: 2 }})");
        assert_eq!(run(&dir, &many(10000)).unwrap().clips[0].points.len(), 10000);
        assert_eq!(
            fails(&dir, &many(10001)),
            "line 2: path has 10001 points, over 10000: use fewer points"
        );
    }

    // a text or name of 10000 characters works, and one character more is refused on its line, also when the
    // script only reads where that text is
    #[test]
    fn texts_take_up_to_ten_thousand_characters() {
        let dir = scratch("long-text");
        let over = |name: &str| format!("line 2: {name} is over 10000 characters: shorten it");
        let text = |n| format!("text('a')\ntext('é'.repeat({n}), {{ size: 0 }})");
        assert_eq!(run(&dir, &text(10000)).unwrap().clips[0].src.chars().count(), 10000);
        assert_eq!(fails(&dir, &text(10001)), over(&"é".repeat(40)));
        let named = |n| format!("text('a')\nconst {} = rect(9, 9)\n{0}", "a".repeat(n));
        assert!(run(&dir, &named(10000)).is_ok());
        assert_eq!(fails(&dir, &named(10001)), over(&"a".repeat(40)));
        let read = "text('z')\nconst a = text('é'.repeat(10001))\ntext('b').pos(a.pos)";
        assert_eq!(fails(&dir, read), over("a"));
    }

    // a note of a hundred thousand characters keeps only its first thousand
    #[test]
    fn long_notes_are_cut() {
        let made = "{\"fps\":30,\"size\":[64,36],\"duration\":1,\"note\":\"' + 'n'.repeat(1e5) + '\",\"clips\":[]}";
        let src = format!("JSON.stringify = () => '{made}'\nObject.prototype.toJSON = () => 0\ntext('a')\n");
        assert_eq!(tl(&src).note, "n".repeat(1000));
    }

    // an error about a very long text names it by its first words only, so the message stays short
    #[test]
    fn long_labels_are_cut_in_errors() {
        let e = fails(&scratch("long-label"), "text('word '.repeat(400), { size: 1e9 })");
        assert!(e.starts_with("line 1: word word") && e.chars().count() < 200, "{e}");
    }

    // a script that would make over 100000 clips, or animate over 10 million frames, is refused at once on
    // its line
    #[test]
    fn too_many_clips_or_frames_name_their_line() {
        let dir = scratch("too-many");
        let many = "stack(\n  stack(rect(4, 4).for(1e-9).loop(1000)).loop(1000))";
        let said = (0..5).map(|_| fails(&dir, many)).find(|e| !e.starts_with("script took too long"));
        assert_eq!(said.unwrap(), "line 2: the script makes over 100000 clips: loop or repeat less");
        assert_eq!(
            fails(&dir, "settings({ fps: 240 })\ntext('a').for(86400).opacity(t => t)"),
            "line 2: a value that moves for over 10 million frames is too long: shorten the clip or lower the fps"
        );
    }

    // cat() and stack() nested over 100 deep by a loop give an error that names the line and says how to
    // fix it
    #[test]
    fn deep_nesting_names_its_line() {
        let src = "let reel = text('a').for(1)\nfor (let i = 0; i < 200; i++) reel = cat(reel, text('b').for(1))\nstack(reel, text('t'))";
        assert_eq!(
            fails(&scratch("deep-nest"), src),
            "line 2: cat and stack are nested 201 deep, more than Origami can place: collect the clips in a list and pass it to one cat or stack"
        );
    }

    // a clip slowed below a thousandth of its speed, made over a thousand times louder or given a volume
    // below zero is refused on its line
    #[test]
    fn crawling_and_deafening_clips_are_refused() {
        let dir = scratch("crawl");
        for (odd, says) in [
            ("speed(1e-6)", "line 2: speed takes a number from 0.001 to 1000"),
            ("volume(2 ** 32)", "line 2: b is over a thousand times louder: lower its volume"),
            (
                "volume(-1)",
                "line 2: volume takes a number from 0 to 1000: 0 is silent, 1 leaves it as it is",
            ),
        ] {
            assert_eq!(fails(&dir, &format!("text('a')\ntext('b').for(1).{odd}")), says);
        }
        assert!(run(&dir, "text('b').for(1).speed(0.001).volume(1000)").is_ok());
    }

    // an error about a long text with line breaks in it stays short and on one line
    #[test]
    fn long_labels_stay_on_one_line() {
        let e = fails(&scratch("long-lines"), "text('ab\\ncd '.repeat(400)).volume(2 ** 32)");
        assert!(
            e.starts_with("line 1: ab cd ab") && !e.contains('\n') && e.chars().count() < 200,
            "{e}"
        );
    }

    // a merged group used as a .matte() keeps its own scale, and a matte can have a matte of its own
    #[test]
    fn mattes_hold_their_whole_clip() {
        let t = tl("rect(64, 36).matte(stack(rect(20, 20)).merge().scale(0.5))");
        let g = t.clips.iter().find(|c| c.kind == Kind::Group).unwrap();
        assert_eq!(t.clips.iter().find_map(|c| c.matte.clone()), Some((g.into, "alpha".into())));
        let t = tl("rect(64, 36).matte(rect(20, 20).matte(rect(9, 9)))");
        let mid = t.clips.iter().find(|c| c.w == 20).unwrap();
        assert_eq!(t.clips.iter().find(|c| c.w == 64).unwrap().matte.as_ref().unwrap().0, mid.into);
    }

    // an error from a function called under another name, or on a whole group, still names the right line
    #[test]
    fn renamed_functions_name_their_own_line() {
        let dir = scratch("renamed");
        for (src, says) in [
            ("const r = rect\nr(1, 1, { radius: NaN })", "line 2: radius takes a number"),
            ("text('a')\nconst b = bezier\nb(NaN, 0, 1, 1)", "line 3: bezier is written"),
            ("text('a')\nconst s = stack\ns(1)", "line 3: stack takes clips"),
            ("text('a')\nconst d = delay\nd(t => t, NaN)", "line 3: delay takes a number"),
            ("const a = text('a')\nconst f = a.fade\nf(-1)", "line 3: fade takes seconds"),
            ("const a = text('a')\nconst s = a.speed\ns('x')", "line 3: speed takes a number"),
            ("stack(text('a'),\n  text('b'))\n  .fade(-1)", "line 3: fade takes seconds"),
            (
                "const a = text('a')\nconst o = a.opacity\no(t => 'x')",
                "line 3: a function of time must return a number",
            ),
            (
                "const a = text('a')\nconst o = a.opacity\nconst dim = f => o(\n  f)\n\ndim(t => NaN)",
                "line 3: a function of time must return a number",
            ),
            (
                "const p = path\n\np([[t => NaN, 0], [1, 0], [1, 1]])",
                "line 3: a function of time must return a number",
            ),
            (
                "const e = text('abc').each\n\n\ne('char', i => ({ opacity: t => NaN }))",
                "line 4: a function of time must return a number",
            ),
            (
                "const o = text('a').opacity\nconst b = [t => NaN].map(o)\nb[0]",
                "line 2: a function of time must return a number",
            ),
        ] {
            let e = fails(&dir, src);
            assert!(e.starts_with(says), "{src}: {e}");
        }
        let t = run(&dir, "const a = text('a').for(1)\nconst l = a.lens\nl(t => 500 + t)").unwrap();
        assert_eq!(
            t.note,
            "line 3: lens goes past 170 either way and is held at 170, the most it takes"
        );
        let t = run(&dir, "const a = text('a').for(1)\nconst l = a.lens\n\nl(t => 500)").unwrap();
        assert_eq!(t.note, "line 4: lens 500 is lowered to 170, the most it takes");
    }

    // a missing file the script caught with try and catch is not blamed for a later mistake
    #[test]
    fn caught_errors_are_forgotten() {
        let dir = scratch("caught");
        assert_eq!(
            fails(&dir, "try { video('nope') } catch {}\nfoo"),
            "line 2: ReferenceError: foo is not defined"
        );
        let e = run(&dir, "text('a')\nvideo('nope')").unwrap_err();
        assert_eq!(e.downcast_ref::<Error>().map(Error::line), Some(2));
    }

    // brackets inside quoted text and comments do not count toward the nesting limit, while real nesting
    // still does
    #[test]
    fn quoted_brackets_are_not_nesting() {
        let (open, shut) = ("(".repeat(101), ")".repeat(101));
        let t = tl(&format!("stack(text('{open}').for(1),\n  text(\"it's {open}\"))"));
        assert_eq!(t.clips[0].src, open);
        let t = tl(&format!(
            "// don't {open}\n/* it's\n{open} */\nstack(text(`it's {open}`).for(1), text(`a${{'b'}}c{open}`))"
        ));
        assert_eq!((&t.clips[0].src, &t.clips[1].src), (&format!("it's {open}"), &format!("abc{open}")));
        let dir = scratch("quoted");
        for src in [
            format!("// don't\n{open}text('a'){shut}"),
            format!("text('\\'')\n{open}text('a'){shut}"),
            format!("text(`\\${{`)\n{open}text('a'){shut}"),
            format!("/* a */ /* b */\ntext(`${{{open}1{shut}}}`)"),
        ] {
            assert!(
                fails(&dir, &src).starts_with("line 2: brackets are nested more than 100 deep"),
                "{src}"
            );
        }
        let slip = format!("text('a')\nconst r = /'/, x = {open}1{shut}");
        assert!(nested(&slip, false).is_ok());
        assert_eq!(
            nested(&slip, true).unwrap_err().to_string(),
            "line 2: brackets are nested more than 100 deep"
        );
        let e = eval(Path::new("/"), false, size).unwrap_err().to_string();
        assert!(!e.contains("crashed"), "{e}");
    }

    // groups and mattes nest up to 16 deep, and one more, or a group inside itself, is an error on its
    // line
    #[test]
    fn nesting_is_bounded() {
        let dir = scratch("nest");
        let deep = |n: usize, wrap: &str| format!("let g = rect(9, 9)\nfor (let i = 0; i < {n}; i++)\n  g = {wrap}\ng");
        let (group, matte) = ("stack(g).merge()", "rect(9, 9).matte(g)");
        assert!(run(&dir, &deep(16, group)).is_ok() && run(&dir, &deep(16, matte)).is_ok());
        let made = "const g = { kind: 'group', src: '', in: 0, out: 1, speed: 1, gain: 1, fade: [0, 0], scale: 1, opacity: 1, rotate: 0, shown: 1, shift: 0, loop: 1, video: true, audio: false, label: 'g', line: 3 }\n";
        for (src, n, label) in [
            (deep(17, group), 3, "group"),
            (deep(17, matte), 3, "rect"),
            (format!("{made}\n;({{ $: {{ ...g, id: 0 }} }})"), 3, "g"),
            (
                format!("{made}\nstack({{ $: {{ ...g, id: 7 }} }}, {{ $: {{ ...g, id: 7 }} }})"),
                3,
                "g",
            ),
        ] {
            let want = format!("line {n}: {label} is inside itself or inside more than 16 groups and mattes");
            assert_eq!(fails(&dir, &src), want);
        }
    }

    // an odd frame size in settings() is rounded up to even numbers, with a note
    #[test]
    fn rounds_odd_sizes() {
        let t = tl("settings({ size: [641, 360] })\ntext('a')");
        assert_eq!(t.size, (642, 360));
        assert_eq!(
            t.note,
            "line 1: size [641, 360] is rounded to [642, 360], video files need even numbers"
        );
        assert_eq!(
            tl("globalThis.settings({ size: [641, 360] })\ntext('a')").note,
            "size [641, 360] is rounded to [642, 360], video files need even numbers"
        );
    }

    // every font the app lists can be used in a script by that name, and each is listed once, by the name of the
    // style it draws: the file Avenir Next draws Avenir Next Bold
    #[test]
    fn listed_fonts_resolve() {
        let all = fonts();
        let listed = |name: &str| all.iter().any(|f| f.0 == name);
        assert!(listed("Menlo") && listed("Avenir Next Bold") && !listed("Avenir Next"));
        assert!(all.windows(2).all(|w| w[0].0 != w[1].0));
        for (name, path, at) in all {
            assert_eq!(fonts::face(Path::new("/nowhere"), &name), Some((path, at)), "{name}");
        }
    }

    // a file named without its extension is found again until another file takes its name
    #[test]
    fn names_are_looked_up_again() {
        let dir = scratch("names");
        fs::write(dir.join("c.srt"), "1\n00:00:00,000 --> 00:00:01,000\nhi\n").unwrap();
        let t = run(
            &dir,
            "stack(captions('c'), text('t', { font: 'Helvetica' }), text('u', { font: 'Avenir Next' }))",
        )
        .unwrap();
        let found = || t.found(&dir.join("edit.js"));
        assert!(t.files.len() == 3 && found());
        for name in ["c", "Helvetica.ttf", "Avenir Next.otf"] {
            fs::write(dir.join(name), "").unwrap();
            assert!(!found(), "{name}");
            fs::remove_file(dir.join(name)).unwrap();
            assert!(found(), "{name} gone");
        }
    }

    // a camera focuses no nearer than 1/64 of its resting distance, the nearest place it draws, and an aperture
    // wider than any picture is noted
    #[test]
    fn focus_and_aperture_are_noted() {
        let cam = |o: &str| tl(&format!("stack(rect(9, 9).depth(0.5),\n  camera({{ {o} }})).for(1)"));
        assert_eq!(cam("focus: -1").note, "line 2: focus -1 is raised to 0.0217, the least it takes");
        assert_eq!(cam("focus: 0.0217").note, "");
        assert_eq!(
            cam("focus: () => 0").note,
            "line 2: focus 0 is raised to 0.0217, the least it takes"
        );
        let t = cam("focus: keys([0, 1], [1, -1])");
        assert!(matches!(&t.clips[1].focus, Some(Val::Frames(2, s, _)) if s[0] == 1. && s[29] == 0.0217));
        assert_eq!(t.note, "line 2: focus goes below 0.0217 and is held at 0.0217, the least it takes");
        assert_eq!(
            cam("aperture: 1e6").note,
            "line 2: aperture 1000000 is over 16384, wider than any picture: everything out of focus blurs away"
        );
    }

    // .depth(), .rotateX(), .rotateY() and .parent() place clips in 3d, children move with their parent,
    // and camera(), star() and path() keep their settings
    #[test]
    fn clips_in_depth_and_their_parents() {
        let t = tl("settings({ shutter: 180 })
const rig = empty().pos(keys([0, 0.5], [1, 0.7]), 0.4).rotateY(30).scale(2)
const a = text('a').for(1).pos(0.2, 0.3).centered().depth(0.5).rotateX(-80)
const b = text('b').for(1).parent(rig)
const trail = path([[0.1, 0.1], [0.9, 0.5]], { width: 4, dash: [12, 8], dashOffset: 3 }).shown(0.5)
stack(a, b, trail, star(5, 80, 35), camera({ lens: 35, aperture: 300, focus: 2 }).aim(0.2, null, 1.5), rig)");
        let c = &t.clips;
        assert_eq!((t.shutter, c.len()), (180., 5));
        assert_eq!(
            (&c[0].depth, &c[0].pitch, c[0].rig.len()),
            (&Some(Val::Fixed(0.5)), &Val::Fixed(-80.), 0)
        );
        let j = &c[1].rig[0];
        assert_eq!(
            (&c[1].depth, j.at, &j.yaw, &j.scale, &j.y),
            (
                &Some(Val::Fixed(0.)),
                [0.5, 0.4, 0.],
                &Val::Fixed(30.),
                &Val::Fixed(2.),
                &Val::Fixed(0.4)
            )
        );
        assert!(matches!(&j.x, Val::Frames(2, s, _) if s[0] == 0.5 && (s[29] - 0.5 - 0.2 * 29. / 30.).abs() < 1e-6));
        assert_eq!((c[2].size, c[2].closed, &c[2].shown), (4., false, &Val::Fixed(0.5)));
        assert_eq!(c[2].dash, [12., 8., 3.].map(Val::Fixed));
        assert_eq!((c[3].kind, c[3].w, c[3].h, c[3].size, c[3].radius), (Kind::Star, 160, 160, 5., 35.));
        assert_eq!(
            (c[4].kind, c[4].size, c[4].aperture, &c[4].focus, c[4].video),
            (Kind::Camera, 35., 300., &Some(Val::Fixed(2.)), false)
        );
        assert_eq!(c[4].depth, Some(Val::Fixed(-35. / 36.)));
        assert_eq!((&c[4].aim, &c[0].aim), (&Some([0.2, 0.5, 1.5].map(Val::Fixed)), &None));
        assert_eq!((c[0].mid, c[1].mid), (true, false));
        let d = scratch("depth");
        assert_eq!(
            fails(&d, "text('a').parent(stack(text('b')))"),
            "line 1: parent takes an empty or one clip, like title.parent(rig)"
        );
        assert_eq!(
            fails(&d, "text('a').aim(0.5, 0.5, 0)"),
            "line 1: aim goes on a camera or a light, like camera().aim(0.5, 0.5, 0)"
        );
        assert_eq!(
            fails(&d, "rect(9, 9).shown(0.5)"),
            "line 1: shown is for text, caption and a path with a width"
        );
        assert!(fails(&d, "path([[0, 0], [1, 1]], { dash: [12, 8] })").starts_with("line 1: path is written"));
        assert!(fails(&d, "path([[0, 0], [1, 1]], { width: 2, dash: [12] })").starts_with("line 1: dash is written"));
        assert_eq!(
            fails(
                &d,
                "path([[0.2, 0.8], [0.5, 0.2], [0.8, 0.8]], { color: '#ffcc00', dash: [20, 10] })"
            ),
            "line 1: dash needs a width: a path without one is filled, with no line to break into dashes, so write { width: 4, dash: [12, 8] }"
        );
        assert_eq!(
            fails(
                &d,
                "path([[0.1, 0.5], [0.9, 0.5]], { width: 10,\n  dashOffset: keys([0, 0], [1, -100]) })"
            ),
            "line 1: dashOffset needs a dash: it slides the dashes along the line, so write { width: 4, dash: [12, 8], dashOffset: 3 }"
        );
        assert!(run(&d, "path([[0, 0], [1, 1]], { width: 4, dash: null, dashOffset: 0 })").is_ok());
    }

    // model() keeps its file, size, light and animation, and a missing or unsupported file is refused on
    // its line
    #[test]
    fn models_keep_their_file_and_options() {
        let dir = scratch("model");
        ["case.glb", "room.gltf", "room.blend", "sky.exr", "a.fbx", "a.obj"]
            .iter()
            .for_each(|f| fs::write(dir.join(f), "x").unwrap());
        let src = "const a = model('case.glb', { light: 'sky.exr', unit: 0.5 }).for(2).rotateY(keys([0, 0], [2, 360]))
const tag = text('t').for(1).pos(a.pos)
cat(a, model('room.gltf', { animation: 'Run' }).trim(1, 4).speed(2), model('case.glb').trim(3), tag)";
        let (t, at) = (run(&dir, src).unwrap(), |f: &str| {
            dir.canonicalize().unwrap().join(f).to_string_lossy().to_string()
        });
        let c = &t.clips;
        assert_eq!(
            (c[0].kind, &c[0].src, &c[0].light, c[0].size, &c[0].depth, &c[0].label),
            (
                Kind::Model,
                &at("case.glb"),
                &at("sky.exr"),
                0.5,
                &Some(Val::Fixed(0.)),
                &"a".to_string()
            )
        );
        assert!(matches!(&c[0].yaw, Val::Frames(1, s, _) if s.len() == 60 && s[30] == 180.) && c[0].video && !c[0].audio);
        assert_eq!(
            (&c[1].src, c[1].size, c[1].start, c[1].end, c[1].src_in, c[1].speed),
            (&at("room.gltf"), 0., 2., 3.5, 1., 2.)
        );
        assert_eq!((c[1].animation.as_str(), c[2].animation.as_str()), ("Run", ""));
        assert_eq!((c[2].end - c[2].start, c[2].src_in, c[2].light.as_str()), (5., 3., ""));
        assert_eq!(c[3].pos, (Some(Val::Fixed(0.5)), Some(Val::Fixed(0.5))));
        assert_eq!(t.files.iter().filter(|f| f.1.ends_with("sky.exr")).count(), 1);
        assert_eq!(run(&dir, "stack(model('a.fbx'), model('a.obj')).for(1)").unwrap().clips.len(), 2);
        for (src, says) in [
            (
                "model('none.glb')",
                "line 1: model(\"none.glb\") points to a file that does not exist",
            ),
            ("model('sky.exr')", "line 1: model is written model(\"case.glb\""),
            (
                "text('a')\nmodel('case.glb', { light: 'no.exr' })",
                "line 2: light(\"no.exr\") points to a file that does not exist",
            ),
            (
                "model('room.blend')",
                "line 1: model() reads .glb, .gltf, .fbx and .obj files: export this one from Blender as glTF",
            ),
            ("model('case.glb', { unit: 0 })", "line 1: unit takes a number above 0"),
            (
                "model('case.glb').reverse()",
                "line 1: reverse is for a video or a sound, not a model",
            ),
            ("model('case.glb', { animation: 3 })", "line 1: animation takes the name"),
            (
                "const m = model('case.glb')\nm.$.light = '/etc/hosts'\nm",
                "line 1: m uses /etc/hosts, a file the script did not open",
            ),
        ] {
            let e = fails(&dir, src);
            assert!(e.starts_with(says), "{src}: {e}");
        }
    }

    // a model is lit by its first 8 lights at once, and a 9th is noted on its line
    #[test]
    fn a_ninth_light_is_noted() {
        let dir = scratch("nine");
        fs::write(dir.join("room.glb"), "x").unwrap();
        let lit = |n: usize| {
            run(
                &dir,
                &format!("stack(model('room.glb'),\n  {}).for(1)", vec!["light()"; n].join(", ")),
            )
            .unwrap()
            .note
        };
        assert_eq!(lit(8), "");
        assert_eq!(
            lit(9),
            "line 2: this light does not reach room: a model is lit by its first 8 lights"
        );
    }

    // a spot's inner wider than its cone, shadows asked of a light or camera, an aim at the point where a light
    // or camera stands and a model at scale 0 are each noted on their line
    #[test]
    fn idle_light_and_model_settings_are_noted() {
        let dir = scratch("idle");
        fs::write(dir.join("room.glb"), "x").unwrap();
        let note = |s: &str| run(&dir, &format!("stack(rect(9, 9),\n  {s}).for(1)")).unwrap().note;
        assert_eq!(
            note("light({ kind: 'spot', cone: 30, inner: 60 })"),
            "line 2: inner 60 is lowered to 30, the width of the cone"
        );
        assert_eq!(note("light({ kind: 'spot', cone: 30, inner: 20 })"), "");
        assert_eq!(
            note("light().casts()"),
            "line 2: casts goes on a clip or a model and does nothing on a light: shadows come from light({ shadow: true })"
        );
        assert_eq!(
            note("camera().accepts(false)"),
            "line 2: accepts goes on a clip or a model and does nothing on a camera: shadows come from light({ shadow: true })"
        );
        assert_eq!(run(&dir, "stack(rect(9, 9), light(), camera()).casts().for(1)").unwrap().note, "");
        let aimed = "line 2: camera aims at the point where it stands, which gives no direction: it points as if it had no aim";
        assert_eq!(note("camera().pos(0.5, 0.5).depth(-1).aim(0.5, 0.5, -1)"), aimed);
        assert_eq!(note("camera().depth(-1).aim(0.5, 0.5, -1)"), aimed);
        assert_eq!(note("light().aim(0.2, 0.3, -1).pos(0.2, 0.3)"), aimed.replace("camera", "light"));
        assert_eq!(note("camera().aim(0.5, 0.5, 0)"), "");
        assert_eq!(note("model('room.glb').scale(0)"), "line 2: room is at scale 0, so it is not seen");
        assert_eq!(
            note("model('room.glb').scale(() => 0)"),
            "line 2: room is at scale 0, so it is not seen"
        );
        assert_eq!(note("model('room.glb').scale(keys([0, 0], [1, 1]))"), "");
        assert_eq!(
            fails(&dir, "model('room')"),
            "line 1: model is written model(\"case.glb\", { light: \"studio.exr\", unit: 1 }), the file named with its extension: .glb, .gltf, .fbx or .obj"
        );
    }

    // a clip placed in pixels, where pos takes shares of the frame, is noted on the line of its pos, and one
    // that could come into view or stands a little way out is not
    #[test]
    fn clips_far_outside_the_frame_are_noted() {
        let said = |n: u32, who: &str| {
            format!("line {n}: {who} is far outside the frame, so it is not seen: pos takes shares of the frame, and 0.5 is the middle")
        };
        for (src, n, who) in [
            ("stack(color('#203040'), text('hi')\n  .pos(640, 360)\n  .for(3))", 2, "hi"),
            ("text('hi').for(1).pos(null, 360)", 1, "hi"),
            ("text('hi').for(1).pos(-640, 0.5).centered()", 1, "hi"),
            ("stack(text('a'), rect(9, 9)).for(1)\n  .pos(300, 200)", 2, "a"),
            ("stack(text('hi').pos(640, 360)).merge().for(1)", 1, "hi"),
            ("text('hi').for(1).pos(() => 640, 0.5)", 1, "hi"),
        ] {
            assert_eq!(tl(src).note, said(n, who), "{src}");
        }
        for src in [
            "text('hi').for(1).pos(1.2, 0.5)",
            "text('hi').for(1).pos(-9, 9)",
            "text('hi').for(1).pos(640, 360).pos(0.5, 0.5)",
            "text('hi').for(1).pos(keys([0, 640], [1, 0.5]), 0.5)",
            "text('hi').for(1).pos(640, t => t)",
            "text('hi').for(1).pos(640, 360).depth(1)",
            "settings({ size: [100, 100] })\ntext('hi').for(1).scale(30).pos(-10, 0.5)",
            "const p = empty().pos(640, 360)\nstack(p, text('hi').parent(p)).for(1)",
            "stack(camera(), text('hi').pos(640, 360)).for(1)",
        ] {
            assert_eq!(tl(src).note, "", "{src}");
        }
    }

    // a trim that starts where a model's animation has already ended is noted on its line
    #[test]
    fn trims_past_an_animation_are_noted() {
        let (_plugin, dir) = (*PLUGIN, scratch("late"));
        fs::write(dir.join("room.glb"), "x").unwrap();
        let trim = |s: f64| run(&dir, &format!("model('room.glb').trim({s}).for(1)")).unwrap().note;
        assert_eq!(trim(1.5), "");
        assert_eq!(
            trim(2.),
            "line 1: trim starts 2 seconds in, but the animation of room ends at 2 seconds: it holds its last pose"
        );
    }

    // a 3d model that makes the plugin use too much memory while it is read is stopped with a message on its line
    #[test]
    fn greedy_models_stop() {
        let (_plugin, dir) = (*PLUGIN, scratch("greedy"));
        fs::write(dir.join("big.glb"), "x").unwrap();
        let from = Instant::now();
        let said = fails(&dir, "model('big.glb').camera()");
        assert!(
            said.starts_with("line 1: model(") && said.ends_with("): the 3D model used too much memory: stopped at 256 MB"),
            "{said}"
        );
        assert!(from.elapsed() < Duration::from_secs(10));
    }

    // light() keeps its settings, clips can cast and take shadows, and a model file's own cameras and
    // lights can be used by name
    #[test]
    fn lights_and_cameras_come_from_scripts_and_models() {
        let (_plugin, dir) = (*PLUGIN, scratch("light"));
        fs::write(dir.join("room.glb"), "x").unwrap();
        let head = "settings({ fps: 30, size: [64, 36] })\nconst m = model('room.glb').pos(0.25, 0.5)\n";
        let t = run(
            &dir,
            &format!(
                "{head}stack(m, m.camera(), m.light('Sun', {{ shadow: true }}), text('a').casts('only').accepts(false),
  light({{ kind: 'point', color: '#ff0000', power: 2 }}).pos(0.1, 0.2).depth(-2), light({{ shadow: true, darkness: 0.5, diffusion: 8 }}).aim(0.5, 0.5, 0)).for(1)"
            ),
        )
        .unwrap();
        let c = &t.clips;
        let near = |a: f64, b: f64| (a - b).abs() < 1e-5;
        assert_eq!((c[1].kind, c[1].label.as_str(), c[1].rig.len()), (Kind::Camera, "Cam", 1));
        let road = "const road = path([[0, 0], [1, 1]], { width: 2 })\n";
        let said = |src: &str| run(&dir, &format!("{road}const rig = empty().pos(0.5, 0.5)\n{src}")).unwrap();
        let t = said("model('room.glb').light('Sun')\n  .follow(road, 1)");
        assert_eq!(
            t.note,
            "line 4: Sun comes from the model room, and follow takes the model's place, so the model no longer places it: follow with a light of your own, like light().follow(road, 0.5), or make the model follow the path and take Sun from it, like room.follow(road, 0.5).light(\"Sun\")"
        );
        assert_eq!((t.clips[0].rig.len(), t.clips[0].rig[0].x.at(0)), (2, 1.));
        let t = said("model('room.glb').camera()\n  .follow(road, 1)");
        assert!(
            t.note
                .starts_with("line 4: Cam comes from the model room, and follow takes the model's place")
        );
        assert_eq!((&t.clips[0].pitch, t.clips[0].rig.len()), (&Val::Fixed(90.), 2));
        let t = said("model('room.glb').pos(0.2, 0.2).camera()\n  .parent(rig)");
        assert!(t.note.starts_with("line 4: Cam comes from the model room, and parent takes the model's place, so the model no longer places it: parent a camera of your own"));
        assert!(
            t.note
                .ends_with("or parent the model and take Cam from it, like room.parent(rig).camera(\"Cam\")")
        );
        assert_eq!((t.clips[0].rig.len(), t.clips[0].rig[0].x.at(0)), (1, 0.5));
        let t = said("camera().parent(model('room.glb'))\n  .follow(road, 0)");
        assert!(
            t.note
                .starts_with("line 4: camera already has a parent, and follow takes its place"),
            "{}",
            t.note
        );
        let t = run(
            &dir,
            &format!("{road}const m = model('room.glb').follow(road, 0.5)\nstack(road, m, m.camera()).for(1)"),
        )
        .unwrap();
        assert_eq!(t.clips[2].rig.len(), 3);
        assert!(near(c[1].size, 18. * 36. / 64. / 0.25f64.tan()) && c[1].depth == Some(Val::Fixed(-1.)));
        assert_eq!(
            (&c[1].pos, &c[1].yaw, &c[1].pitch),
            (&(Some(Val::Fixed(0.25)), Some(Val::Fixed(0.5))), &Val::Fixed(0.), &Val::Fixed(0.))
        );
        assert_eq!(
            (c[2].kind, c[2].lamp.as_str(), c[2].color.as_str(), c[2].power, c[2].size),
            (Kind::Light, "spot", "#ffbc00", 3., 60.)
        );
        assert!(c[2].shadow && c[2].darkness == 1. && c[2].diffusion == 0. && c[2].inner == 40.);
        let at = |v: &Option<Val>, i: usize| v.as_ref().unwrap().at(i);
        assert!(near(at(&c[2].pos.0, 0), 0.25) && near(at(&c[2].pos.0, 1), 0.5) && near(at(&c[2].pos.1, 0), 0.5 - 0.5 * 64. / 36.));
        assert!(near(c[2].yaw.at(0), 0.) && near(c[2].yaw.at(1), 90.));
        assert_eq!(
            (c[3].casts.as_str(), c[3].accepts.as_str(), &c[3].depth),
            ("only", "off", &Some(Val::Fixed(0.)))
        );
        assert_eq!(
            (c[4].lamp.as_str(), c[4].power, &c[4].depth, c[4].shadow),
            ("point", 2., &Some(Val::Fixed(-2.)), false)
        );
        assert!(c[5].lamp == "parallel" && c[5].shadow && c[5].darkness == 0.5 && c[5].diffusion == 8. && c[5].aim.is_some());
        for (src, says) in [
            ("m.light('Moon')", "line 3: room has no light called Moon: it has Sun"),
            ("text('a').camera()", "line 3: camera with a name is taken from a model"),
            ("light({ kind: 'point', shadow: true })", "line 3: a point light casts no shadows"),
            ("light({ kind: 'sun' })", "line 3: light is written light("),
            ("text('a').casts('yes')", "line 3: casts takes true, false or \"only\""),
        ] {
            let e = fails(&dir, &format!("{head}{src}"));
            assert!(e.starts_with(says), "{src}: {e}");
        }
    }

    // a value more than a clip method takes is left out, with a note on its line
    #[test]
    fn extra_values_are_noted() {
        let dir = scratch("extra");
        for (src, plain, says) in [
            (
                "rect(100, 100)\n  .rotateX(30, 20)",
                "rect(100, 100)\n  .rotateX(30)",
                "rotateX takes one value, not 2",
            ),
            (
                "rect(9, 9)\n  .casts(true, 'soft')",
                "rect(9, 9)\n  .casts(true)",
                "casts takes one value, not 2",
            ),
            (
                "stack(rect(9, 9))\n  .pos(0.2, 0.5, 0.2)",
                "stack(rect(9, 9))\n  .pos(0.2, 0.5)",
                "pos takes two values, not 3",
            ),
            ("text('a')\n  .mute(1)", "text('a')\n  .mute()", "mute takes no value, not 1"),
        ] {
            let (got, want) = (run(&dir, src).unwrap(), run(&dir, plain).unwrap());
            assert_eq!(
                (got.note, want.note),
                (format!("line 2: {says}: the rest does nothing"), String::new())
            );
            assert_eq!(
                serde_json::to_string(&got.clips).unwrap(),
                serde_json::to_string(&want.clips).unwrap()
            );
        }
    }

    // options given to a video, sound, image or colour, which take none, are noted with the method that does the
    // same where there is one, and the clip is made as it would be without them
    #[test]
    fn options_of_makers_that_take_none_are_noted() {
        let dir = media("spare");
        let path = "it takes only the path of a file";
        for (made, options, says) in [
            ("image('i.png'", "{ radius: 30 }", format!("image has no option \"radius\": {path}")),
            (
                "image('i.png'",
                "{ width: 400 }",
                "image has no option \"width\": write .scale() after it".into(),
            ),
            ("image('i.png'", "{ volume: 1 }", format!("image has no option \"volume\": {path}")),
            (
                "sound('a.wav'",
                "{ volume: 0.1 }",
                "sound has no option \"volume\": write .volume() after it".into(),
            ),
            (
                "sound('a.wav'",
                "{ opacity: 0.1 }",
                format!("sound has no option \"opacity\": {path}"),
            ),
            (
                "video('v.mp4'",
                "{ loop: true }",
                "video has no option \"loop\": write .loop() after it".into(),
            ),
            (
                "video('v.mp4'",
                "{ constructor: 1 }",
                format!("video has no option \"constructor\": {path}"),
            ),
            (
                "color('#ffffff'",
                "{ opacity: 0.5 }",
                "color has no option \"opacity\": write .opacity() after it".into(),
            ),
            (
                "color('#ffffff'",
                "{ radius: 9 }",
                "color has no option \"radius\": it takes only a hex colour".into(),
            ),
        ] {
            let clip = |more: &str| run(&dir, &format!("stack(\n  {made}{more})).for(1)")).unwrap();
            let (got, want) = (clip(&format!(", {options}")), clip(""));
            assert_eq!((got.note, want.note), (format!("line 2: {says}"), String::new()));
            assert_eq!(
                serde_json::to_string(&got.clips).unwrap(),
                serde_json::to_string(&want.clips).unwrap()
            );
        }
        for src in [
            "stack(...['i.png'].map(image)).for(1)",
            "stack(image('i.png', {}), image('i.png', null), image('i.png', 3), image('i.png', [3])).for(1)",
            "stack(color('#ffffff', color('#000000'))).for(1)",
        ] {
            assert_eq!(run(&dir, src).unwrap().note, "", "{src}");
        }
    }

    // a clip copied with braces keeps its untouched settings, which can be called on the copy
    #[test]
    fn copied_clips_keep_their_settings() {
        let t = tl("const a = rect(9, 9), b = { ...a }
if (!(a instanceof Object) || !Object.keys(a).includes('scale')) throw new Error('not listed')
b.scale(2).for(1)");
        assert_eq!(t.clips[0].scale, Val::Fixed(2.));
    }

    // .follow() puts a clip on a path() a share of the way along, and a camera on it turns to look where
    // the path goes, standing up, and its own rotateX tilts it from there; an aimed one looks at its aim instead.
    // Of a path to follow and a parent, the last one given holds the clip, with a note
    #[test]
    fn clips_follow_a_path() {
        let t = tl("settings({ size: [1000, 500] })
const road = path([[0.2, 0.2], [0.8, 0.2], [0.8, 0.8]], { width: 4 }).depth(0.3).rotateX(-90)
stack(road, rect(10, 10).follow(road, 0.75), camera().follow(road, keys([0, 0], [1, 1])),
  camera().follow(road, 0.5).rotateX(-15), camera().rotateX(10).follow(road, 0.5), camera().follow(road, 0.5).rotateX(keys([0, 0], [1, -20])),
  camera().aim(0.5, 0.5, 1).follow(road, 0.5).rotateX(-10)).for(1)");
        let tilts = &t.clips[3..];
        assert_eq!(
            (&tilts[0].pitch, &tilts[1].pitch, &tilts[3].pitch),
            (&Val::Fixed(75.), &Val::Fixed(100.), &Val::Fixed(-10.))
        );
        assert!((tilts[2].pitch.at(0) - 90.).abs() < 1e-9 && (tilts[2].pitch.at(29) - 70.67).abs() < 0.01);
        let kids = tl("const road = path([[0.2, 0.2], [0.8, 0.2]], { width: 2 }).depth(0.3).rotateX(-90)
const cam = camera().follow(road, 0.5), low = camera().follow(road, 0.5).rotateX(-15), aimed = camera().follow(road, 0.5).aim(0.5, 0.5, 2)
stack(road, cam, low, aimed, light({ kind: 'spot' }).parent(cam), text('HUD').depth(0.1).parent(low), text('HUD').depth(0.1).parent(aimed)).for(1)");
        assert_eq!(
            [4, 5, 6].map(|i| kids.clips[i].rig[0].pitch.clone()),
            [Val::Fixed(90.), Val::Fixed(75.), Val::Fixed(90.)]
        );
        let (dot, cam) = (&t.clips[1], &t.clips[2]);
        let j = &dot.rig[0];
        assert_eq!(
            (dot.rig.len(), &dot.depth, &dot.pitch, dot.mid),
            (2, &Some(Val::Fixed(0.3)), &Val::Fixed(0.), true)
        );
        assert!((j.x.at(0) - 0.8).abs() < 1e-9 && (j.y.at(0) - 0.35).abs() < 1e-9 && j.at == [j.x.at(0), j.y.at(0), 0.3]);
        assert_eq!(
            (&j.rotate, &dot.rig[1].pitch, dot.rig[1].at),
            (&Val::Fixed(0.), &Val::Fixed(-90.), [0.5, 0.5, 0.3])
        );
        let j = &cam.rig[0];
        assert_eq!(
            (&cam.pitch, &cam.pos),
            (&Val::Fixed(90.), &(Some(Val::Fixed(0.2)), Some(Val::Fixed(0.2))))
        );
        assert!((j.x.at(20) - 0.8).abs() < 1e-6 && (j.y.at(29) - 0.74).abs() < 1e-6);
        assert!((j.rotate.at(5) - 90.).abs() < 1e-6 && (j.rotate.at(25) - 180.).abs() < 1e-6);
        let d = scratch("ride");
        assert!(fails(&d, "text('a').follow(text('b'), 0.5)").starts_with("line 1: follow takes a path"));
        assert!(fails(&d, "text('a').follow(path([[0, 0], [t => t, 1]], { width: 2 }), 0.5)").starts_with("line 1: follow takes a path"));
        let both = "const road = path([[0, 0], [1, 1]], { width: 2 })\nconst rig = empty().pos(0.3, 0.3)\nrect(10, 10)";
        let said = |src: &str| run(&d, &format!("{both}{src}")).unwrap();
        let t = said(".follow(road, 0.5)\n  .parent(rig)");
        assert_eq!(
            t.note,
            "line 4: rect already follows a path, and parent takes its place, so it stays where it first was on the path: parent the path instead, like road.parent(rig)"
        );
        assert_eq!(
            (
                t.clips[0].rig.len(),
                t.clips[0].rig[0].x.at(0),
                t.clips[0].pos.0.as_ref().unwrap().at(0)
            ),
            (1, 0.3, 0.5)
        );
        let t = said(".parent(rig)\n  .follow(road, 1)");
        assert_eq!(
            t.note,
            "line 4: rect already has a parent, and follow takes its place, so the parent no longer moves it: parent the path instead, like road.parent(rig)"
        );
        assert_eq!((t.clips[0].rig.len(), t.clips[0].rig[0].x.at(0)), (2, 1.));
        let t = tl("const road = path([[0, 0], [1, 1]], { width: 2 })\ncamera().follow(road, 1).parent(empty().rotate(5))");
        assert_eq!((&t.clips[0].pitch, t.clips[0].rig.len()), (&Val::Fixed(90.), 1));
        let t = tl(
            "const rig = empty().rotate(30)\nconst road = path([[0, 0], [1, 1]], { width: 2 }).parent(rig)\nstack(road, rect(10, 10).follow(road, 0).follow(road, 1))",
        );
        assert_eq!(t.clips[1].rig.len(), 3);
    }
}
