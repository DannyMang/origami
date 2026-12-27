use crate::{
    export::CEASED,
    memo::{self, films, home},
    place::{held, leaps, nth, opens, passed, sees},
    preview::{known, probe},
    space::{Eye, Mat, eye, inverse, mul, pose},
    text::rgba,
};
use anyhow::{Result, bail};
use lru::LruCache;
use origami_lang::{Clip, Joint, Kind, NEEDS, Timeline, UNTRUSTED, Val, ffmpeg, heavy, info, start, trusted};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    fs::{self, FileTimes},
    hash::{DefaultHasher, Hash, Hasher},
    io::{self, BufRead, BufReader, Read},
    iter,
    num::NonZeroUsize,
    os::unix::{
        fs::{DirBuilderExt, MetadataExt},
        process::CommandExt,
    },
    path::{Path, PathBuf},
    process::{self, Command, Stdio},
    sync::{
        LazyLock, Mutex, Once,
        atomic::{AtomicU64, Ordering::Relaxed},
    },
    thread,
    time::{Duration, SystemTime},
};

const ROOM: u64 = 2 << 30;
const MOST: usize = origami_lang::LIGHTS;
const LONG: usize = 250_000;
const HEAVY: u64 = if cfg!(test) { 128 << 20 } else { 4 << 30 };
pub const SIDE: usize = 1024;

#[derive(Clone, Debug, PartialEq)]
pub enum Film {
    Missing,
    Rendering(usize, usize),
    Failed(String),
    Ready(PathBuf),
}

struct Job {
    run: u64,
    pid: u32,
    slot: (String, u32),
    kept: bool,
    state: Film,
}

static JOBS: LazyLock<Mutex<HashMap<u64, Job>>> = LazyLock::new(Mutex::default);
static KEYS: LazyLock<Mutex<LruCache<u64, u64>>> = LazyLock::new(|| Mutex::new(LruCache::new(NonZeroUsize::new(256).unwrap())));
static TURN: Mutex<()> = Mutex::new(());
static RUNS: AtomicU64 = AtomicU64::new(0);
static HALTS: AtomicU64 = AtomicU64::new(0);

unsafe extern "C" {
    fn kill(pid: i32, sig: i32) -> i32;
}

fn end(pid: u32) {
    if pid > 0 {
        unsafe { kill(-(pid as i32), 9) };
    }
}

pub fn plugin() -> Option<PathBuf> {
    origami_lang::plugin(&home())
}

fn sweep(key: Option<u64>) {
    let all: Vec<PathBuf> = memo::made().collect();
    let split = |p: &PathBuf| {
        let name = p.file_name()?.to_str()?;
        let (key, rest) = name.split_at_checked(16)?;
        let beside = rest == ".depth.mkv" || (0..MOST).any(|i| rest == format!(".light{i}.mkv"));
        let whole = rest == ".mov" || beside && p.with_file_name(format!("{key}.mov")).is_file();
        (u64::from_str_radix(key, 16).is_ok() && rest.starts_with('.') && !whole).then(|| (key.to_string(), rest.to_string()))
    };
    let live = |rest: &str| {
        let pid = rest.strip_suffix(".json").and_then(|r| r.get(1..)?.parse::<i32>().ok());
        pid.is_some_and(|pid| pid > 0 && unsafe { kill(pid, 0) } == 0)
    };
    let busy = |key: &str| all.iter().filter_map(split).any(|(k, rest)| k == key && live(&rest));
    for (p, (k, _)) in all.iter().filter_map(|p| Some((p, split(p)?))) {
        let left = match key {
            Some(key) => k == format!("{key:016x}"),
            None => !busy(&k),
        };
        if left {
            let _ = match fs::symlink_metadata(p).is_ok_and(|m| m.is_dir()) {
                true => fs::remove_dir_all(p),
                false => fs::remove_file(p),
            };
        }
    }
}

fn spare(mut films: Vec<(SystemTime, u64, bool, PathBuf)>, room: u64) -> Vec<PathBuf> {
    let mut held: u64 = films.iter().map(|f| f.1).sum();
    films.sort();
    let old = films.into_iter().filter(|f| !f.2).take_while(|f| {
        let over = held > room;
        held -= if over { f.1 } else { 0 };
        over
    });
    old.map(|f| f.3).collect()
}

fn evict(used: &[u64], room: u64) {
    let all = memo::made();
    let films = all.filter(|p| p.extension().is_some_and(|e| e == "mov")).filter_map(|p| {
        let (m, stem) = (p.metadata().ok()?, p.file_stem()?.to_str()?.to_string());
        let all = m.len() + beside(&p).filter_map(|f| f.metadata().ok()).map(|m| m.len()).sum::<u64>();
        Some((m.accessed().ok()?, all, used.iter().any(|k| format!("{k:016x}") == stem), p))
    });
    for p in spare(films.collect(), room) {
        let _ = fs::remove_file(&p);
        beside(&p).for_each(|f| drop(fs::remove_file(f)));
    }
}

pub fn deep(film: &Path) -> PathBuf {
    film.with_extension("depth.mkv")
}

pub fn shade(film: &Path, i: usize) -> PathBuf {
    film.with_extension(format!("light{i}.mkv"))
}

fn beside(film: &Path) -> impl Iterator<Item = PathBuf> {
    iter::once(deep(film)).chain((0..MOST).map(|i| shade(film, i)))
}

pub fn lights<'a>(tl: &'a Timeline, c: &Clip) -> impl Iterator<Item = (&'a Clip, bool)> {
    let side = |l: &Clip| {
        l.dissolves
            .iter()
            .all(|v| c.dissolves.iter().all(|b| b.5 != v.5 || (b.2 > 0.) == (v.2 > 0.)))
    };
    let lit = tl
        .clips
        .iter()
        .filter(move |l| l.kind == Kind::Light && l.start < c.end && c.start < l.end && side(l));
    let casts = !c.casts.is_empty();
    lit.take(MOST).map(move |l| (l, casts && l.shadow && l.lamp != "point"))
}

fn made(tl: &Timeline, c: &Clip, film: &Path) -> Vec<PathBuf> {
    let maps = lights(tl, c).enumerate().filter(|l| l.1.1).map(|l| shade(film, l.0));
    iter::once(film.to_path_buf()).chain([deep(film)]).chain(maps).collect()
}

fn ball(c: &Clip) -> ([f64; 3], f64) {
    let told = (c.size > 0.).then(|| info(c.src.as_ref(), "30", &c.animation).ok()).flatten();
    let ends = told.and_then(|t| serde_json::from_str::<Value>(&t).ok()?["bounds"].as_array().cloned());
    let side = |i: usize, j: usize| ends.as_ref().and_then(|e| e[i][j].as_f64());
    let axis = |j: usize| Some((side(0, j)?, side(1, j)?));
    match (axis(0), axis(1), axis(2)) {
        (Some(x), Some(y), Some(z)) => {
            let far = [x, y, z].iter().map(|a| (a.1 - a.0).powi(2)).sum::<f64>().sqrt();
            ([x, y, z].map(|a| (a.0 + a.1) / 2.), far * 0.625)
        }
        _ => ([0.; 3], 1.1),
    }
}

