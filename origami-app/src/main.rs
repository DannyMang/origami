mod adjust;
mod agent;
#[cfg(test)]
mod basics;
mod begin;
mod carry;
mod clip;
mod comment;
mod complete;
mod copies;
mod crash;
mod detach;
mod doubt;
mod edit;
mod fade;
mod feel;
mod fold;
mod frame;
mod full;
mod graph;
mod grip;
mod input;
mod journal;
mod keys;
mod knob;
mod land;
mod later;
mod lint;
mod look;
mod loud;
mod media;
mod menu;
mod merge;
mod mix;
mod motion;
mod mouse;
mod oblong;
mod peek;
mod pen;
mod plug;
mod prefs;
mod pulse;
mod quill;
mod regain;
mod release;
mod ripple;
mod rise;
mod saves;
mod scene;
mod search;
mod settings;
mod several;
mod shelf;
mod ship;
mod site;
mod stage;
mod tracks;
mod trim;
mod tune;
mod uses;
mod view;
mod voice;
mod warn;
mod web;
mod windows;
mod words;

use gpui::{
    App, Application, Bounds, Context, FocusHandle, Keystroke, Pixels, Point, RenderImage, ScrollHandle, UniformListScrollHandle, Window,
    point, px, size,
};
use image::{Frame, RgbaImage};
use mouse::Grab;
use origami_engine::{Film, Look, Player, Preview, film, fontless, footprint, halt, near, peaks, thumb, warm};
use origami_lang::{Clip, Fx, Kind, Timeline};
use regain::{Page, carried};
use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, HashSet},
    env,
    ffi::{OsStr, c_void},
    fs, mem,
    path::{Path, PathBuf},
    process::Command,
    rc::Rc,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    task::Waker,
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

#[derive(Clone, PartialEq)]
enum Mode {
    Normal,
    Visual(f64),
    Command(String),
    Search(String),
}

const SLOW: Duration = Duration::from_millis(100);

type Shot = (i64, usize, (usize, usize));

enum Asset {
    Thumb(Arc<RenderImage>),
    Wave(Vec<f32>),
}

