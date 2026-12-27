use crate::{
    Asset, Origami,
    crash::home,
    feel::{ENTER, dull, enter},
    land::{Carry, Chip, kind},
    peek::{Facts, Hold},
    saves::civil,
    shelf::zone,
    ship::button,
    view::{BAR, BG, BLUE, BORDER, DIM, RED, TEXT},
};
use gpui::{
    AnyElement, ClickEvent, Context, Div, MouseButton, MouseDownEvent, ObjectFit, PathPromptOptions, SharedString, Stateful, StyledImage,
    Window, div, img, prelude::*, px, rgb, uniform_list,
};
use origami_lang::{ffprobe, literal, output};
use std::{
    collections::{BTreeMap, VecDeque},
    fs::{self, File},
    io::Read,
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const VIEWS: [&str; 3] = ["Compact", "Detailed", "Gallery"];
const DEEP: usize = 5;
const MOST: usize = 20_000;
const PART: &str = ".origami-import";

#[derive(Clone, PartialEq)]
pub struct Item {
    pub path: PathBuf,
    name: String,
    size: u64,
    at: SystemTime,
    place: String,
    long: Option<String>,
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

fn gather(dir: &Path, used: &[(u32, PathBuf)]) -> Vec<Item> {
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
    for (_, path) in used {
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
    items.sort_by_cached_key(|i| (i.name.to_lowercase(), i.path.clone()));
    items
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

fn bring(file: &Path, dir: &Path) -> Result<(), String> {
    let name = file.file_name().unwrap_or_default().to_string_lossy().to_string();
    let failed = |why: String| format!("{name} not imported: {why}");
    if kind(file).is_none() {
        return Err(failed("not a video, sound, picture or .srt".into()));
    }
    let whole = |p: &Path| fs::canonicalize(p).unwrap_or(p.into());
    if whole(file).starts_with(whole(dir)) {
        return Ok(());
    }
    let (to, part) = (dir.join(&name), dir.join(format!(".{name}{PART}")));
    if to.symlink_metadata().is_ok() {
        return Err(failed("the project folder already has a file with this name".into()));
    }
    let copy = || {
        fs::copy(file, &part)?;
        if let Ok(at) = fs::metadata(file).and_then(|m| m.modified()) {
            let _ = File::open(&part).and_then(|f| f.set_modified(at));
        }
        fs::rename(&part, &to)
    };
    copy().map_err(|e| {
        let _ = fs::remove_file(&part);
        failed(e.to_string())
    })
}

fn sweep(dir: &Path) {
    let cut = |e: &fs::DirEntry| e.file_name().to_string_lossy().ends_with(PART);
    for left in fs::read_dir(dir).into_iter().flatten().flatten().filter(cut) {
        let _ = fs::remove_file(left.path());
    }
}

impl Origami {
    pub fn pile(&mut self, cx: &mut Context<Self>) {
        self.lull();
        self.blink(cx);
        (self.finding, self.seeker, self.away, self.saves, self.hover) = (None, None, false, None, None);
        (self.media.open, self.media.seen) = (true, None);
        self.repile(cx);
    }

    pub fn repile(&mut self, cx: &mut Context<Self>) {
        if self.media.open && (self.cursor.is_some() || self.finding.is_some() || self.saves.is_some()) {
            self.media.open = false;
            cx.notify();
        }
        let fresh = self.media.seen.is_some_and(|s| s.elapsed() < Duration::from_secs(2));
        if !self.media.open || self.media.busy || fresh {
            return;
        }
        (self.media.busy, self.media.seen) = (true, Some(Instant::now()));
        let (script, used) = (self.script.clone(), self.tl.files.clone());
        let was = self.media.items.clone().unwrap_or_default();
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
            let items = cx.background_executor().spawn(look).await;
            let bare: Vec<PathBuf> = items.iter().filter(|i| i.long.is_none()).map(|i| i.path.clone()).collect();
            let kept = this.update(cx, |this, cx| {
                let here = this.script == script;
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
            ..Default::default()
        };
    }

    fn forage(&mut self, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some("Import".into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = picked.await {
                let _ = this.update(cx, |this, cx| this.ingest(paths, cx));
            }
        })
        .detach();
    }

    pub fn ingest(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        if self.media.taking.is_some() {
            return;
        }
        let (script, all) = (self.script.clone(), paths.len());
        (self.media.taking, self.media.note) = (Some((1, all)), String::new());
        cx.notify();
        cx.spawn(async move |this, cx| {
            let dir = script.parent().unwrap_or(&script).to_path_buf();
            let mut left = vec![];
            for (n, path) in paths.into_iter().enumerate() {
                this.update(cx, |this, cx| {
                    this.media.taking = Some((n + 1, all));
                    cx.notify();
                })?;
                let dir = dir.clone();
                let job = async move {
                    if n == 0 {
                        sweep(&dir);
                    }
                    bring(&path, &dir)
                };
                left.extend(cx.background_executor().spawn(job).await.err());
            }
            this.update(cx, |this, cx| {
                (this.media.taking, this.media.seen) = (None, None);
                if this.script == script {
                    this.media.note = left.join(" \u{b7} ");
                }
                cx.notify();
            })
        })
        .detach();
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
                this.prefs.assets = n;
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
        Some(enter(list.w(px(170.)).left(x).top(y).bottom_auto(), "views", ENTER, true))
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
        let (near, shown) = (facts.clone(), i.path.file_name().unwrap_or_default().to_string_lossy().to_string());
        div()
            .id(("asset", n))
            .cursor_pointer()
            .debug_selector(move || format!("asset-{n}"))
            .on_drag(Carry(i.path.clone()), move |_, at, _, cx| cx.new(|_| Chip(shown.clone(), at)))
            .on_hover(cx.listener(move |this, on: &bool, window, _| {
                let top = f32::from(window.mouse_position().y) - 15.;
                this.nears(Facts { top, ..near.clone() }, *on)
            }))
            .on_mouse_down(MouseButton::Right, Self::aimed(cx, Some(i.path.clone())))
            .on_click(cx.listener(move |this, e: &ClickEvent, _, cx| {
                if e.click_count() == 2 {
                    let top = f32::from(e.position().y) - 15.;
                    this.regard(Facts { top, ..facts.clone() }, Hold::Pinned, cx);
                    cx.notify();
                }
            }))
    }

    fn line(&mut self, n: usize, i: &Item, cx: &mut Context<Self>) -> Div {
        let cell = |text: String, tone: u32| div().flex_none().text_size(px(12.)).text_color(rgb(tone)).child(text);
        let (detailed, long) = (self.prefs.assets == 1, i.long.clone().unwrap_or_default());
        let row = self.slab(n, i, cx).px(px(8.)).flex().items_center().rounded(px(4.));
        let row = row.hover(|s| s.bg(rgb(BAR))).when(self.regards(&i.path), |d| d.bg(rgb(BAR)));
        let name = div().truncate().child(i.name.clone());
        if !detailed {
            let place = cell(i.place.clone(), DIM).w(px(130.)).truncate();
            let row = row.h(px(30.)).gap(px(10.)).child(name.flex_1().min_w_0()).child(place);
            let long = cell(long, DIM).w(px(40.)).text_right();
            return div()
                .pb(px(2.))
                .child(row.child(long).child(cell(size(i.size), TEXT).w(px(56.)).text_right()));
        }
        let frame = div()
            .w(px(107.))
            .h(px(60.))
            .flex_none()
            .rounded(px(4.))
            .overflow_hidden()
            .bg(rgb(BAR));
        let frame = frame.children(sight(&i.path).then(|| self.still(&i.path)).flatten());
        let words = div().flex_1().min_w_0().flex().flex_col().gap(px(4.));
        let words = words.child(name).child(cell(i.place.clone(), DIM).truncate());
        let sums = div().flex_none().flex().flex_col().items_end().gap(px(4.));
        let sums = sums.child(cell(long, TEXT)).child(cell(size(i.size), DIM));
        div()
            .pb(px(2.))
            .child(row.h(px(76.)).gap(px(14.)).child(frame).child(words).child(sums))
    }

    fn tile(&mut self, n: usize, i: &Item, wide: f32, cx: &mut Context<Self>) -> Stateful<Div> {
        let frame = div().h(px((wide * 0.5625).floor())).rounded(px(4.)).overflow_hidden().bg(rgb(BAR));
        let frame = match self.playing(&i.path) {
            Some(image) => frame.child(img(image).size_full().object_fit(ObjectFit::Cover)),
            None => frame.children(self.still(&i.path)),
        };
        let part = self
            .slab(n, i, cx)
            .w(px(wide))
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(4.))
            .pb(px(18.));
        let name = i.path.file_name().unwrap_or_default().to_string_lossy().to_string();
        part.child(frame).child(div().truncate().text_size(px(12.)).child(name))
    }

    pub fn piler(&self, cx: &mut Context<Self>) -> Option<Div> {
        let m = Some(&self.media).filter(|m| m.open)?;
        let tiles = self.prefs.assets == 2;
        let shown = |i: &&Item| !tiles || sight(&i.path);
        let all = m.items.iter().flatten().filter(shown).count();
        let across = if tiles { ((self.side - 6.) / 170.).floor().max(1.) } else { 1. };
        let wide = ((self.side - 17. - 10. * (across - 1.)) / across).floor();
        let step = across as usize;
        let rows = uniform_list(
            SharedString::from(format!("assets-{}-{across}", self.prefs.assets)),
            all.div_ceil(step),
            cx.processor(move |this: &mut Self, range: std::ops::Range<usize>, _, cx| {
                let items = this.media.items.iter().flatten().filter(|i| !tiles || sight(&i.path));
                let seen = items.enumerate().skip(range.start * step).take(range.len() * step);
                let seen: Vec<(usize, Item)> = seen.map(|(n, i)| (n, i.clone())).collect();
                let row = |part: &[(usize, Item)]| match tiles {
                    true => div()
                        .flex()
                        .gap(px(10.))
                        .children(part.iter().map(|(n, i)| this.tile(*n, i, wide, cx)).collect::<Vec<_>>()),
                    false => this.line(part[0].0, &part[0].1, cx),
                };
                seen.chunks(step).map(row).collect::<Vec<_>>()
            }),
        );
        let none = match (&m.items, tiles) {
            (None, _) => "",
            (Some(items), true) if !items.is_empty() => "No videos or pictures in this project",
            _ => "No assets in this project yet",
        };
        let body = match all {
            0 => div().flex_1().p(px(16.)).text_color(rgb(DIM)).child(none).into_any_element(),
            _ => rows.flex_1().min_h_0().p(px(8.)).into_any_element(),
        };
        let said = div().flex_1().min_w_0().text_size(px(12.)).debug_selector(|| "assets-said".into());
        let said = match (m.taking, m.note.is_empty(), &m.items) {
            (Some((_, 1)), ..) => said.child("importing\u{2026}"),
            (Some((n, all)), ..) => said.child(format!("importing {n} of {all}\u{2026}")),
            (_, false, _) => said.text_color(rgb(RED)).line_clamp(2).child(m.note.clone()),
            (.., Some(items)) => {
                let bytes = items.iter().map(|i| i.size).sum();
                said.child(format!("{} \u{b7} {}", count(items.len()), size(bytes)))
            }
            _ => said,
        };
        let import = dull(button("Import\u{2026}", false), m.taking.is_some())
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
            .on_mouse_down(MouseButton::Left, shut)
            .on_mouse_down(MouseButton::Right, Self::aimed(cx, None));
        Some(pane.child(body).child(foot))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{film, scratch, shown};
    use gpui::{Entity, Modifiers, TestAppContext, VisualTestContext, point};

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
        let used = [(1, dir.join("b.mov")), (2, away.join("drone.mov")), (3, away.join("gone.mov"))];
        let items = gather(&dir, &used);
        assert_eq!(names(&items), ["A.wav", "b.mov", "drone.mov", "media/c.png", "real.ts"]);
        assert!(items[2].place.contains('/') && !items[1].place.contains('/'), "{}", items[2].place);
        assert_eq!(items[3].path, dir.join("media/c.png"));
    }

    // an imported file is copied beside the script with its date, one already in the project stays as it is,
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
        fs::write(away.join("a.mov"), "other").unwrap();
        let said = bring(&away.join("a.mov"), &dir).unwrap_err();
        assert_eq!(said, "a.mov not imported: the project folder already has a file with this name");
        assert_eq!(fs::read_to_string(dir.join("a.mov")).unwrap(), "new");
        assert!(bring(&away.join("n.pdf"), &dir).is_err() && bring(&away.join("none.mov"), &dir).is_err());
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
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
        assert!(cx.debug_bounds("asset-1").is_none() && tile.size.width > px(140.), "{tile:?}");
        to(cx, tile.center());
        until(&view, cx, "the video never played", &|o| o.playing(&film).is_some());
        to(cx, off);
        until(&view, cx, "the video never stopped", &|o| o.peek.is_none());
        view.update(cx, |o, cx| o.ingest(vec![away.join("new.mp4")], cx));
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
}