pub fn lit(tl: &Timeline, c: &Clip, l: &Clip, (f, ahead): (f64, f64), (w, h): (f64, f64)) -> (Mat, [f64; 3]) {
    let (lamp, (mid, far)) = (
        pose(l, nth(l, when(tl, c, f), tl.fps as f64) + ahead, (w, h), (0., 0.), false),
        ball(c),
    );
    if l.lamp != "parallel" {
        return (inverse(&lamp), [SIDE as f64 / 2. / (l.size.to_radians() / 2.).tan(), 0., 0.]);
    }
    let (world, far) = (world(c, valued(tl, c, f) + ahead, (w, h)), far * metre(c, w));
    let mid = [0, 1, 2].map(|r| world[r][3] + world[r][0] * mid[0] + world[r][1] * mid[1] + world[r][2] * mid[2]);
    let long = (0..3).map(|r| lamp[r][2].powi(2)).sum::<f64>().sqrt().max(1e-9);
    let turned = [0, 1, 2].map(|r| [0, 1, 2].map(|i| lamp[r][i] / long));
    let from = [0, 1, 2].map(|r| mid[r] - turned[r][2] * 2. * far);
    let rows = [0, 1, 2].map(|i| {
        let back: f64 = (0..3).map(|r| turned[r][i] * from[r]).sum();
        [turned[0][i], turned[1][i], turned[2][i], -back]
    });
    (rows, [2. * far, far, 3. * far])
}

fn when(tl: &Timeline, c: &Clip, f: f64) -> f64 {
    (opens(c, tl.fps as f64) + f) / tl.fps as f64
}

fn valued(tl: &Timeline, c: &Clip, f: f64) -> f64 {
    nth(c, when(tl, c, f), tl.fps as f64)
}

fn lead(tl: &Timeline, c: &Clip) -> f64 {
    (c.handles.0 * tl.fps as f64).round()
}

fn frames(tl: &Timeline, c: &Clip) -> usize {
    ((c.end - c.start) * tl.fps as f64).round() as usize + 1
}

pub fn metre(c: &Clip, w: f64) -> f64 {
    c.scale.max() * w * if c.size > 0. { c.size } else { 0.5 }
}

fn world(c: &Clip, f: f64, (w, h): (f64, f64)) -> Mat {
    let k = metre(c, w);
    mul(
        &pose(c, f, (w, h), (0., 0.), false),
        &[[k, 0., 0., 0.], [0., -k, 0., 0.], [0., 0., -k, 0.]],
    )
}

pub fn view(tl: &Timeline, c: &Clip, (f, ahead): (f64, f64), size: (f64, f64), seen: Option<Eye>) -> (Mat, f64) {
    let e = seen.unwrap_or_else(|| eye(tl, &c.dissolves, when(tl, c, f), ahead, size, None));
    (mul(&e.view, &world(c, valued(tl, c, f) + ahead, size)), e.zoom)
}

fn job(tl: &Timeline, c: &Clip) -> Value {
    let (size, fps, n) = ((tl.size.0 as f64, tl.size.1 as f64), tl.fps as f64, frames(tl, c));
    let own = |k: usize| k as f64 - lead(tl, c);
    let (zoom, open) = (view(tl, c, (0., 0.), size, None).1, tl.shutter / 360.);
    let views = |ahead: f64| -> Vec<Vec<f64>> {
        let at = |k| {
            let t = when(tl, c, own(k));
            let cam = tl.clips.iter().rev().find(|m| m.kind == Kind::Camera && sees(m, &c.dissolves, t));
            let hops = [
                leaps(c, nth(c, t, fps), open),
                cam.map_or(vec![], |m| leaps(m, nth(m, t, fps), open)),
            ]
            .concat();
            let ahead = hops.iter().fold(ahead, |a, h| match (ahead < 0., *h <= 0.) {
                (true, true) => a.max(h + 1e-6),
                (false, false) => a.min(h - 1e-6),
                _ => a,
            });
            let (mut m, z) = view(tl, c, (own(k), ahead), size, None);
            m[..2].as_flattened_mut().iter_mut().for_each(|v| *v *= z / zoom);
            m.as_flattened().to_vec()
        };
        (0..n).map(at).collect()
    };
    let times: Vec<f64> = (0..n).map(|k| (c.src_in + own(k) / fps * c.speed).max(0.)).collect();
    let mut job = json!({ "src": c.src, "size": tl.size, "fps": tl.fps, "zoom": zoom, "times": times, "views": views(0.) });
    if open > 0. {
        (job["from"], job["to"], job["span"]) = (views(-open / 2.).into(), views(open / 2.).into(), (open / fps * c.speed).into());
    }
    if !c.light.is_empty() {
        job["light"] = c.light.as_str().into();
    }
    if !c.animation.is_empty() {
        job["animation"] = c.animation.as_str().into();
    }
    if c.size <= 0. {
        job["fit"] = true.into();
    }
    let lamps = lights(tl, c).map(|(l, casts)| {
        let (seen, ends) = (|k: usize| lit(tl, c, l, (own(k), 0.), size), lit(tl, c, l, (0., 0.), size).1);
        let views: Vec<Vec<f64>> = (0..n)
            .map(|k| mul(&seen(k).0, &world(c, valued(tl, c, own(k)), size)).as_flattened().to_vec())
            .collect();
        let color = rgba(&l.color).map(|v| (v as f64 / 255.).powf(2.2));
        let mut lamp = json!({ "kind": l.lamp, "color": color[..3], "power": l.power, "cone": l.size, "views": views });
        let lit = |k: usize| sees(l, &c.dissolves, when(tl, c, own(k.min(n.saturating_sub(2)))));
        if !(0..n).all(lit) {
            lamp["powers"] = (0..n).map(|k| if lit(k) { l.power } else { 0. }).collect();
        }
        if l.inner > 0. {
            lamp["inner"] = l.inner.into();
        }
        if c.accepts == "off" {
            lamp["self"] = false.into();
        }
        if casts {
            lamp["size"] = SIDE.into();
            match l.lamp == "parallel" {
                true => (lamp["span"], lamp["near"], lamp["far"]) = (ends[0].into(), ends[1].into(), ends[2].into()),
                false => lamp["zoom"] = ends[0].into(),
            }
        }
        lamp
    });
    let lamps: Vec<Value> = lamps.collect();
    if !lamps.is_empty() {
        job["lights"] = lamps.into();
    }
    job
}

fn only(mut job: Value, k: usize) -> Value {
    let cut = |v: &mut Value, name: &str| {
        if let Some(all) = v.get_mut(name).and_then(Value::as_array_mut) {
            *all = vec![all[k].take()];
        }
    };
    ["times", "views", "from", "to"].iter().for_each(|name| cut(&mut job, name));
    for lamp in job.get_mut("lights").and_then(Value::as_array_mut).into_iter().flatten() {
        ["views", "powers"].iter().for_each(|name| cut(lamp, name));
    }
    job
}

fn mark(h: &mut DefaultHasher, c: &Clip) {
    let joints = c.rig.iter().flat_map(Joint::vals);
    let named = c.vals().inspect(|v| v.0.hash(h)).map(|v| v.1).collect::<Vec<_>>();
    for v in named.into_iter().chain(joints).chain(c.aim.iter().flatten()) {
        match v {
            Val::Fixed(x) => x.to_bits().hash(h),
            Val::Frames(_, s, j) => {
                s.iter().map(|x| x.to_bits()).collect::<Vec<_>>().hash(h);
                j.iter().map(|x| x.to_bits()).collect::<Vec<_>>().hash(h);
            }
        }
    }
    let nums = [c.start, c.end, c.size, c.src_in, c.speed, c.handles.0, c.handles.1]
        .into_iter()
        .chain(c.dissolves.iter().flat_map(|v| [v.2, v.5 as f64]))
        .chain(c.rig.iter().flat_map(|j| j.at));
    (
        nums.map(f64::to_bits).collect::<Vec<_>>(),
        c.mid,
        c.aim.is_some(),
        &c.src,
        &c.light,
        &c.animation,
        (
            &c.lamp,
            &c.color,
            c.power.to_bits(),
            c.inner.to_bits(),
            c.shadow,
            &c.casts,
            &c.accepts,
        ),
    )
        .hash(h);
}