struct Origami {
    script: PathBuf,
    titled: PathBuf,
    lines: Vec<String>,
    mtime: Option<SystemTime>,
    tl: Arc<Timeline>,
    rev: usize,
    scans: RefCell<(u64, Rc<view::Scans>)>,
    linted: RefCell<Vec<(String, f64, Vec<lint::Issue>)>>,
    traced: RefCell<uses::Traced>,
    err: String,
    bad: u32,
    note: String,
    t: f64,
    mode: Mode,
    mouse: bool,
    scrubbing: bool,
    drag: Option<(Grab, Clip, f64, f64)>,
    base: Vec<String>,
    edging: Option<mouse::Edge>,
    sel: Option<u32>,
    lent: bool,
    many: Vec<u32>,
    mates: Vec<Clip>,
    lasso: Option<(Point<Pixels>, Point<Pixels>)>,
    rungs: Vec<(u32, f32, f32)>,
    hop: Option<(f32, f32, usize)>,
    risen: Option<rise::Lift>,
    down: bool,
    unpicked: bool,
    gap: Option<ripple::Gap>,
    follow: Option<(Option<u32>, Clip)>,
    carry: Option<(Vec<String>, Vec<usize>)>,
    tried: HashSet<(u32, u32)>,
    laid: Option<(Vec<String>, (usize, usize))>,
    stiff: (usize, HashSet<u32>),
    cuts: Vec<([(Vec<String>, Clip); 2], bool)>,
    held: Option<f64>,
    push: Option<Pixels>,
    again: bool,
    zoom: f64,
    pan: f64,
    cursor: Option<(usize, usize)>,
    anchor: Option<(usize, usize)>,
    picking: Option<Point<Pixels>>,
    press: Option<Point<Pixels>>,
    offers: (usize, Vec<complete::Offer>),
    pick: usize,
    slide: f32,
    left: f32,
    folded: Vec<String>,
    hover: Option<(usize, usize)>,
    since: Instant,
    tipped: bool,
    knobbed: Option<(usize, usize)>,
    paint: Option<adjust::Paint>,
    wiped: Option<adjust::Paint>,
    kept: Option<(usize, usize)>,
    caret: Option<(usize, usize)>,
    turning: Option<knob::Turn>,
    tint: (f64, (f32, f32, f32)),
    motion: bool,
    graph: bool,
    web: bool,
    adjust: bool,
    whole: bool,
    dials: RefCell<adjust::Dials>,
    hand: Option<adjust::Hand>,
    hush: adjust::Hold,
    seekers: adjust::Hold,
    before: Option<Arc<Timeline>>,
    roam: (f32, f32),
    open: Vec<u32>,
    tie: Option<(u32, &'static str)>,
    cord: Option<motion::Cord>,
    lift: f32,
    climb: (f32, f32),
    tracks: tracks::Tracks,
    squash: f32,
    key: Option<(u32, &'static str, usize)>,
    slip: Option<motion::Slip>,
    grip: Option<grip::Grip>,
    entry: Option<motion::Entry>,
    stage: Bounds<Pixels>,
    dense: f32,
    finding: Option<String>,
    away: bool,
    hit: usize,
    modes: [bool; 3],
    peek: Option<peek::Peek>,
    brood: peek::Brood,
    media: media::Media,
    scout: Arc<Mutex<Preview>>,
    eyeing: bool,
    seeker: Option<regex::Regex>,
    fresh: bool,
    run: Option<((usize, usize), usize, Instant)>,
    past: edit::History,
    future: edit::History,
    full: bool,
    dirty: bool,
    saved: String,
    top: f32,
    fit: usize,
    recent: Vec<PathBuf>,
    rate: f64,
    side: f32,
    dock: f32,
    pull: Option<bool>,
    menu: &'static str,
    aired: Cell<&'static str>,
    sift: (String, f32, bool),
    reel: ScrollHandle,
    rack: UniformListScrollHandle,
    pin: Point<Pixels>,
    about: usize,
    copied: Vec<(f64, String)>,
    style: Option<Result<look::Style, String>>,
    shut: &'static str,
    count: String,
    pending: Option<char>,
    marks: HashMap<char, f64>,
    layer: usize,
    query: String,
    last: String,
    help: bool,
    preview: Arc<Mutex<Preview>>,
    image: Option<Arc<RenderImage>>,
    shown: Option<Shot>,
    ready: Vec<(Shot, Option<Look>, Arc<RenderImage>)>,
    walls: Vec<(i64, (usize, usize), Option<Look>)>,
    back: bool,
    rough: bool,
    rest: Option<Instant>,
    sought: Option<(Instant, bool)>,
    fine: Option<(Shot, Instant)>,
    toil: Duration,
    halt: Arc<AtomicBool>,
    busy: bool,
    pace: f64,
    lag: i32,
    reading: bool,
    retry: Option<Instant>,
    boot: Option<(Instant, bool)>,
    clash: bool,
    agreed: Vec<String>,
    ours: Option<bool>,
    strange: bool,
    stale: Option<u32>,
    home: Option<f64>,
    known: usize,
    asked: (u64, several::Stamps),
    spent: bool,
    pages: [Vec<String>; 2],
    later: Vec<later::Act>,
    checks: usize,
    read: Option<(usize, u64, Arc<several::Stamps>)>,
    loose: Vec<((u32, u32), Vec<String>)>,
    origin: Vec<String>,
    rifts: Vec<merge::Rift>,
    rifted: usize,
    sealed: bool,
    player: Option<(Instant, f64, Option<Player>)>,
    cued: bool,
    planning: bool,
    assets: HashMap<String, Option<Asset>>,
    aged: HashMap<String, Option<Asset>>,
    stamps: HashMap<String, Option<(u64, SystemTime)>>,
    jobs: Vec<(String, String, Option<f64>)>,
    loading: usize,
    export: Option<Arc<Mutex<(String, bool)>>>,
    failed: String,
    made: Option<PathBuf>,
    crashed: bool,
    parting: bool,
    verdicts: Vec<later::Verdict>,
    spurned: usize,
    refused: Option<String>,
    ship: Option<ship::Ship>,
    doubt: Option<doubt::Doubt>,
    begin: Option<begin::Begin>,
    shelf: Option<Arc<shelf::Shelf>>,
    saves: Option<saves::Saves>,
    shelving: bool,
    take: Option<voice::Take>,
    pen: bool,
    comments: Vec<comment::Comment>,
    commenting: bool,
    writing: Option<comment::Comment>,
    recalled: Option<u32>,
    lost: Vec<u32>,
    landing: Option<(f64, bool)>,
    laden: bool,
    arrivals: ((Vec<PathBuf>, land::Part), Vec<Clip>),
    falling: Vec<(Vec<PathBuf>, land::Part)>,
    veiled: bool,
    outside: bool,
    trace: Option<Vec<(f64, f64)>>,
    oblong: Option<Vec<(f64, f64)>>,
    look: Option<Look>,
    orbit: Option<(Point<Pixels>, f64, f64)>,
    glow: Option<(Instant, usize, usize)>,
    ghost: Option<Vec<(f64, f64)>>,
    words: Option<words::Words>,
    mics: Vec<String>,
    stir: Instant,
    stirs: usize,
    lively: Instant,
    waker: Option<Waker>,
    latest: Option<release::Update>,
    plug: plug::Plug,
    prefs: prefs::Prefs,
    prior: prefs::Prefs,
    desk: Option<settings::Page>,
    deaf: bool,
    moved: feel::Moved,
    hint: feel::Tip,
    keyed: bool,
    heard: bool,
    struck: Option<Keystroke>,
    marked: String,
    focus: FocusHandle,
}

static SAVED: Mutex<(u64, String)> = Mutex::new((u64::MAX, String::new()));

type Early = (PathBuf, Option<SystemTime>, mpsc::Receiver<anyhow::Result<Timeline>>);
static EARLY: Mutex<Option<Early>> = Mutex::new(None);

fn clock(script: &Path) -> String {
    let mtime = fs::metadata(script).and_then(|m| m.modified()).ok();
    let secs = mtime.and_then(|m| m.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
    let saved = SAVED.lock().unwrap().clone();
    if saved.0 == secs / 60 {
        return saved.1;
    }
    let text = crash::reply(Command::new("/bin/date").args(["-r", &secs.to_string(), "+%H:%M"]));
    *SAVED.lock().unwrap() = (secs / 60, text.clone());
    text
}

fn shed(image: Arc<RenderImage>, cx: &mut App) {
    cx.defer(|cx| cx.drop_image(image, None));
}

fn bitmap(px: Vec<u8>, w: usize, h: usize) -> Arc<RenderImage> {
    Arc::new(RenderImage::new(vec![Frame::new(
        RgbaImage::from_raw(w as u32, h as u32, px).unwrap(),
    )]))
}

impl Origami {
    fn fps(&self) -> f64 {
        self.tl.fps.max(1) as f64
    }

    fn end(&self) -> f64 {
        (self.tl.duration - 1. / self.fps()).max(0.)
    }

    fn under(&self) -> Vec<&Clip> {
        self.tl.clips.iter().filter(|c| self.within(c)).collect()
    }

    fn akin(&self, c: &Clip, was: &Clip) -> bool {
        let (near, bare) = (|a: f64, b: f64| (a - b).abs() < 0.02, clip::between(c));
        c.kind == was.kind && c.name() == was.name() && near(bare.start, was.start) && near(bare.end, was.end)
    }

    fn like(&self, was: &Clip) -> u32 {
        let same = |c: &&Clip| c.z >= was.z && self.akin(c, was);
        let found = self.tl.clips.iter().filter(same).min_by_key(|c| c.z);
        found.map_or(was.z, |c| c.z)
    }

    fn within(&self, c: &Clip) -> bool {
        c.start <= self.t + 1e-6 && self.t + 1e-6 < c.end
    }

    fn opened(&self) -> Option<&Clip> {
        self.tl.clips.iter().find(|c| Some(c.z) == self.sel)
    }

    fn beneath(&self) -> Option<&Clip> {
        let under = self.under();
        under.get(self.layer.min(under.len().saturating_sub(1))).copied()
    }

    fn focused(&self) -> Option<&Clip> {
        let loose = !self.unpicked && self.laid.is_none();
        self.opened().or_else(|| self.beneath().filter(|_| loose))
    }

    fn snapped(&self, t: f64) -> f64 {
        (t.max(0.).min(self.end()) * self.fps() + 1e-6).round() / self.fps()
    }

    fn first(&self, t: f64) -> f64 {
        self.snapped((t * self.fps() - 1e-6).ceil() / self.fps())
    }

    fn seek(&mut self, t: f64) {
        let was = self.t;
        self.home = None;
        self.t = self.snapped(t);
        self.back = self.t < was;
        self.whole |= mem::take(&mut self.unpicked);
        if self.t != was {
            self.stray();
        }
        self.sought = (!self.scrubbing).then(|| (Instant::now(), self.t != was));
        match self.scrubbing {
            _ if self.player.is_none() => {}
            true => self.player = Some((Instant::now(), self.t, None)),
            false => self.play(),
        }
    }

    fn bare(&self) -> bool {
        self.tl.clips.is_empty() && self.err.is_empty() && !self.reading
    }

    fn borrow(&mut self) {
        self.lent |= self.sel.is_none();
    }

    fn stray(&mut self) {
        if self.lent && !self.motion && !self.web {
            self.let_go();
            if self.follow.take().is_some() {
                self.sel = None;
            }
        }
    }

    fn let_go(&mut self) {
        let held = self.motion || self.web || self.banded() || self.opened().is_some_and(|c| self.within(c));
        self.sel = self.sel.filter(|_| held);
    }

    fn play(&mut self) {
        if self.bare() {
            if self.player.take().is_none() {
                self.note = "nothing to play yet: add a clip first".into();
            }
            return;
        }
        if self.t >= self.end() {
            self.t = 0.;
        }
        (self.player, self.cued) = (Some((Instant::now(), self.t, None)), true);
    }

    fn job<T: Send + 'static>(
        cx: &mut Context<Self>,
        work: impl Future<Output = T> + Send + 'static,
        done: impl FnOnce(&mut Self, T, &mut Context<Self>) + 'static,
    ) {
        let work = cx.background_executor().spawn(work);
        cx.spawn(async move |this, cx| {
            let got = work.await;
            this.update(cx, |this, cx| done(this, got, cx))
        })
        .detach();
    }

    fn cue(&mut self, cx: &mut Context<Self>) {
        let Some(&(_, t, _)) = self.player.as_ref().filter(|_| self.cued && !self.planning && !self.scrubbing) else {
            return;
        };
        let (tl, job, rate) = (self.tl.clone(), self.tl.clone(), self.rate);
        self.planning = true;
        #[cfg(test)]
        let mute = tests::MUTE.get();
        let plan = async move {
            #[cfg(test)]
            anyhow::ensure!(!mute, "no audio device");
            Player::plan(&job, t, rate).and_then(Player::new)
        };
        Self::job(cx, plan, move |this, made, cx| {
            this.planning = false;
            let same = this.player.as_ref().is_some_and(|p| p.1 == t) && Arc::ptr_eq(&this.tl, &tl) && this.rate == rate;
            if this.cued && !this.scrubbing && same {
                let player = made.map_err(|e| this.note = e.to_string()).ok().inspect(Player::play);
                (this.player, this.cued) = (Some((Instant::now(), t, player)), false);
                cx.notify();
            }
        });
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        let read = origami_lang::load(&self.script);
        self.sealed = read.is_err() && fs::metadata(&self.script).is_ok();
        let gone = read.is_err() && !self.fresh;
        let disk: Vec<String> = read.as_deref().unwrap_or_default().lines().map(String::from).collect();
        let mine: Vec<String> = self.mine().cloned().collect();
        let seen = (!self.reading).then(|| several::stamps(&self.tl)).unwrap_or_default();
        self.asked = (several::mark(&disk), seen);
        self.pages[1].clone_from(&disk);
        let (differs, read) = (disk != mine, read.ok());
        self.dirty &= !(self.fresh && mine.is_empty());
        if differs || self.fresh {
            self.drop_drag();
            self.ours = Some(false).filter(|_| !self.fresh);
            self.strange = !self.fresh;
        }
        if let (true, Some(_), Some(shelf)) = (differs || self.fresh, &read, &self.shelf) {
            let text: String = disk.iter().flat_map(|l| [l.as_str(), "\n"]).collect();
            match self.dirty && differs {
                true => shelf.put(text, Some(shelf::DISK.into())),
                false => shelf.find(text),
            }
        }
        let held = !self.prefs.reload && differs && !self.fresh && disk != self.agreed;
        if self.dirty && !self.fresh && read.is_some() && self.prefs.merge && (self.prefs.reload || !self.rifts.is_empty()) {
            let mine = match self.rifts.is_empty() {
                true => mine,
                false => mem::take(&mut self.origin),
            };
            let base = mem::take(&mut self.agreed);
            self.reconcile(base, mine, disk);
        } else if self.dirty || gone || held {
            (self.clash, self.dirty) = (differs && (gone || self.clash || disk != self.agreed), differs);
            if read.is_some() {
                self.agreed = disk;
            }
        } else {
            self.rifts.clear();
            self.agreed.clone_from(&disk);
            if differs {
                let old = std::mem::replace(&mut self.lines, disk);
                if !self.fresh {
                    self.log(old);
                }
            }
        }
        self.hem();
        let fresh = self.fresh;
        self.fresh &= self.sealed;
        if fresh && self.prefs.fold {
            self.fold_all(true);
        }
        let ours = if self.dirty { None } else { self.ours.take() }.map(|o| (o, self.lines.clone()));
        let step = self.past.len();
        let (script, path) = (self.script.clone(), self.script.clone());
        let saved = cx.background_executor().spawn(async move { clock(&path) });
        let early = EARLY.lock().unwrap().take_if(|e| e.0 == script && e.1 == self.mtime);
        match early.as_ref().and_then(|e| e.2.try_recv().ok()) {
            Some(tl) => self.heard(tl, ours.clone(), step, cx),
            None => self.reading = true,
        }
        let job = script.clone();
        let eval = self.reading.then(|| {
            cx.background_executor().spawn(async move {
                let got = early.and_then(|e| e.2.recv().ok());
                got.unwrap_or_else(|| origami_lang::eval(&job, true, footprint))
            })
        });
        cx.spawn(async move |this, cx| {
            if let Some(eval) = eval {
                let tl = eval.await;
                this.update(cx, |this, cx| {
                    if this.script == script {
                        this.heard(tl, ours, step, cx);
                    }
                })?;
            }
            let saved = saved.await;
            this.update(cx, |this, cx| {
                if this.saved != saved {
                    this.saved = saved;
                    cx.notify();
                }
            })
        })
        .detach();
    }

    fn took(&mut self, tl: anyhow::Result<Timeline>, cx: &mut Context<Self>) {
        self.reading = false;
        let follow = self.follow.take();
        let unread = |e: &anyhow::Error| matches!(e.downcast_ref(), Some(origami_lang::Error::Unread { .. }));
        self.retry = tl.as_ref().err().filter(|e| unread(e)).map(|_| Instant::now());
        match tl {
            Ok(mut tl) => {
                if tl.preview == "auto" {
                    tl.preview.clone_from(&self.prefs.quality);
                }
                tl.proxy &= self.prefs.proxy;
                let (was, now) = (&self.tl.clips, &tl.clips);
                let led = follow.as_ref().is_some_and(|f| f.0 == self.sel);
                let strange = mem::take(&mut self.strange) && !led && self.words.is_none();
                let moved = self.carry.take().filter(|m| m.0 == self.pages[1]);
                if let Some((_, to)) = &moved {
                    let on = |z: u32| to.get(z as usize).map(|z| *z as u32);
                    self.sel = self.sel.and_then(on);
                    self.many = self.many.iter().filter_map(|z| on(*z)).collect();
                } else if strange {
                    let (old, new) = (
                        Page {
                            lines: &self.pages[0],
                            clips: was,
                        },
                        Page {
                            lines: &self.pages[1],
                            clips: now,
                        },
                    );
                    let rows = regain::rows(old.lines, new.lines);
                    let steady = regain::steady(&old, &new, &rows);
                    let undone = self.future.last().is_some();
                    let find = |z: u32| match (z as usize) < was.len() {
                        true if !steady => regain::regain(&old, &new, &rows, z),
                        false if undone => Some(z).filter(|z| (*z as usize) < now.len()),
                        _ => Some(z),
                    };
                    let held = self.sel;
                    self.many = self.many.iter().filter_map(|z| find(*z)).collect();
                    self.sel = held.and_then(|z| find(z).or(self.many.last().copied()));
                    self.unpicked |= held.is_some() && self.sel.is_none();
                }
                let same = |z: &u32| {
                    let pair = was.get(*z as usize).zip(now.get(*z as usize));
                    pair.is_some_and(|(o, n)| {
                        let len = (o.end - o.start - n.end + n.start).abs() < 1e-6;
                        len && (o.kind, &o.label, o.src_in) == (n.kind, &n.label, n.src_in)
                    })
                };
                let new = !self.many.is_empty() && self.many.iter().all(|z| *z as usize >= was.len());
                let added = new && now.len() >= was.len() + self.many.len();
                match added {
                    true => self.many = (was.len() as u32..now.len() as u32).collect(),
                    false if strange || moved.is_some() || now.len() == was.len() && self.many.iter().all(same) => {}
                    false => self.many.clear(),
                }
                (self.tl, self.rev, self.before) = (Arc::new(tl), self.rev + 1, None);
                let (mark, seen) = (self.asked.0, mem::take(&mut self.asked.1));
                self.read = Some((Arc::as_ptr(&self.tl) as usize, mark, Arc::new(seen)));
                self.pages[0] = self.pages[1].clone();
                if added {
                    self.sel = self.many.last().copied();
                    if let Some(main) = self.team().last() {
                        self.prime(main.z);
                    }
                }
                self.boot = self.boot.filter(|_| self.tl.duration > 0.);
                self.gap = None;
                self.menu = if self.menu == "clip" { "" } else { self.menu };
                self.err.clear();
                self.bad = 0;
                if let Some(gone) = origami_lang::missing().or_else(|| fontless(&self.tl.clips)) {
                    journal::log(&gone);
                    self.note = gone;
                }
                let kept = self.unpicked;
                match self.media.next.filter(|_| !self.behind()) {
                    Some(t) => {
                        self.media.next = None;
                        self.seek(self.first(t));
                        self.let_go();
                    }
                    None => {
                        let home = self.home.filter(|_| !self.behind()).map(|t| self.first(t));
                        self.seek(home.unwrap_or(self.t));
                        self.unpicked = kept;
                    }
                }
                self.sel = follow.filter(|f| f.0 == self.sel).map(|f| self.like(&f.1)).or(self.sel);
                let landed = self.landed(&self.pages[1], &self.tl);
                match landed {
                    Some(z) => {
                        self.many.clear();
                        self.single(z);
                    }
                    None => {
                        let on = |(was, spot): &(Vec<String>, _), lines: &[String]| carried(was, lines, *spot).is_some();
                        self.laid = self.laid.take().filter(|l| on(l, &self.lines) && !on(l, &self.pages[1]));
                    }
                }
                self.regrasp();
                self.trail();
                self.redraft(landed, cx);
                self.refresh(cx);
            }
            Err(e) => {
                let waited = !mem::take(&mut self.later).is_empty();
                (self.media.next, self.home) = (None, None);
                self.boot = None;
                let text = e.to_string();
                let text = text.lines().next().unwrap_or_default();
                self.bad = ["at :", "line "]
                    .iter()
                    .find_map(|k| {
                        let rest = &text[text.find(k)? + k.len()..];
                        rest[..rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len())].parse().ok()
                    })
                    .unwrap_or(0);
                let said = text.split(" (").next().unwrap_or_default().trim_start_matches("Error: ");
                self.err = said.chars().take(1000).collect();
                if self.tl.size.0 == 0 && self.err.ends_with("must end with a clip") {
                    self.frame_empty(cx);
                }
                let cut = !self.dirty && self.err.ends_with("abrupt end");
                if let Some((line, said)) = lint::unclosed(&self.lines).filter(|_| cut) {
                    (self.bad, self.err) = (line as _, said);
                }
                if let Some(why) = self.refused.as_mut().filter(|_| waited) {
                    why.clone_from(&self.err);
                }
                self.unfold((self.bad as usize).saturating_sub(1));
            }
        }
        self.watch(cx);
        cx.notify();
    }

    fn wide(&self) -> f32 {
        f32::from(self.sheet().size.width) * self.dense
    }

    fn idle(&self) -> bool {
        self.player.is_none() && !self.scrubbing
    }

    fn here(&self) -> Shot {
        let whole = Preview::size(&self.tl, self.wide() as f64, true);
        ((self.t * self.fps()).round() as i64, self.rev, whole)
    }

    fn sharp(&self) -> bool {
        self.idle() && !self.rough && self.shown == Some(self.here())
    }

    fn drawn(&self) -> Arc<Timeline> {
        self.before.as_ref().unwrap_or(&self.tl).clone()
    }

    fn nearby(&self) -> Vec<i64> {
        let ((f, _, (w, h)), last) = (self.here(), (self.end() * self.fps()).round() as i64);
        #[cfg(test)]
        let level = tests::LEVEL.get();
        #[cfg(not(test))]
        let level = origami_engine::pressure();
        let most = ((60i64 << 20) >> (2 * (level - 1))) / (w * h * 4) as i64;
        let near = (0..most.min(12)).map(|i| if i % 3 == 1 { -i / 3 - 1 } else { (2 * i + 3) / 3 });
        let way = if self.back { -1 } else { 1 };
        [0].into_iter()
            .chain(near)
            .map(|i| f + i * way)
            .filter(|i| (0..=last).contains(i))
            .collect()
    }

    fn early(&mut self, cx: &mut Context<Self>) {
        let wait = Duration::from_millis(300);
        let stepped = self.ready.len() > 1 || self.sought.is_some_and(|(since, moved)| moved && since.elapsed() < wait);
        let rested = stepped || self.rest.is_some_and(|r| r.elapsed() > wait);
        if self.busy || !rested || self.toil >= SLOW || !self.sharp() {
            return;
        }
        let (here, fps) = (self.here(), self.fps());
        let filmed = |f: i64| {
            let live = |c: &&Clip| c.kind == Kind::Model && c.start <= f as f64 / fps && (f as f64) / fps < c.end;
            self.tl
                .clips
                .iter()
                .filter(live)
                .all(|c| matches!(film(&self.tl, c), Film::Ready(_)))
        };
        let missing = |f: &i64| self.ready.iter().all(|r| r.0.0 != *f);
        let open = |f: &i64| {
            let clear = |w: i64| w * (f - here.0) <= 0 || (f - here.0).abs() < w.abs();
            self.walls.iter().filter(|w| missing(&w.0)).all(|w| clear(w.0 - here.0))
        };
        let Some(f) = self.nearby().into_iter().find(|f| missing(f) && open(f) && filmed(*f)) else {
            return;
        };
        let want = (f, here.1, here.2);
        (self.busy, self.fine) = (true, Some((want, Instant::now() - SLOW)));
        let (preview, tl, look, halt) = (self.preview.clone(), self.drawn(), self.look, self.halt.clone());
        let began = Instant::now();
        let draw = async move {
            let mut preview = preview.lock().unwrap();
            (preview.look, preview.live, preview.halt, preview.fast) = (look, false, halt, false);
            (preview.frame(&tl, f as f64 / fps, want.2), preview.rough)
        };
        Self::job(cx, draw, move |this, (px, rough), cx| {
            let (took, halted) = (began.elapsed(), this.halt.swap(false, Ordering::Relaxed));
            this.toil = if halted { took.max(this.toil) } else { took };
            if took >= SLOW {
                this.walls.push((f, want.2, look));
            }
            (this.busy, this.fine) = (false, None);
            if !halted && !rough {
                this.ready.push((want, look, bitmap(px, want.2.0, want.2.1)));
            }
            this.refresh(cx);
        });
    }

    fn swap(&mut self, image: Arc<RenderImage>, cx: &mut Context<Self>) {
        if let Some(old) = self.image.replace(image) {
            shed(old, cx);
        }
        self.rest = Some(Instant::now());
        cx.notify();
    }

    fn gauge(&self, took: Duration, (want, whole): (Shot, (usize, usize)), still: bool, rough: bool, cut: bool) -> Duration {
        let (t, (w, h)) = (want.0 as f64 / self.fps(), want.2);
        let blurs = |c: &Clip| c.start <= t && t < c.end && c.fx.iter().any(|f| matches!(f, Fx::Blur(_)));
        let more = match (rough, still) {
            (true, _) => 3.,
            (_, false) if self.tl.clips.iter().any(blurs) => 6.,
            _ => 1.,
        };
        let took = took.mul_f64((whole.0 * whole.1) as f64 / (w * h) as f64 * more);
        let full = still || want.2 == whole && !rough;
        let cold = self.shown.is_none_or(|s| s.2 != want.2 || s.0.abs_diff(want.0) > 1);
        match (cut, full, cold) {
            (false, true, true) => took / 3,
            (false, true, false) => took,
            (false, ..) if took * 2 < SLOW => took,
            _ => took.max(self.toil),
        }
    }

    fn refresh(&mut self, cx: &mut Context<Self>) -> bool {
        let (wide, idle, here, near) = (self.wide(), self.idle(), self.here(), self.nearby());
        self.ready
            .retain(|r| idle && r.1 == self.look && (r.0.1, r.0.2) == (here.1, here.2) && near.contains(&r.0.0));
        self.walls.retain(|w| (w.1, w.2) == (here.2, self.look) && near.contains(&w.0));
        let walled = self.walls.iter().any(|w| w.0 == here.0);
        let still = idle
            && (self.shown == Some(here)
                || self
                    .sought
                    .is_none_or(|(since, moved)| moved && self.toil < SLOW && !walled || since.elapsed() > Duration::from_millis(200)));
        let deep = !still && self.tl.clips.iter().any(|c| c.depth.is_some());
        let pace = if idle && self.sought.is_some_and(|s| s.1) {
            self.pace.max(0.5)
        } else {
            self.pace
        };
        let lean = (wide as f64).min(1920.).min(self.tl.size.0 as f64) * pace;
        let (w, h) = Preview::size(&self.tl, if deep { lean } else { wide as f64 }, still);
        let (whole, want) = (here.2, (here.0, here.1, (w, h)));
        if self.scrubbing && !self.busy && self.shown == Some(want) && self.rest.is_some_and(|r| r.elapsed() > Duration::from_millis(150)) {
            self.rest = None;
            let (preview, tl, t, size) = (self.preview.clone(), self.tl.clone(), want.0 as f64 / self.fps(), whole);
            cx.background_executor()
                .spawn(async move { preview.lock().unwrap().prime(&tl, t, size) })
                .detach();
        }
        if self.bare() {
            self.shown = None;
            return self.image.take().map(|old| shed(old, cx)).is_some();
        }
        if self.sharp() {
            return false;
        }
        if let Some(image) = self.ready.iter().find(|r| r.0 == here).map(|r| r.2.clone()) {
            (self.shown, self.rough) = (Some(here), false);
            self.swap(image, cx);
            return true;
        }
        if self.fine.is_some_and(|(f, at)| f != want && at.elapsed() > SLOW) {
            self.halt.store(true, Ordering::Relaxed);
        }
        if self.busy || self.shown == Some(want) && !(self.rough && still) || self.tl.duration <= 0. || wide <= 0. {
            return false;
        }
        (self.busy, self.fine) = (true, still.then(|| (want, Instant::now())));
        let (scrub, hop) = (self.tl.proxy && self.scrubbing, self.tl.proxy && idle && self.shown != Some(want));
        let (preview, tl, t, look) = (self.preview.clone(), self.drawn(), want.0 as f64 / self.fps(), self.look);
        let halt = self.halt.clone();
        let began = Instant::now();
        let draw = async move {
            let mut preview = preview.lock().unwrap();
            (preview.look, preview.live, preview.halt) = (look, !still, halt);
            preview.fast = scrub || hop && !preview.ready(&tl, t, (w, h));
            (preview.frame(&tl, t, (w, h)), preview.rough, preview.fast)
        };
        Self::job(cx, draw, move |this, (px, rough, fast), cx| {
            this.fine = None;
            let halted = this.halt.swap(false, Ordering::Relaxed);
            if !(rough && fast) {
                let took = began.elapsed();
                this.toil = this.gauge(took, (want, whole), still, rough, halted);
                if !halted && took.max(this.toil) < SLOW {
                    this.walls.retain(|w| w.0 != want.0);
                }
            }
            if halted {
                this.busy = false;
                this.refresh(cx);
                return;
            }
            let image = bitmap(px, w, h);
            if still && !rough && !fast {
                this.ready.push((want, look, image.clone()));
            }
            if this.sharp() {
                this.busy = false;
                return;
            }
            this.swap(image, cx);
            this.boot = this.boot.filter(|_| want.1 != this.rev);
            if this.shown.is_none_or(|s| s.1 != want.1) {
                let tl = this.tl.clone();
                cx.background_executor().spawn(async move { warm(&tl, 0.) }).detach();
            }
            let settled = deep && this.shown.is_some_and(|s| s.2 == want.2);
            (this.busy, this.shown, this.rough) = (false, (this.look == look).then_some(want), rough);
            let frames = began.elapsed().as_secs_f64() * this.fps();
            this.lag = match (settled, frames > 1., frames < 0.4) {
                (true, true, _) => this.lag.max(0) + 1,
                (true, _, true) => this.lag.min(0) - 1,
                _ => 0,
            };
            if this.lag >= 2 || this.lag <= -12 || settled && frames > 2. {
                let step = if frames > 1. { frames.sqrt().recip().max(0.5) } else { 1.25 };
                (this.pace, this.lag) = ((this.pace * step).clamp(0.125, 1.), 0);
            }
            this.refresh(cx);
        });
        true
    }

    fn asset(&mut self, key: String, path: &str, t: Option<f64>) -> Option<&Asset> {
        if !self.assets.contains_key(&key) {
            let kept = self.aged.remove(&key);
            if kept.is_none() {
                self.jobs.push((key.clone(), path.into(), t));
            }
            self.assets.insert(key.clone(), kept.flatten());
        }
        self.assets[&key].as_ref()
    }

    fn watch(&mut self, cx: &mut Context<Self>) {
        self.reseat(cx);
        self.retrack(cx);
        let (tl, mut seen) = (self.tl.clone(), HashSet::new());
        let media = tl
            .clips
            .iter()
            .filter(|c| matches!(c.kind, Kind::Video | Kind::Sound | Kind::Image | Kind::Model))
            .flat_map(|c| [&c.src, &c.light]);
        let looks = tl
            .clips
            .iter()
            .flat_map(|c| &c.grade)
            .flat_map(|g| g.input_lut.iter().chain(g.look.iter().map(|l| &l.0)));
        for src in media.chain(looks).filter(|s| seen.insert(*s)) {
            let now = fs::metadata(src).and_then(|m| Ok((m.len(), m.modified()?))).ok();
            if self.stamps.insert(src.clone(), now).is_some_and(|was| was != now) {
                for assets in [&mut self.assets, &mut self.aged] {
                    assets.retain(|k, _| !k.starts_with(src));
                }
                self.rev += 1;
                self.mtime = self.mtime.filter(|_| self.dirty);
            }
        }
        let mtime = fs::metadata(&self.script).and_then(|m| m.modified()).ok();
        let again = self.retry.is_some_and(|r| r.elapsed() > Duration::from_secs(1));
        if (mtime != self.mtime || again) && !self.reading {
            (self.mtime, self.retry) = (mtime, None);
            self.load(cx);
        } else if !self.reading && self.drag.is_none() && self.checks == 0 {
            let step = (self.lines == self.pages[0]).then(|| self.past.len());
            self.tracks.keep(&self.tl.clips, self.tl.fps.max(1) as f64, self.rev, step);
        }
    }

    pub fn posed(&self) -> bool {
        self.begin.is_some() || self.doubt.is_some() || self.ship.is_some()
    }

    pub fn usher(&mut self) -> bool {
        let free = !self.posed();
        if free {
            self.menu = "";
        }
        free
    }

    fn tick(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.keyed = false;
        if self.full && self.posed() {
            self.fullscreen();
            cx.notify();
        }
        let arrived = menu::ARRIVED.lock().unwrap().is_some() && windows::ahead(window, cx);
        if let Some(path) = arrived.then(|| menu::ARRIVED.lock().unwrap().take()).flatten() {
            self.switch(path, window, cx);
        }
        if mem::replace(&mut self.laden, cx.has_active_drag()) != self.laden {
            cx.notify();
        }
        self.watch(cx);
        #[cfg(not(test))]
        if agent::asked() && windows::ahead(window, cx) {
            self.answer(cx);
        }
        self.poll(cx);
        self.stow(cx);
        crash::mind(
            crash::UNSAVED.lock().unwrap().entry(cx.entity_id()).or_default(),
            self.dirty.then(|| (self.script.clone(), self.text())),
        );
        if self.glow.is_some() && self.lit().is_none() {
            self.glow = None;
            cx.notify();
        }
        if self.creep(window) || self.dwell() || self.hint.due() || self.lit().is_some() {
            cx.notify();
        }
        self.repile(cx);
        self.brew(cx);
        self.gaze(cx);
        if !(window.is_window_active() || self.busy || self.rough || self.player.is_some())
            && let Ok(mut preview) = self.preview.try_lock()
        {
            preview.idle();
        } else if !(self.busy || self.scrubbing || self.player.is_some())
            && self.rest.is_some_and(|r| r.elapsed() > Duration::from_secs(10))
            && let Ok(mut preview) = self.preview.try_lock()
        {
            preview.close(&self.tl, self.t);
        }
        if self.push.is_some() {
            self.again = true;
            cx.notify();
        }
        let wait = self.boot.is_some_and(|b| !b.1 && b.0.elapsed() > Duration::from_millis(100));
        self.boot = self.boot.map(|b| (b.0, b.1 || wait));
        self.heed();
        if wait || self.take.is_some() || self.full && (2.0..2.1).contains(&self.stir.elapsed().as_secs_f32()) {
            cx.notify();
        }
        let was = (self.t, self.player.is_some());
        if let Some((since, t0, player)) = self.player.as_ref().filter(|_| !self.scrubbing && !self.cued) {
            let t = player.as_ref().map_or(t0 + since.elapsed().as_secs_f64() * self.rate, Player::time);
            let mark = |m| self.marks.get(&m).copied();
            let (a, b) = mark('a')
                .zip(mark('b'))
                .filter(|_| self.prefs.looping)
                .unwrap_or((0., self.tl.duration));
            let done = player.as_ref().is_some_and(Player::done);
            if t < b && !done {
                self.t = (t * self.fps()).round() / self.fps();
                self.sync(t);
            } else if done && t == *t0 {
                let gone = self
                    .tl
                    .clips
                    .iter()
                    .find(|c| matches!(c.kind, Kind::Video | Kind::Sound) && !Path::new(&c.src).is_file());
                self.note = gone.map_or("the sound could not be read, so playback stopped".into(), |c| {
                    format!("line {}: {} is missing, so playback stopped", c.line, c.name())
                });
                self.player = None;
            } else if self.prefs.looping {
                self.t = a;
                self.play();
            } else {
                self.player = None;
                self.t = self.end();
            }
        }
        if self.t != was.0 {
            self.stray();
        }
        self.cue(cx);
        self.films(cx);
        if self.assets.len() > 500 {
            for (key, asset) in mem::replace(&mut self.aged, mem::take(&mut self.assets)) {
                match asset {
                    Some(Asset::Thumb(image)) => cx.drop_image(image, Some(window)),
                    Some(wave) => drop(self.assets.insert(key, Some(wave))),
                    None => {}
                }
            }
        }
        if let Some(job) = self.export.clone() {
            let (note, done) = mem::take(&mut *job.lock().unwrap());
            if done && !note.starts_with("exported ") {
                (self.failed, self.note, self.made) = (note, String::new(), None);
                cx.notify();
            } else if !note.is_empty() {
                self.note = note;
                cx.notify();
            }
            self.export = self.export.take().filter(|_| !done);
        }
        if !self.refresh(cx) && was != (self.t, self.player.is_some()) {
            cx.notify();
        }
        match window.is_window_active() {
            true => self.early(cx),
            false => self.ready.clear(),
        }
        self.fill(cx);
    }

    fn fill(&mut self, cx: &mut Context<Self>) {
        while self.boot.is_none()
            && self.loading < 4
            && let Some(i) = self.jobs.iter().rposition(|j| j.2.is_some()).or(self.jobs.len().checked_sub(1))
        {
            let (key, path, t) = self.jobs.remove(i);
            let native = self.tl.clips.iter().any(|c| c.native && c.src == path);
            let (w, h) = if key.ends_with("@tile") { (352, 200) } else { (176, 100) };
            self.loading += 1;
            let load = async move {
                match t {
                    Some(t) => thumb(&path, t, w, h, native).map(|px| Asset::Thumb(bitmap(px, w, h))),
                    None => Some(Asset::Wave(peaks(&path))),
                }
            };
            Self::job(cx, load, move |this, asset, cx| {
                this.assets.insert(key, asset);
                this.loading -= 1;
                this.fill(cx);
                cx.notify();
            });
        }
    }
}

fn fresh(focus: FocusHandle, recent: Vec<PathBuf>) -> Origami {
    Origami {
        script: PathBuf::new(),
        titled: PathBuf::new(),
        lines: vec![],
        mtime: None,
        tl: Arc::default(),
        rev: 0,
        scans: RefCell::default(),
        linted: RefCell::default(),
        traced: RefCell::default(),
        err: String::new(),
        bad: 0,
        note: String::new(),
        t: 0.,
        mode: Mode::Normal,
        mouse: true,
        scrubbing: false,
        drag: None,
        base: vec![],
        edging: None,
        sel: None,
        lent: false,
        many: vec![],
        mates: vec![],
        lasso: None,
        rungs: vec![],
        hop: None,
        risen: None,
        down: false,
        unpicked: false,
        gap: None,
        follow: None,
        carry: None,
        tried: HashSet::new(),
        laid: None,
        stiff: (usize::MAX, HashSet::new()),
        cuts: vec![],
        held: None,
        push: None,
        again: false,
        zoom: 1.,
        pan: 0.,
        cursor: None,
        anchor: None,
        picking: None,
        press: None,
        offers: (0, vec![]),
        pick: 0,
        slide: 0.,
        left: 0.,
        folded: vec![],
        hover: None,
        since: Instant::now(),
        tipped: false,
        knobbed: None,
        paint: None,
        wiped: None,
        kept: None,
        caret: None,
        turning: None,
        tint: Default::default(),
        motion: false,
        graph: false,
        web: false,
        adjust: false,
        whole: false,
        dials: RefCell::default(),
        hand: None,
        hush: None,
        seekers: None,
        before: None,
        roam: (0., 0.),
        open: vec![],
        tie: None,
        cord: None,
        lift: 0.,
        climb: (0., 0.),
        tracks: Default::default(),
        squash: 1.,
        key: None,
        slip: None,
        grip: None,
        entry: None,
        stage: Bounds::default(),
        dense: 1.,
        finding: None,
        away: false,
        hit: 0,
        modes: [false; 3],
        peek: None,
        brood: Default::default(),
        media: Default::default(),
        scout: Arc::default(),
        eyeing: false,
        seeker: None,
        fresh: false,
        run: None,
        past: Default::default(),
        future: Default::default(),
        full: false,
        dirty: false,
        saved: String::new(),
        top: 0.,
        fit: 24,
        recent,
        rate: 1.,
        side: 520.,
        dock: 214.,
        pull: None,
        menu: "",
        aired: Cell::default(),
        sift: Default::default(),
        reel: ScrollHandle::new(),
        rack: UniformListScrollHandle::new(),
        pin: Point::default(),
        about: 0,
        copied: vec![],
        style: None,
        shut: "",
        count: String::new(),
        pending: None,
        marks: HashMap::new(),
        layer: 0,
        query: String::new(),
        last: String::new(),
        help: false,
        preview: Arc::default(),
        image: None,
        shown: None,
        ready: vec![],
        walls: vec![],
        back: false,
        rough: false,
        rest: None,
        sought: None,
        toil: Duration::ZERO,
        fine: None,
        halt: Arc::default(),
        busy: false,
        pace: 1.,
        lag: 0,
        reading: false,
        retry: None,
        boot: None,
        clash: false,
        agreed: vec![],
        ours: None,
        strange: false,
        stale: None,
        home: None,
        known: 0,
        asked: Default::default(),
        spent: false,
        pages: Default::default(),
        later: vec![],
        checks: 0,
        read: None,
        loose: vec![],
        origin: vec![],
        rifts: vec![],
        rifted: 0,
        sealed: false,
        player: None,
        cued: false,
        planning: false,
        assets: HashMap::new(),
        aged: HashMap::new(),
        stamps: HashMap::new(),
        jobs: vec![],
        loading: 0,
        export: None,
        failed: String::new(),
        made: None,
        crashed: false,
        parting: false,
        verdicts: vec![],
        spurned: 0,
        refused: None,
        ship: None,
        doubt: None,
        begin: None,
        shelf: None,
        saves: None,
        shelving: false,
        take: None,
        pen: false,
        comments: vec![],
        commenting: false,
        writing: None,
        recalled: None,
        lost: vec![],
        landing: None,
        laden: false,
        arrivals: Default::default(),
        falling: vec![],
        veiled: false,
        outside: false,
        trace: None,
        oblong: None,
        look: None,
        orbit: None,
        glow: None,
        ghost: None,
        words: None,
        mics: vec![],
        stir: Instant::now(),
        stirs: 0,
        lively: Instant::now(),
        waker: None,
        latest: None,
        plug: plug::Plug::default(),
        prefs: Default::default(),
        prior: Default::default(),
        desk: None,
        deaf: false,
        moved: None,
        keyed: false,
        hint: Default::default(),
        heard: false,
        struck: None,
        marked: String::new(),
        focus,
    }
}

unsafe extern "C" {
    fn MTLCreateSystemDefaultDevice() -> *mut c_void;
}

fn tool<'a>(mut args: impl Iterator<Item = &'a OsStr>) -> bool {
    args.next()
        .is_some_and(|a| Path::new(a).file_name().is_some_and(|n| n == "origami"))
        || args.next().is_some_and(|a| ["ir", "render", "frame"].iter().any(|v| a == *v))
}

