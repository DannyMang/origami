use crate::{
    Asset, Origami, bitmap,
    feel::{ENTER, calm, enter, press},
    keys::stamp,
    knob::groove,
    land::{Carry, Chip, Part, call, kind},
    later::Act,
    mouse::down,
    ship::button,
    view::{BG, BLUE, BORDER, DIM, GREEN, INK, MUTED, TEXT, card},
    voice::defined,
};
use gpui::{
    AnyElement, App, Bounds, Context, FontWeight, MouseButton, MouseDownEvent, MouseMoveEvent, ObjectFit, PathBuilder, Pixels, RenderImage,
    StyledImage, Window, canvas, div, img, point, prelude::*, px, rgb, rgba,
};
use origami_engine::{Player, Preview, footprint};
use origami_lang::{Clip, Kind, Timeline};
use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};

const WIDE: f32 = 278.;

#[derive(Clone, Copy, PartialEq)]
pub enum Hold {
    Pinned,
    Loose,
    Tile,
}

#[derive(Default)]
pub struct Brood {
    over: Option<(Facts, Instant)>,
    due: bool,
    left: Option<Instant>,
    card: bool,
}

#[derive(Clone)]
pub struct Facts {
    pub path: PathBuf,
    pub size: String,
    pub place: String,
    pub top: f32,
}

pub struct Peek {
    row: usize,
    facts: Option<Facts>,
    hold: Hold,
    tl: Arc<Timeline>,
    t: f64,
    part: (f64, f64),
    held: Option<(bool, f32)>,
    run: Option<(Instant, f64, Option<Player>)>,
    cued: bool,
    image: Option<Arc<RenderImage>>,
    shown: Option<i64>,
    rough: bool,
    busy: bool,
}

impl Peek {
    fn wide(&self) -> f32 {
        if self.facts.is_some() { 256. } else { WIDE }
    }

    fn new(row: usize, tl: Timeline) -> Self {
        Self {
            row,
            facts: None,
            hold: Hold::Pinned,
            part: (0., tl.duration),
            held: None,
            tl: Arc::new(tl),
            t: 0.,
            run: None,
            cued: false,
            image: None,
            shown: None,
            rough: false,
            busy: false,
        }
    }

    fn cuts(&self) -> bool {
        let runs = |c: &Clip| matches!(c.kind, Kind::Video | Kind::Sound);
        self.hold == Hold::Pinned && self.facts.is_some() && self.tl.clips.first().is_some_and(runs)
    }

    fn frame(&self) -> f64 {
        1. / self.tl.fps.max(1) as f64
    }

    fn seek(&mut self, t: f64) {
        let last = (self.tl.duration - self.frame()).max(0.);
        (self.cued, self.run, self.t) = (false, None, t.clamp(0., last));
    }

    fn mark(&mut self, out: bool, t: f64) {
        let (frame, all) = (self.frame(), self.tl.duration);
        let t = if out { t } else { t.min((all - frame).max(0.)) };
        let t = down((t / frame).round() * frame, 1e3);
        let (a, b) = self.part;
        self.part = match out {
            true if t > all - frame / 2. => (a, all),
            true => (if a < t { a } else { 0. }, t),
            false => (t, if b > t { b } else { all }),
        };
    }

    fn part(&self) -> Part {
        let ((a, b), all) = (self.part, self.tl.duration);
        (self.cuts() && (a > 0. || b < all)).then(|| (a, (b < all).then_some(b)))
    }
}

impl Origami {
    pub fn glance(&mut self, row: usize, cx: &mut Context<Self>) {
        let linked = |c: &&Clip| matches!(c.kind, Kind::Video | Kind::Sound) && self.owns(c, row);
        if let Some(c) = self.tl.clips.iter().find(linked) {
            let clip = Clip {
                start: 0.,
                end: c.end - c.start,
                z: 0,
                ..c.clone()
            };
            let tl = Timeline {
                fps: self.tl.fps,
                size: self.tl.size,
                duration: clip.end,
                preview: self.tl.preview.clone(),
                proxy: self.tl.proxy,
                clips: vec![clip],
                ..Default::default()
            };
            return self.peek = Some(Peek::new(row, tl));
        }
        let Some(line) = self.lines.get(row).map(|l| l.trim_start()) else {
            return;
        };
        let named = defined(line);
        let Some(name) = named
            .filter(|_| line.contains("video(") || line.contains("sound("))
            .and_then(|l| l.split('=').next())
        else {
            return;
        };
        let (script, src) = (self.script.clone(), format!("{}\n{}\n", self.lines[..=row].join("\n"), name.trim()));
        let seen = async move { origami_lang::peek(&script, &src, footprint) };
        Self::job(cx, seen, move |this, tl, cx| {
            this.peek = tl.ok().filter(|tl| tl.duration > 0.).map(|tl| Peek::new(row, tl));
            cx.notify();
        });
    }

    pub fn regards(&self, path: &Path) -> bool {
        let open = |p: &Peek| p.facts.as_ref().is_some_and(|f| f.path == path);
        self.peek.as_ref().is_some_and(open)
    }

    pub fn nears(&mut self, facts: Facts, on: bool) {
        let b = &mut self.brood;
        if on {
            (b.over, b.due) = (Some((facts, Instant::now())), true);
        } else if b.over.as_ref().is_some_and(|o| o.0.path == facts.path) {
            (b.over, b.due, b.left) = (None, false, Some(Instant::now()));
        }
    }

