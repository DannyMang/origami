use crate::{
    Asset, Origami, bitmap,
    feel::{ENTER, calm, enter, press},
    keys::stamp,
    knob::groove,
    land::{call, kind},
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
            let mut peek = Peek::new(0, tl.unwrap_or_default());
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
        if let Some(p) = self.peek.as_mut() {
            let end = (p.tl.duration - 1. / p.tl.fps.max(1) as f64).max(0.);
            (p.cued, p.run, p.t) = (
                false,
                None,
                (((f32::from(x) - left - 11.) / p.wide()) as f64 * p.tl.duration).clamp(0., end),
            );
        }
    }

    pub fn peep(&mut self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.media.open && self.peek.as_ref().is_some_and(|p| p.facts.is_some()) {
            self.blink(cx);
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
        let bar = div()
            .h(px(14.))
            .flex()
            .items_center()
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                Self::touch(cx, |this, e: &MouseDownEvent, window, _| {
                    this.eyeing = true;
                    this.scan(e.position.x, window);
                }),
            )
            .child(groove(done * wide, rgb(BLUE)).w_full());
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
            .children(media.map(|media| media.rounded(px(3.)).overflow_hidden()))
            .children(runs.is_some().then_some(bar))
            .children(runs)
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
}