fn main() {
    if tool(env::args_os().collect::<Vec<_>>().iter().map(|a| a.as_os_str())) {
        if let Err(e) = origami_engine::cli() {
            eprintln!("Error: {e:?}");
            std::process::exit(1);
        }
        return;
    }
    crash::guard();
    let prefs = prefs::Prefs::load();
    if !prefs.ffmpeg.is_empty() {
        origami_lang::prefer(PathBuf::from(&prefs.ffmpeg));
    }
    prefs.apply();
    origami_lang::serve(footprint);
    thread::spawn(|| unsafe {
        MTLCreateSystemDefaultDevice();
    });
    let Ok(script) = env::args_os().nth(1).map(fs::canonicalize).transpose() else {
        return eprintln!("usage: origami-app [script.js]");
    };
    if let Some((path, Err(e))) = script.as_ref().map(|s| (s, origami_lang::load(s))) {
        return eprintln!("{} was not opened: {e}", path.display());
    }
    let script = script.unwrap_or_default();
    if !script.as_os_str().is_empty() {
        let ((tell, heard), job) = (mpsc::channel(), script.clone());
        *EARLY.lock().unwrap() = Some((script.clone(), fs::metadata(&script).and_then(|m| m.modified()).ok(), heard));
        thread::spawn(move || {
            let tl = origami_lang::eval(&job, true, footprint);
            let first = tl.as_ref().ok().cloned();
            drop(tell.send(tl));
            first.inspect(|tl| near(tl, 0.));
        });
    }
    thread::spawn(Player::warm);
    thread::spawn(complete::warm);
    agent::serve(prefs.port);
    let app = Application::new();
    app.on_open_urls(|urls| {
        if let Some(path) = urls.iter().filter_map(|u| menu::local(u)).next_back() {
            *menu::ARRIVED.lock().unwrap() = Some(path);
        }
    });
    app.run(move |cx: &mut App| {
        let _ = cx.text_system().add_fonts(view::faces());
        menu::install(cx);
        menu::bind(cx, &prefs);
        let (wide, tall) = if prefs.layout { prefs.window } else { (1512., 900.) };
        let room = size(px(wide.max(680.)), px(tall.max(330.)));
        let spot = prefs.spot.filter(|_| prefs.layout).map(|(x, y)| point(px(x), px(y)));
        let spot = spot.filter(|at| cx.displays().iter().any(|d| d.bounds().contains(at)));
        let fit = cx
            .primary_display()
            .map_or(room, |d| room.min(&d.bounds().size.map(|side| side - px(1.))));
        let frame = spot.map_or_else(|| Bounds::centered(None, fit, cx), |at| Bounds::new(at, room));
        windows::closing(cx);
        cx.on_app_quit(|_| {
            halt();
            async {}
        })
        .detach();
        if let Err(e) = windows::raise(cx, prefs, frame, script, true) {
            journal::log(&format!("the window could not be opened: {e}"));
            eprintln!("Origami could not open its window: {e}");
            halt();
            std::process::exit(1);
        }
        cx.activate(true);
    });
}