    pub fn brew(&mut self, cx: &mut Context<Self>) {
        if !self.media.open {
            self.brood = Brood::default();
            return;
        }
        let tiles = self.prefs.assets == 2;
        let still = self.menu.is_empty() && !self.posed() && !cx.has_active_drag();
        if self.eyeing {
            return;
        }
        let loose = self.peek.as_ref().is_some_and(|p| p.hold != Hold::Pinned);
        if !still && loose {
            return self.blink(cx);
        }
        let wait = Duration::from_millis(match (tiles, loose) {
            (true, _) => 120,
            (_, true) => 80,
            _ => 450,
        });
        let due = self.brood.due && still && !(tiles && calm());
        let over = self.brood.over.as_ref().filter(|o| due && o.1.elapsed() > wait);
        if let Some(facts) = over.map(|o| o.0.clone()) {
            self.brood.due = false;
            if (loose || self.peek.is_none()) && !self.regards(&facts.path) {
                self.regard(facts, if tiles { Hold::Tile } else { Hold::Loose }, cx);
            }
        }
        let back = self.brood.over.as_ref().is_some_and(|o| self.regards(&o.0.path));
        if self.brood.left.is_some_and(|l| l.elapsed() > Duration::from_millis(200)) {
            self.brood.left = None;
            if loose && !back && !self.brood.card {
                self.blink(cx);
                cx.notify();
            }
        }
    }

    pub fn playing(&self, path: &Path) -> Option<Arc<RenderImage>> {
        let shown = |p: &&Peek| p.hold == Hold::Tile && p.facts.as_ref().is_some_and(|f| f.path == path);
        self.peek.as_ref().filter(shown)?.image.clone()
    }

    pub fn regard(&mut self, facts: Facts, hold: Hold, cx: &mut Context<Self>) {
        if self.regards(&facts.path) {
            return match self.peek.as_mut().filter(|p| p.hold != Hold::Pinned) {
                Some(p) => (p.hold, p.cued, p.run, p.facts) = (Hold::Pinned, false, None, Some(facts)),
                None => self.blink(cx),
            };
        }
        let script = self.script.clone();
        let dir = script.parent().unwrap_or(&script);
        let code = kind(&facts.path)
            .filter(|kind| *kind != "captions")
            .map(|kind| call(&facts.path, kind, dir, 1.));
        let seen = async move { origami_lang::peek(&script, &code?, footprint).ok() };
        Self::job(cx, seen, move |this, tl, cx| {
            let near = this.brood.over.as_ref().is_some_and(|o| o.0.path == facts.path);
            if hold != Hold::Pinned && !near {
                return;
            }
            this.blink(cx);
            let mut tl = tl.unwrap_or_default();
            tl.fps = this.tl.fps.max(1);
            let mut peek = Peek::new(0, tl);
            (peek.facts, peek.hold) = (Some(facts), hold);
            peek.run = (hold == Hold::Tile).then(|| (Instant::now(), 0., None));
            this.peek = Some(peek);
            cx.notify();
        });
    }

    pub fn blink(&mut self, cx: &mut Context<Self>) {
        let Some(p) = self.peek.take() else { return };
        self.brood.card = false;
        if let Some(image) = p.image {
            crate::shed(image, cx);
        }
        self.scout = Arc::default();
        self.room(cx);
    }

    pub fn unpin(&mut self, cx: &mut Context<Self>) {
        if self.peek.as_ref().is_some_and(|p| p.facts.is_none()) {
            self.blink(cx);
            cx.notify();
        }
    }

    pub fn gaze(&mut self, cx: &mut Context<Self>) {
        let Some(p) = self.peek.as_mut() else { return };
        if let Some((since, t0, player)) = &p.run {
            let t = player.as_ref().map_or(t0 + since.elapsed().as_secs_f64(), Player::time);
            match t < p.tl.duration && !player.as_ref().is_some_and(Player::done) {
                true => p.t = t,
                false => (p.run, p.t) = (None, 0.),
            }
            cx.notify();
        }
        let fps = p.tl.fps.max(1) as f64;
        let want = (p.t * fps).round() as i64;
        let seen = |c: &Clip| c.video || c.kind == Kind::Image;
        if p.busy || p.shown == Some(want) && (!p.rough || self.eyeing) || !p.tl.clips.iter().any(seen) {
            return;
        }
        p.busy = true;
        let (scout, tl, fast) = (self.scout.clone(), p.tl.clone(), self.eyeing && p.tl.proxy);
        let (w, h) = Preview::size(&tl, (WIDE * self.dense) as f64, false);
        let job = tl.clone();
        let draw = async move {
            let mut scout = scout.lock().unwrap();
            scout.fast = fast;
            (scout.frame(&job, want as f64 / fps, (w, h)), scout.rough)
        };
        Self::job(cx, draw, move |this, (px, rough), cx| {
            let image = bitmap(px, w, h);
            let old = match this.peek.as_mut().filter(|p| Arc::ptr_eq(&p.tl, &tl)) {
                Some(p) => {
                    (p.busy, p.shown, p.rough) = (false, Some(want), rough);
                    p.image.replace(image)
                }
                None => Some(image),
            };
            if let Some(old) = old {
                cx.drop_image(old, None);
            }
            cx.notify();
        });
    }