fn key(tl: &Timeline, c: &Clip) -> u64 {
    let stamp = |f: &Path| fs::metadata(f).map(|m| (m.len(), m.mtime(), m.mtime_nsec())).ok();
    let stamps = (stamp(c.src.as_ref()), stamp(c.light.as_ref()), plugin().and_then(|p| stamp(&p)));
    let (mut seen, mut h) = (DefaultHasher::new(), DefaultHasher::new());
    (tl.fps, tl.size, tl.shutter.to_bits(), stamps).hash(&mut seen);
    let around = tl.clips.iter().filter(|c| matches!(c.kind, Kind::Camera | Kind::Light));
    iter::once(c).chain(around).for_each(|c| mark(&mut seen, c));
    let seen = seen.finish();
    if let Some(key) = KEYS.lock().unwrap().get(&seen) {
        return *key;
    }
    (job(tl, c).to_string(), stamps).hash(&mut h);
    KEYS.lock().unwrap().put(seen, h.finish());
    h.finish()
}

fn said(run: Result<(bool, String), io::Error>, all: &[PathBuf]) -> Option<String> {
    match run {
        Err(e) => Some(format!("the 3D plugin could not start: {e}")),
        Ok((true, _)) if all.iter().all(|f| f.is_file()) => None,
        Ok((true, _)) => Some("the 3D plugin wrote no film".into()),
        Ok((false, err)) => {
            let line = err.lines().map(str::trim).find(|l| !l.is_empty());
            Some(
                line.unwrap_or("the 3D plugin stopped without saying why")
                    .chars()
                    .take(300)
                    .collect(),
            )
        }
    }
}

fn render(tool: Option<PathBuf>, key: u64, run: u64, mut job: Value, all: &[PathBuf], used: &[u64]) {
    let set = |f: &dyn Fn(&mut Job)| JOBS.lock().unwrap().get_mut(&key).filter(|j| j.run == run).map(f).is_some();
    let (out, learn) = (&all[0], || all.iter().for_each(|f| drop(probe(&f.to_string_lossy()))));
    let Some(tool) = tool else {
        learn();
        JOBS.lock().unwrap().retain(|k, j| (*k, j.run) != (key, run));
        return;
    };
    let _turn = TURN.lock();
    if !set(&|_| {}) {
        return;
    }
    let file = out.with_extension(format!("{}.json", process::id()));
    (job["out"], job["depth"]) = (out.to_string_lossy().into(), deep(out).to_string_lossy().into());
    job["ffmpeg"] = ffmpeg().get_program().to_string_lossy().into();
    for (i, lamp) in job
        .get_mut("lights")
        .and_then(Value::as_array_mut)
        .into_iter()
        .flatten()
        .enumerate()
    {
        if lamp["size"].is_number() {
            lamp["shade"] = shade(out, i).to_string_lossy().into();
        }
    }
    let spawn = || {
        fs::DirBuilder::new().recursive(true).mode(0o700).create(films())?;
        fs::write(&file, job.to_string())?;
        let mut cmd = Command::new(&tool);
        cmd.arg("render").arg(&file).process_group(0);
        start(cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()))
    };
    if !trusted(&tool) {
        set(&|j| j.state = Film::Failed(UNTRUSTED.into()));
        return;
    }
    let ran = spawn().and_then(|mut child| {
        let (pid, mut err) = (child.id(), child.stderr.take().unwrap());
        if !set(&|j| j.pid = pid) {
            end(pid);
        }
        let mut tie = Command::new("/bin/sh");
        tie.args(["-c", "read x; kill -9 -- \"-$0\"", &pid.to_string()]).process_group(0);
        let tie = start(tie.stdin(Stdio::piped()).stderr(Stdio::null())).ok();
        let err = thread::spawn(move || {
            let mut said = vec![];
            let _ = err.by_ref().take(1 << 20).read_to_end(&mut said);
            let _ = io::copy(&mut err, &mut io::sink());
            String::from_utf8_lossy(&said).into_owned()
        });
        let over = heavy(pid, HEAVY);
        for line in BufReader::new(child.stdout.take().unwrap()).lines().map_while(Result::ok) {
            let words: Vec<_> = line.split(' ').collect();
            if let ["frame", k, n] = words[..]
                && let (Ok(k), Ok(n)) = (k.parse(), n.parse())
            {
                set(&|j| j.state = Film::Rendering(k, n));
            }
        }
        let over = over();
        let done = child.wait()?.success();
        set(&|j| j.pid = 0);
        if let Some(mut t) = tie {
            let _ = (t.kill(), t.wait());
        }
        let said = err.join().unwrap_or_default();
        Ok(over.map_or((done, said), |why| (false, why)))
    });
    sweep(Some(key));
    let why = said(ran, all);
    if why.is_none() {
        learn();
        evict(used, ROOM);
    }
    let mut jobs = JOBS.lock().unwrap();
    let Some(j) = jobs.get_mut(&key).filter(|j| j.run == run) else {
        return;
    };
    match why {
        Some(why) => (j.pid, j.state) = (0, Film::Failed(why)),
        None => drop(jobs.remove(&key)),
    }
}

fn still(tl: &Timeline, c: &Clip, at: f64) -> (u64, usize) {
    let k = ((passed(c, held(c, at), tl.fps as f64) + lead(tl, c)).max(0.) as usize).min(frames(tl, c) - 1);
    let mut h = DefaultHasher::new();
    (key(tl, c), k).hash(&mut h);
    (h.finish(), k)
}

fn used(tl: &Timeline, at: Option<f64>) -> Vec<u64> {
    let models = tl.clips.iter().filter(|o| o.kind == Kind::Model);
    models
        .flat_map(|o| [Some(key(tl, o)), at.map(|t| still(tl, o, t).0)])
        .flatten()
        .collect()
}

fn ask(tl: &Timeline, c: &Clip, keep: bool, at: Option<f64>, go: bool) -> Option<Film> {
    static SWEPT: Once = Once::new();
    SWEPT.call_once(|| {
        thread::spawn(|| {
            let _turn = TURN.lock();
            sweep(None)
        });
    });
    if frames(tl, c) > LONG {
        return Some(Film::Failed(format!(
            "a model is drawn for up to {LONG} frames and this one lasts {}: shorten it or lower the fps",
            frames(tl, c)
        )));
    }
    let (key, slot) = (at.map_or_else(|| key(tl, c), |t| still(tl, c, t).0), (c.src.clone(), c.line));
    let n = if at.is_some() { 1 } else { frames(tl, c) };
    let out = films().join(format!("{key:016x}.mov"));
    let mut jobs = JOBS.lock().unwrap();
    if let Some(j) = jobs.get_mut(&key) {
        j.kept |= keep;
        return Some(j.state.clone());
    }
    let all = made(tl, c, &out);
    let made = fs::metadata(&out).ok().filter(|_| all.iter().all(|f| f.is_file()));
    if let Some(m) = &made {
        if m.accessed().is_ok_and(|a| a.elapsed().is_ok_and(|d| d > Duration::from_secs(60))) {
            let now = FileTimes::new().set_accessed(SystemTime::now());
            let _ = fs::File::open(&out).and_then(|f| f.set_times(now));
        }
        if all.iter().all(|f| known(&f.to_string_lossy())) {
            return Some(Film::Ready(out));
        }
    }
    if !go && made.is_none() {
        return None;
    }
    let tool = match (plugin(), &made) {
        (None, None) => return Some(Film::Missing),
        (tool, made) => tool.filter(|_| made.is_none()),
    };
    let used = used(tl, at);
    let wanted: Vec<u64> = (tl.clips.iter())
        .filter(|o| o.kind == Kind::Model && (&o.src, o.line) == (&c.src, c.line))
        .map(|o| self::key(tl, o))
        .collect();
    jobs.retain(|k, j| {
        let stale = j.slot == slot && !j.kept && !wanted.contains(k);
        if stale {
            end(j.pid);
        }
        !stale
    });
    let job = match (&tool, at) {
        (None, _) => Value::Null,
        (Some(_), None) => job(tl, c),
        (Some(_), Some(t)) => only(job(tl, c), still(tl, c, t).1),
    };
    let run = RUNS.fetch_add(1, Relaxed);
    let state = Film::Rendering(if tool.is_some() { 0 } else { n }, n);
    jobs.insert(
        key,
        Job {
            run,
            pid: 0,
            slot,
            kept: keep,
            state: state.clone(),
        },
    );
    thread::spawn(move || render(tool, key, run, job, &all, &used));
    Some(state)
}