#[cfg(test)]
pub mod tests {
    use crate::Origami;
    use gpui::{Context, Entity, TestAppContext, VisualTestContext};
    use origami_lang::{ffmpeg, status};
    use std::{
        cell::Cell,
        env, fs,
        path::{Path, PathBuf},
        process::Command,
        sync::{Arc, RwLock},
        thread,
        time::Duration,
    };

    unsafe extern "C" {
        fn clock_gettime(clock: i32, at: *mut [i64; 2]) -> i32;
    }

    thread_local!(pub static MUTE: Cell<bool> = const { Cell::new(false) });
    thread_local!(pub static LEVEL: Cell<u32> = const { Cell::new(1) });

    pub const WHITE: &str = "stack(\n  cat(\n    color(\"ffffff\").for(5),\n  ),\n)\n";

    pub static ALONE: RwLock<()> = RwLock::new(());

    pub fn spent() -> f32 {
        let mut at = [0; 2];
        unsafe { clock_gettime(16, &mut at) };
        at[0] as f32 + at[1] as f32 / 1e9
    }

    pub fn scratch(name: &str) -> PathBuf {
        let dir = env::temp_dir().join(format!("origami-{name}-test"));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    pub fn film(out: &Path, src: &str, more: &[&str]) {
        let made = status(ffmpeg().args(["-v", "error", "-y", "-f", "lavfi", "-i", src]).args(more).arg(out));
        assert!(made.unwrap().success());
    }

    pub(crate) fn shown<'a>(
        cx: &'a mut TestAppContext,
        focused: bool,
        set: impl FnOnce(&mut Origami, &mut Context<Origami>),
    ) -> (Entity<Origami>, &'a mut VisualTestContext) {
        cx.add_window_view(|window, cx| {
            let mut app = crate::fresh(cx.focus_handle(), vec![]);
            set(&mut app, cx);
            if focused {
                window.focus(&app.focus);
            }
            app
        })
    }

