use crate::{
    Asset, Origami,
    crash::home,
    feel::{ENTER, SLIDE, calm, enter, out},
    land::{Carry, Chip, kind},
    later::Act,
    peek::{Facts, Hold},
    saves::civil,
    scene::stroke,
    shelf::zone,
    ship::button,
    view::{BAR, BG, BLUE, BORDER, DIM, RED, TEXT},
};
use gpui::{
    Animation, AnimationExt, AnyElement, App, Bounds, ClickEvent, Context, Div, DragMoveEvent, ExternalPaths, FontWeight, MouseButton,
    MouseDownEvent, ObjectFit, PathPromptOptions, Pixels, Point, Rgba, ScrollStrategy, SharedString, Stateful, StyledImage,
    UniformListScrollHandle, Window, canvas, div, ease_in_out, img, point, prelude::*, px, relative, rgb, rgba, uniform_list,
};
use origami_lang::{Used, ffprobe, literal, output};
use std::{
    collections::{BTreeMap, VecDeque},
    fs::{self, File},
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const VIEWS: [&str; 3] = ["Compact", "Detailed", "Gallery"];
const DEEP: usize = 5;
const MOST: usize = 20_000;
const EDGE: u64 = 1 << 20;
const PART: &str = ".origami-import";
const TAKEN: &str = "the project folder already has a file with this name";
const REST: Duration = Duration::from_millis(500);
const FLY: Duration = Duration::from_millis(500);
const CARDS: usize = 5;

#[derive(Clone, PartialEq)]
pub struct Item {
    pub path: PathBuf,
    name: String,
    size: u64,
    at: SystemTime,
    place: String,
    long: Option<String>,
}

#[derive(Clone)]
struct Load {
    script: PathBuf,
    from: PathBuf,
    item: Item,
}

type Vetted = (Result<Option<Item>, String>, PathBuf);

struct Flight {
    since: Instant,
    at: Point<Pixels>,
    files: Vec<(PathBuf, PathBuf)>,
}

#[derive(Default)]
pub struct Media {
    pub open: bool,
    items: Option<Vec<Item>>,
    seen: Option<Instant>,
    busy: bool,
    taking: Option<(usize, usize)>,
    note: String,
    aim: Option<PathBuf>,
    coming: VecDeque<Load>,
    got: u64,
    came: Option<(PathBuf, Instant)>,
    over: Option<Point<Pixels>>,
    rest: Option<Instant>,
    flight: Option<Flight>,
    rows: UniformListScrollHandle,
    pub held: bool,
    picked: Option<PathBuf>,
    pub adding: bool,
    pub next: Option<f64>,
}

pub fn size(bytes: u64) -> String {
    match bytes as f64 / (1 << 20) as f64 {
        mb if mb < 1. => format!("{} KB", bytes.div_ceil(1024)),
        mb if mb < 1000. => format!("{mb:.0} MB"),
        mb => format!("{:.1} GB", mb / 1024.),
    }
}

fn count(n: usize) -> String {
    format!("{n} asset{}", if n == 1 { "" } else { "s" })
}

fn sight(path: &Path) -> bool {
    matches!(kind(path), Some("video" | "image"))
}

fn stream(path: &Path) -> bool {
    let ext = path.extension().unwrap_or_default();
    if !["ts", "mts"].iter().any(|e| ext.eq_ignore_ascii_case(e)) {
        return true;
    }
    let mut head = [0; 5];
    let read = File::open(path).and_then(|mut f| f.read_exact(&mut head));
    read.is_ok() && (head[0] == 0x47 || head[4] == 0x47)
}

fn item(path: PathBuf, name: String, away: bool) -> Option<Item> {
    let meta = fs::metadata(&path).ok().filter(|m| m.is_file() && kind(&path).is_some())?;
    let at = meta.modified().unwrap_or(UNIX_EPOCH);
    let t = at.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let (day, month) = civil((t as i64 + zone(t)).div_euclid(86_400));
    let dir = path.parent().unwrap_or(&path);
    let place = match (away, dir.strip_prefix(home())) {
        (false, _) => format!("{month} {day}"),
        (true, Ok(rest)) => Path::new("~").join(rest).to_string_lossy().into(),
        (true, Err(_)) => dir.to_string_lossy().into(),
    };
    stream(&path).then_some(Item {
        path,
        name,
        size: meta.len(),
        at,
        place,
        long: None,
    })
}

fn gather(dir: &Path, used: &[Used]) -> Vec<Item> {
    let root = fs::canonicalize(dir).unwrap_or(dir.into());
    let (mut found, mut left) = (BTreeMap::new(), MOST);
    let mut dirs = VecDeque::from([(root.clone(), 0)]);
    let deep = if home().starts_with(&root) { 0 } else { DEEP };
    while let Some((at, depth)) = dirs.pop_front() {
        for entry in fs::read_dir(&at).into_iter().flatten().flatten() {
            let (path, name) = (entry.path(), entry.file_name());
            if left == 0 {
                break;
            }
            left -= 1;
            if name.to_string_lossy().starts_with('.') || name == "node_modules" {
                continue;
            }
            match entry.file_type() {
                Ok(t) if t.is_dir() && depth < deep => dirs.push_back((path, depth + 1)),
                Ok(t) if !t.is_dir() => {
                    let rel = path.strip_prefix(&root).unwrap_or(&path);
                    if let Some(item) = item(dir.join(rel), rel.to_string_lossy().into(), false) {
                        found.insert(fs::canonicalize(&path).unwrap_or(path), item);
                    }
                }
                _ => {}
            }
        }
    }
    for (_, path, _) in used {
        let whole = fs::canonicalize(path).unwrap_or(path.clone());
        if found.contains_key(&whole) {
            continue;
        }
        let made = match whole.strip_prefix(&root) {
            Ok(rel) => item(dir.join(rel), rel.to_string_lossy().into(), false),
            Err(_) => item(path.clone(), path.file_name().unwrap_or_default().to_string_lossy().into(), true),
        };
        if let Some(made) = made {
            found.insert(whole, made);
        }
    }
    let mut items: Vec<Item> = found.into_values().collect();
    order(&mut items);
    items
}

fn order(items: &mut [Item]) {
    items.sort_by_cached_key(|i| (i.name.to_lowercase(), i.path.clone()));
}

fn length(path: &Path) -> String {
    if !matches!(kind(path), Some("video" | "sound")) {
        return String::new();
    }
    let name = path.to_string_lossy();
    let mut cmd = ffprobe();
    cmd.args(["-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0"]);
    let said = output(cmd.args(literal(&name)).arg(path)).map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string());
    let secs = said.ok().and_then(|s| s.parse::<f64>().ok()).filter(|s| *s > 0.1);
    secs.map_or(String::new(), |s| {
        let s = s.round() as u64;
        format!("{}:{:02}", s / 60, s % 60)
    })
}

fn missed(file: &Path, why: impl std::fmt::Display) -> String {
    format!("{} not imported: {why}", file.file_name().unwrap_or_default().to_string_lossy())
}

fn part(to: &Path) -> PathBuf {
    to.with_file_name(format!(".{}{PART}", to.file_name().unwrap_or_default().to_string_lossy()))
}