pub fn film(tl: &Timeline, c: &Clip) -> Film {
    ask(tl, c, false, None, true).unwrap_or(Film::Missing)
}

pub fn look(tl: &Timeline, c: &Clip, at: f64, wait: bool, keep: bool) -> Film {
    match (wait, ask(tl, c, false, None, !wait)) {
        (true, None) => ask(tl, c, keep, Some(at), true),
        (_, got) => got,
    }
    .unwrap_or(Film::Missing)
}

pub fn wait(tl: &Timeline, (from, to): (f64, f64), mut seen: impl FnMut(usize, usize)) -> Result<()> {
    let halts = HALTS.load(Relaxed);
    let shown = |c: &&Clip| c.kind == Kind::Model && c.video && c.scale.max() > 0. && c.start <= to && from < c.end;
    let (clips, mut slow): (Vec<&Clip>, Vec<bool>) = (tl.clips.iter().filter(shown).collect(), vec![]);
    let ones: Vec<Option<f64>> = (clips.iter())
        .map(|c| (from == to && ask(tl, c, true, None, false).is_none()).then_some(from))
        .collect();
    let total: Vec<usize> = clips.iter().zip(&ones).map(|(c, one)| one.map_or(frames(tl, c), |_| 1)).collect();
    loop {
        let states: Vec<Film> = clips
            .iter()
            .zip(&ones)
            .map(|(c, one)| ask(tl, c, true, *one, true).unwrap_or(Film::Missing))
            .collect();
        for (c, state) in clips.iter().zip(&states) {
            match state {
                Film::Missing => bail!(NEEDS),
                Film::Failed(why) => bail!("line {}: {why}", c.line),
                _ => {}
            }
        }
        if slow.is_empty() {
            slow = states.iter().map(|s| matches!(s, Film::Rendering(k, n) if k < n)).collect();
        }
        let late = || total.iter().zip(&states).zip(&slow).filter(|x| *x.1).map(|x| x.0);
        let done = late().map(|(n, state)| match state {
            Film::Rendering(k, _) => *k.min(n),
            _ => *n,
        });
        seen(done.sum(), late().map(|(n, _)| *n).sum());
        if states.iter().all(|s| matches!(s, Film::Ready(_))) {
            return Ok(());
        }
        if HALTS.load(Relaxed) != halts || CEASED.get() {
            bail!("stopped while the 3D models were being drawn");
        }
        thread::sleep(Duration::from_millis(50));
    }
}