    pub(crate) fn window<'a>(cx: &'a mut TestAppContext, name: &str, src: &str) -> (Entity<Origami>, &'a mut VisualTestContext) {
        let path = env::temp_dir().join(format!("origami-{name}-test.js"));
        fs::write(&path, src).unwrap();
        let tl = origami_lang::eval(&path, false, origami_engine::footprint).unwrap();
        shown(cx, false, |app, _| {
            (app.script, app.lines, app.tl) = (path, src.lines().map(String::from).collect(), Arc::new(tl))
        })
    }

    pub(crate) fn settle(view: &Entity<Origami>, cx: &mut VisualTestContext) {
        cx.run_until_parked();
        view.update(cx, |o, cx| o.watch(cx));
        cx.run_until_parked();
    }

    fn readers(media: &Path) -> usize {
        let found = Command::new("/usr/bin/pgrep").arg("-f").arg(media).output().unwrap();
        found.stdout.iter().filter(|b| **b == b'\n').count()
    }

    fn tick(view: &Entity<Origami>, cx: &mut VisualTestContext) {
        view.update_in(cx, |o, window, cx| o.tick(window, cx));
        cx.run_until_parked();
        thread::sleep(Duration::from_millis(200));
    }

    // when another app is in front and nothing is playing, the hidden video reader shuts down,
    // and while origami is in front it keeps running
    #[gpui::test]
    fn decoders_stop_in_the_background(cx: &mut TestAppContext) {
        let media = env::temp_dir().join("origami-away-test.mp4");
        film(&media, "color=red:s=640x360:r=30:d=2", &[]);
        let (view, cx) = window(cx, "away", "stack(video(\"origami-away-test.mp4\"))");
        view.update_in(cx, |_, window, _| window.activate_window());
        cx.run_until_parked();
        tick(&view, cx);
        tick(&view, cx);
        assert_eq!(readers(&media), 1);
        cx.deactivate_window();
        tick(&view, cx);
        let gone = |_| {
            thread::sleep(Duration::from_millis(10));
            readers(&media) == 0
        };
        assert!((0..500).any(gone));
    }

    // playing a video moves the playhead; if its file was deleted, play stops in place and names the missing file,
    // and a file renamed while it plays keeps playing
    #[gpui::test]
    fn lost_files_stop_playback_in_place(cx: &mut TestAppContext) {
        let media = env::temp_dir().join("origami-lost-test.mp4");
        let make = || {
            film(
                &media,
                "color=red:s=64x36:r=30:d=30",
                &["-f", "lavfi", "-i", "anullsrc", "-t", "30"],
            )
        };
        make();
        let (view, cx) = window(cx, "lost", "stack(video(\"origami-lost-test.mp4\"))");
        let tick = |cx: &mut VisualTestContext| {
            view.update_in(cx, |o, window, cx| o.tick(window, cx));
            cx.run_until_parked();
        };
        let played = |cx: &mut VisualTestContext| {
            tick(cx);
            tick(cx);
            thread::sleep(Duration::from_millis(400));
            tick(cx);
            view.update(cx, |o, _| (o.t, o.player.is_some(), std::mem::take(&mut o.note)))
        };
        let lost = "line 1: origami-lost-test is missing, so playback stopped".to_string();
        tick(cx);
        fs::remove_file(&media).unwrap();
        tick(cx);
        view.update(cx, |o, _| o.toggle());
        assert_eq!(played(cx), (0., false, lost.clone()));
        make();
        tick(cx);
        view.update(cx, |o, _| o.toggle());
        let (t, playing, _) = played(cx);
        assert!(t > 0. && playing);
        fs::rename(&media, media.with_extension("moved")).unwrap();
        let (later, still, note) = played(cx);
        assert!(later > t && still, "{t} {later} {still} {note}");
        view.update(cx, |o, _| o.seek(1.));
        assert_eq!(played(cx), (1., false, lost));
    }

    // after ten seconds paused, videos that ended before the playhead stop being read,
    // and the one under the playhead stays ready
    #[gpui::test]
    fn paused_decoders_stop_behind_the_playhead(cx: &mut TestAppContext) {
        let dir = scratch("rest");
        let (a, b) = (dir.join("a.mp4"), dir.join("b.mp4"));
        for f in [&a, &b] {
            film(f, "color=red:s=640x360:r=30:d=2", &[]);
        }
        let src = format!("cat(video(\"{}\"), video(\"{}\"))", a.display(), b.display());
        let (view, cx) = window(cx, "rest", &src);
        view.update_in(cx, |_, window, _| window.activate_window());
        cx.run_until_parked();
        tick(&view, cx);
        view.update(cx, |o, _| o.seek(3.));
        tick(&view, cx);
        tick(&view, cx);
        assert_eq!((readers(&a), readers(&b)), (1, 1));
        view.update(cx, |o, _| o.rest = o.rest.map(|r| r - Duration::from_secs(11)));
        tick(&view, cx);
        let gone = |_| {
            thread::sleep(Duration::from_millis(10));
            readers(&a) == 0
        };
        assert!((0..500).any(gone));
        assert_eq!(readers(&b), 1);
    }

    // the program runs as the command-line tool when started as origami or with a tool command,
    // and as the desktop app otherwise
    #[test]
    fn named() {
        let tool = |args: &[&str]| crate::tool(args.iter().map(|a| a.as_ref()));
        assert!(tool(&["origami"]));
        assert!(tool(&["/Applications/Origami.app/Contents/MacOS/origami", "edit.js"]));
        assert!(tool(&["origami-app", "render", "edit.js", "out.mp4"]));
        assert!(tool(&["/Applications/Origami.app/Contents/MacOS/origami-app", "frame"]));
        assert!(tool(&["Origami", "ir", "edit.js"]));
        assert!(!tool(&["origami-app"]));
        assert!(!tool(&["/origami/origami-app", "edit.js"]));
        assert!(!tool(&["Origami", "edit.js", "render"]));
        assert!(!tool(&["origami-app", "render.js"]));
        assert!(!tool(&[]));
        assert!(!tool(&[""]));
    }
}