    fn eye(&mut self, cx: &mut Context<Self>) {
        let Some(p) = self.peek.as_mut() else { return };
        (p.cued, p.run) = (!p.cued && p.run.is_none(), None);
        if !p.cued {
            return;
        }
        self.player = None;
        let (tl, job, t) = (p.tl.clone(), p.tl.clone(), p.t);
        let plan = async move { Player::plan(&job, t, 1.).and_then(Player::new) };
        Self::job(cx, plan, move |this, made, cx| {
            if let Some(p) = this.peek.as_mut().filter(|p| p.cued && p.t == t && Arc::ptr_eq(&p.tl, &tl)) {
                (p.cued, p.run) = (false, Some((Instant::now(), t, made.ok().inspect(Player::play))));
                cx.notify();
            }
        });
    }

    fn perch(&self, window: &Window) -> Option<(f32, f32)> {
        let p = self.peek.as_ref().filter(|p| p.hold != Hold::Tile)?;
        let (w, h) = (f32::from(window.viewport_size().width), f32::from(window.viewport_size().height));
        let tall = match p.tl.clips.first() {
            Some(c) if c.video || c.kind == Kind::Image => 230.,
            Some(_) => 130.,
            None => 0.,
        };
        if let Some(f) = &p.facts {
            let tall = tall + if p.cuts() { 62. } else { 0. };
            return Some((w - self.side - 288., f.top.min(h - 158. - tall).max(0.)));
        }
        let y = self.line_y(p.row)?;
        Some((
            (w - self.side + self.gutter()).min(w - WIDE - 26.),
            if y + self.row() + tall > h - 28. {
                (y - tall).max(8.)
            } else {
                y + self.row()
            },
        ))
    }

    pub fn scan(&mut self, x: Pixels, window: &Window) {
        let Some((left, _)) = self.perch(window) else { return };
        let Some(p) = self.peek.as_mut() else { return };
        let (off, all) = (p.held.map_or(0., |h| h.1), p.tl.duration);
        let t = ((f32::from(x) - left - 11. - off) / p.wide()) as f64 * all;
        let Some((out, _)) = p.held else { return p.seek(t) };
        let (a, b) = p.part;
        let t = match out {
            true => t.clamp(a + p.frame(), all.max(a + p.frame())),
            false => t.clamp(0., (b - p.frame()).max(0.)),
        };
        p.mark(out, t);
        p.seek(if out { p.part.1 - p.frame() } else { p.part.0 });
    }

    fn nip(&mut self, out: bool, x: Pixels, window: &Window) {
        let Some((left, _)) = self.perch(window) else { return };
        if let Some(p) = self.peek.as_mut() {
            let end = if out { p.part.1 } else { p.part.0 };
            let at = left + 11. + (end / p.tl.duration) as f32 * p.wide();
            (p.held, self.eyeing) = (Some((out, f32::from(x) - at)), true);
        }
    }

    pub fn drive(&mut self, k: &str, again: bool, cx: &mut Context<Self>) -> bool {
        let Some(p) = self.peek.as_mut().filter(|p| p.cuts()) else {
            return false;
        };
        let (t, frame) = (p.t, p.frame());
        let step = |by: f64| ((t / frame).round() + by) * frame;
        let stops = [0., p.part.0, p.part.1 - frame, p.tl.duration - frame];
        match (k, self.prefs.plain(k)) {
            ("i" | "I", _) => p.mark(false, t),
            ("o" | "O", _) => p.mark(true, t + frame),
            (_, "left") => p.seek(step(-1.)),
            (_, "right") => p.seek(step(1.)),
            (_, "up") => p.seek(stops.into_iter().rfind(|s| *s < t - frame / 2.).unwrap_or(0.)),
            (_, "down") => p.seek(stops.into_iter().find(|s| *s > t + frame / 2.).unwrap_or(t)),
            (_, "space") if !again => self.eye(cx),
            ("enter", _) if !again => self.embed(cx),
            (_, "space") | ("enter", _) => {}
            _ => return false,
        }
        true
    }

    fn embed(&mut self, cx: &mut Context<Self>) {
        let made = self.peek.as_ref().and_then(|p| Some((p.facts.as_ref()?.path.clone(), p.part())));
        match made {
            Some((path, _)) if self.copied(&path).is_some() => self.note = "that file is still being copied".into(),
            Some((path, part)) => self.act(Act::Put(path, part), cx),
            None => {}
        }
    }