pub fn halt() {
    HALTS.fetch_add(1, Relaxed);
    JOBS.lock().unwrap().retain(|_, j| {
        end(j.pid);
        !matches!(j.state, Film::Rendering(..))
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        export::{Opts, render},
        preview::{Preview, thumb},
        tests::{TIDY, clip, scratch, script, timeline, until},
    };
    use std::{os::unix::fs::PermissionsExt, time::Instant};

    static ONE: Mutex<()> = Mutex::new(());
    static PLUGIN: LazyLock<()> = LazyLock::new(|| {
        let dir = home().join("Library/Application Support/Origami/plugins");
        let _ = (fs::remove_dir_all(films()), fs::create_dir_all(&dir));
        fs::write(dir.join("new"), include_str!("../tests/fake-3d.sh")).unwrap();
        fs::set_permissions(dir.join("new"), fs::Permissions::from_mode(0o755)).unwrap();
        fs::rename(dir.join("new"), dir.join("origami-3d")).unwrap();
    });

    fn shot(dir: &Path, model: &str) -> Timeline {
        let src = format!("settings({{ fps: 30, size: [64, 36] }})\nstack(color('#0000ff'), {model}).for(0.1)");
        script(dir, &src)
    }

    fn settled(tl: &Timeline) -> Film {
        let from = Instant::now();
        loop {
            match film(tl, tl.clips.iter().find(|c| c.kind == Kind::Model).unwrap()) {
                Film::Rendering(..) if from.elapsed() < Duration::from_secs(30) => thread::sleep(Duration::from_millis(20)),
                state => return state,
            }
        }
    }

    fn lines(file: &Path) -> Vec<String> {
        fs::read_to_string(file).unwrap_or_default().lines().map(String::from).collect()
    }

    fn seen(tl: &Timeline, c: &Clip, p: [f64; 3]) -> (f64, f64, f64) {
        let (m, zoom) = view(tl, c, (0., 0.), (1920., 1080.), None);
        let q = m.map(|r| r[0] * p[0] + r[1] * p[1] + r[2] * p[2] + r[3]);
        (zoom * q[0] / q[2] + 960., zoom * q[1] / q[2] + 540., q[2])
    }

    fn alive(pid: &str) -> bool {
        origami_lang::output(Command::new("/bin/kill").args(["-0", pid]))
            .unwrap()
            .status
            .success()
    }

    fn begun(dir: &Path, n: usize) -> bool {
        let pids = || lines(&dir.join("slow.glb.pids")).len();
        until(|| pids() >= n);
        pids() == n
    }

    fn near(a: (f64, f64, f64), b: (f64, f64, f64)) -> bool {
        (a.0 - b.0).abs() < 1e-6 && (a.1 - b.1).abs() < 1e-6 && (a.2 - b.2).abs() < 1e-6
    }

    // a model() that lasts a whole day is refused with a clear message instead of eating memory
    #[test]
    fn day_long_models_are_refused() {
        let long = Clip {
            end: 86400.,
            ..clip("model", "")
        };
        let tl = timeline(30, (64, 36), 86400., vec![long]);
        let said = "a model is drawn for up to 250000 frames and this one lasts 2592001: shorten it or lower the fps";
        assert_eq!(film(&tl, &tl.clips[0]), Film::Failed(said.into()));
    }

    // a model's film has one frame more than its clip has values: that frame is shown on the clip's last frame
    // after a clip that is not a whole number of frames long, and is seen from where the last value puts the model,
    // by the camera and by a lamp alike
    #[test]
    fn the_film_runs_a_frame_past_the_values() {
        let model = Clip {
            start: 0.3,
            end: 1.3,
            pos: (Some(Val::Frames(0, (0..24).map(|i| i as f32 / 24.).collect(), vec![])), None),
            ..clip("model", r#","depth":0"#)
        };
        let [spot, sun] = ["spot", "parallel"].map(|kind| Clip {
            start: 0.3,
            end: 1.3,
            lamp: kind.into(),
            ..clip("light", r#","depth":-1"#)
        });
        let tl = timeline(24, (1920, 1080), 1.3, vec![model.clone(), spot]);
        assert_eq!([30., 31.].map(|f| still(&tl, &model, f / 24.).1), [23, 24]);
        let at = |f| view(&tl, &model, (f, 0.), (1920., 1080.), None).0;
        assert!(at(24.) == at(23.) && at(23.) != at(22.));
        let job = job(&tl, &model);
        let lit = |k: usize| &job["lights"][0]["views"][k];
        assert!(lit(24).is_array() && lit(24) == lit(23) && lit(23) != lit(22));
        let lit = |f| super::lit(&tl, &model, &sun, (f, 0.), (1920., 1080.)).0;
        assert!(lit(24.) == lit(23.) && lit(23.) != lit(22.));
    }

    // the film of a model beside dissolves counts its values from the cut and holds the first and the last of them
    // outside the cuts, sharp under motion blur, seen by the camera and by a lamp alike, and its own time in the file runs
    // on from before the cut
    #[test]
    fn the_film_holds_outside_the_cuts() {
        let marks = vec![-20., 40.];
        let model = Clip {
            start: 0.5,
            end: 2.5,
            handles: (0.5, 0.5),
            src_in: 1.,
            pos: (Some(Val::Frames(0, (0..24).map(|i| i as f32 / 24.).collect(), marks)), None),
            ..clip("model", r#","depth":0"#)
        };
        let spot = Clip {
            end: 3.,
            lamp: "spot".into(),
            ..clip("light", r#","depth":-1"#)
        };
        let mut tl = timeline(24, (1920, 1080), 3., vec![model.clone(), spot]);
        tl.shutter = 180.;
        assert_eq!([12., 24., 47., 59.].map(|f| still(&tl, &model, f / 24.).1), [0, 12, 35, 47]);
        let job = &job(&tl, &model);
        let [now, from, to] = ["views", "from", "to"].map(|side| move |k: usize| &job[side][k]);
        assert!((0..12).chain(36..49).all(|k| now(k) == from(k) && now(k) == to(k)));
        assert!((0..12).all(|k| now(k) == now(12)) && (36..49).all(|k| now(k) == now(35)));
        assert!((13..35).all(|k| from(k) != now(k) && now(k) != to(k) && now(k) != now(k + 1)));
        assert_eq!([0, 12, 24].map(|k| job["times"][k].as_f64().unwrap()), [0.5, 1., 1.5]);
        let lit = |k: usize| &job["lights"][0]["views"][k];
        assert!((0..12).all(|k| lit(k) == lit(12)) && (36..49).all(|k| lit(k) == lit(35)));
        assert!((12..35).all(|k| lit(k) != lit(k + 1)));
    }

    // inside a dissolve a model's motion blur stops where the camera of its own side jumps, not where the other one does
    #[test]
    fn films_blur_up_to_their_own_cameras_jump() {
        let dir = scratch("model-jump");
        fs::write(dir.join("case.glb"), "x").unwrap();
        let tl = script(
            &dir,
            "settings({ size: [64, 36], fps: 30, shutter: 180 })
const cam = camera().pos(t => t < 54.03 / 30 ? 0.5 : 0.2, 0.5)
cat(stack(cam, model('case.glb').depth(0)).for(2), dissolve(), stack(camera(), color('#000')).for(2))",
        );
        let job = job(&tl, tl.clips.iter().find(|c| c.kind == Kind::Model).unwrap());
        let [now, from, to] = ["views", "from", "to"].map(|side| job[side].as_array().unwrap());
        assert!(now[54] != now[55] && now == from && now == to);
    }

    // a model between dissolves has a film of its own, not that of a model that plays at the same times without them,
    // and another one when only the cuts inside its time differ or the lamp beside it belongs to another dissolve
    #[test]
    fn films_differ_by_their_dissolves() {
        let (_one, _plugin) = (ONE.lock(), *PLUGIN);
        let dir = scratch("model-mix");
        fs::write(dir.join("case.glb"), "x").unwrap();
        let tl = |cat: &str| script(&dir, &format!("settings({{ size: [64, 36] }})\nconst dark = color('#000')\n{cat}"));
        let find = |tl: &Timeline| tl.clips.iter().position(|c| c.kind == Kind::Model).unwrap();
        let film = |tl: &Timeline| (job(tl, &tl.clips[find(tl)]), key(tl, &tl.clips[find(tl)]));
        let plain = tl("stack(dark.for(4), model('case.glb').for(3).at(0.5))");
        let mixed = tl("cat(dark.for(1), dissolve(), model('case.glb').for(2), dissolve(), dark.for(1))");
        let times = |tl: &Timeline| Some(&tl.clips[find(tl)]).map(|c| (c.start, c.end, c.src_in));
        assert_eq!(times(&plain), times(&mixed));
        let lit = tl("cat(stack(light({ kind: 'spot' }), model('case.glb')).for(2), dissolve(), dark.for(2))");
        let (mut moved, mut other, nth) = (mixed.clone(), lit.clone(), find(&mixed));
        moved.clips[nth].handles.0 = 0.25;
        let lamp = other.clips.iter_mut().find(|c| c.kind == Kind::Light).unwrap();
        lamp.dissolves[0].5 += 9;
        for (a, b) in [(&plain, &mixed), (&mixed, &moved), (&lit, &other)] {
            let ((a, one), (b, two)) = (film(a), film(b));
            assert!(a != b && one != two);
        }
    }

    // a model() one metre wide fills the frame width, the right way up and not mirrored,
    // and responds to scale, position, depth, rotation and camera like any clip
    #[test]
    fn a_metre_spans_the_frame() {
        let model = Clip {
            size: 1.,
            ..clip("model", r#","depth":0"#)
        };
        let (rest, zoom) = (timeline(30, (1920, 1080), 1., vec![]), 1920. / 0.72);
        assert!(near(seen(&rest, &model, [-0.5, 0., 0.]), (0., 540., zoom)));
        assert!(near(seen(&rest, &model, [0.5, 0., 0.]), (1920., 540., zoom)));
        assert!(near(seen(&rest, &model, [0., 0.25, 0.]), (960., 60., zoom)));
        assert!(near(seen(&rest, &model, [0., 0., 0.5]), (960., 540., zoom - 960.)));
        let m = view(&rest, &model, (0., 0.), (1920., 1080.), None).0;
        let det = m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1]) - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
            + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0]);
        assert!((det - 1920f64.powi(3)).abs() < 1.);
        let half = Clip {
            size: 0.5,
            ..model.clone()
        };
        assert!(near(seen(&rest, &half, [0.5, 0., 0.]), (1440., 540., zoom)));
        let fit = Clip { size: 0., ..model.clone() };
        assert!(near(seen(&rest, &fit, [-0.5, 0., 0.]), (480., 540., zoom)));
        assert!(near(seen(&rest, &fit, [0.5, 0.5, 0.]), (1440., 60., zoom)));
        assert_eq!((&job(&rest, &fit)["fit"], &job(&rest, &model)["fit"]), (&json!(true), &Value::Null));
        let grown = Clip {
            scale: Val::Fixed(2.),
            ..half
        };
        assert!(near(seen(&rest, &grown, [0.5, 0., 0.]), (1920., 540., zoom)));
        let put = Clip {
            pos: (Some(Val::Fixed(0.25)), Some(Val::Fixed(0.75))),
            ..model.clone()
        };
        assert!(near(seen(&rest, &put, [0., 0., 0.]), (480., 810., zoom)));
        let far = Clip {
            depth: Some(Val::Fixed(zoom / 1920.)),
            ..model.clone()
        };
        assert!(near(seen(&rest, &far, [0.5, 0., 0.]), (1440., 540., 2. * zoom)));
        let swung = Clip {
            yaw: Val::Fixed(90.),
            ..model.clone()
        };
        assert!(near(seen(&rest, &swung, [0.5, 0., 0.]), (960., 540., zoom - 960.)));
        let cam = Clip {
            size: 50.,
            pos: (Some(Val::Fixed(0.6)), Some(Val::Fixed(0.5))),
            ..clip("camera", r#","depth":-1.3888888888888888"#)
        };
        let moved = timeline(30, (1920, 1080), 1., vec![cam]);
        assert!(near(seen(&moved, &model, [0., 0., 0.]), (768., 540., zoom)));
    }

    // a model() is rendered once by the 3d plugin and reused, keeps its transparency, never freezes the
    // preview, and is rendered again only when its pose or file changes
    #[test]
    fn films_render_once_and_keep_their_alpha() {
        let (_one, _tidy, _plugin) = (ONE.lock(), TIDY.read(), *PLUGIN);
        let dir = scratch("model-film");
        ["case.glb", "sky.exr"].iter().for_each(|f| fs::write(dir.join(f), "x").unwrap());
        let model = |more: &str| {
            shot(
                &dir,
                &format!("model('case.glb', {{ light: 'sky.exr', animation: 'Run' }}).trim(1).speed(2){more}"),
            )
        };
        let (tl, runs) = (model(""), || lines(&dir.join("case.glb.runs")).len());
        let px = |tl: &Timeline, x: usize| {
            let mut pv = Preview::default();
            pv.wait = true;
            let px = pv.frame(tl, 0., (64, 36));
            (px[(18 * 64 + x) * 4] / 16, px[(18 * 64 + x) * 4 + 2] / 16)
        };
        let from = Instant::now();
        assert_eq!(film(&tl, &tl.clips[1]), Film::Rendering(0, 4));
        assert!(px(&tl, 8) == (15, 0) && from.elapsed() < Duration::from_secs(2));
        let Film::Ready(file) = settled(&tl) else { panic!() };
        let job: Value = serde_json::from_str(&fs::read_to_string(dir.join("case.glb.job")).unwrap()).unwrap();
        let (views, times) = (job["views"].as_array().unwrap(), job["times"].as_array().unwrap());
        assert!(file.starts_with(films()) && job["out"] == *file.to_string_lossy() && job["ffmpeg"].is_string());
        assert_eq!((views.len(), times.len(), views[0].as_array().unwrap().len()), (4, 4, 12));
        assert_eq!(
            (&job["size"], &job["fps"], &job["from"]),
            (&json!([64, 36]), &json!(30), &Value::Null)
        );
        assert!(job["depth"] == *deep(&file).to_string_lossy() && job.get("lights").is_none());
        assert!((job["zoom"].as_f64().unwrap() - 64. / 0.72).abs() < 1e-9 && (times[3].as_f64().unwrap() - 1.2).abs() < 1e-9);
        assert_eq!((&job["light"], &job["animation"]), (&json!(tl.clips[1].light), &json!("Run")));
        assert_eq!((px(&tl, 8), px(&tl, 56), runs()), ((0, 15), (15, 0), 1));
        let mut small = Preview::default();
        small.wait = true;
        let row = small.frame(&tl, 0., (32, 18))[9 * 32 * 4..][..32 * 4].to_vec();
        assert!(row.chunks(4).all(|p| p[0] as u32 + p[2] as u32 > 235), "{row:?}");
        let mut pv = Preview::default();
        let mut red = || pv.frame(&tl, 0., (64, 36))[(18 * 64 + 8) * 4 + 2] > 200;
        assert!(!red());
        until(&mut red);
        assert!(red());
        let faint = model(".opacity(0.5)");
        assert_eq!((settled(&faint), px(&faint, 8), runs()), (Film::Ready(file.clone()), (8, 8), 1));
        let turned = model(".rotateY(30)");
        assert!(matches!(settled(&turned), Film::Ready(f) if f != file) && runs() == 2);
        fs::write(dir.join("case.glb"), "new").unwrap();
        let (out, lit) = (dir.join("out.mp4"), model(".rotateX(10)"));
        let mut steps = vec![];
        render(&lit, &out.to_string_lossy(), &Opts::default(), |p| steps.push(p)).unwrap();
        let share = 32. / 35.;
        assert!(
            steps[0] == 0. && steps.contains(&share) && steps.is_sorted() && steps.last() >= Some(&share),
            "{steps:?}"
        );
        let px = thumb(&out.to_string_lossy(), 0., 64, 36, false).unwrap();
        assert!(px[(18 * 64 + 8) * 4 + 2] > 200 && px[(18 * 64 + 56) * 4] > 200 && runs() == 3);
        assert!(matches!(settled(&tl), Film::Ready(f) if f != file) && runs() == 4);
    }

    // a still waits for its one film frame instead of the whole film, and uses the whole film once that is drawn
    #[test]
    fn stills_wait_for_one_frame() {
        let (_one, _tidy, _plugin) = (ONE.lock(), TIDY.read(), *PLUGIN);
        let dir = scratch("model-still");
        fs::write(dir.join("case.glb"), "x").unwrap();
        let src = "settings({ fps: 30, size: [64, 36] })
stack(color('#0000ff'), model('case.glb').rotateY(keys([0, 0], [2, 90]))).for(2)";
        let (tl, runs) = (script(&dir, src), || lines(&dir.join("case.glb.runs")).len());
        let asked = || -> Value { serde_json::from_str(&fs::read_to_string(dir.join("case.glb.job")).unwrap()).unwrap() };
        let all: Value = serde_json::from_str(&job(&tl, tl.clips.iter().find(|c| c.kind == Kind::Model).unwrap()).to_string()).unwrap();
        wait(&tl, (1., 1.), |_, _| {}).unwrap();
        let one = asked();
        assert_eq!((runs(), one["times"].as_array().unwrap().len()), (1, 1));
        assert_eq!((&one["times"][0], &one["views"][0]), (&all["times"][30], &all["views"][30]));
        let shot = || {
            let mut pv = Preview::default();
            pv.wait = true;
            pv.frame(&tl, 1., (64, 36))
        };
        let still = shot();
        assert!(runs() == 1 && still.chunks(4).any(|p| p[2] > 100));
        wait(&tl, (0., 2.), |_, _| {}).unwrap();
        assert_eq!((runs(), asked()["times"].as_array().unwrap().len()), (2, 61));
        assert!(shot() == still);
        wait(&tl, (1.5, 1.5), |_, _| {}).unwrap();
        assert_eq!(runs(), 2);
    }

    // a still keeps the one-frame films of every model it shows when the cache makes room, so two models
    // cannot take turns deleting each other's film
    #[test]
    fn stills_keep_each_others_films() {
        let (_one, _tidy, _plugin) = (ONE.lock(), TIDY.write(), *PLUGIN);
        let dir = scratch("model-stills");
        for f in ["a.glb", "b.glb"] {
            fs::write(dir.join(f), "x").unwrap();
        }
        let src = "settings({ fps: 30, size: [64, 36] })
stack(color('#0000ff'), model('a.glb'), model('b.glb').rotateY(30)).for(2)";
        let tl = script(&dir, src);
        wait(&tl, (1., 1.), |_, _| {}).unwrap();
        let models = || tl.clips.iter().filter(|c| c.kind == Kind::Model);
        let kept = || {
            models()
                .map(|c| films().join(format!("{:016x}.mov", still(&tl, c, 1.).0)).is_file())
                .collect::<Vec<_>>()
        };
        assert_eq!(kept(), [true, true]);
        evict(&used(&tl, Some(1.)), 0);
        assert_eq!(kept(), [true, true]);
        evict(&used(&tl, None), 0);
        assert_eq!(kept(), [false, false]);
    }

    // an export that finds no whole film asks for one moment at a time and stops the moment it no longer shows,
    // while the moment an agent looks at keeps rendering until it is drawn
    #[test]
    fn only_a_look_keeps_its_moment() {
        let (_one, _tidy, _plugin) = (ONE.lock(), TIDY.read(), *PLUGIN);
        let dir = scratch("model-moment");
        fs::write(dir.join("slow.glb"), "x").unwrap();
        let tl = script(
            &dir,
            "settings({ fps: 30, size: [64, 36] })\nstack(color('#0000ff'), model('slow.glb')).for(2)",
        );
        let pids = || lines(&dir.join("slow.glb.pids"));
        let moment = |t: f64, keep: bool| matches!(look(&tl, &tl.clips[1], t, true, keep), Film::Rendering(..));
        assert!(moment(0.5, false) && begun(&dir, 1) && moment(1.5, false) && begun(&dir, 2));
        assert!(!alive(&pids()[0]) && alive(&pids()[1]));
        assert!(moment(1., true) && begun(&dir, 3) && moment(0.2, false));
        thread::sleep(Duration::from_millis(300));
        assert!(alive(&pids()[2]) && pids().len() == 3);
        halt();
        drop(TURN.lock());
    }

    // a model() is drawn in front of clips farther away and behind nearer ones,
    // and is rendered again for motion blur
    #[test]
    fn models_are_sorted_by_depth() {
        let (_one, _tidy, _plugin) = (ONE.lock(), TIDY.read(), *PLUGIN);
        let dir = scratch("model-deep");
        fs::write(dir.join("case.glb"), "x").unwrap();
        let shot = |depth: f64, more: &str| {
            let model = "model('case.glb').speed(2).rotateY(keys([0, 0], [0.1, 90]))";
            let src = format!(
                "settings({{ fps: 30, size: [64, 36]{more} }})
stack(color('#0000ff'), {model}, rect(64, 36, {{ color: '#00ff00' }}).depth({depth})).for(0.1)"
            );
            script(&dir, &src)
        };
        let px = |tl: &Timeline| {
            let mut pv = Preview::default();
            pv.wait = true;
            assert!(matches!(settled(tl), Film::Ready(_)));
            let px = pv.frame(tl, 0., (64, 36));
            [8, 56].map(|x| (px[(18 * 64 + x) * 4 + 1] > 200, px[(18 * 64 + x) * 4 + 2] > 200))
        };
        assert_eq!(px(&shot(0.2, "")), [(false, true), (true, false)]);
        assert_eq!(px(&shot(-0.2, "")), [(true, false), (true, false)]);
        assert_eq!(px(&shot(0.2, ", shutter: 180")), [(false, true), (true, false)]);
        let job: Value = serde_json::from_str(&fs::read_to_string(dir.join("case.glb.job")).unwrap()).unwrap();
        let (from, to) = (job["from"].as_array().unwrap(), job["to"].as_array().unwrap());
        assert!(from.len() == 4 && to.len() == 4 && from[1] != to[1] && from[1] != job["views"][1]);
        assert!((job["span"].as_f64().unwrap() - 0.5 / 30. * 2.).abs() < 1e-12);
        assert_eq!(lines(&dir.join("case.glb.runs")).len(), 2);
    }

    // a model() keeps step with a shape in the same clip, in the preview and in an export, wherever between two frames
    // the clip starts, also trimmed, sped up, with motion blur and at a lower frame rate of its own; on its last frame a
    // shape may hold its value while this film counts on, and beside a dissolve this film counts from before the cut
    #[test]
    fn models_keep_step_with_shapes() {
        let (_one, _tidy, _plugin) = (ONE.lock(), TIDY.read(), *PLUGIN);
        let dir = scratch("model-step");
        fs::write(dir.join("count.glb"), "x").unwrap();
        for (start, mix, shutter, model) in [
            ("8 / 24", "", 0, ""),
            ("0.3", "", 0, ""),
            ("7.5 / 24", "", 0, ""),
            ("7.6 / 24", "", 0, ""),
            ("0.3", "", 180, ".rotateY(t => 90 * t)"),
            ("0.3", "", 0, ".speed(2)"),
            ("0.3", "", 0, ".trim(0.2)"),
            ("0.3", "", 0, ".fps(10)"),
            ("1", "dissolve(7 / 24), ", 0, ""),
            ("1.1", "dissolve(0.3), ", 0, ""),
            ("1.1", "dissolve(0.3), ", 180, ".rotateY(t => 90 * t)"),
        ] {
            let step = if model == ".fps(10)" { model } else { "" };
            let src = format!(
                "settings({{ fps: 24, size: [64, 36], shutter: {shutter} }})
cat(color('#000').for({start}), {mix}stack(
  color('#000'), model('count.glb'){model}, rect(24, 36).centered().pos(0.8, 0.5).opacity(t => t * 24 * 8 / 255){step},
).for(1))"
            );
            let tl = script(&dir, &src);
            assert!(matches!(settled(&tl), Film::Ready(_)));
            let mut pv = Preview::default();
            pv.wait = true;
            let n = (tl.duration * 24.).round() as usize;
            let lead = (tl.clips.iter().find(|c| c.kind == Kind::Model).unwrap().handles.0 * 24.).round() as usize;
            let from = if lead > 0 { 24 + 5 } else { 0 };
            let shown: Vec<_> = (0..n).map(|k| pv.frame(&tl, k as f64 / 24., (64, 36))).collect();
            let out = dir.join("out.mp4").to_string_lossy().to_string();
            render(&tl, &out, &Opts::default(), |_| {}).unwrap();
            let args = ["-v", "error", "-i", &out, "-f", "rawvideo", "-pix_fmt", "rgba", "-"];
            let made = origami_lang::output(origami_lang::ffmpeg().args(args)).unwrap().stdout;
            for frames in [shown.concat(), made] {
                let pair = |f: &[u8]| [16, 51].map(|x| f[(18 * 64 + x) * 4]);
                let seen: Vec<_> = frames.chunks_exact(64 * 36 * 4).map(pair).collect();
                let step = |[a, b]: &[u8; 2]| a.abs_diff(*b + lead as u8 * 8) < 4;
                assert!(
                    seen.len() == n && seen[n - 2][0] > 120 && seen[from..n - 1].iter().all(step),
                    "{src}: {seen:?}"
                );
            }
        }
    }

    // a light() lights a model(), the model's shadow falls on the clips around it,
    // and changing the light renders the model again
    #[test]
    fn lights_reach_the_plugin_and_come_back_as_shadows() {
        let (_one, _tidy, _plugin) = (ONE.lock(), TIDY.read(), *PLUGIN);
        let dir = scratch("model-light");
        fs::write(dir.join("case.glb"), "x").unwrap();
        let shot = |model: &str, light: &str| {
            let src = format!(
                "settings({{ fps: 30, size: [64, 36] }})
stack(color('#0000ff'), rect(64, 36, {{ color: '#ffffff' }}).depth(0.5), model('case.glb'){model}, {light}).for(0.1)"
            );
            script(&dir, &src)
        };
        let sun = "light({ color: '#ff0000', power: 2, shadow: true }).rotateY(30)";
        let tl = shot(".casts()", &format!("{sun}, light({{ kind: 'point' }})"));
        let Film::Ready(file) = settled(&tl) else { panic!() };
        let job: Value = serde_json::from_str(&fs::read_to_string(dir.join("case.glb.job")).unwrap()).unwrap();
        let lamps = job["lights"].as_array().unwrap();
        assert_eq!(
            (lamps.len(), &lamps[0]["kind"], &lamps[0]["color"], &lamps[0]["power"]),
            (2, &json!("parallel"), &json!([1., 0., 0.]), &json!(2.))
        );
        assert_eq!((lamps[0]["views"].as_array().unwrap().len(), &lamps[0]["size"]), (4, &json!(SIDE)));
        assert_eq!(
            (&lamps[0]["shade"], &lamps[1]["shade"]),
            (&json!(shade(&file, 0).to_string_lossy()), &Value::Null)
        );
        assert!(lamps[0]["span"].as_f64() > Some(0.) && lamps[0]["near"].as_f64() < lamps[0]["far"].as_f64() && shade(&file, 0).is_file());
        let mut pv = Preview::default();
        pv.wait = true;
        let px = pv.frame(&tl, 0., (64, 36));
        let at = |x: usize| px[(18 * 64 + x) * 4..][..3].to_vec();
        assert_eq!((at(40), at(50)), (vec![0, 0, 0], vec![255, 255, 255]));
        assert!(matches!(settled(&shot("", sun)), Film::Ready(f) if f != file && !shade(&f, 0).exists()));
        assert_eq!(lines(&dir.join("case.glb.runs")).len(), 2);
        assert!(lamps[0].get("powers").is_none() && lamps[0].get("self").is_none() && lamps[0].get("inner").is_none());
        let brief = shot(
            ".casts().accepts(false)",
            "light({ kind: 'spot', inner: 20, shadow: true }).for(0.05)",
        );
        assert!(matches!(settled(&brief), Film::Ready(_)));
        let job: Value = serde_json::from_str(&fs::read_to_string(dir.join("case.glb.job")).unwrap()).unwrap();
        let lamp = &job["lights"][0];
        assert_eq!(
            (&lamp["powers"], &lamp["self"], &lamp["inner"]),
            (&json!([1., 1., 0., 0.]), &json!(false), &json!(20.))
        );
        sweep(None);
        assert!(shade(&file, 0).is_file());
        fs::remove_file(&file).unwrap();
        sweep(None);
        assert!(!shade(&file, 0).exists() && !deep(&file).exists());
    }

    // a model() the plugin cannot draw shows the plugin's error on its script line,
    // and out-of-date renders are stopped, also when the app quits
    #[test]
    fn failed_and_stale_renders_stop() {
        let (_one, _tidy, _plugin) = (ONE.lock(), TIDY.read(), *PLUGIN);
        let dir = scratch("model-stop");
        ["fail.glb", "slow.glb"].iter().for_each(|f| fs::write(dir.join(f), "x").unwrap());
        let bad = shot(&dir, "model('fail.glb')");
        assert_eq!(settled(&bad), Film::Failed("this model has no meshes".into()));
        let said = render(&bad, &dir.join("out.mp4").to_string_lossy(), &Opts::default(), |_| {});
        assert_eq!(said.unwrap_err().to_string(), "line 2: this model has no meshes");
        assert_eq!(lines(&dir.join("fail.glb.runs")).len(), 1);
        let slow = |turn: u32| shot(&dir, &format!("model('slow.glb').rotateY({turn})"));
        let pids = || lines(&dir.join("slow.glb.pids"));
        assert!(matches!(film(&slow(0), &slow(0).clips[1]), Film::Rendering(0, 4)) && begun(&dir, 1));
        let next = slow(40);
        assert!(matches!(film(&next, &next.clips[1]), Film::Rendering(..)) && begun(&dir, 2));
        assert!(!alive(&pids()[0]) && alive(&pids()[1]));
        halt();
        until(|| !alive(&pids()[1]));
        assert!(!alive(&pids()[1]) && JOBS.lock().unwrap().values().all(|j| j.state != Film::Rendering(0, 4)));
        drop(TURN.lock());
        let whole = |p: PathBuf| p.extension().is_some_and(|e| e == "mov" || e == "mkv");
        assert!(fs::read_dir(films()).unwrap().flatten().all(|e| whole(e.path())));
    }

    // a 3d render that uses too much memory is stopped at once and says so
    #[test]
    fn greedy_renders_stop() {
        let (_one, _tidy, _plugin) = (ONE.lock(), TIDY.read(), *PLUGIN);
        let dir = scratch("model-greedy");
        fs::write(dir.join("big.glb"), "x").unwrap();
        let (tl, from) = (shot(&dir, "model('big.glb')"), Instant::now());
        assert_eq!(
            settled(&tl),
            Film::Failed("the 3D model used too much memory: stopped at 128 MB".into())
        );
        assert!(from.elapsed() < Duration::from_secs(10));
    }

    // half-finished 3d render files from a render that is no longer running are cleaned up,
    // and finished ones are kept
    #[test]
    fn leftovers_are_swept() {
        let (_one, _plugin) = (ONE.lock(), *PLUGIN);
        let (dead, live) = ("00000000000000aa", format!("00000000000000bb.{}.json", process::id()));
        let at = |name: &str| films().join(name);
        fs::create_dir_all(at(&format!("{dead}.mov.frames"))).unwrap();
        let names = [
            &format!("{dead}.mov"),
            &format!("{dead}.mov.part"),
            &format!("{dead}.mov.frames/1.png"),
            &format!("{dead}.999999999.json"),
            &live,
            "00000000000000bb.mov.part",
            "notes.txt",
            &format!("{dead}.depth.mkv"),
            "00000000000000cc.depth.mkv",
        ];
        names.iter().for_each(|n| fs::write(at(n), "x").unwrap());
        let left = || names.iter().map(|n| at(n).exists()).collect::<Vec<_>>();
        sweep(None);
        assert_eq!(left(), [true, false, false, false, true, true, true, true, false]);
        sweep(Some(0xbb));
        assert_eq!(left(), [true, false, false, false, false, false, true, true, false]);
        [names[0], "notes.txt", names[7]].iter().for_each(|n| drop(fs::remove_file(at(n))));
    }

    // an oddly named leftover file in the 3d cache folder is cleaned up instead of crashing
    #[test]
    fn jobs_without_a_number_are_swept() {
        let (_one, _plugin) = (ONE.lock(), *PLUGIN);
        let odd = films().join("00000000000000dd.json");
        fs::write(&odd, "x").unwrap();
        sweep(None);
        assert!(!odd.exists());
    }

    // when the 3d cache is over its size limit the renders used longest ago are deleted,
    // never one the project uses
    #[test]
    fn old_films_make_room() {
        let film = |age: u64, size: u64, used: bool| {
            let at = SystemTime::UNIX_EPOCH + Duration::from_secs(age);
            (at, size, used, PathBuf::from(age.to_string()))
        };
        let all = vec![
            film(3, 40, false),
            film(1, 40, false),
            film(0, 40, true),
            film(2, 40, false),
            film(4, 40, false),
        ];
        let gone = |room: u64| spare(all.clone(), room);
        assert_eq!(gone(200), Vec::<PathBuf>::new());
        assert_eq!(gone(199), ["1"].map(PathBuf::from));
        assert_eq!(gone(100), ["1", "2", "3"].map(PathBuf::from));
        assert_eq!(gone(0), ["1", "2", "3", "4"].map(PathBuf::from));
    }
}