fn twin(a: &Path, b: &Path) -> bool {
    let facts = |p: &Path| fs::metadata(p).ok().map(|m| (m.is_file(), m.len(), m.modified().ok()));
    let ends = |p: &Path| {
        let (mut file, mut said) = (File::open(p)?, vec![]);
        file.by_ref().take(EDGE).read_to_end(&mut said)?;
        let left = file.metadata()?.len().saturating_sub(EDGE).max(EDGE);
        file.seek(SeekFrom::Start(left))?;
        file.take(EDGE).read_to_end(&mut said)?;
        Ok::<_, std::io::Error>(said)
    };
    let same = a.file_name() == b.file_name() && facts(a).is_some_and(|f| f.0 && facts(b) == Some(f));
    same && matches!((ends(a), ends(b)), (Ok(a), Ok(b)) if a == b)
}

fn vet(file: &Path, dir: &Path) -> Result<Option<Item>, String> {
    fs::metadata(file).map_err(|e| missed(file, e))?;
    let name = file.file_name().unwrap_or_default().to_string_lossy().to_string();
    let to = dir.join(&name);
    let found = item(file.into(), name, false).ok_or_else(|| missed(file, "not a video, sound, picture or .srt"))?;
    let whole = |p: &Path| fs::canonicalize(p).unwrap_or(p.into());
    if whole(file).starts_with(whole(dir)) || twin(file, &to) {
        return Ok(None);
    }
    if to.symlink_metadata().is_ok() {
        return Err(missed(file, TAKEN));
    }
    Ok(Some(Item { path: to, ..found }))
}

fn bring(file: &Path, dir: &Path) -> Result<(), String> {
    let Some(Item { path: to, .. }) = vet(file, dir)? else {
        return Ok(());
    };
    let part = part(&to);
    let copy = || {
        fs::copy(file, &part)?;
        if let Ok(at) = fs::metadata(file).and_then(|m| m.modified()) {
            let _ = File::open(&part).and_then(|f| f.set_modified(at));
        }
        fs::rename(&part, &to)
    };
    copy().map_err(|e| {
        let _ = fs::remove_file(&part);
        missed(file, e)
    })
}

fn sweep(dir: &Path) {
    let cut = |e: &fs::DirEntry| e.file_name().to_string_lossy().ends_with(PART);
    for left in fs::read_dir(dir).into_iter().flatten().flatten().filter(cut) {
        let _ = fs::remove_file(left.path());
    }
}

fn fill(part: f32) -> Div {
    div()
        .absolute()
        .top_0()
        .bottom_0()
        .left_0()
        .w(relative(part))
        .bg(rgba(BLUE << 8 | 0x2e))
}

fn tray() -> Div {
    let draw = |b: Bounds<Pixels>, _, window: &mut Window, _: &mut App| {
        for line in [
            &[(20., 6.), (20., 25.)][..],
            &[(12.5, 18.), (20., 25.5), (27.5, 18.)],
            &[(7., 27.), (7., 33.), (33., 33.), (33., 27.)],
        ] {
            let spots: Vec<_> = line.iter().map(|(x, y)| b.origin + point(px(*x), px(*y))).collect();
            stroke(window, 2.2, rgb(BLUE), |path| path.add_polygon(&spots, false));
        }
    };
    div().size(px(40.)).child(canvas(|_, _, _| (), draw).size_full())
}

impl Origami {
    pub fn pile(&mut self, cx: &mut Context<Self>) {
        self.lull();
        self.blink(cx);
        (self.finding, self.seeker, self.away, self.saves, self.hover) = (None, None, false, None, None);
        (self.media.open, self.media.seen, self.media.held, self.adjust) = (true, None, false, false);
        self.untuck();
        self.repile(cx);
    }

    fn attend(&mut self, cx: &mut Context<Self>) {
        let m = &mut self.media;
        if !cx.has_active_drag() && (m.over.take().is_some() | m.rest.take().is_some()) {
            cx.notify();
        }
        if m.flight.as_ref().is_some_and(|f| f.since.elapsed() > FLY * 2) {
            m.flight = None;
        }
        let got = m
            .coming
            .front()
            .and_then(|l| fs::metadata(part(&l.item.path)).ok())
            .map_or(m.got, |p| p.len());
        if got != m.got {
            m.got = got;
            cx.notify();
        }
        if m.rest.is_some_and(|r| r.elapsed() > REST) {
            m.rest = None;
            self.pile(cx);
        }
    }

    pub fn repile(&mut self, cx: &mut Context<Self>) {
        self.attend(cx);
        if (self.media.open || self.adjust) && (self.cursor.is_some() || self.finding.is_some() || self.saves.is_some()) {
            (self.media.open, self.adjust) = (false, false);
            cx.notify();
        }
        let fresh = self.media.seen.is_some_and(|s| s.elapsed() < Duration::from_secs(2));
        if !(self.media.open && self.prefs.panel) || self.media.busy || fresh {
            return;
        }
        (self.media.busy, self.media.seen) = (true, Some(Instant::now()));
        let (script, used) = (self.script.clone(), self.tl.files.clone());
        let was = self.media.items.clone().unwrap_or_default();
        let before = self.media.coming.clone();
        cx.spawn(async move |this, cx| {
            let dir = script.parent().unwrap_or(&script).to_path_buf();
            let look = async move {
                let mut items = gather(&dir, &used);
                let was: BTreeMap<_, _> = was.into_iter().map(|i| ((i.path, i.size, i.at), i.long)).collect();
                for i in &mut items {
                    i.long = was.get(&(i.path.clone(), i.size, i.at)).cloned().flatten();
                }
                items
            };
            let mut items = cx.background_executor().spawn(look).await;
            let bare: Vec<PathBuf> = items.iter().filter(|i| i.long.is_none()).map(|i| i.path.clone()).collect();
            let kept = this.update(cx, |this, cx| {
                let here = this.script == script;
                let landed = before.iter().filter(|l| l.item.path.is_file());
                for load in landed.chain(&this.media.coming).filter(|l| l.script == script) {
                    if items.iter().all(|i| i.path != load.item.path) {
                        items.push(load.item.clone());
                    }
                }
                order(&mut items);
                if here && this.media.items.as_ref() != Some(&items) {
                    this.media.items = Some(items);
                    cx.notify();
                }
                here
            });
            for path in bare.into_iter().filter(|_| matches!(kept, Ok(true))) {
                let at = path.clone();
                let long = cx.background_executor().spawn(async move { length(&at) }).await;
                let more = this.update(cx, |this, cx| {
                    let item = this.media.items.iter_mut().flatten().find(|i| i.path == path);
                    if let Some(item) = item {
                        item.long = Some(long);
                        cx.notify();
                    }
                    this.media.open && this.script == script
                });
                if !matches!(more, Ok(true)) {
                    break;
                }
            }
            this.update(cx, |this, _| this.media.busy = false)
        })
        .detach();
    }

    pub fn unpile(&mut self) {
        self.media = Media {
            busy: self.media.busy,
            taking: self.media.taking,
            coming: std::mem::take(&mut self.media.coming),
            got: self.media.got,
            ..Default::default()
        };
    }