    pub fn peep(&mut self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.media.open && self.peek.as_ref().is_some_and(|p| p.facts.is_some()) {
            self.blink(cx);
        }
        if cx.has_active_drag() {
            return None;
        }
        let (left, top) = self.perch(window)?;
        let c = self.peek.as_ref()?.tl.clips.first().cloned();
        let sound = c.as_ref().filter(|c| !c.video && c.kind != Kind::Image);
        let mut bars: Vec<f32> = match sound.and_then(|c| Some((c, self.asset(c.src.clone(), &c.src, None)?))) {
            Some((c, Asset::Wave(w))) => {
                let b = (((c.src_in + c.end * c.speed) * 20.) as usize).min(w.len());
                let part = &w[((c.src_in * 20.) as usize).min(b)..b];
                part.chunks((part.len() / 139).max(1))
                    .map(|c| c.iter().fold(0., |m: f32, &p| m.max(p)))
                    .collect()
            }
            _ => vec![],
        };
        if c.as_ref().is_some_and(|c| c.reverse) {
            bars.reverse();
        }
        let p = self.peek.as_ref()?;
        let (wide, done) = (p.wide(), (p.t / p.tl.duration.max(0.001)) as f32);
        let wave = move |b: Bounds<Pixels>, _, window: &mut Window, _: &mut App| {
            let w = b.size.width / bars.len().max(1) as f32;
            for (i, bar) in bars.iter().enumerate() {
                let (x, tall) = (b.origin.x + w * i as f32, b.size.height * bar.max(0.04));
                let y = b.origin.y + (b.size.height - tall) / 2.;
                let mut shape = PathBuilder::fill();
                shape.add_polygon(
                    &[point(x, y), point(x + w * 0.6, y), point(x + w * 0.6, y + tall), point(x, y + tall)],
                    true,
                );
                if let Ok(shape) = shape.build() {
                    let ink = if (i as f32) < done * bars.len() as f32 { BLUE } else { GREEN };
                    window.paint_path(shape, rgba(ink << 8 | 0xc0));
                }
            }
        };
        let tall = px((wide * 0.5625).floor());
        let media = c.as_ref().map(|_| match (sound.is_none(), &p.image) {
            (true, Some(i)) => {
                let poster = div().h(tall).debug_selector(|| "peek-poster".into());
                poster.child(img(i.clone()).size_full().object_fit(ObjectFit::Cover))
            }
            (true, None) => div().h(tall).bg(rgb(BG)),
            _ => div().h(px(56.)).child(canvas(|_, _, _| (), wave).size_full()),
        });
        let play = press(div(), "peek-press")
            .size(px(24.))
            .flex_none()
            .rounded_full()
            .bg(rgb(BORDER))
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(10.))
            .cursor_pointer()
            .hover(|s| s.bg(rgb(DIM)).text_color(rgb(INK)))
            .debug_selector(|| "peek-play".into())
            .child(if p.cued || p.run.is_some() { "||" } else { "\u{25b6}" })
            .on_mouse_down(MouseButton::Left, Self::touch(cx, |this, _, _, cx| this.eye(cx)));
        let (cuts, (a, b)) = (p.cuts(), p.part);
        let spot = |t: f64| (t / p.tl.duration.max(0.001)) as f32 * wide;
        let kept = div().absolute().left(px(spot(a))).w(px(spot(b) - spot(a))).h_full().bg(rgb(BLUE));
        let dot = groove(done * wide, rgba(0)).bg(rgba(0)).absolute().inset_0();
        let track = div().w_full().h(px(4.)).rounded(px(2.)).bg(rgb(BORDER)).child(kept).child(dot);
        let end = |out: bool| {
            let (x, inset) = if out { (spot(b) + 1., -1.) } else { (spot(a) - 11., 7.) };
            let grip = div().absolute().left(px(inset)).w(px(4.)).h_full().rounded(px(1.)).bg(rgb(TEXT));
            div()
                .absolute()
                .top(px(-2.))
                .left(px(x))
                .w(px(10.))
                .h(px(18.))
                .cursor_col_resize()
                .debug_selector(move || format!("peek-{}", if out { "out" } else { "in" }))
                .on_mouse_down(
                    MouseButton::Left,
                    Self::touch(cx, move |this, e: &MouseDownEvent, window, _| this.nip(out, e.position.x, window)),
                )
                .child(grip)
        };
        let marks = cuts.then(|| {
            let said = |label: &'static str, t: f64| {
                let label = div().text_color(rgb(MUTED)).child(label);
                div().flex().gap(px(6.)).child(label).child(stamp(t))
            };
            let long = ((b * 100.).round() - (a * 100.).round()) / 100.;
            let long = div().text_color(rgb(BLUE)).child(format!("{long:.2} s"));
            let row = div().flex().justify_between().whitespace_nowrap();
            row.child(said("in", a)).child(said("out", b)).child(long)
        });
        let add = cuts.then(|| {
            button("Add this part", false)
                .debug_selector(|| "peek-add".into())
                .px(px(12.))
                .justify_between()
                .child(div().text_size(px(11.)).text_color(rgb(DIM)).child("\u{21b5}"))
                .on_mouse_down(MouseButton::Left, Self::touch(cx, |this, _, _, cx| this.embed(cx)))
        });
        let held = p.facts.as_ref().filter(|f| cuts && self.copied(&f.path).is_none()).map(|f| {
            let name = f.path.file_name().unwrap_or_default().to_string_lossy().to_string();
            (Carry(f.path.clone(), p.part()), name)
        });
        let bar = div()
            .h(px(14.))
            .flex()
            .items_center()
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                Self::touch(cx, |this, e: &MouseDownEvent, window, _| {
                    this.eyeing = true;
                    this.peek.iter_mut().for_each(|p| p.held = None);
                    this.scan(e.position.x, window);
                }),
            )
            .map(|d| match cuts {
                true => d.child(track).child(end(false)).child(end(true)),
                false => d.child(groove(done * wide, rgb(BLUE)).w_full()),
            })
            .debug_selector(|| "peek-bar".into());
        let about = c.as_ref().filter(|_| p.facts.is_none()).map(|c| match c.video {
            true => format!("{}\u{d7}{}{}", c.w, c.h, if c.audio { " \u{b7} sound" } else { "" }),
            false => c.src.rsplit('/').next().unwrap_or_default().to_string(),
        });
        let runs = c.as_ref().filter(|c| c.kind != Kind::Image).map(|_| {
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(play)
                .child(format!("{} / {}", stamp(p.t), stamp(p.tl.duration)))
                .child(div().flex_1())
                .children(about.map(|about| div().text_color(rgb(DIM)).whitespace_nowrap().child(about)))
        });
        let facts = p.facts.as_ref().map(|f| {
            let fact = |label: &'static str, value: String| {
                let row = div().flex().gap(px(8.));
                row.child(div().w(px(64.)).flex_none().text_color(rgb(MUTED)).child(label))
                    .child(div().min_w_0().truncate().child(value))
            };
            let secs = p.tl.duration.round() as u64;
            let long = runs.is_some().then(|| fact("Length", format!("{}:{:02}", secs / 60, secs % 60)));
            let seen = c.as_ref().filter(|_| sound.is_none());
            let name = f.path.file_name().unwrap_or_default().to_string_lossy().to_string();
            let name = div()
                .min_w_0()
                .truncate()
                .text_size(px(14.))
                .font_weight(FontWeight::SEMIBOLD)
                .child(name);
            div()
                .flex()
                .flex_col()
                .gap(px(4.))
                .when(c.is_some(), |d| d.pt(px(10.)).border_t_1().border_color(rgb(BORDER)))
                .debug_selector(|| "peek-facts".into())
                .child(div().pb(px(4.)).flex().items_center().gap(px(4.)).child(name))
                .children(long)
                .children(seen.map(|c| fact("Picture", format!("{} \u{d7} {}", c.w, c.h))))
                .child(fact("Size", f.size.clone()))
                .child(fact(if f.place.contains('/') { "Folder" } else { "Modified" }, f.place.clone()))
        });
        let shown = card()
            .id("peek")
            .on_hover(cx.listener(|this, on: &bool, _, _| {
                (this.brood.card, this.brood.left) = (*on, (!on).then(Instant::now));
            }))
            .absolute()
            .left(px(left))
            .top(px(top))
            .w(px(wide + 22.))
            .p(px(10.))
            .flex()
            .flex_col()
            .gap_2()
            .text_size(px(12.))
            .text_color(rgb(TEXT))
            .occlude()
            .capture_any_mouse_down(cx.listener(|this, _, _, _| this.menu = ""))
            .on_mouse_down_out(cx.listener(|this, _, _, cx| this.unpin(cx)))
            .on_mouse_move(cx.listener(|this, e: &MouseMoveEvent, window, cx| {
                if this.eyeing {
                    this.scan(e.position.x, window);
                    cx.notify();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.release();
                    cx.notify();
                }),
            )
            .children(media.map(|media| {
                let media = media
                    .rounded(px(3.))
                    .overflow_hidden()
                    .id("peek-media")
                    .debug_selector(|| "peek-media".into());
                media.when_some(held, |d, (carry, name)| {
                    d.on_drag(carry, move |_, at, _, cx| cx.new(|_| Chip(name.clone(), at)))
                })
            }))
            .children(runs.is_some().then_some(bar))
            .children(runs)
            .children(marks)
            .children(add)
            .children(facts);
        Some(enter(div().absolute().top_0().left_0().child(shown), "peek-enter", ENTER, true))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{Modifiers, point};

    // the hover preview of a sound whose file could not be read still shows, without a waveform, instead of crashing
    #[gpui::test]
    fn unread_sounds_still_preview(cx: &mut gpui::TestAppContext) {
        let dir = std::env::temp_dir().join("origami-peek-sound-test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let made = origami_lang::ffmpeg()
            .args(["-v", "error", "-f", "lavfi", "-i", "sine=d=2"])
            .arg(dir.join("s.wav"))
            .status();
        assert!(made.unwrap().success());
        let src = "sound(\"s.wav\").trim(1)";
        std::fs::write(dir.join("edit.js"), src).unwrap();
        let tl = origami_lang::eval(&dir.join("edit.js"), false, footprint).unwrap();
        let (view, cx) = crate::tests::shown(cx, false, |app, _| {
            (app.script, app.lines) = (dir.join("edit.js"), vec![src.into()]);
            app.assets.insert(tl.clips[0].src.clone(), Some(Asset::Wave(vec![])));
            app.peek = Some(Peek::new(0, tl));
        });
        cx.run_until_parked();
        assert!(view.update_in(cx, |o, window, cx| o.peep(window, cx).is_some()));
    }

    // playing the hover preview prepares its sound without holding up the window, starts once that is done, and
    // pressing again stops it, also while it is still being prepared
    #[gpui::test]
    fn previews_play_once_their_sound_is_ready(cx: &mut gpui::TestAppContext) {
        let path = crate::tests::scratch("peek-play").join("edit.js");
        std::fs::write(&path, "color(\"#203040\").for(4)\n").unwrap();
        let tl = origami_lang::eval(&path, false, footprint).unwrap();
        let (view, cx) = crate::tests::shown(cx, false, |app, _| app.peek = Some(Peek::new(0, tl)));
        let press = |cx: &mut gpui::VisualTestContext| {
            view.update(cx, |o, cx| {
                o.eye(cx);
                let p = o.peek.as_ref().unwrap();
                (p.cued, p.run.is_some())
            })
        };
        let runs = |cx: &mut gpui::VisualTestContext| view.update(cx, |o, _| o.peek.as_ref().unwrap().run.is_some());
        assert_eq!(press(cx), (true, false));
        assert_eq!(press(cx), (false, false));
        cx.run_until_parked();
        assert!(!runs(cx));
        assert_eq!(press(cx), (true, false));
        cx.run_until_parked();
        assert!(runs(cx));
        assert_eq!(press(cx), (false, false));
    }

    // a triple click on a line that a reload just took away does nothing instead of crashing
    #[gpui::test]
    fn triple_clicks_past_a_shorter_reload(cx: &mut gpui::TestAppContext) {
        use gpui::{MouseDownEvent, MouseUpEvent};
        let path = crate::tests::scratch("peek-reload").join("edit.js");
        std::fs::write(&path, "stack(\n  color(\"#203040\").for(1),\n  color(\"#203040\").for(1),\n)\n").unwrap();
        let (view, cx) = crate::tests::shown(cx, true, |app, cx| app.open(path.clone(), cx));
        cx.run_until_parked();
        let at = view.update_in(cx, |o, window, _| {
            let w = f32::from(window.viewport_size().width);
            point(px(w - o.side + o.inset() + 4.), px(o.head() + 3.5 * o.row()))
        });
        for click_count in 1..=3 {
            if click_count == 3 {
                std::fs::write(&path, "color(\"#203040\").for(1)\n").unwrap();
                view.update(cx, |o, cx| o.watch(cx));
            }
            let (button, modifiers) = (MouseButton::Left, Modifiers::default());
            cx.simulate_event(MouseDownEvent {
                position: at,
                button,
                modifiers,
                click_count,
                first_mouse: false,
            });
            cx.simulate_event(MouseUpEvent {
                position: at,
                button,
                modifiers,
                click_count,
            });
        }
        assert_eq!(view.update(cx, |o, _| (o.lines.len(), o.peek.is_none())), (1, true));
    }

    // a triple click on a named video that the timeline does not play yet previews it
    #[gpui::test]
    fn unused_videos_preview(cx: &mut gpui::TestAppContext) {
        let (dir, src) = (crate::tests::scratch("peek-named"), "const v = video(\"v.mp4\")");
        crate::tests::film(&dir.join("v.mp4"), "color=red:s=64x36:r=30:d=2", &[]);
        std::fs::write(dir.join("edit.js"), src).unwrap();
        let (view, cx) = crate::tests::shown(cx, false, |app, _| {
            (app.script, app.lines) = (dir.join("edit.js"), vec![src.into()]);
        });
        view.update(cx, |o, cx| o.glance(0, cx));
        cx.run_until_parked();
        let held = view.update(cx, |o, _| o.peek.as_ref().map(|p| (p.row, p.tl.duration)));
        assert_eq!(held, Some((0, 2.)));
    }

    // closing the hover preview frees the frames it held, and the next one uses the cache size from settings.
    // opening another project closes it too
    #[gpui::test]
    fn closed_previews_keep_nothing(cx: &mut gpui::TestAppContext) {
        let (view, cx) = crate::tests::shown(cx, false, |_, _| {});
        view.update(cx, |o, cx| {
            let was = o.scout.clone();
            (o.prefs.cache, o.peek) = (512, Some(Peek::new(0, Timeline::default())));
            o.blink(cx);
            assert_eq!((Arc::strong_count(&was), o.scout.lock().unwrap().room), (1, 512 << 20));
            let kept = o.scout.clone();
            o.blink(cx);
            assert!(Arc::ptr_eq(&kept, &o.scout));
            o.peek = Some(Peek::new(0, Timeline::default()));
            o.open(crate::tests::scratch("peek-open").join("edit.js"), cx);
            assert!(o.peek.is_none() && !Arc::ptr_eq(&kept, &o.scout));
        });
    }

    // dragging along the hover preview's bar moves its playhead, even when the pointer leaves the bar, until release
    #[gpui::test]
    fn scrub(cx: &mut gpui::TestAppContext) {
        let path = std::env::temp_dir().join("origami-peek-test.js");
        std::fs::write(&path, "stack(color(\"#203040\").for(4))\n").unwrap();
        let tl = origami_lang::eval(&path, false, footprint).unwrap();
        let (view, cx) = crate::tests::shown(cx, false, |app, _| {
            (app.script, app.lines) = (path.clone(), vec!["stack(color(\"#203040\").for(4))".into()]);
            app.peek = Some(Peek::new(0, tl));
        });
        let (left, top) = view.update_in(cx, |o, window, _| o.perch(window)).unwrap();
        cx.run_until_parked();
        let bar = |f: f32| point(px(left + 11. + f * WIDE), px(top + 11. + 156. + 8. + 7.));
        let at = |cx: &mut gpui::VisualTestContext| view.update(cx, |o, _| (o.peek.as_ref().unwrap().t, o.eyeing));
        cx.simulate_mouse_move(bar(0.5), None, Modifiers::default());
        cx.simulate_mouse_down(bar(0.5), MouseButton::Left, Modifiers::default());
        assert!(at(cx).1);
        cx.simulate_mouse_move(bar(0.25), Some(MouseButton::Left), Modifiers::default());
        assert!((at(cx).0 - 1.).abs() < 0.05, "{:?}", at(cx));
        cx.simulate_mouse_up(bar(0.25), MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_move(bar(0.9), None, Modifiers::default());
        cx.simulate_mouse_move(point(px(left - 300.), px(top + 300.)), None, Modifiers::default());
        assert!((at(cx).0 - 1.).abs() < 0.05 && !at(cx).1, "{:?}", at(cx));
        cx.simulate_mouse_down(bar(0.5), MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_move(
            point(px(left - 300.), px(top + 300.)),
            Some(MouseButton::Left),
            Modifiers::default(),
        );
        cx.simulate_mouse_up(point(px(left - 300.), px(top + 300.)), MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_move(bar(0.9), None, Modifiers::default());
        assert!(!at(cx).1 && at(cx).0 < 0.05, "{:?}", at(cx));
    }

    // the player that a triple click opens over the code goes away when typing goes on or on a click anywhere else, and
    // stays while its own buttons are used
    #[gpui::test]
    fn players_leave_the_code_free(cx: &mut gpui::TestAppContext) {
        let src = "stack(color(\"#203040\").for(4))";
        let (view, cx) = crate::tests::window(cx, "peek-leaves", src);
        let open = |cx: &mut gpui::VisualTestContext| {
            view.update_in(cx, |o, window, cx| {
                window.focus(&o.focus);
                (o.cursor, o.peek) = (Some((0, 0)), Some(Peek::new(0, (*o.tl).clone())));
                cx.notify();
            });
            cx.run_until_parked();
        };
        let shown = |cx: &mut gpui::VisualTestContext| view.update(cx, |o, _| o.peek.is_some());
        open(cx);
        let play = cx.debug_bounds("peek-play").unwrap().center();
        cx.simulate_click(play, Modifiers::default());
        assert!(shown(cx));
        cx.simulate_keystrokes("x");
        assert_eq!((shown(cx), view.update(cx, |o, _| o.lines[0].starts_with("xstack"))), (false, true));
        open(cx);
        cx.simulate_click(point(px(200.), px(200.)), Modifiers::default());
        assert!(!shown(cx));
    }

    fn player<'a>(cx: &'a mut gpui::TestAppContext, name: &str, file: &str) -> (gpui::Entity<Origami>, &'a mut gpui::VisualTestContext) {
        crate::tests::MUTE.set(true);
        let dir = crate::tests::scratch(name);
        crate::tests::film(&dir.join("shot.mp4"), "testsrc2=s=64x36:r=30:d=4", &["-an"]);
        crate::tests::film(&dir.join("beat.wav"), "sine=d=4", &[]);
        std::fs::write(dir.join("edit.js"), "stack(\n  color(\"#203040\").for(9),\n)\n").unwrap();
        let (view, cx) = crate::tests::shown(cx, true, |o, cx| o.open(dir.join("edit.js"), cx));
        crate::tests::settle(&view, cx);
        let file = dir.join(file);
        view.update(cx, |o, cx| {
            o.pile(cx);
            o.t = 1.;
            let facts = Facts {
                path: file.clone(),
                size: String::new(),
                place: String::new(),
                top: 0.,
            };
            o.regard(facts, Hold::Pinned, cx);
        });
        cx.run_until_parked();
        assert!(view.update(cx, |o, _| o.regards(&file)));
        (view, cx)
    }

    fn at(view: &gpui::Entity<Origami>, cx: &mut gpui::VisualTestContext) -> [f64; 4] {
        view.update(cx, |o, _| {
            let p = o.peek.as_ref().unwrap();
            [p.t, p.part.0, p.part.1, o.t].map(|t| (t * 30.).round())
        })
    }

    fn lands(view: &gpui::Entity<Origami>, cx: &mut gpui::VisualTestContext, name: &str) -> (Vec<String>, (f64, f64, f64)) {
        for _ in 0..4 {
            crate::tests::settle(view, cx);
        }
        view.update(cx, |o, _| {
            let near = |t: f64| (t * 100.).round() / 100.;
            let c =
                o.tl.clips
                    .iter()
                    .find(|c| c.src.ends_with(name))
                    .unwrap_or_else(|| panic!("{:?} {}", o.lines, o.note));
            (o.lines.clone(), (near(c.start), near(c.end - c.start), near(c.src_in)))
        })
    }

    // while a file's player is open the arrows, I, O and Space act on it and leave the timeline alone, Enter adds the marked
    // part at the playhead as one undo step with the frame shown at O as its last and never empty, and once it is closed the keys are the
    // timeline's again
    #[gpui::test]
    fn marks_add_a_part(cx: &mut gpui::TestAppContext) {
        let (view, cx) = player(cx, "peek-marks", "shot.mp4");
        assert_eq!(at(&view, cx), [0., 0., 120., 30.]);
        for (keys, want) in [
            ("right right right left", [2., 0., 120., 30.]),
            ("i", [2., 2., 120., 30.]),
            ("down", [119., 2., 120., 30.]),
            ("o", [119., 2., 120., 30.]),
            ("left left o", [117., 2., 118., 30.]),
            ("up", [2., 2., 118., 30.]),
            ("down", [117., 2., 118., 30.]),
            ("up", [2., 2., 118., 30.]),
            ("up o", [0., 0., 1., 30.]),
            ("right right i", [2., 2., 120., 30.]),
            ("down left left left o up", [2., 2., 117., 30.]),
        ] {
            cx.simulate_keystrokes(keys);
            assert_eq!(at(&view, cx), want, "{keys}");
        }
        view.update(cx, |o, _| o.peek.as_mut().unwrap().t = 3.99);
        cx.simulate_keystrokes("i");
        assert_eq!(at(&view, cx)[1..3], [119., 120.]);
        cx.simulate_keystrokes("up up right right i down left left left o up");
        assert_eq!(at(&view, cx), [2., 2., 117., 30.]);
        cx.simulate_keystrokes("space");
        cx.run_until_parked();
        assert!(view.update(cx, |o, _| o.player.is_none() && o.peek.as_ref().unwrap().run.is_some()));
        cx.simulate_keystrokes("space enter");
        let (lines, spot) = lands(&view, cx, "shot.mp4");
        assert_eq!(spot, (1., 3.83, 0.07));
        assert!(
            lines.contains(&"const shot = video(\"shot.mp4\").trim(0.066, 3.9)".into()),
            "{lines:?}"
        );
        view.update(cx, |o, _| {
            assert_eq!(o.past.len(), 1);
            o.undo();
            assert!(!o.lines.iter().any(|l| l.contains("shot")));
            o.media.held = false;
            o.t = 1.;
        });
        for _ in 0..4 {
            crate::tests::settle(&view, cx);
        }
        cx.simulate_keystrokes("escape right i o");
        assert!(view.update(cx, |o, _| o.peek.is_none() && (o.t * 30.).round() == 31.));
    }

    // a file added from its player without marks goes in whole, and only a start leaves the end of the file open
    #[gpui::test]
    fn no_marks_add_it_all(cx: &mut gpui::TestAppContext) {
        let (view, cx) = player(cx, "peek-whole", "beat.wav");
        cx.simulate_keystrokes("enter");
        let (lines, _) = lands(&view, cx, "beat.wav");
        assert!(lines.contains(&"const beat = sound(\"beat.wav\")".into()), "{lines:?}");
        view.update(cx, |o, _| (o.undo(), o.t = 1.));
        for _ in 0..4 {
            crate::tests::settle(&view, cx);
        }
        cx.simulate_keystrokes("right right right i");
        let add = cx.debug_bounds("peek-add").unwrap().center();
        cx.simulate_click(add, Modifiers::default());
        let (lines, _) = lands(&view, cx, "beat.wav");
        assert!(lines.contains(&"const beat = sound(\"beat.wav\").trim(0.1)".into()), "{lines:?}");
    }

    // the playhead's dot scrubs also where it lies on a mark, the ends of the bar drag the marks without crossing, a press
    // on an end moves nothing, and the picture or the waveform
    // dragged to the timeline lands only the marked part where it is let go
    #[gpui::test]
    fn ends_and_pictures_drag(cx: &mut gpui::TestAppContext) {
        for (name, file) in [("peek-drag-film", "shot.mp4"), ("peek-drag-sound", "beat.wav")] {
            let (view, cx) = player(cx, name, file);
            let left = Some(MouseButton::Left);
            let drag = |cx: &mut gpui::VisualTestContext, end: &'static str, by: f32| {
                let grip = cx.debug_bounds(end).unwrap();
                let x = if end == "peek-in" {
                    grip.left() + px(3.)
                } else {
                    grip.right() - px(3.)
                };
                let from = point(x, grip.center().y);
                cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
                cx.simulate_mouse_move(from + point(px(by), px(40.)), left, Modifiers::default());
                cx.simulate_mouse_up(from + point(px(by), px(40.)), MouseButton::Left, Modifiers::default());
                cx.run_until_parked();
            };
            let dot = cx.debug_bounds("peek-bar").unwrap();
            let dot = point(dot.left() + px(1.), dot.center().y);
            cx.simulate_mouse_down(dot, MouseButton::Left, Modifiers::default());
            cx.simulate_mouse_move(dot + point(px(63.), px(0.)), left, Modifiers::default());
            cx.simulate_mouse_up(dot + point(px(63.), px(0.)), MouseButton::Left, Modifiers::default());
            cx.run_until_parked();
            assert_eq!(at(&view, cx), [30., 0., 120., 30.]);
            for (end, by, want) in [
                ("peek-in", 64., [30., 30., 120., 30.]),
                ("peek-out", -64., [89., 30., 90., 30.]),
                ("peek-in", 0., [30., 30., 90., 30.]),
                ("peek-in", 250., [89., 89., 90., 30.]),
                ("peek-in", -126., [30., 30., 90., 30.]),
            ] {
                drag(cx, end, by);
                assert_eq!(at(&view, cx), want, "{file} {end} {by}");
            }
            let bar = cx.debug_bounds("peek-bar").unwrap().center();
            cx.simulate_click(bar, Modifiers::default());
            assert_eq!(at(&view, cx), [60., 30., 90., 30.]);
            let from = cx.debug_bounds("peek-media").unwrap().center();
            let to = view.update_in(cx, |o, window, _| {
                let high = f32::from(window.viewport_size().height) - o.dock / 2. - 28.;
                point(px(o.lead() + (2. / o.per_px(window)) as f32), px(high))
            });
            cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
            for spot in [from + point(px(0.), px(9.)), to, to + point(px(1.), px(0.)), to] {
                cx.simulate_mouse_move(spot, left, Modifiers::default());
            }
            cx.run_until_parked();
            assert!(view.update_in(cx, |o, window, cx| o.peep(window, cx).is_none()));
            let ghost = view.update(cx, |o, _| o.arrivals.1.first().map(|c| (c.end - c.start, c.src_in)));
            assert_eq!(ghost, Some((2., 1.)));
            cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
            let (lines, spot) = lands(&view, cx, file);
            assert!((spot.0 - 2.).abs() < 0.05 && (spot.1, spot.2) == (2., 1.), "{spot:?} {lines:?}");
            assert!(lines.iter().any(|l| l.ends_with("trim(1, 3)")), "{lines:?}");
        }
    }
}