    pub fn forage(&mut self, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some("Import".into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = picked.await {
                let _ = this.update(cx, |this, cx| {
                    if !(this.media.open && this.prefs.panel) {
                        this.pile(cx);
                    }
                    this.ingest(paths, None, cx)
                });
            }
        })
        .detach();
    }

    pub fn beckon(&mut self, e: &DragMoveEvent<ExternalPaths>, cx: &mut Context<Self>) {
        let on = e.bounds.contains(&e.event.position);
        self.media.rest = on.then(|| self.media.rest.unwrap_or(Instant::now()));
        cx.notify();
    }

    fn tempt(&mut self, paths: &[PathBuf], pane: Bounds<Pixels>, at: Point<Pixels>, cx: &mut Context<Self>) {
        let over = pane.contains(&at) && paths.iter().any(|p| kind(p).is_some());
        if over != self.media.over.is_some() {
            cx.notify();
        }
        self.media.over = over.then(|| at - pane.origin);
        for path in paths.iter().filter(|p| over && sight(p)).take(CARDS) {
            let name = path.to_string_lossy().to_string();
            self.asset(format!("{name}@tile"), &name, Some(0.));
        }
    }

    pub fn ingest(&mut self, paths: Vec<PathBuf>, at: Option<Point<Pixels>>, cx: &mut Context<Self>) {
        let script = self.script.clone();
        self.media.note.clear();
        cx.notify();
        cx.spawn(async move |this, cx| {
            let dir = script.parent().unwrap_or(&script).to_path_buf();
            let near = dir.clone();
            let look = async move { paths.into_iter().map(|p| (vet(&p, &near), p)).collect() };
            let vetted = cx.background_executor().spawn(look).await;
            if !this.update(cx, |this, cx| this.enlist(script, vetted, at, cx))? {
                return Ok(());
            }
            cx.background_executor().spawn(async move { sweep(&dir) }).await;
            while let Some(load) = this.update(cx, |this, _| this.media.coming.front().cloned())? {
                let Load { script, from, item } = load.clone();
                let job = async move { bring(&from, item.path.parent().unwrap_or(&script)) };
                let failed = cx.background_executor().spawn(job).await.err();
                this.update(cx, |this, cx| this.arrive(load, failed, cx))?;
            }
            anyhow::Ok(())
        })
        .detach();
    }

    fn enlist(&mut self, script: PathBuf, vetted: Vec<Vetted>, at: Option<Point<Pixels>>, cx: &mut Context<Self>) -> bool {
        let (here, mut files) = (self.script == script, vec![]);
        for (found, from) in vetted {
            match found {
                Ok(Some(item)) if self.copied(&item.path).is_none() => {
                    files.push((item.path.clone(), from.clone()));
                    if let Some(items) = self.media.items.as_mut().filter(|_| here) {
                        items.push(item.clone());
                    }
                    let script = script.clone();
                    self.media.coming.push_back(Load { script, from, item });
                }
                Ok(None) => {}
                Ok(Some(_)) => self.grumble(here, missed(&from, TAKEN)),
                Err(why) => self.grumble(here, why),
            }
        }
        let (idle, new) = (self.media.taking.is_none(), files.len());
        if new > 0 {
            let (n, all) = self.media.taking.unwrap_or((1, 0));
            self.media.taking = Some((n, all + new));
        }
        if let Some(items) = &mut self.media.items {
            order(items);
        }
        if here && new > 0 {
            let first = self.shown().position(|i| files.iter().any(|f| f.0 == i.path));
            if let Some(n) = first {
                self.media.rows.scroll_to_item(n / self.across(), ScrollStrategy::Top);
            }
            let since = Instant::now();
            self.media.flight = at.filter(|_| !calm()).map(|at| Flight { since, at, files });
        }
        cx.notify();
        idle && new > 0
    }

    fn grumble(&mut self, here: bool, why: String) {
        if here {
            let gap = if self.media.note.is_empty() { "" } else { " \u{b7} " };
            self.media.note += &format!("{gap}{why}");
        }
    }

    fn arrive(&mut self, load: Load, failed: Option<String>, cx: &mut Context<Self>) {
        self.media.coming.pop_front();
        self.media.got = 0;
        let more = !self.media.coming.is_empty();
        self.media.taking = self.media.taking.filter(|_| more).map(|(n, all)| (n + 1, all));
        self.media.seen = None;
        match failed {
            Some(why) => {
                let here = self.script == load.script;
                self.grumble(here, why);
                if let Some(items) = self.media.items.as_mut().filter(|_| here) {
                    items.retain(|i| i.path != load.item.path);
                }
            }
            None => self.media.came = Some((load.item.path, Instant::now())),
        }
        cx.notify();
    }

    pub fn local(&self, file: &Path, dir: &Path) -> PathBuf {
        let near = file.file_name().map(|name| dir.join(name));
        let listed = self.media.items.iter().flatten().map(|i| i.path.clone());
        let mut kept = near.into_iter().chain(listed).filter(|p| p.starts_with(dir));
        let found = kept.find(|p| !file.starts_with(dir) && twin(file, p));
        found.unwrap_or(file.into())
    }

    pub fn copied(&self, path: &Path) -> Option<(f32, String)> {
        let n = self.media.coming.iter().position(|l| l.item.path == path)?;
        let done = (self.media.got as f32 / self.media.coming[n].item.size.max(1) as f32).min(1.);
        Some(if n == 0 {
            (done, format!("{:.0}%", (done * 100.).floor()))
        } else {
            (0., String::new())
        })
    }

    fn shown(&self) -> impl Iterator<Item = &Item> {
        let tiles = self.prefs.assets == 2;
        self.media.items.iter().flatten().filter(move |i| !tiles || sight(&i.path))
    }

    fn across(&self) -> usize {
        if self.prefs.assets == 2 {
            ((self.side - 6.) / 170.).floor().max(1.) as usize
        } else {
            1
        }
    }

    fn listing(&self) -> bool {
        self.media.held && self.media.open && self.prefs.panel
    }

    fn chosen_file(&self) -> usize {
        let picked = self.media.picked.as_ref();
        self.shown().position(|i| Some(&i.path) == picked).unwrap_or(0)
    }

    fn mark(&self, n: usize, path: &Path) -> Option<Rgba> {
        match self.listing() {
            true => (n == self.chosen_file()).then(|| rgba(BLUE << 8 | 0x4c)),
            false => (self.media.picked.as_deref() == Some(path)).then(|| rgb(BAR)),
        }
    }

    pub fn riffle(&mut self, k: &str, again: bool, cx: &mut Context<Self>) -> bool {
        if self.prefs.plain(k) == "tab" && self.saves.is_none() {
            let held = !self.listing();
            if held && !(self.media.open && self.prefs.panel) {
                self.pile(cx);
            }
            self.media.held = held;
            return true;
        }
        if !self.listing() {
            return false;
        }
        let (at, across, last) = (self.chosen_file(), self.across(), self.shown().count().saturating_sub(1));
        let to = match k {
            "escape" => {
                self.media.held = false;
                return true;
            }
            "enter" => {
                let path = self.shown().nth(at).map(|i| i.path.clone()).filter(|_| !again);
                match path {
                    Some(path) if self.copied(&path).is_some() => self.note = "that file is still being copied".into(),
                    Some(path) => self.act(Act::Put(path, None), cx),
                    None => {}
                }
                return true;
            }
            "up" => at.checked_sub(across).unwrap_or(at),
            "down" if at / across < last / across => (at + across).min(last),
            "left" if across > 1 => at.saturating_sub(1),
            "right" if across > 1 => (at + 1).min(last),
            "left" | "right" | "down" | "backspace" | "delete" => at,
            _ => return false,
        };
        let picked = self.shown().nth(to).map(|i| i.path.clone());
        self.media.picked = picked;
        self.media.rows.scroll_to_item(to / across, ScrollStrategy::Center);
        true
    }

    pub fn vista(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.media.open || self.menu != "views" {
            return None;
        }
        let row = |label: &'static str, on: bool| {
            let mark = div().w(px(14.)).text_color(rgb(BLUE)).children(on.then_some("\u{2713}"));
            div().flex().gap(px(6.)).child(mark).child(label)
        };
        let views = VIEWS.iter().enumerate().map(|(n, label)| {
            let pick = self.tool(row(label, n == self.prefs.assets), cx, move |this, _, cx| {
                (this.prefs.assets, this.media.rows) = (n, UniformListScrollHandle::new());
                this.prefs.save();
                this.blink(cx);
            });
            pick.debug_selector(move || format!("view-{n}"))
        });
        let list = Self::list(views.collect());
        let list = list.children(self.media.aim.clone().map(|path| {
            let show = self.tool(row("Show in Finder", false), cx, move |_, _, cx| cx.reveal_path(&path));
            let rule = div().h(px(1.)).my(px(4.)).flex_none().bg(rgb(BORDER));
            div().child(rule).child(show.debug_selector(|| "asset-show".into()))
        }));
        let tall = if self.media.aim.is_some() { 131. } else { 96. };
        let far = window.viewport_size();
        let (x, y) = (self.pin.x.min(far.width - px(178.)), self.pin.y.min(far.height - px(tall)));
        Some(self.unroll(list.w(px(170.)).left(x).top(y).bottom_auto(), "views"))
    }

    fn aimed(cx: &Context<Self>, path: Option<PathBuf>) -> impl Fn(&MouseDownEvent, &mut Window, &mut gpui::App) + 'static {
        Self::touch(cx, move |this, e, _, _| {
            (this.menu, this.pin, this.media.aim) = ("views", e.position, path.clone());
        })
    }

    fn still(&mut self, path: &Path) -> Option<gpui::Img> {
        let name = path.to_string_lossy().to_string();
        let image = match self.asset(format!("{name}@tile"), &name, Some(0.))? {
            Asset::Thumb(image) => image.clone(),
            Asset::Wave(_) => return None,
        };
        Some(img(image).size_full().object_fit(ObjectFit::Cover))
    }

    fn slab(&self, n: usize, i: &Item, cx: &Context<Self>) -> Stateful<Div> {
        let facts = Facts {
            path: i.path.clone(),
            size: size(i.size),
            place: i.place.clone(),
            top: 0.,
        };
        let row = div().id(("asset", n)).debug_selector(move || format!("asset-{n}"));
        if self.copied(&i.path).is_some() {
            return row;
        }
        let path = i.path.clone();
        let (near, shown) = (facts.clone(), i.path.file_name().unwrap_or_default().to_string_lossy().to_string());
        row.cursor_pointer()
            .on_drag(Carry(i.path.clone(), None), move |_, at, _, cx| cx.new(|_| Chip(shown.clone(), at)))
            .on_hover(cx.listener(move |this, on: &bool, window, _| {
                let top = f32::from(window.mouse_position().y) - 15.;
                this.nears(Facts { top, ..near.clone() }, *on)
            }))
            .on_mouse_down(MouseButton::Right, Self::aimed(cx, Some(i.path.clone())))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| {
                    (this.media.picked, this.media.held) = (Some(path.clone()), true);
                    cx.notify();
                }),
            )
            .on_click(cx.listener(move |this, e: &ClickEvent, _, cx| {
                if e.click_count() == 2 {
                    let top = f32::from(e.position().y) - 15.;
                    this.regard(Facts { top, ..facts.clone() }, Hold::Pinned, cx);
                    cx.notify();
                }
            }))
    }

    fn fresh(&self, n: usize, i: &Item, facts: Div) -> AnyElement {
        let came = self.media.came.as_ref().is_some_and(|c| c.0 == i.path && c.1.elapsed() < SLIDE * 4);
        enter(facts, ("came", n), SLIDE, came)
    }

    fn line(&mut self, n: usize, i: &Item, cx: &mut Context<Self>) -> Div {
        let cell = |text: String, tone: u32| div().flex_none().text_size(px(12.)).text_color(rgb(tone)).child(text);
        let (detailed, long) = (self.prefs.assets == 1, i.long.clone().unwrap_or_default());
        let row = self.slab(n, i, cx).px(px(8.)).flex().items_center().rounded(px(4.));
        let mark = self.mark(n, &i.path);
        let row = row.hover(move |s| s.bg(mark.unwrap_or(rgb(BAR))));
        let row = row.when_some(mark.or(self.regards(&i.path).then(|| rgb(BAR))), |d, tone| d.bg(tone));
        let share = self.copied(&i.path);
        let row = row.relative().children(share.as_ref().map(|(part, _)| fill(*part).rounded(px(4.))));
        let name = div()
            .truncate()
            .child(i.name.clone())
            .when(share.is_some(), |d| d.text_color(rgb(DIM)));
        if !detailed {
            let row = row.h(px(30.)).gap(px(10.)).child(name.flex_1().min_w_0());
            let facts = div().flex().flex_none().gap(px(10.));
            let facts = match share {
                Some((_, said)) => facts.child(cell(said, TEXT)),
                None => facts
                    .child(cell(i.place.clone(), DIM).w(px(130.)).truncate())
                    .child(cell(long, DIM).w(px(40.)).text_right())
                    .child(cell(size(i.size), TEXT).w(px(56.)).text_right()),
            };
            return div().pb(px(2.)).child(row.child(self.fresh(n, i, facts)));
        }
        let frame = div()
            .w(px(107.))
            .h(px(60.))
            .flex_none()
            .rounded(px(4.))
            .overflow_hidden()
            .bg(rgb(BAR));
        let ready = share.is_none() && sight(&i.path);
        let frame = frame.children(ready.then(|| self.still(&i.path)).flatten());
        let words = div().flex_1().min_w_0().flex().flex_col().gap(px(4.));
        let words = words.child(name).child(cell(i.place.clone(), DIM).truncate());
        let sums = div().flex_none().flex().flex_col().items_end().gap(px(4.));
        let sums = sums.child(cell(share.map_or(long, |s| s.1), TEXT)).child(cell(size(i.size), DIM));
        let row = row.h(px(76.)).gap(px(14.)).child(frame).child(words);
        div().pb(px(2.)).child(row.child(self.fresh(n, i, sums)))
    }

    fn tile(&mut self, n: usize, i: &Item, wide: f32, cx: &mut Context<Self>) -> Stateful<Div> {
        let frame = div().h(px((wide * 0.5625).floor())).rounded(px(4.)).overflow_hidden().bg(rgb(BAR));
        let frame = match (self.copied(&i.path), self.playing(&i.path)) {
            (Some((part, said)), _) => {
                let said = div().text_size(px(12.)).child(said);
                frame
                    .relative()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(fill(part))
                    .child(said)
            }
            (_, Some(image)) => frame.child(img(image).size_full().object_fit(ObjectFit::Cover)),
            _ => frame.children(self.still(&i.path)),
        };
        let ring = self.mark(n, &i.path).map(|_| {
            let ring = div().absolute().inset_0().rounded(px(4.)).border_2();
            ring.border_color(rgb(if self.listing() { BLUE } else { DIM }))
        });
        let frame = frame.relative().children(ring);
        let part = self
            .slab(n, i, cx)
            .w(px(wide))
            .h(px(self.pitch(wide)))
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(4.));
        let name = i.path.file_name().unwrap_or_default().to_string_lossy().to_string();
        part.child(frame).child(div().truncate().text_size(px(12.)).child(name))
    }

    fn pitch(&self, wide: f32) -> f32 {
        [32., 78., (wide * 0.5625).floor() + 41.5][self.prefs.assets.min(2)]
    }

    fn drift(&self) -> impl Fn(usize) -> (f32, f32) + use<> {
        let flight = self.media.flight.as_ref();
        let ms = flight.map_or(f32::MAX, |f| f.since.elapsed().as_secs_f32() * 1000.);
        let new: Vec<usize> = flight
            .into_iter()
            .flat_map(|f| &f.files)
            .filter_map(|f| self.shown().position(|i| i.path == f.0))
            .collect();
        move |n| match new.iter().position(|i| *i == n) {
            Some(k) => (((ms - 170. - 50. * k.min(CARDS - 1) as f32) / 120.).clamp(0., 1.), 0.),
            None => {
                let above = new.iter().filter(|i| **i < n).count() as f32;
                (1., above * (1. - ease_in_out((ms / 250.).min(1.))))
            }
        }
    }

    fn cards(&self, wide: f32) -> Vec<AnyElement> {
        let Some(flight) = self.media.flight.as_ref().filter(|f| f.since.elapsed() < FLY) else {
            return vec![];
        };
        let (across, down) = (self.across(), self.media.rows.0.borrow().base_handle.offset().y);
        let card = |(k, (to, from)): (usize, &(PathBuf, PathBuf))| {
            let n = self.shown().position(|i| i.path == *to)?;
            let (x, y) = ((n % across) as f32 * (wide + 10.) + 8., (n / across) as f32 * self.pitch(wide) + 8.);
            let (dx, dy, w, h) =
                [(8., 7., 28., 16.), (8., 8., 107., 60.), (0., 0., wide, (wide * 0.5625).floor())][self.prefs.assets.min(2)];
            let (start, end) = (flight.at + point(px(22.), px(14.)), point(px(x + dx), px(y + dy) + down));
            let image = match self.assets.get(&format!("{}@tile", from.to_string_lossy())) {
                Some(Some(Asset::Thumb(image))) => Some(img(image.clone()).size_full().object_fit(ObjectFit::Cover)),
                _ => None,
            };
            let card = div().absolute().rounded(px(3.)).overflow_hidden().bg(rgb(BLUE)).children(image);
            let fly = Animation::new(FLY);
            Some(
                card.with_animation(("card", k), fly, move |el, t| {
                    let t: f32 = ((t * FLY.as_millis() as f32 - 50. * k as f32) / 280.).clamp(0., 1.);
                    let (go, span) = (out(t), |a: f32, b: f32| px(a + (b - a) * out(t)));
                    el.left(start.x + (end.x - start.x) * go)
                        .top(start.y + (end.y - start.y) * go)
                        .w(span(72., w))
                        .h(span(42., h))
                        .opacity(((1. - t) / 0.3).min(1.))
                })
                .into_any_element(),
            )
        };
        flight.files.iter().take(CARDS).enumerate().filter_map(card).collect()
    }

    pub fn piler(&self, cx: &mut Context<Self>) -> Option<Div> {
        let m = Some(&self.media).filter(|m| m.open)?;
        let tiles = self.prefs.assets == 2;
        let all = self.shown().count();
        let step = self.across();
        let wide = ((self.side - 17. - 10. * (step as f32 - 1.)) / step as f32).floor();
        let rows = uniform_list(
            SharedString::from(format!("assets-{}-{step}", self.prefs.assets)),
            all.div_ceil(step),
            cx.processor(move |this: &mut Self, range: std::ops::Range<usize>, _, cx| {
                let drift = this.drift();
                let seen = this.shown().enumerate().skip(range.start * step).take(range.len() * step);
                let seen: Vec<(usize, Item)> = seen.map(|(n, i)| (n, i.clone())).collect();
                let row = |part: &[(usize, Item)]| match tiles {
                    true => div().flex().gap(px(10.)).children(
                        part.iter()
                            .map(|(n, i)| this.tile(*n, i, wide, cx).opacity(drift(*n).0))
                            .collect::<Vec<_>>(),
                    ),
                    false => {
                        let (seen, up) = drift(part[0].0);
                        let line = this.line(part[0].0, &part[0].1, cx).opacity(seen);
                        line.relative().top(px(-up * this.pitch(wide)))
                    }
                };
                seen.chunks(step).map(row).collect::<Vec<_>>()
            }),
        );
        let none = match (&m.items, tiles) {
            (None, _) => "",
            (Some(items), true) if !items.is_empty() => "No videos or pictures in this project",
            _ => "Drop files here",
        };
        let body = match all {
            0 => {
                let body = div().flex_1().flex().items_center().justify_center();
                body.text_color(rgb(DIM)).child(none).into_any_element()
            }
            _ => rows.track_scroll(m.rows.clone()).flex_1().min_h_0().p(px(8.)).into_any_element(),
        };
        let said = div().flex_1().min_w_0().text_size(px(12.)).debug_selector(|| "assets-said".into());
        let said = match (m.taking, m.note.is_empty(), &m.items) {
            (Some((n, all)), ..) => {
                let done = m
                    .coming
                    .front()
                    .and_then(|l| self.copied(&l.item.path))
                    .map_or(String::new(), |s| s.1);
                let which = if all == 1 { String::new() } else { format!(" {n} of {all}") };
                said.child(format!("importing{which}\u{2026} {done}"))
            }
            (_, false, _) => said.text_color(rgb(RED)).line_clamp(2).child(m.note.clone()),
            (.., Some(items)) => {
                let bytes = items.iter().map(|i| i.size).sum();
                said.child(format!("{} \u{b7} {}", count(items.len()), size(bytes)))
            }
            _ => said,
        };
        let import = button("Import\u{2026}", false)
            .h(px(28.))
            .px(px(12.))
            .flex_none()
            .debug_selector(|| "import".into())
            .on_mouse_down(MouseButton::Left, Self::touch(cx, |this, _, _, cx| this.forage(cx)));
        let foot = div().h(px(46.)).px(px(12.)).flex().flex_none().items_center().gap(px(10.));
        let foot = foot.border_t_1().border_color(rgb(BORDER)).child(said).child(import);
        let shut = cx.listener(|this, _, _, cx| {
            if !this.menu.is_empty() {
                this.lull();
                cx.notify();
            }
        });
        let pane = div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .bg(rgb(BG))
            .debug_selector(|| "assets".into());
        let pane = pane
            .relative()
            .overflow_hidden()
            .on_drag_move(cx.listener(|this, e: &DragMoveEvent<ExternalPaths>, _, cx| {
                let paths = e.drag(cx).paths().to_vec();
                this.tempt(&paths, e.bounds, e.event.position, cx);
            }))
            .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
                let at = this.media.over.take();
                this.ingest(paths.paths().to_vec(), at, cx);
            }))
            .on_mouse_down(MouseButton::Left, shut)
            .on_mouse_down(MouseButton::Right, Self::aimed(cx, None));
        let zone = m.over.filter(|_| cx.has_active_drag()).map(|_| {
            let zone = div()
                .absolute()
                .inset(px(10.))
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(12.));
            let zone = zone
                .rounded(px(8.))
                .border_2()
                .border_dashed()
                .border_color(rgb(BLUE))
                .bg(rgba(BLUE << 8 | 0x14));
            let words = div().text_size(px(18.)).font_weight(FontWeight::SEMIBOLD).child("Drop files here");
            let zone = zone.debug_selector(|| "drop".into()).child(tray()).child(words);
            enter(div().absolute().inset_0().bg(rgba(BG << 8 | 0xd1)).child(zone), "drop", ENTER, true)
        });
        Some(pane.child(body).child(foot).children(self.cards(wide)).children(zone))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{film, scratch, shown};
    use gpui::{Entity, FileDropEvent, Modifiers, TestAppContext, VisualTestContext, point};

    fn names(items: &[Item]) -> Vec<&str> {
        items.iter().map(|i| i.name.as_str()).collect()
    }

    // the list holds the media in the project's folder and its subfolders plus files the script uses from elsewhere,
    // each once, and leaves out hidden files, other files and TypeScript files that share an ending with video
    #[test]
    fn lists_the_folder_and_what_the_script_uses() {
        let (dir, away) = (scratch("assets-list"), scratch("assets-list-away"));
        fs::create_dir_all(dir.join("media/node_modules")).unwrap();
        for name in [
            "b.mov",
            "A.wav",
            "media/c.png",
            ".hidden.mov",
            "media/node_modules/x.png",
            "notes.txt",
            "edit.js",
        ] {
            fs::write(dir.join(name), "x").unwrap();
        }
        fs::write(dir.join("code.ts"), "export const a = 1").unwrap();
        fs::write(dir.join("real.ts"), [0x47; 188]).unwrap();
        fs::write(away.join("drone.mov"), "x").unwrap();
        let used = [(1, dir.join("b.mov")), (2, away.join("drone.mov")), (3, away.join("gone.mov"))]
            .map(|(line, file)| (line, file, String::new()));
        let items = gather(&dir, &used);
        assert_eq!(names(&items), ["A.wav", "b.mov", "drone.mov", "media/c.png", "real.ts"]);
        assert!(items[2].place.contains('/') && !items[1].place.contains('/'), "{}", items[2].place);
        assert_eq!(items[3].path, dir.join("media/c.png"));
    }

    // an imported file is copied beside the script with its date, one already in the project stays as it is, copied or not,
    // and a taken name or a file of another kind is refused with nothing left behind
    #[test]
    fn brings_copies() {
        let (dir, away) = (scratch("assets-bring"), scratch("assets-bring-away"));
        let old = UNIX_EPOCH + Duration::from_secs(1_000_000_000);
        fs::write(away.join("a.mov"), "new").unwrap();
        fs::write(away.join("n.pdf"), "x").unwrap();
        File::open(away.join("a.mov")).unwrap().set_modified(old).unwrap();
        assert_eq!(bring(&away.join("a.mov"), &dir), Ok(()));
        assert_eq!(fs::metadata(dir.join("a.mov")).unwrap().modified().unwrap(), old);
        assert!(away.join("a.mov").is_file());
        assert_eq!(bring(&dir.join("a.mov"), &dir), Ok(()));
        assert_eq!(bring(&away.join("a.mov"), &dir), Ok(()));
        fs::write(away.join("a.mov"), "other").unwrap();
        let said = bring(&away.join("a.mov"), &dir).unwrap_err();
        assert_eq!(said, "a.mov not imported: the project folder already has a file with this name");
        assert_eq!(fs::read_to_string(dir.join("a.mov")).unwrap(), "new");
        assert!(bring(&away.join("n.pdf"), &dir).is_err() && bring(&away.join("none.mov"), &dir).is_err());
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
    }

    // two files count as the same only when their contents match too, not just name, size and date
    #[test]
    fn twins_match_inside() {
        let (dir, away) = (scratch("assets-twin"), scratch("assets-twin-away"));
        let at = UNIX_EPOCH + Duration::from_secs(1_000_000_000);
        let twins = |here: &[u8], there: &[u8]| {
            for (d, said) in [(&dir, here), (&away, there)] {
                fs::write(d.join("a.wav"), said).unwrap();
                File::open(d.join("a.wav")).unwrap().set_modified(at).unwrap();
            }
            twin(&dir.join("a.wav"), &away.join("a.wav"))
        };
        assert!(twins(b"one", b"one") && !twins(b"one", b"two"));
        let long = vec![0; 3 << 20];
        let end = [&long[1..], b"x"].concat();
        assert!(twins(&long, &long) && !twins(&long, &end));
        assert!(bring(&away.join("a.wav"), &dir).is_err());
    }

    // sizes read as Finder-like units
    #[test]
    fn sizes_read_well() {
        assert_eq!(
            [size(0), size(1), size(265 << 20), size(1229 << 20)],
            ["0 KB", "1 KB", "265 MB", "1.2 GB"]
        );
    }

    fn until(view: &Entity<Origami>, cx: &mut VisualTestContext, what: &str, ok: &dyn Fn(&Origami) -> bool) {
        let from = Instant::now();
        while !view.update(cx, |o, _| ok(o)) {
            view.update_in(cx, |o, window, cx| {
                o.tick(window, cx);
                cx.notify();
            });
            cx.run_until_parked();
            assert!(from.elapsed() < Duration::from_secs(30), "{what}");
            std::thread::sleep(Duration::from_millis(10));
        }
        view.update(cx, |_, cx| cx.notify());
        cx.run_until_parked();
    }

    fn click(cx: &mut VisualTestContext, name: &'static str, button: MouseButton, times: usize) {
        let position = cx.debug_bounds(name).unwrap_or_else(|| panic!("no {name}")).center();
        cx.simulate_event(MouseDownEvent {
            button,
            position,
            click_count: times,
            ..Default::default()
        });
        cx.simulate_event(gpui::MouseUpEvent {
            button,
            position,
            click_count: times,
            ..Default::default()
        });
        cx.run_until_parked();
    }

    // Assets opens beside the script with each file's length; resting on a row shows its card and moving away closes it;
    // a double click keeps the card until Escape, and a second Escape goes back to the script; a dragged row lands on the timeline;
    // a right click switches views and offers Finder only on a file; Gallery plays the one under the pointer; Import adds a file
    #[gpui::test]
    fn the_tab_works(cx: &mut TestAppContext) {
        let (dir, away) = (scratch("assets-tab"), scratch("assets-tab-away"));
        crate::tests::MUTE.set(true);
        film(&dir.join("v.mp4"), "testsrc2=s=320x180:r=30:d=2", &["-an"]);
        film(&dir.join("a.wav"), "sine=f=220:d=1", &[]);
        film(&away.join("new.mp4"), "color=red:s=64x36:r=30:d=3", &["-an"]);
        fs::write(dir.join("edit.js"), "stack(video(\"v.mp4\"), sound(\"a.wav\"))\n").unwrap();
        let path = dir.join("edit.js");
        let (view, cx) = shown(cx, true, |o, cx| o.open(path, cx));
        until(&view, cx, "the script never loaded", &|o| o.tl.duration > 0.);
        assert!(cx.debug_bounds("line-1").is_some() && cx.debug_bounds("assets").is_none());
        click(cx, "tab-assets", MouseButton::Left, 1);
        let long = |o: &Origami, n: usize| o.media.items.as_ref().and_then(|i| i.get(n)?.long.clone());
        until(&view, cx, "the lengths never came", &|o| long(o, 1).is_some());
        assert_eq!(
            view.update(cx, |o, _| (long(o, 0), long(o, 1))),
            (Some("0:01".into()), Some("0:02".into()))
        );
        assert_eq!(cx.debug_bounds("asset-1").unwrap().size.height, px(30.));
        let film = dir.join("v.mp4");
        let row = cx.debug_bounds("asset-1").unwrap().center();
        let dock = view.update_in(cx, |o, window, _| {
            let high = window.viewport_size().height - px(o.dock / 2. + 28.);
            point(window.viewport_size().width / 3., high)
        });
        cx.simulate_mouse_down(row, MouseButton::Left, Modifiers::none());
        for at in [row + point(px(0.), px(9.)), dock, dock + point(px(1.), px(0.))] {
            cx.simulate_mouse_move(at, MouseButton::Left, Modifiers::none());
        }
        cx.run_until_parked();
        assert!(view.update(cx, |o, _| o.landing.is_some_and(|(t, fit)| t > 0. && fit)));
        cx.simulate_mouse_up(dock, MouseButton::Left, Modifiers::none());
        view.update(cx, |o, _| {
            assert!(o.lines.iter().any(|l| l == "const v_2 = video(\"v.mp4\")"), "{:?}", o.lines);
            assert!(o.landing.is_none() && o.media.open);
        });
        let to = |cx: &mut VisualTestContext, at| cx.simulate_mouse_move(at, None, Modifiers::none());
        let off = point(px(4.), px(4.));
        to(cx, off);
        to(cx, row);
        until(&view, cx, "resting never opened the card", &|o| o.regards(&film));
        to(cx, off);
        until(&view, cx, "moving away never closed the card", &|o| o.peek.is_none());
        click(cx, "asset-1", MouseButton::Left, 2);
        until(&view, cx, "the card never opened", &|o| o.regards(&film));
        let (card, pane) = (cx.debug_bounds("peek-facts").unwrap(), cx.debug_bounds("assets").unwrap());
        assert!(card.right() < pane.left() && cx.debug_bounds("peek-play").is_some());
        cx.simulate_keystrokes("escape");
        assert!(view.update(cx, |o, _| o.peek.is_none() && o.media.open));
        click(cx, "import", MouseButton::Right, 1);
        assert!(cx.debug_bounds("view-0").is_some() && cx.debug_bounds("asset-show").is_none());
        cx.simulate_keystrokes("escape");
        click(cx, "asset-1", MouseButton::Right, 1);
        assert!(cx.debug_bounds("asset-show").is_some());
        click(cx, "view-1", MouseButton::Left, 1);
        assert_eq!(cx.debug_bounds("asset-1").unwrap().size.height, px(76.));
        click(cx, "asset-1", MouseButton::Right, 1);
        click(cx, "view-2", MouseButton::Left, 1);
        to(cx, off);
        let tile = cx.debug_bounds("asset-0").unwrap();
        assert!(tile.size.width > px(140.) && tile.size.height > px(76.), "{tile:?}");
        to(cx, tile.center());
        until(&view, cx, "the video never played", &|o| o.playing(&film).is_some());
        to(cx, off);
        until(&view, cx, "the video never stopped", &|o| o.peek.is_none());
        view.update(cx, |o, cx| o.ingest(vec![away.join("new.mp4")], None, cx));
        until(&view, cx, "the file was never imported", &|o| long(o, 1) == Some("0:03".into()));
        assert!(dir.join("new.mp4").is_file() && view.update(cx, |o, _| o.media.taking.is_none()));
        cx.simulate_keystrokes("escape");
        assert!(view.update(cx, |o, _| !o.media.open));
        assert!(cx.debug_bounds("line-1").is_some());
    }

    // a folder with thousands of files draws only the rows on screen, and asks for pictures of those alone
    #[gpui::test]
    fn long_lists_draw_what_shows(cx: &mut TestAppContext) {
        let dir = scratch("assets-long");
        for n in 0..3000 {
            fs::write(dir.join(format!("{n:04}.png")), "x").unwrap();
        }
        fs::write(dir.join("edit.js"), "color(\"#203040\").for(1)\n").unwrap();
        let path = dir.join("edit.js");
        let (view, cx) = shown(cx, true, |o, cx| {
            o.prefs.assets = 1;
            o.open(path, cx);
        });
        until(&view, cx, "the script never loaded", &|o| o.tl.duration > 0.);
        click(cx, "tab-assets", MouseButton::Left, 1);
        until(&view, cx, "the list never came", &|o| {
            o.media.items.as_ref().is_some_and(|i| i.len() == 3000)
        });
        assert!(cx.debug_bounds("asset-0").is_some());
        let asked = view.update(cx, |o, _| o.assets.len());
        assert!((1..60).contains(&asked), "{asked}");
    }

    // clicking the script's tab, finding text and opening another project all put the script back
    #[gpui::test]
    fn the_script_comes_back(cx: &mut TestAppContext) {
        let dir = scratch("assets-back");
        fs::write(dir.join("edit.js"), "color(\"#203040\").for(1)\n").unwrap();
        let path = dir.join("edit.js");
        let (view, cx) = shown(cx, true, |o, cx| o.open(path.clone(), cx));
        until(&view, cx, "the script never loaded", &|o| o.tl.duration > 0.);
        let open = |o: &Origami| o.media.open;
        click(cx, "tab-assets", MouseButton::Left, 1);
        assert!(view.update(cx, |o, _| open(o)));
        click(cx, "tab-script", MouseButton::Left, 1);
        assert!(!view.update(cx, |o, _| open(o)));
        click(cx, "tab-assets", MouseButton::Left, 1);
        cx.simulate_keystrokes("cmd-f");
        view.update_in(cx, |o, window, cx| o.tick(window, cx));
        assert!(view.update(cx, |o, _| !open(o) && o.finding.is_some()));
        click(cx, "tab-assets", MouseButton::Left, 1);
        view.update(cx, |o, cx| o.open(path.clone(), cx));
        assert!(!view.update(cx, |o, _| open(o)));
    }

    // files held over the tab open it after a rest, files over the list show the drop box until they leave,
    // and dropped files are copied in; ones of another kind are named in the footer
    #[gpui::test]
    fn files_drop_in(cx: &mut TestAppContext) {
        let (dir, away) = (scratch("assets-drop"), scratch("assets-drop-away"));
        fs::write(dir.join("edit.js"), "color(\"#203040\").for(1)\n").unwrap();
        film(&away.join("one.mp4"), "testsrc2=s=64x36:r=30:d=1", &["-an"]);
        film(&away.join("two.mp4"), "testsrc2=s=64x36:r=30:d=2", &["-an"]);
        fs::write(away.join("n.pdf"), "x").unwrap();
        let path = dir.join("edit.js");
        let (view, cx) = shown(cx, true, |o, cx| o.open(path, cx));
        until(&view, cx, "the script never loaded", &|o| o.tl.duration > 0.);
        let position = cx.debug_bounds("tab-assets").unwrap().center();
        let paths = ExternalPaths::default();
        cx.simulate_event(FileDropEvent::Entered { position, paths });
        cx.simulate_event(FileDropEvent::Pending { position });
        assert!(view.update(cx, |o, _| o.media.rest.is_some() && !o.media.open));
        until(&view, cx, "resting never opened the tab", &|o| o.media.open);
        let pane = cx.debug_bounds("assets").unwrap();
        let films = [away.join("one.mp4"), away.join("two.mp4"), away.join("n.pdf")];
        view.update(cx, |o, cx| {
            o.tempt(&films[2..], pane, pane.center(), cx);
            assert!(o.media.over.is_none());
            o.tempt(&films, pane, pane.center(), cx);
        });
        cx.run_until_parked();
        let zone = cx.debug_bounds("drop").unwrap();
        assert!(pane.contains(&zone.origin) && zone.size.width > pane.size.width - px(24.));
        view.update(cx, |o, cx| o.ingest(films.to_vec(), Some(pane.center() - pane.origin), cx));
        cx.simulate_event(FileDropEvent::Exited);
        until(&view, cx, "the files never came", &|o| {
            o.media
                .items
                .as_ref()
                .is_some_and(|i| i.len() == 2 && i.iter().all(|i| i.long.is_some()))
                && o.media.taking.is_none()
        });
        view.update(cx, |o, _| {
            assert!(o.media.over.is_none() && o.media.coming.is_empty());
            assert!(o.media.note.starts_with("n.pdf not imported"), "{}", o.media.note);
        });
        assert!(dir.join("one.mp4").is_file() && dir.join("two.mp4").is_file());
    }

    // a file on its way has a row at once, in every view, which says how much of it is copied and survives a rescan;
    // more files wait behind it, a name on its way is taken, and a failed one leaves the list
    #[gpui::test]
    fn rows_tell_how_far(cx: &mut TestAppContext) {
        let (dir, away) = (scratch("assets-far"), scratch("assets-far-away"));
        fs::write(dir.join("edit.js"), "color(\"#203040\").for(1)\n").unwrap();
        fs::write(dir.join("z.png"), "x").unwrap();
        for name in ["a.mp4", "b.mp4"] {
            fs::write(away.join(name), [0; 1000]).unwrap();
        }
        let path = dir.join("edit.js");
        let (view, cx) = shown(cx, true, |o, cx| o.open(path.clone(), cx));
        until(&view, cx, "the script never loaded", &|o| o.tl.duration > 0.);
        click(cx, "tab-assets", MouseButton::Left, 1);
        until(&view, cx, "the list never came", &|o| o.media.items.is_some());
        let look = |name: &str| (vet(&away.join(name), &dir), away.join(name));
        let (a, b) = (dir.join("a.mp4"), dir.join("b.mp4"));
        view.update(cx, |o, cx| {
            let at = Some(point(px(100.), px(100.)));
            assert!(o.enlist(path.clone(), vec![look("a.mp4")], at, cx));
            assert!(!o.enlist(path.clone(), vec![look("b.mp4"), look("a.mp4")], at, cx));
            assert_eq!(o.media.taking, Some((1, 2)));
            assert!(o.media.note.contains("a.mp4 not imported"));
            assert_eq!(names(o.media.items.as_ref().unwrap()), ["a.mp4", "b.mp4", "z.png"]);
        });
        fs::write(part(&a), [0; 420]).unwrap();
        until(&view, cx, "the row never moved on", &|o| o.media.got == 420);
        for n in 0..3 {
            view.update(cx, |o, cx| {
                assert_eq!(o.copied(&a), Some((0.42, "42%".into())));
                assert_eq!(o.copied(&b), Some((0., String::new())));
                (o.prefs.assets, o.media.seen) = (n, None);
                cx.notify();
            });
            until(&view, cx, "the list was never read again", &|o| {
                o.media.seen.is_some() && !o.media.busy
            });
            view.update(cx, |o, _| assert_eq!(o.media.items.as_ref().unwrap().len(), 3));
        }
        view.update(cx, |o, cx| {
            let load = o.media.coming[0].clone();
            o.arrive(load, Some("a.mp4 not imported: full".into()), cx);
            assert_eq!(names(o.media.items.as_ref().unwrap()), ["b.mp4", "z.png"]);
            assert_eq!((o.media.taking, o.copied(&b)), (Some((2, 2)), Some((0., "0%".into()))));
        });
    }

    // Tab reaches the list and leaves it, the arrows pick a file there in every view, and Return adds files one after another;
    // Escape and a click elsewhere give the arrows back to the playhead, and Delete never reaches a clip from the list
    #[gpui::test]
    fn the_keyboard_adds_files(cx: &mut TestAppContext) {
        let dir = scratch("assets-keys");
        crate::tests::MUTE.set(true);
        for (name, long) in [("a.mp4", "1.01"), ("b.mp4", "0.5"), ("c.mp4", "1")] {
            film(&dir.join(name), &format!("testsrc2=s=64x36:r=100:d={long}"), &["-an"]);
        }
        film(&dir.join("d.wav"), "sine=f=220:d=1", &[]);
        fs::write(dir.join("bad.mp4"), "x").unwrap();
        fs::write(dir.join("edit.js"), "stack(\n  color(\"#203040\").for(9),\n)\n").unwrap();
        let path = dir.join("edit.js");
        let (view, cx) = shown(cx, true, |o, cx| o.open(path, cx));
        until(&view, cx, "the script never loaded", &|o| o.tl.duration > 0.);
        view.update(cx, |o, _| (o.mouse, o.t) = (true, 1.));
        cx.simulate_keystrokes("tab");
        until(&view, cx, "the list never came", &|o| {
            o.media.items.as_ref().is_some_and(|i| i.len() == 5)
        });
        let state = |cx: &mut VisualTestContext| view.update(cx, |o, _| (o.listing(), o.chosen_file(), (o.t * 30.).round()));
        assert_eq!(state(cx), (true, 0, 30.));
        for (key, at) in [
            ("down", 1),
            ("down", 2),
            ("up", 1),
            ("left", 1),
            ("delete", 1),
            ("up", 0),
            ("up", 0),
        ] {
            cx.simulate_keystrokes(key);
            assert_eq!(state(cx), (true, at, 30.), "{key}");
        }
        assert_eq!(
            view.update(cx, |o, _| (o.past.len(), o.mark(0, Path::new("")).is_some())),
            (0, true)
        );
        cx.simulate_keystrokes("tab right tab right escape right");
        assert_eq!(state(cx), (false, 0, 32.));
        assert!(view.update(cx, |o, _| o.media.open));
        click(cx, "asset-2", MouseButton::Left, 1);
        assert_eq!(state(cx), (true, 2, 32.));
        click(cx, "ruler", MouseButton::Left, 1);
        assert!(!state(cx).0);
        view.update(cx, |o, _| (o.t, o.media.picked) = (1., None));
        cx.simulate_keystrokes("tab enter down enter down enter down enter");
        until(&view, cx, "the files never landed", &|o| {
            !o.waits() && o.lines.iter().any(|l| l.contains("c.at"))
        });
        let said = view.update(cx, |o, _| {
            assert_eq!(o.past.len(), 3);
            let at = |n: &str| o.tl.clips.iter().find(|c| c.src.ends_with(n)).map(|c| (c.start, c.end)).unwrap();
            let (a, b, c) = (at("a.mp4"), at("b.mp4"), at("c.mp4"));
            assert!(
                (a.0 - 1.).abs() < 1e-6 && (b.0 - a.1).abs() < 2e-3 && (c.0 - b.1).abs() < 2e-3,
                "{a:?} {b:?} {c:?}"
            );
            assert_eq!((o.t * 30.).round(), (c.1 * 30. - 1e-6).ceil());
            o.note.clone()
        });
        assert!(said.starts_with("added c"), "{said}");
        for (view_n, right) in [(1, 0), (2, 1)] {
            view.update(cx, |o, cx| {
                (o.prefs.assets, o.media.picked, o.side) = (view_n, None, 520.);
                cx.notify();
            });
            cx.run_until_parked();
            cx.simulate_keystrokes("right");
            assert_eq!(state(cx).1, right);
        }
        let across = view.update(cx, |o, _| o.across());
        cx.simulate_keystrokes("left down");
        assert!(across > 1 && state(cx).1 == across, "{across} {:?}", state(cx));
    }
}
