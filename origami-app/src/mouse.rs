use crate::{
    Origami,
    clip::{between, takes},
    comment, crash,
    scene::{FOOT, LEAD, sink},
    shelf::Shelf,
    tracks::pictured,
    view::{HEAD, RULER},
};
use gpui::{Context, Pixels, ScrollWheelEvent, Window, px};
use origami_lang::{Clip, Kind, Timeline};
use std::{
    fs, mem,
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};

pub fn recent() -> PathBuf {
    carried(&crash::home())
}

fn carried(home: &Path) -> PathBuf {
    let (list, old) = (
        home.join("Library/Application Support/Origami/recent"),
        home.join(".origami/recent"),
    );
    if !list.exists() && old.exists() {
        let _ = fs::create_dir_all(list.parent().unwrap());
        let _ = origami_lang::load(&old).and_then(|text| origami_lang::save(&list, text));
    }
    list
}

pub fn opened() -> Vec<PathBuf> {
    origami_lang::load(&recent())
        .unwrap_or_default()
        .lines()
        .map(PathBuf::from)
        .collect()
}

fn listed(recent: &[PathBuf]) -> String {
    let all: Vec<_> = recent
        .iter()
        .map(|p| p.to_string_lossy())
        .filter(|p| !p.contains(['\n', '\r']))
        .collect();
    all.join("\n")
}

fn deep(zoom: f64, duration: f64, fps: f64) -> f64 {
    zoom.clamp(1., (duration * fps / 8.).clamp(1., 64.))
}

fn within(pan: f64, duration: f64, span: f64) -> f64 {
    pan.min(duration - span * 0.8).max(0.)
}

fn pane(want: f32, room: f32, least: f32) -> f32 {
    want.min(room).max(least)
}

pub fn down(t: f64, parts: f64) -> f64 {
    (t * parts + 1e-3).floor() / parts
}

#[derive(Clone, PartialEq)]
pub enum Grab {
    Move,
    Left,
    Right,
    Fade(bool, Pixels, (f64, f64)),
    Volume(Pixels, f64),
}

pub enum Edge {
    Waits,
    LetGo(Grab, Clip, f64),
    Barred(String),
}

impl Origami {
    pub fn span(&self) -> f64 {
        self.held.unwrap_or(self.tl.duration).max(1e-3) / self.zoom
    }

    pub fn lead(&self) -> f32 {
        if self.motion { LEAD } else { HEAD }
    }

    pub fn depth(&self) -> f64 {
        deep(f64::MAX, self.tl.duration, self.fps()).ln().max(1e-9)
    }

    pub fn per_px(&self, window: &Window) -> f64 {
        self.span() / (f32::from(window.viewport_size().width) - self.side - self.lead() - 12.).max(1.) as f64
    }

    pub fn at(&self, x: Pixels, window: &Window) -> f64 {
        self.pan + (f32::from(x) - self.lead()) as f64 * self.per_px(window)
    }

    pub fn toggle(&mut self) {
        match self.player.take() {
            Some(_) => {}
            None => self.play(),
        }
    }

    pub fn open(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.desk = None;
        if path != self.script {
            let old = mem::take(&mut self.preview);
            self.blink(cx);
            self.room(cx);
            cx.background_executor().spawn(async move { drop(old) }).detach();
        }
        self.recent = opened();
        self.recent.retain(|p| *p != path);
        self.recent.insert(0, path.clone());
        self.recent.truncate(6);
        let list = recent();
        let _ = fs::create_dir_all(list.parent().unwrap());
        let _ = origami_lang::save(&list, listed(&self.recent));
        self.hoist(cx);
        self.unpile();
        self.adjust = false;
        (self.script, self.mtime, self.t, self.dirty, self.clash) = (path, None, 0., false, false);
        self.rifts.clear();
        self.copied.clear();
        self.style = None;
        self.later.clear();
        self.falling.clear();
        self.loose.clear();
        (self.unpicked, self.ours, self.strange, self.stale) = (false, None, false, None);
        (self.past, self.future, self.cursor, self.top, self.left) = (Default::default(), Default::default(), None, 0., 0.);
        (self.folded, self.fresh, self.saves, self.ship) = (vec![], true, None, None);
        (self.finding, self.seeker, self.away, self.hit) = (None, None, false, 0);
        (self.pen, self.trace, self.oblong, self.laid) = (false, None, None, None);
        (self.sel, self.many, self.follow, self.carry) = (None, vec![], None, None);
        (self.menu, self.paint, self.wiped, self.entry) = ("", None, None, None);
        (self.comments, self.commenting, self.writing, self.recalled) = (comment::read(&self.script), false, None, None);
        self.marks.clear();
        self.tracks = Default::default();
        (self.tl, self.rev, self.shown, self.boot) = (Arc::default(), self.rev + 1, None, Some((Instant::now(), false)));
        self.walls.clear();
        if let Some(old) = self.image.take() {
            crate::shed(old, cx);
        }
        if self.shelf.as_ref().is_none_or(|s| !s.holds(&self.script)) {
            let old = self.shelf.replace(Arc::new(Shelf::new(&self.script)));
            cx.background_executor()
                .spawn(async move {
                    if let Some(s) = old {
                        s.drain(true, Duration::from_secs(10));
                    }
                })
                .detach();
        }
        let spare = crash::spare(&self.script);
        let mine = |t: String| Some(t.strip_prefix(&*self.script.to_string_lossy())?.strip_prefix('\0')?.to_string());
        if fs::symlink_metadata(&spare).is_ok_and(|m| m.is_file())
            && let Some(text) = origami_lang::load(&spare).ok().and_then(mine)
        {
            let _ = fs::remove_file(&spare);
            if origami_lang::load(&self.script).unwrap_or_default().lines().ne(text.lines()) {
                (self.lines, self.dirty) = (text.lines().map(String::from).collect(), true);
                self.note = "recovered unsaved changes from last time: keep mine saves them, use disk drops them".into();
            }
        }
        self.mtime = fs::metadata(&self.script).and_then(|m| m.modified()).ok();
        self.load(cx);
    }

    pub fn reset(&mut self) {
        self.untuck();
        (self.side, self.dock, self.prefs.font) = (520., 214., 13.);
        self.prefs.save();
        (self.zoom, self.pan) = (1., 0.);
    }

    pub fn step(&mut self, frames: f64) {
        self.seek(self.t + frames / self.fps());
    }

    pub fn pace(&mut self) {
        self.rate = if self.rate == 2. { 0.5 } else { self.rate * 2. };
        if self.player.is_some() {
            self.play();
        }
    }

    pub fn magnify(&mut self, k: f64) {
        self.zoom = deep(self.zoom * k, self.tl.duration, self.fps());
        self.pan = within(self.t - self.span() / 2., self.tl.duration, self.span());
    }

    pub fn scrub(&mut self, x: Pixels, window: &Window) {
        if self.mouse {
            self.scrubbing = true;
            self.seek(self.at(x, window));
        }
    }

    pub fn grab(&mut self, c: &Clip, x: Pixels, window: &Window) {
        if !self.mouse {
            return;
        }
        if matches!(self.edging, Some(Edge::LetGo(..))) {
            return self.note = self.unread("drag");
        }
        self.edging = None;
        let (t, edge) = (self.at(x, window), 8. * self.per_px(window));
        let grab = match () {
            _ if t - c.start < edge => Grab::Left,
            _ if c.end - t < edge => Grab::Right,
            _ => Grab::Move,
        };
        if !self.many.contains(&c.z) {
            self.many.clear();
        }
        self.mates = if grab == Grab::Move { self.party(c) } else { vec![c.clone()] };
        let (y, tall) = (f32::from(window.mouse_position().y), f32::from(window.viewport_size().height));
        let top = tall - 28. - self.dock + RULER - self.climb.0;
        let band = self.rungs.iter().find(|r| r.0 == c.z && (r.1..r.2).contains(&(y - top)));
        let (floor, high) = band.map_or((y + 28. * self.squash, 56. * self.squash), |r| (top + r.2, r.2 - r.1));
        self.tracks.aim(None);
        self.tracks.own = Some(self.rev);
        let on = self.tracks.on(&self.tl.clips, self.fps());
        let lane = self.tl.clips.iter().position(|o| o.z == c.z).map(|i| on[i]);
        self.hop = lane.map(|lane| (floor, high, lane));
        (self.drag, self.base, self.held) = (Some((grab, c.clone(), t, 0.)), self.lines.clone(), Some(self.tl.duration));
    }

    pub fn halt(&self, grab: &Grab, c: &Clip, dt: f64) -> f64 {
        let first = self.copies(c).iter().map(|o| o.start).fold(c.start, f64::min);
        match grab {
            Grab::Right => dt,
            Grab::Left if matches!(c.kind, Kind::Video | Kind::Sound) && self.rides(c) => dt,
            _ => dt.max((-first).min(0.)),
        }
    }

    pub fn reshape(&mut self, grab: &Grab, c: &Clip, dt: f64) {
        let ((lead, tail), dt, c) = (takes(c), self.halt(grab, c, dt), &between(c));
        let (len, least) = (c.end - c.start, ((lead + tail + 0.002) * 100.).ceil() / 100.);
        let dt = match grab {
            Grab::Right if lead + tail > 0. => dt.max((least - len).min(0.)),
            Grab::Left if lead + tail > 0. => dt.min((len - least).max(0.)),
            _ => dt,
        };
        let (a, b, d) = (c.src_in, c.src_in + (c.end - c.start) * c.speed, dt * c.speed);
        let top = if c.total > 0. { c.total.max(0.04) } else { f64::MAX };
        let kept = |a: f64, b: f64| {
            let a = down(a.clamp(0., top - 0.04), 1e3);
            (a, b.max(a + 0.04).min(top))
        };
        let trim = |a: f64, b: f64| {
            let (a, b) = kept(a, b);
            format!("{a:.3}, {b:.3}")
        };
        let slid = |by: f64| format!("{:.4}", down(by / c.speed, 1e4));
        let last = |n: f64| format!("{:.2}", n.max(0.04));
        let (at, fps) = (c.start + dt, self.fps());
        let at = Some((at * fps).round() / fps).filter(|f| (f - at).abs() < 1e-3).unwrap_or(at);
        let (media, by) = (
            matches!(c.kind, Kind::Video | Kind::Sound),
            format!("{:.4}", down(at - c.start, 1e4)),
        );
        let mut edits = match grab {
            Grab::Move => vec![("shift", by)],
            Grab::Left if media && c.reverse => vec![("trim", trim(a, b - d))],
            Grab::Right if media && c.reverse => vec![("trim", trim((a - d).min(b - 0.04), b))],
            Grab::Left if media => vec![("trim", trim((a + d).min(b - 0.04), b))],
            Grab::Right if media => vec![("trim", trim(a, b + d))],
            Grab::Right => vec![("for", last(len + dt))],
            Grab::Left => vec![("for", last(len - dt)), ("shift", by)],
            Grab::Fade(..) | Grab::Volume(..) => vec![],
        };
        if media && *grab == Grab::Left && !self.rides(c) {
            edits.push(match c.reverse {
                true => ("shift", slid(b - kept(a, b - d).1)),
                false => ("shift", slid(kept((a + d).min(b - 0.04), b).0 - a)),
            });
        }
        let same = [format!("{a:.3}, {b:.3}"), last(len), "0.0000".into(), "-0.0000".into()];
        edits.retain(|e| dt != 0. && !same.contains(&e.1));
        if media && *grab != Grab::Move && !edits.is_empty() {
            edits.push(("for", String::new()));
        }
        self.retime(c, if *grab == Grab::Move { "move" } else { "trim" }, &edits);
    }

    pub fn tow(&mut self, grab: &Grab, all: &[Clip], dt: f64) {
        if let [c] = all {
            return self.reshape(grab, c, dt);
        }
        if dt == 0. {
            return;
        }
        let from = self.lines.clone();
        let mut was = from.clone();
        for c in all {
            was.clone_from(&self.lines);
            self.note.clear();
            self.reshape(grab, c, dt);
            if self.lines == was {
                let why = match self.note.is_empty() {
                    true => format!("{} cannot be moved, edit the script to move it", c.name()),
                    false => mem::take(&mut self.note),
                };
                self.note = format!("{why} \u{b7} nothing moved");
                return self.lines = from;
            }
        }
    }

    pub fn stops(&self, moves: impl Fn(&Clip) -> bool) -> Vec<f64> {
        let edges = self.tl.clips.iter().filter(|c| !moves(c)).flat_map(|c| [c.start, c.end]);
        let mut all: Vec<f64> = edges.chain([0.]).collect();
        if all.iter().all(|e| (e - self.t).abs() * self.fps() > 1.01) {
            all.push(self.t);
        }
        all
    }

    fn catches(&self, grab: &Grab, c: &Clip) -> Vec<f64> {
        if *grab == Grab::Move {
            let moves = |o: &Clip| o.z == c.z || self.mates.iter().any(|m| m.z == o.z);
            return self.stops(moves).into_iter().flat_map(|e| [e - c.start, e - c.end]).collect();
        }
        let (rides, media) = (self.rides(c), matches!(c.kind, Kind::Video | Kind::Sound));
        if rides && media && *grab == Grab::Left {
            return vec![];
        }
        let own: Vec<u32> = self.copies(c).iter().map(|o| o.z).collect();
        let end = self.tl.clips.iter().find(|o| o.z == c.z).map_or(c.end, |o| between(o).end);
        let moves = |o: &Clip| o.z == c.z || own.contains(&o.z) || rides && between(o).start > end - 1e-3;
        let edge = if *grab == Grab::Left { c.start } else { c.end };
        let by = self.stops(moves).into_iter().map(|e| e - edge);
        by.filter(|by| by.abs() > 1e-6).collect()
    }

    pub fn drag_to(&mut self, x: Pixels, window: &Window) {
        let edge = f32::from(window.viewport_size().width) - self.side - 12.;
        let (past, x) = (f32::from(x) > edge, px(f32::from(x).min(edge + 12.)));
        let still = matches!(self.drag, None | Some((Grab::Volume(..), ..)));
        self.push = Some(x).filter(|_| past && !still);
        if self.push.is_some() {
            self.held = Some(self.tl.duration);
        }
        let (t, f, snap) = (self.at(x, window), self.fps(), 8. * self.per_px(window));
        if self.scrubbing {
            self.seek(t);
        }
        let Some((grab, c, t0, was)) = self.drag.take() else {
            return;
        };
        if let Grab::Fade(out, y, was) = grab {
            let now = self.bend(&c, out, t - t0, f32::from(y - window.mouse_position().y), window);
            if now != was && !self.locked() {
                self.lines = self.base.clone();
                self.fade(&c, out, now);
                self.store();
            }
            let moved = (self.lines != self.base) as u8 as f64;
            self.drag = Some((Grab::Fade(out, y, now), c, t0, moved));
            return;
        }
        if let Grab::Volume(y, _) = grab {
            let now = self.louder(&c, y, window);
            let moved = (now != c.gain) as u8 as f64;
            self.drag = Some((Grab::Volume(y, now), c, t0, moved));
            return;
        }
        let mut dt = if (t - t0).abs() < snap / 2. {
            0.
        } else {
            ((t - t0) * f).round() / f
        };
        if dt != 0. && self.prefs.snap && !window.modifiers().platform {
            let near = self
                .catches(&grab, &c)
                .into_iter()
                .min_by(|a, b| (a - dt).abs().total_cmp(&(b - dt).abs()));
            dt = near.filter(|n| (n - dt).abs() < snap).unwrap_or(dt);
        }
        let all = if grab == Grab::Move { self.mates.clone() } else { vec![c.clone()] };
        let dt = all.iter().fold(dt, |dt, c| self.halt(&grab, c, dt));
        let own = self.tl.clips.iter().find(|o| o.z == c.z && grab == Grab::Move && all.len() == 1);
        let aim = own.zip(self.hop).and_then(|(own, (floor, high, lane))| {
            let rows = ((floor - f32::from(window.mouse_position().y)) / high).floor() as isize;
            let to = if pictured(own) { lane as isize + rows } else { 0 };
            let held = Clip {
                start: c.start + dt,
                end: c.end + dt,
                ..own.clone()
            };
            (rows != 0).then_some((held, to.max(0) as usize))
        });
        self.tracks.aim(aim.as_ref().map(|(c, to)| (c, *to)));
        if dt != was && !self.locked() {
            match &self.edging {
                Some(Edge::Barred(why)) => self.note.clone_from(why),
                Some(_) => {}
                None => {
                    self.lines = self.base.clone();
                    self.tow(&grab, &all, dt);
                    self.store();
                }
            }
        }
        self.drag = Some((grab, c, t0, dt));
    }

    pub fn ahead(&self) -> Arc<Timeline> {
        let mut tl = self.tl.clone();
        if let Some((Grab::Fade(out, _, now), c, ..)) = &self.drag
            && self.lines != self.base
        {
            self.swell(Arc::make_mut(&mut tl), c, *out, *now);
        }
        if let Some((Grab::Volume(_, now), c, ..)) = &self.drag {
            self.gains(Arc::make_mut(&mut tl), c, *now);
        }
        if let Some((Grab::Move, c, _, dt)) = &self.drag
            && self.lines != self.base
            && let Some(by) = tl
                .clips
                .iter()
                .find(|o| o.z == c.z && o.line == c.line)
                .map(|o| c.start + dt - o.start)
            && by != 0.
        {
            for o in Arc::make_mut(&mut tl)
                .clips
                .iter_mut()
                .filter(|o| o.z == c.z || self.mates.iter().any(|m| m.z == o.z))
            {
                (o.start, o.end) = (o.start + by, o.end + by);
            }
        }
        tl
    }

    pub fn resize(&mut self, wide: bool, x: Pixels, y: Pixels, window: &Window) {
        let (w, h) = (f32::from(window.viewport_size().width), f32::from(window.viewport_size().height));
        match wide {
            true => self.side = pane(w - f32::from(x), w - 420., 260.),
            false => self.dock = pane(h - f32::from(y) - 62., h - 260., 70.),
        }
    }

    pub fn untuck(&mut self) {
        if !mem::replace(&mut self.prefs.panel, true) {
            (self.side, self.left) = (self.prefs.side, 0.);
        }
    }

    pub fn tuck(&mut self, cx: &mut Context<Self>) {
        if !self.prefs.panel {
            return self.untuck();
        }
        self.lull();
        if self.clash {
            return self.note = "the file changed on disk: choose what to keep, above the code".into();
        }
        self.blink(cx);
        (self.finding, self.seeker, self.away, self.saves, self.hover) = (None, None, false, None, None);
        (self.prefs.panel, self.prefs.side, self.side) = (false, self.side, 0.);
    }

    pub fn settle(&mut self, window: &Window) {
        if self.clash || self.cursor.is_some() || self.finding.is_some() || self.saves.is_some() {
            self.untuck();
        }
        let (w, h) = (f32::from(window.viewport_size().width), f32::from(window.viewport_size().height));
        self.dock = pane(self.dock, h - 260., 70.);
        self.side = if self.prefs.panel { pane(self.side, w - 420., 260.) } else { 0. };
        self.fit = ((h - self.head() - 28.) / self.row()).max(1.) as usize;
        self.lift = sink(self.lift, self.tall(), self.dock - RULER - FOOT);
        self.roll(0.);
        self.sway(0.);
        if self.held.is_none() {
            self.zoom = deep(self.zoom, self.tl.duration, self.fps());
            self.pan = within(self.pan, self.tl.duration, self.span());
        }
    }

    pub fn release(&mut self) {
        if self.scrubbing && self.player.is_some() {
            self.play();
        }
        if self.turning.is_some() && self.past.last() == Some(&self.lines) {
            self.past.pop();
        } else if matches!(self.turning, Some(crate::knob::Turn::Shade | crate::knob::Turn::Hue)) {
            self.stash();
        }
        self.dried();
        (self.scrubbing, self.pull, self.picking, self.turning, self.held, self.push) = (false, None, None, None, None, None);
        (self.orbit, self.lasso, self.hand) = (None, None, None);
        if self.before.take().is_some() {
            self.rev += 1;
        }
        let slip = self.slip.take();
        if let Some(entry) = slip.and_then(|s| s.tapped()) {
            self.entry = Some(entry);
        } else if slip.is_some() && self.lines != self.base {
            let base = mem::take(&mut self.base);
            self.log(base);
        }
        self.eyeing = false;
        match self.cord.take() {
            Some(c) if c.still() => {
                let shut = self.shut == "follow" && self.tie == Some(c.to);
                (self.menu, self.tie) = (if shut { "" } else { "follow" }, Some(c.to));
            }
            Some(c) => drop(c.over.map(|from| self.bind(c.to, from))),
            None => {}
        }
        self.lay_oblong();
        let rose = self.rise();
        (self.hop, self.down) = (None, false);
        let Some((grab, c, _, dt)) = self.drag.take() else {
            return;
        };
        if let Grab::Volume(_, now) = grab
            && dt != 0.
        {
            return self.volume(&c, now);
        }
        let edging = self.edging.take_if(|e| !matches!(e, Edge::LetGo(..)));
        if dt == 0. && rose.is_none() {
            self.single(c.z);
            self.many.clear();
            return self.show(&c);
        }
        if let Some(Edge::Waits) = edging {
            return self.edging = Some(Edge::LetGo(grab, c, dt));
        }
        if grab == Grab::Move && self.many.is_empty() {
            self.single(rose.unwrap_or(c.z));
        }
        if self.lines != self.base {
            let base = mem::take(&mut self.base);
            self.log(base);
        }
    }

    pub fn scroll(&mut self, e: &ScrollWheelEvent, window: &Window) {
        let (d, t, per) = (e.delta.pixel_delta(px(16.)), self.at(e.position.x, window), self.per_px(window));
        if self.web {
            return self.roam = (self.roam.0 - f32::from(d.x), self.roam.1 - f32::from(d.y));
        }
        if self.motion && t < self.pan {
            return self.lift -= f32::from(d.y);
        }
        let (k, free, mut along) = ((t - self.pan) / self.span(), !e.modifiers.platform, f64::from(d.x));
        match (!self.motion && free && self.climb.1 > 0., self.prefs.pans && free) {
            (true, _) => self.climb.0 -= f32::from(d.y),
            (_, true) => along += f64::from(d.y),
            _ => self.zoom = deep(self.zoom * (f64::from(d.y) / 200.).exp(), self.tl.duration, self.fps()),
        }
        self.pan = within(t - k * self.span() - along * per, self.tl.duration, self.span());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{film, window};
    use gpui::{MouseButton, TestAppContext};
    use std::{cell::RefCell, env, rc::Rc};

    // opening a project shows its own code at once and never the previous project's clips,
    // and saving or exporting while it is still loading cannot write the wrong thing
    #[gpui::test]
    fn opens_with_its_own_code(cx: &mut TestAppContext) {
        let dir = crate::tests::scratch("open");
        let (a, b) = (dir.join("a.js"), dir.join("b.js"));
        fs::write(&a, "stack(text(\"a\"),\n  text(\"b\"))\n").unwrap();
        fs::write(&b, "text(\"c\").for(1)\n").unwrap();
        let (view, cx) = crate::tests::shown(cx, false, |app, cx| {
            app.open(a.clone(), cx);
            assert_eq!(app.lines, ["stack(text(\"a\"),", "  text(\"b\"))"]);
        });
        cx.run_until_parked();
        assert_eq!(view.update(cx, |o, _| o.tl.clips.len()), 2);
        let seen = Rc::new(RefCell::new(vec![]));
        let log = seen.clone();
        cx.update(|_, cx| {
            let note = move |v: gpui::Entity<Origami>, cx: &mut gpui::App| {
                let o = v.read(cx);
                log.borrow_mut().push((o.script.clone(), o.tl.clips.len()));
            };
            cx.observe(&view, note).detach()
        });
        view.update(cx, |o, cx| {
            o.open(a.clone(), cx);
            o.open(b.clone(), cx);
            assert!(o.tl.clips.is_empty() && o.lines == ["text(\"c\").for(1)"] && o.reading);
            o.store();
            o.send(dir.join("b.mp4").to_string_lossy().into(), Default::default(), cx);
        });
        assert_eq!(fs::read_to_string(&b).unwrap(), "text(\"c\").for(1)\n");
        cx.run_until_parked();
        let shipped = view.update(cx, |o, _| o.export.as_ref().map(|j| j.lock().unwrap().0.clone()));
        assert_eq!(shipped.as_deref(), Some("nothing to export: the timeline is empty"));
        assert!(!dir.join("b.mp4").exists());
        assert_eq!(view.update(cx, |o, _| (o.tl.clips.len(), o.reading)), (1, false));
        assert!(!seen.borrow().is_empty() && !seen.borrow().iter().any(|(s, n)| *s == b && *n == 2));
    }

    // clips selected in one project are not selected in the next one, so Delete there takes the clip under the playhead only
    #[gpui::test]
    fn a_new_project_has_nothing_selected(cx: &mut TestAppContext) {
        let dir = crate::tests::scratch("open-selected");
        let paths = ["a.js", "b.js"].map(|n| dir.join(n));
        for path in &paths {
            fs::write(path, "cat(\n  text(\"a\").for(1),\n  text(\"b\").for(1),\n)\n").unwrap();
        }
        let (view, cx) = crate::tests::shown(cx, true, |app, cx| app.open(paths[0].clone(), cx));
        cx.run_until_parked();
        cx.simulate_keystrokes("cmd-a");
        view.update(cx, |o, cx| {
            assert_eq!(o.many.len(), 2);
            o.open(paths[1].clone(), cx);
            assert_eq!((o.sel, o.many.len()), (None, 0));
        });
        cx.run_until_parked();
        cx.simulate_keystrokes("backspace");
        assert_eq!(view.update(cx, |o, _| o.lines.join("\n")), "cat(\n  text(\"b\").for(1),\n)");
    }

    // a project read before the window opens shows in the very first frame,
    // unless its file changed in the meantime
    #[gpui::test]
    fn uses_the_early_timeline(cx: &mut TestAppContext) {
        let dir = crate::tests::scratch("early");
        let (a, other) = (dir.join("a.js"), dir.join("other.js"));
        fs::write(&a, "text(\"a\").for(2)\n").unwrap();
        fs::write(&other, "stack(text(\"x\"), text(\"y\"), text(\"z\"))\n").unwrap();
        let early = |at: Option<std::time::SystemTime>| {
            let (tell, heard) = std::sync::mpsc::channel();
            *crate::EARLY.lock().unwrap() = Some((a.clone(), at, heard));
            tell
        };
        let made = || origami_lang::eval(&other, true, origami_engine::footprint);
        let stamp = |p: &Path| fs::metadata(p).and_then(|m| m.modified()).ok();
        early(stamp(&a)).send(made()).unwrap();
        let (view, cx) = crate::tests::shown(cx, false, |app, cx| {
            app.open(a.clone(), cx);
            assert_eq!((app.tl.clips.len(), app.reading), (3, false));
        });
        assert!(view.update(cx, |o, _| o.image.is_some() && o.boot.is_none()));
        let late = early(stamp(&a));
        view.update(cx, |o, cx| {
            o.open(a.clone(), cx);
            assert!(o.reading && o.tl.clips.is_empty());
        });
        late.send(made()).unwrap();
        cx.run_until_parked();
        assert_eq!(view.update(cx, |o, _| o.tl.clips.len()), 3);
        early(stamp(&a).map(|t| t - Duration::from_secs(1))).send(made()).unwrap();
        view.update(cx, |o, cx| o.open(a.clone(), cx));
        cx.run_until_parked();
        assert_eq!(view.update(cx, |o, _| o.tl.clips.len()), 1);
    }

    // a script file that cannot be read as text is never saved over,
    // while a script file that was deleted can be saved again
    #[gpui::test]
    fn never_saves_over_an_unread_script(cx: &mut TestAppContext) {
        let dir = crate::tests::scratch("unread");
        let (odd, gone) = (dir.join("odd.js"), dir.join("gone.js"));
        fs::write(&odd, b"text(\"caf\xe9\")\n").unwrap();
        let (view, cx) = crate::tests::shown(cx, false, |_, _| {});
        view.update(cx, |o, cx| o.open(odd.clone(), cx));
        cx.run_until_parked();
        view.update(cx, |o, _| {
            assert!(o.lines.is_empty() && !o.err.is_empty());
            o.store();
            o.lines = vec!["text(\"b\")".into()];
            o.store();
        });
        assert_eq!(fs::read(&odd).unwrap(), b"text(\"caf\xe9\")\n");
        view.update(cx, |o, cx| o.open(gone.clone(), cx));
        cx.run_until_parked();
        view.update(cx, |o, _| {
            o.lines = vec!["text(\"b\")".into()];
            o.store();
        });
        assert_eq!(fs::read_to_string(&gone).unwrap(), "text(\"b\")\n");
    }

    // a clip dragged along the timeline follows the pointer right away,
    // and a drag that is refused leaves it where it was
    #[gpui::test]
    fn dragged_clips_follow_at_once(cx: &mut TestAppContext) {
        let src = "const a = text(\"a\").for(2)\nconst b = text(\"b\").for(2).shift(1)\nconst c = text(\"c\").for(1).at(6)\n\
                   stack(cat(a, b), stack(c, color(\"#000\").for(1)).merge(), [0, 1].map(() => text(\"d\").for(1)))\n";
        let (view, cx) = window(cx, "ahead", src);
        for (label, by, moves) in [("a", 24., true), ("b", -9., true), ("c", 30., true), ("d", 12., false)] {
            let (z, was, ahead, held) = view.update_in(cx, |o, window, _| {
                let c =
                    o.tl.clips
                        .iter()
                        .find(|c| c.label == label && c.kind == Kind::Text)
                        .unwrap()
                        .clone();
                let x = o.lead() + ((c.start + c.end) / 2. / o.per_px(window)) as f32;
                o.grab(&c, px(x), window);
                o.drag_to(px(x + by), window);
                let (z, dt) = (c.z as usize, o.drag.as_ref().unwrap().3);
                assert!(dt != 0. && (o.lines != o.base) == moves, "{label} {dt} {}", o.note);
                (z, c.start, o.ahead().clips[z].start, if moves { c.start + dt } else { c.start })
            });
            assert_eq!(ahead, held, "{label}");
            let now = view.update(cx, |o, _| {
                o.tl = Arc::new(origami_lang::eval(&o.script, false, origami_engine::footprint).unwrap());
                let (shown, real) = (o.ahead().clips[z].clone(), o.tl.clips[z].clone());
                assert!((shown.end - shown.start - real.end + real.start).abs() < 1e-9 && (shown.start - real.start).abs() < 1e-3);
                o.release();
                assert_eq!(o.ahead().clips[z].start, real.start);
                real.start
            });
            assert!((now - held).abs() < 1e-3 && (now != was) == moves, "{label} {was} {now} {held}");
        }
    }

    // a clip dragged out past the end of its group leaves the timeline,
    // and no other clip jumps under the pointer in its place
    #[gpui::test]
    fn dragged_out_clips_leave_alone(cx: &mut TestAppContext) {
        let src = "const a = text(\"a\").for(1)\nstack(stack(a).for(2), text(\"b\").for(5))\n";
        let (view, cx) = window(cx, "ahead-out", src);
        view.update_in(cx, |o, window, _| {
            let (c, x) = (o.tl.clips[0].clone(), o.lead() + (0.5 / o.per_px(window)) as f32);
            o.grab(&c, px(x), window);
            o.drag_to(px(x + (3. / o.per_px(window)) as f32), window);
            o.tl = Arc::new(origami_lang::eval(&o.script, false, origami_engine::footprint).unwrap());
            assert_eq!(o.ahead().clips, o.tl.clips);
        });
    }

    // opening another project lets go of the pictures kept from the last one, and opening the same one again keeps them
    #[gpui::test]
    fn another_project_frees_the_last_ones_pictures(cx: &mut TestAppContext) {
        let dir = crate::tests::scratch("let-go");
        let (a, b) = (dir.join("a.js"), dir.join("b.js"));
        for p in [&a, &b] {
            fs::write(p, "text(\"a\").for(1)\n").unwrap();
        }
        let (view, cx) = cx.add_window_view(|_, cx| crate::fresh(cx.focus_handle(), vec![]));
        view.update(cx, |o, _| o.prefs.cache = 64);
        let mut open = |p: &PathBuf| {
            view.update(cx, |o, cx| o.open(p.clone(), cx));
            cx.run_until_parked();
            view.update(cx, |o, _| (Arc::downgrade(&o.preview), o.preview.lock().unwrap().room))
        };
        let first = open(&a);
        assert!(open(&a).0.ptr_eq(&first.0));
        let next = open(&b);
        assert_eq!(
            (first.0.upgrade().is_none(), next.0.upgrade().is_some(), next.1),
            (true, true, 64 << 20)
        );
    }

    // thumbnails and waveforms wait until the project's first picture is on screen
    #[gpui::test]
    fn thumbnails_wait_for_the_first_picture(cx: &mut TestAppContext) {
        let dir = crate::tests::scratch("thumbs");
        let film = dir.join("v.mp4");
        crate::tests::film(&film, "color=red:s=64x64:d=1", &[]);
        fs::write(dir.join("a.js"), "video(\"v.mp4\")\n").unwrap();
        let (view, cx) = crate::tests::shown(cx, false, |_, _| {});
        view.update(cx, |o, cx| o.open(dir.join("a.js"), cx));
        cx.run_until_parked();
        let held = view.update_in(cx, |o, window, cx| {
            (o.boot, o.jobs, o.loading) = (
                Some((Instant::now(), false)),
                vec![("k".into(), film.to_string_lossy().into(), Some(0.))],
                0,
            );
            o.tick(window, cx);
            (o.jobs.len(), o.loading)
        });
        assert_eq!(held, (1, 0));
        let went = view.update_in(cx, |o, window, cx| {
            o.boot = None;
            o.tick(window, cx);
            (o.jobs.len(), o.loading)
        });
        assert_eq!(went, (0, 1));
    }

    // a loading message naming the project appears after a short delay,
    // and goes away once the picture shows or the script turns out to have an error
    #[gpui::test]
    fn tells_what_is_loading(cx: &mut TestAppContext) {
        let dir = crate::tests::scratch("wait");
        let (a, bad) = (dir.join("a.js"), dir.join("bad.js"));
        fs::write(&a, "text(\"a\").for(2)\n").unwrap();
        fs::write(&bad, "stack(\n").unwrap();
        let (view, cx) = crate::tests::shown(cx, false, |app, cx| {
            app.open(a.clone(), cx);
            assert_eq!(app.wait(), None);
            app.boot = app.boot.map(|b| (b.0 - Duration::from_millis(200), b.1));
            assert_eq!(app.wait(), Some("loading a.js".into()));
        });
        cx.run_until_parked();
        assert!(view.update(cx, |o, _| o.image.is_some() && o.wait().is_none()));
        view.update(cx, |o, cx| {
            o.open(bad.clone(), cx);
            assert!(o.image.is_none());
            o.boot = o.boot.map(|b| (b.0 - Duration::from_millis(200), b.1));
            assert_eq!(o.wait(), Some("loading bad.js".into()));
        });
        cx.run_until_parked();
        assert!(view.update(cx, |o, _| o.wait().is_none() && !o.err.is_empty()));
        let told = Rc::new(RefCell::new(0));
        let count = told.clone();
        cx.update(|_, cx| cx.observe(&view, move |_, _| *count.borrow_mut() += 1).detach());
        for _ in 0..2 {
            view.update_in(cx, |o, window, cx| {
                o.boot = o.boot.or(Some((Instant::now() - Duration::from_secs(1), false)));
                o.tick(window, cx);
            });
        }
        assert_eq!(*told.borrow(), 1);
    }

    // the recent projects list moves to its new place once, keeping the old entries,
    // and the old list never replaces the new one
    #[test]
    fn recent_list_moves() {
        let home = env::temp_dir().join("origami-recent-test");
        let _ = fs::remove_dir_all(&home);
        let (list, old) = (
            home.join("Library/Application Support/Origami/recent"),
            home.join(".origami/recent"),
        );
        assert_eq!(carried(&home), list);
        assert!(!list.exists());
        fs::create_dir_all(old.parent().unwrap()).unwrap();
        fs::write(&old, "/a.js\n/b.js").unwrap();
        assert_eq!(fs::read_to_string(carried(&home)).unwrap(), "/a.js\n/b.js");
        fs::write(&list, "/c.js").unwrap();
        assert_eq!(fs::read_to_string(carried(&home)).unwrap(), "/c.js");
        assert_eq!(fs::read_to_string(old).unwrap(), "/a.js\n/b.js");
    }

    // a project whose path contains a line break is left out of the recent list, and the rest keep their order
    #[test]
    fn recent_list_skips_line_breaks() {
        let all = ["/a/edit.js", "/b\n/etc/edit.js", "/c\r/edit.js", "/d/edit.js"].map(PathBuf::from);
        assert_eq!(listed(&all).lines().collect::<Vec<_>>(), ["/a/edit.js", "/d/edit.js"]);
    }

    // double-clicking the timeline moves the playhead there, scrolling zooms in,
    // and zooming out stops at showing the whole timeline
    #[gpui::test]
    fn zooms(cx: &mut gpui::TestAppContext) {
        let (view, cx) = window(cx, "zoom", "stack(color(\"#203040\").for(40))");
        cx.run_until_parked();
        let h = view.update_in(cx, |_, window, _| f32::from(window.viewport_size().height));
        let wheel = |cx: &mut gpui::VisualTestContext, y: f32| {
            cx.simulate_event(ScrollWheelEvent {
                position: gpui::point(px(300.), px(h - 100.)),
                delta: gpui::ScrollDelta::Pixels(gpui::point(px(0.), px(y))),
                ..Default::default()
            });
            view.update(cx, |o, _| o.zoom)
        };
        let spot = gpui::point(px(300.), px(h - 40.));
        cx.simulate_event(gpui::MouseDownEvent {
            button: gpui::MouseButton::Left,
            position: spot,
            modifiers: Default::default(),
            click_count: 2,
            first_mouse: false,
        });
        let (t, want) = view.update_in(cx, |o, window, _| (o.t, o.at(spot.x, window)));
        assert!(t > 0. && (t - want).abs() < 0.04);
        assert!(wheel(cx, 200.) > 2.);
        view.update(cx, |o, _| o.mouse = false);
        assert_eq!(wheel(cx, -400.), 1.);
    }

    // a timeline with more rows than fit scrolls up and down between its first and last row,
    // and scrolling with cmd held zooms instead
    #[gpui::test]
    fn many_lanes_scroll(cx: &mut gpui::TestAppContext) {
        let src = format!("stack(\n{})", "  color(\"#203040\").for(4),\n".repeat(40));
        let (view, cx) = window(cx, "lanes", &src);
        cx.run_until_parked();
        let (x, top, h) = view.update_in(cx, |o, window, _| {
            let h = f32::from(window.viewport_size().height);
            (o.lead() + (2. / o.per_px(window)) as f32, h - 28. - o.dock + RULER, h)
        });
        let pick = |cx: &mut gpui::VisualTestContext, y: f32| {
            let at = gpui::point(px(x), px(y));
            cx.simulate_mouse_down(at, gpui::MouseButton::Left, Default::default());
            cx.simulate_mouse_up(at, gpui::MouseButton::Left, Default::default());
            view.update(cx, |o, _| o.sel)
        };
        let turn = |cx: &mut gpui::VisualTestContext, y: f32, platform: bool| {
            cx.simulate_event(ScrollWheelEvent {
                position: gpui::point(px(x), px(top + 40.)),
                delta: gpui::ScrollDelta::Pixels(gpui::point(px(0.), px(y))),
                modifiers: gpui::Modifiers {
                    platform,
                    ..Default::default()
                },
                ..Default::default()
            });
            cx.run_until_parked();
            view.update(cx, |o, _| (o.climb.0, o.zoom))
        };
        let wheel = |cx: &mut gpui::VisualTestContext, y: f32| turn(cx, y, false).0;
        assert_eq!((pick(cx, top + 14.), pick(cx, top + 42.)), (Some(39), Some(38)));
        assert_eq!(turn(cx, -28., false), (28., 1.));
        let (at, zoom) = turn(cx, 200., true);
        assert!(at == 28. && zoom > 2.);
        turn(cx, -400., true);
        assert_eq!(pick(cx, top + 14.), Some(38));
        let dock = view.update(cx, |o, _| o.dock);
        assert_eq!(wheel(cx, -1e6), 40. * 28. - (dock - 30.));
        assert_eq!(pick(cx, h - 28. - 8. - 14.), Some(0));
        assert_eq!(wheel(cx, 1e6), 0.);
    }

    // a click that slips by a pixel still just places the text cursor, while a longer drag selects text
    #[gpui::test]
    fn shaky_clicks_place_the_caret(cx: &mut gpui::TestAppContext) {
        let (view, cx) = window(cx, "shaky", "stack(\n  color(\"#203040\").for(4),\n)");
        cx.run_until_parked();
        let (x, y, glyph) = view.update_in(cx, |o, window, _| {
            let w = f32::from(window.viewport_size().width);
            (w - o.side + o.inset() + 3.45 * o.glyph(), o.head() + o.row() / 2., o.glyph())
        });
        let drag = |cx: &mut gpui::VisualTestContext, by: f32| {
            let (a, b) = (gpui::point(px(x), px(y)), gpui::point(px(x + by), px(y)));
            cx.simulate_mouse_down(a, gpui::MouseButton::Left, Default::default());
            cx.simulate_mouse_move(b, Some(gpui::MouseButton::Left), Default::default());
            cx.simulate_mouse_up(b, gpui::MouseButton::Left, Default::default());
            view.update(cx, |o, _| o.chosen())
        };
        assert_eq!(drag(cx, 1.), None);
        cx.simulate_keystrokes("backspace");
        assert_eq!(view.update(cx, |o, _| o.lines[0].clone()), "stck(");
        cx.simulate_keystrokes("backspace x y");
        assert_eq!(view.update(cx, |o, _| (o.lines[0].clone(), o.chosen())), ("sxyck(".into(), None));
        assert_eq!(drag(cx, 2. * glyph), Some(((0, 3), (0, 5))));
    }

    // a mark set on the timeline is gone after another project is opened
    #[gpui::test]
    fn marks_stay_with_their_script(cx: &mut gpui::TestAppContext) {
        let dir = env::temp_dir().join("origami-marks-test");
        fs::create_dir_all(&dir).unwrap();
        let (one, two) = (dir.join("one.js"), dir.join("two.js"));
        for path in [&one, &two] {
            fs::write(path, "color('#203040').for(4)").unwrap();
        }
        let (view, cx) = crate::tests::shown(cx, true, |app, cx| {
            app.prefs.vim = true;
            app.open(one.clone(), cx);
        });
        cx.run_until_parked();
        cx.simulate_keystrokes("escape m a");
        assert_eq!(view.update(cx, |o, _| o.marks.len()), 1);
        view.update(cx, |o, cx| o.open(two.clone(), cx));
        assert_eq!(view.update(cx, |o, _| o.marks.len()), 0);
    }

    // pointing at a word in the code shows its tip, and moving off the text hides it
    #[gpui::test]
    fn hover_ends_off_the_text(cx: &mut gpui::TestAppContext) {
        let (view, cx) = window(cx, "hover", "stack(\n  color(\"#203040\").for(4),\n)");
        cx.run_until_parked();
        let (x, y, glyph, row) = view.update_in(cx, |o, window, _| {
            let w = f32::from(window.viewport_size().width);
            (w - o.side + o.inset(), o.head(), o.glyph(), o.row())
        });
        let mut over = |col: f32, line: f32| {
            let at = gpui::point(px(x + col * glyph), px(y + (line + 0.5) * row));
            cx.simulate_mouse_move(at, None, Default::default());
            view.update(cx, |o, _| o.hover)
        };
        let seen = [
            over(2.2, 0.),
            over(30., 0.),
            over(4.2, 1.),
            over(4.2, 6.),
            over(2.2, 0.),
            over(2.2, -1.),
        ];
        assert_eq!(seen, [Some((0, 2)), None, Some((1, 4)), None, Some((0, 2)), None]);
    }

    // a selection dragged to an edge of the code keeps scrolling while the mouse is held still, faster further out,
    // stops where the text ends, scrolls back the other way, and ends on release
    #[gpui::test]
    fn selections_scroll_at_the_edges(cx: &mut gpui::TestAppContext) {
        use gpui::{Modifiers, MouseButton::Left, point};
        let long = format!("// {}", "wide ".repeat(60));
        let src = format!("{long}\nstack(color(\"#203040\").for(4))\n{}", "// row\n".repeat(120));
        let (view, cx) = window(cx, "creep", &src);
        cx.run_until_parked();
        let (w, h, side, x, y, row) = view.update_in(cx, |o, window, _| {
            let size = window.viewport_size();
            let (w, h) = (f32::from(size.width), f32::from(size.height));
            (w, h, o.side, w - o.side + o.gutter(), o.head(), o.row())
        });
        let m = Modifiers::default();
        let hold = |cx: &mut gpui::VisualTestContext, x: f32, y: f32, ticks: usize| {
            cx.simulate_mouse_move(point(px(x), px(y)), Some(Left), m);
            for _ in 0..ticks {
                view.update_in(cx, |o, window, cx| o.tick(window, cx));
            }
            view.update(cx, |o, _| (o.left, o.top, o.cursor.unwrap()))
        };
        cx.simulate_mouse_down(point(px(x + 30.), px(y + row / 2.)), Left, m);
        assert_eq!(hold(cx, x + 90., y + row / 2., 5).0, 0.);
        let slow = hold(cx, w - 16., y + row / 2., 10);
        let fast = hold(cx, w - 1., y + row / 2., 10);
        assert!(
            slow.0 > 0. && fast.0 - slow.0 > slow.0 * 2. && fast.2.1 > slow.2.1,
            "{slow:?} {fast:?}"
        );
        let end = hold(cx, w - 1., y + row / 2., 2000);
        assert_eq!(end.2, (0, long.chars().count()));
        assert_eq!(hold(cx, w - 1., y + row / 2., 5), end);
        assert_eq!(hold(cx, w - side + 2., y + row / 2., 2000).0, 0.);
        assert_eq!(hold(cx, w - 1., y + row * 2.5, 20).0, 0.);
        let low = hold(cx, x + 60., h - 4., 40);
        assert!(low.1 > 3. && low.2.0 > 10, "{low:?}");
        assert_eq!(hold(cx, x + 60., y - 20., 2000).1, 0.);
        let last = hold(cx, x + 60., h - 4., 10);
        cx.simulate_mouse_up(point(px(x + 60.), px(h - 4.)), Left, m);
        for _ in 0..10 {
            view.update_in(cx, |o, window, cx| o.tick(window, cx));
        }
        assert_eq!(view.update(cx, |o, _| (o.left, o.top, o.cursor.unwrap())), last);
    }

    // clicking in the code while search is open sends typing to the code,
    // and cmd+f sends typing back to the search bar
    #[gpui::test]
    fn clicks_leave_the_search_bar(cx: &mut gpui::TestAppContext) {
        let (view, cx) = window(cx, "leave", "stack(\n  color(\"#203040\").for(4),\n)");
        cx.run_until_parked();
        view.update(cx, |o, _| o.finding = Some("co".into()));
        let at = view.update_in(cx, |o, window, _| {
            let w = f32::from(window.viewport_size().width);
            gpui::point(px(w - o.side + o.inset() + 2.45 * o.glyph()), px(o.head() + o.row() / 2.))
        });
        cx.simulate_click(at, Default::default());
        cx.simulate_keystrokes("x cmd-f l");
        assert_eq!(
            view.update(cx, |o, _| (o.lines[0].clone(), o.finding.clone())),
            ("stxack(".into(), Some("col".into()))
        );
    }

    // clicking a clip whose lines were just deleted from the code selects it without crashing
    #[gpui::test]
    fn stale_clips_still_click(cx: &mut gpui::TestAppContext) {
        let src = "stack(\n  color(\"#203040\").for(4),\n  text(\"a\").for(4),\n  text(\"b\").for(4),\n)";
        let (view, cx) = window(cx, "stale", src);
        cx.run_until_parked();
        view.update(cx, |o, _| o.lines = vec!["stack(".into()]);
        let (x, top, h) = view.update_in(cx, |o, window, _| {
            let h = f32::from(window.viewport_size().height);
            (o.lead() + (2. / o.per_px(window)) as f32, h - 28. - o.dock + RULER, h)
        });
        let mut picked = None;
        for y in (0..((h - 30. - top) / 6.) as usize).map(|i| top + 6. * i as f32) {
            let at = gpui::point(px(x), px(y));
            cx.simulate_mouse_down(at, gpui::MouseButton::Left, Default::default());
            cx.simulate_mouse_up(at, gpui::MouseButton::Left, Default::default());
            picked = picked.or(view.update(cx, |o, _| o.sel));
        }
        assert!(picked.is_some());
        view.update(cx, |o, _| {
            o.lines.clear();
            (o.motion, o.sel) = (true, None);
            o.pick(2);
            assert_eq!((o.sel, o.top), (Some(2), 0.));
        });
    }

    // a click on empty timeline space drops the selection, so delete removes no clip until one is clicked or the playhead
    // moves; splitting still cuts at the playhead, and a double click there still moves the playhead
    #[gpui::test]
    fn empty_space_drops_the_selection(cx: &mut gpui::TestAppContext) {
        let src = "stack(\n  text(\"a\").for(2),\n  text(\"b\").for(2).at(4),\n)";
        let (view, cx) = window(cx, "empty", src);
        let spot = view.update_in(cx, |o, window, _| {
            window.focus(&o.focus);
            o.seek(1.);
            let y = f32::from(window.viewport_size().height) - 28. - o.dock + RULER;
            let (lead, per) = (o.lead(), o.per_px(window));
            move |t: f64, down: f32| gpui::point(px(lead + (t / per) as f32), px(y + down))
        });
        cx.run_until_parked();
        let press = |cx: &mut gpui::VisualTestContext, position, click_count| {
            let button = gpui::MouseButton::Left;
            cx.simulate_event(gpui::MouseDownEvent {
                button,
                position,
                click_count,
                ..Default::default()
            });
            cx.simulate_mouse_up(position, button, Default::default());
            view.update(cx, |o, _| (o.sel, o.focused().map(|c| c.label.clone()), o.t))
        };
        let (b, gap) = (spot(5., 28.), spot(3., 28.));
        for t in [3., 1.] {
            let empty = spot(t, 100.);
            assert_eq!(press(cx, b, 1), (Some(1), Some("b".into()), 1.));
            assert_eq!(press(cx, empty, 1), (None, None, 1.));
            cx.simulate_keystrokes("delete");
            let (lines, note) = view.update(cx, |o, _| (o.lines.join("\n"), o.note.clone()));
            assert_eq!((lines.as_str(), note.as_str()), (src, "click a clip to remove it"));
        }
        assert_eq!(press(cx, gap, 2), (None, None, 3.));
        let (sel, under, t) = press(cx, spot(1., -8.), 1);
        assert_eq!((sel, under), (None, Some("a".into())));
        assert!((t - 1.).abs() < 0.04);
        press(cx, gap, 1);
        cx.simulate_keystrokes("s");
        assert_eq!(view.update(cx, |o, _| o.lines.len()), 5);
    }

    // pressing a key or the other mouse button while dragging a clip ends the drag as one undo step,
    // and escape puts the clip back
    #[gpui::test]
    fn keys_end_a_drag(cx: &mut gpui::TestAppContext) {
        use gpui::{
            Modifiers,
            MouseButton::{Left, Right},
            point,
        };
        let src = "stack(\n  color(\"#203040\").for(4),\n  text(\"hi\").at(2).for(3),\n)";
        let (view, cx) = window(cx, "drag-keys", src);
        cx.run_until_parked();
        let (x, lane) = view.update_in(cx, |o, window, _| {
            window.focus(&o.focus);
            let (h, x) = (f32::from(window.viewport_size().height), o.lead() + (3.5 / o.per_px(window)) as f32);
            (x, h - 28. - o.dock + RULER + 28.)
        });
        let state = |cx: &mut gpui::VisualTestContext| view.update(cx, |o, _| (o.lines[2].clone(), o.drag.is_some(), o.past.len()));
        let (m, still) = (Modifiers::default(), ("  text(\"hi\").at(2).for(3),".to_string(), false, 0));
        for key in ["escape", "left", "other button"] {
            cx.simulate_mouse_move(point(px(x), px(lane)), None, m);
            cx.simulate_mouse_down(point(px(x), px(lane)), Left, m);
            cx.simulate_mouse_move(point(px(x + 40.), px(lane)), Some(Left), m);
            assert!(state(cx).0.contains(".shift(") && state(cx).1);
            match key {
                "other button" => cx.simulate_mouse_down(point(px(x + 40.), px(lane)), Right, m),
                key => cx.simulate_keystrokes(key),
            }
            let kept = state(cx);
            assert!(
                kept == still || key != "escape" && kept.0.contains(".shift(") && !kept.1 && kept.2 > 0,
                "{key} {kept:?}"
            );
            cx.simulate_mouse_move(point(px(x + 80.), px(lane)), Some(Left), m);
            cx.simulate_mouse_up(point(px(x + 80.), px(lane)), Left, m);
            assert_eq!(state(cx), kept);
        }
    }

    // a clip dragged near the start of the timeline snaps to it,
    // and holding cmd moves it freely by whole frames
    #[gpui::test]
    fn cmd_drags_past_snapping(cx: &mut gpui::TestAppContext) {
        use gpui::{Modifiers, MouseButton::Left, point};
        let src = "stack(\n  color(\"#203040\").for(60),\n  text(\"hi\").at(2).for(3),\n)";
        let (view, cx) = window(cx, "free-drag", src);
        cx.run_until_parked();
        let (x, lane, by, travel, fps) = view.update_in(cx, |o, window, _| {
            let (h, per) = (f32::from(window.viewport_size().height), o.per_px(window));
            let (x, by) = (o.lead() + (3.5 / per) as f32, (5. - 2. / per) as f32);
            let travel = o.at(px(x + by), window) - o.at(px(x), window);
            (x, h - 28. - o.dock + RULER + 28., by, travel, o.fps())
        });
        let drag = |cx: &mut gpui::VisualTestContext, m: Modifiers| {
            cx.run_until_parked();
            view.update(cx, |o, cx| o.watch(cx));
            cx.run_until_parked();
            cx.simulate_mouse_move(point(px(x), px(lane)), None, m);
            cx.simulate_mouse_down(point(px(x), px(lane)), Left, m);
            cx.simulate_mouse_move(point(px(x + by), px(lane)), Some(Left), m);
            let dt = view.update(cx, |o, _| o.drag.as_ref().unwrap().3);
            cx.simulate_mouse_up(point(px(x + by), px(lane)), Left, m);
            view.update(cx, |o, _| {
                let line = o.lines[2].clone();
                o.undo();
                (dt, line)
            })
        };
        let (dt, line) = drag(cx, Modifiers::default());
        assert!(dt == -2. && line.ends_with(".shift(-2.0000),"), "{dt} {line}");
        let (dt, line) = drag(cx, Modifiers::command());
        assert!((dt - travel).abs() <= 0.5 / fps && dt != -2., "{dt} {travel}");
        assert!(line.ends_with(&format!(".shift({dt:.4}),")), "{dt} {line}");
    }

    // the dragged edge of a clip catches on the edges of other clips, so music ends exactly with the video, and cmd or
    // the setting lets it go. An edge in a cat( ) does not catch on the clips that move along with it
    #[gpui::test]
    fn dragged_edges_catch(cx: &mut gpui::TestAppContext) {
        let dir = crate::tests::scratch("edge-snap");
        film(&dir.join("v.mp4"), "color=red:s=64x36:r=30:d=6.1", &[]);
        film(&dir.join("m.wav"), "sine=d=20", &[]);
        let path = dir.join("edit.js");
        let (view, cx) = crate::tests::shown(cx, false, |_, _| {});
        let mut pull = |src: &str, z: usize, grab: Grab, to: f64, off: f64| {
            fs::write(&path, src).unwrap();
            view.update(cx, |o, cx| o.open(path.clone(), cx));
            crate::tests::settle(&view, cx);
            view.update_in(cx, |o, window, _| {
                let (c, per) = (o.tl.clips[z].clone(), o.per_px(window));
                let edge = if grab == Grab::Left { c.start } else { c.end };
                let x = |t: f64| px(o.lead() + (t / per) as f32);
                let (from, to) = (x(edge), x(to + off * per));
                o.grab(&c, from, window);
                assert!(o.drag.as_ref().unwrap().0 == grab);
                o.drag_to(to, window);
            });
            crate::tests::settle(&view, cx);
            view.update(cx, |o, _| {
                o.release();
                let c = &o.tl.clips[z];
                (c.start, c.end, o.tl.duration)
            })
        };
        let song = "stack(\n  video('v.mp4').trim(0, 5.01),\n  sound('m.wav'),\n)";
        for off in [-6., 6.] {
            let (_, end, all) = pull(song, 1, Grab::Right, 5.01, off);
            assert!((end - 5.01).abs() < 1e-9 && all == end, "{off} {end} {all}");
        }
        assert!((pull(song, 1, Grab::Right, 5.01, 40.).1 - 5.01).abs() > 0.1);
        let late = "stack(\n  video('v.mp4').trim(0, 5.01),\n  sound('m.wav').at(2),\n)";
        assert!((pull(late, 1, Grab::Left, 5.01, 6.).0 - 5.01).abs() < 1e-3);
        let row = "stack(\n  cat(video('v.mp4').trim(0, 3), text('t').for(2)),\n  text('u').for(1).at(9),\n)";
        let (_, end, _) = pull(row, 0, Grab::Right, 5., 3.);
        assert!((end - 5.).abs() > 1e-3, "{end}");
    }

    // dragging an edge of a clip whose code was typed over and not saved changes nothing and says to save, however fast the
    // drag; typing elsewhere gives what the same drag gives once saved, as one undo step, and a click still picks the clip
    #[gpui::test]
    fn dragged_edges_keep_unsaved_typing(cx: &mut gpui::TestAppContext) {
        let dir = crate::tests::scratch("edge-typed");
        film(&dir.join("v.mp4"), "color=red:s=64x36:r=30:d=8", &["-f", "lavfi", "-i", "sine=d=8"]);
        let path = dir.join("edit.js");
        let (view, cx) = crate::tests::shown(cx, true, |_, _| {});
        let mut ran = |src: &str, (old, new): (&str, &str), saved: bool, z: usize, left: bool, steps: &str| {
            let text = src.replacen(old, new, 1);
            fs::write(&path, if saved { &text } else { src }).unwrap();
            view.update(cx, |o, cx| {
                o.dirty = false;
                o.open(path.clone(), cx);
            });
            (0..2).for_each(|_| crate::tests::settle(&view, cx));
            view.update(cx, |o, _| {
                if !saved {
                    o.draft(|o| o.lines = text.split('\n').map(String::from).collect());
                }
                (o.past, o.sel, o.edging) = (Default::default(), None, None);
                o.prefs.snap = false;
                o.note.clear();
            });
            let c = view.update(cx, |o, _| o.tl.clips[z].clone());
            let edge = if left { c.start } else { c.end };
            for part in steps.split("wait") {
                view.update_in(cx, |o, window, cx| {
                    for step in part.split_whitespace() {
                        let x = |o: &Origami, by: f64| px(o.lead() + ((edge + by) / o.per_px(window)) as f32);
                        match step {
                            "press" => {
                                o.grab(&c, x(o, 0.), window);
                                o.vouch(cx);
                            }
                            "other" => {
                                let other = o.tl.clips[1 - z].clone();
                                o.grab(&other, x(o, 0.), window);
                                assert!(o.drag.is_none() && o.note.contains("still being read"), "{}", o.note);
                            }
                            "fade" => o.drag = Some((Grab::Fade(false, px(0.), (0., 0.5)), c.clone(), 0., 0.)),
                            "rift" => o.rifts = vec![(0, 1, 0)],
                            "type" => o.draft(|o| o.lines.push("// more".into())),
                            "up" => o.release(),
                            by => o.drag_to(x(o, by.parse().unwrap()), window),
                        }
                    }
                });
                cx.run_until_parked();
            }
            view.update(cx, |o, _| {
                assert!(o.edging.is_none() || steps.contains("fade"), "{steps}");
                (o.drag, o.edging, o.rifts) = (None, None, vec![]);
                let same = fs::read_to_string(&path).unwrap().trim_end() == o.lines.join("\n");
                (o.lines.join("\n"), o.past.len(), o.note.clone(), o.sel, same, text)
            })
        };
        let stack = "stack(\n  video('v.mp4').trim(1, 5).at(1),\n  text('b').for(4).at(1),\n  color('#111').for(9),\n)";
        let cat = "cat(\n  video('v.mp4').trim(1, 5),\n  text('b').for(4),\n)";
        let fast = [
            "press 0.5 up",
            "press wait 0.5 up",
            "press 0.5 wait up",
            "press 0.2 wait 0.9 0.5 up",
        ];
        for (src, left) in [(stack, false), (stack, true), (cat, false), (cat, true)] {
            for steps in fast {
                for typed in [
                    ("trim(1, 5)", "trim(2, 6)"),
                    ("trim(1, 5)", "trim(1, 4)"),
                    ("'v.mp4')", "'v.mp4').speed(2)"),
                ] {
                    let (lines, past, note, _, same, text) = ran(src, typed, false, 0, left, steps);
                    assert_eq!((lines, past, same), (text, 0, false), "{left} {steps} {typed:?}");
                    assert_eq!(
                        note, "save the script first: this clip has unsaved changes",
                        "{left} {steps} {typed:?}"
                    );
                }
                let typed = ("'b'", "'typed'");
                let want = ran(src, typed, true, 0, left, "press 0.5 up");
                assert!(want.0 != want.5 && want.0.contains("typed") && want.1 == 1, "{}", want.0);
                assert_eq!(ran(src, typed, false, 0, left, steps), want, "{left} {steps}");
            }
            for steps in ["press up", "press wait up"] {
                let (lines, past, note, sel, _, text) = ran(src, ("trim(1, 5)", "trim(2, 6)"), false, 0, left, steps);
                assert_eq!((lines, past, note.as_str(), sel), (text, 0, "", Some(0)), "{left} {steps}");
            }
        }
        let (lines, past, ..) = ran(stack, ("'b'", "'typed'"), false, 0, false, "press 0.5 up other wait");
        assert!(lines.contains("trim(1.000, 5.500)") && past == 1, "{lines}");
        let (lines, past, ..) = ran(stack, ("'b'", "'typed'"), false, 0, false, "press 0.5 up fade up wait");
        assert!(lines.contains("trim(1.000, 5.500)") && past == 1, "{lines}");
        let (lines, _, note, .., text) = ran(stack, ("trim(1, 5)", "trim(2, 6)"), false, 0, false, "rift press 0.5 up");
        assert_eq!(lines, text);
        assert!(note.starts_with("the file changed on disk"), "{note}");
        for (steps, more) in [("press 0.5 up type", "\n// more"), ("press 0.5 up fade", "")] {
            let (lines, _, note, .., text) = ran(stack, ("'b'", "'typed'"), false, 0, false, steps);
            assert_eq!(lines, text + more, "{steps}");
            assert_eq!(note, "the script changed meanwhile, so nothing was trimmed", "{steps}");
        }
        let lines = ran(stack, ("trim(1, 5)", "trim(2, 6)"), false, 0, false, "").0;
        let edge = cx.debug_bounds("clip-0").unwrap();
        let m = gpui::Modifiers::default();
        let at = gpui::point(edge.right() - px(3.), edge.center().y);
        cx.simulate_mouse_move(at, None, m);
        cx.simulate_mouse_down(at, MouseButton::Left, m);
        cx.simulate_mouse_move(at + gpui::point(px(40.), px(0.)), MouseButton::Left, m);
        cx.simulate_mouse_up(at + gpui::point(px(40.), px(0.)), MouseButton::Left, m);
        view.update(cx, |o, _| {
            assert_eq!(o.lines.join("\n"), lines);
            assert_eq!(o.note, "save the script first: this clip has unsaved changes");
            o.lines[1] = "  video('v.mp4').trim(1, 5).at(1),".into();
            (o.dirty, o.note) = (true, String::new());
        });
        cx.simulate_mouse_move(at, None, m);
        cx.simulate_mouse_down(at, MouseButton::Left, m);
        view.update_in(cx, |o, window, cx| {
            o.release();
            let c = o.tl.clips[0].clone();
            let x = |t: f64| px(o.lead() + (t / o.per_px(window)) as f32);
            let (from, to) = (x(c.end), x(c.end + 0.5));
            o.grab(&c, from, window);
            o.vouch(cx);
            o.drag_to(to, window);
            o.key(
                &gpui::KeyDownEvent {
                    keystroke: gpui::Keystroke::parse("escape").unwrap(),
                    is_held: false,
                },
                window,
                cx,
            );
        });
        cx.run_until_parked();
        assert_eq!(
            view.update(cx, |o, _| (o.lines[1].clone(), o.note.clone())),
            ("  video('v.mp4').trim(1, 5).at(1),".into(), String::new())
        );
    }

    // letting go of the mouse outside the window ends a clip drag or a playhead scrub right there,
    // and a clip drag leaves one undo step
    #[gpui::test]
    fn drags_end_outside_the_window(cx: &mut gpui::TestAppContext) {
        use gpui::{Modifiers, MouseButton::Left, point};
        let src = "stack(\n  color(\"#203040\").for(4),\n  text(\"hi\").at(2).for(3),\n)";
        let (view, cx) = window(cx, "outside", src);
        cx.run_until_parked();
        let (x, lane, ruler, h) = view.update_in(cx, |o, window, _| {
            let (h, x) = (f32::from(window.viewport_size().height), o.lead() + (3.5 / o.per_px(window)) as f32);
            (x, h - 28. - o.dock + RULER + 28., h - 28. - o.dock + 11., h)
        });
        let state = |cx: &mut gpui::VisualTestContext| {
            view.update(cx, |o, _| (o.lines[2].clone(), o.drag.is_some() || o.scrubbing, o.past.len(), o.t))
        };
        let m = Modifiers::default();
        cx.simulate_mouse_move(point(px(x), px(lane)), None, m);
        cx.simulate_mouse_down(point(px(x), px(lane)), Left, m);
        cx.simulate_mouse_move(point(px(x + 40.), px(lane)), Some(Left), m);
        cx.simulate_mouse_up(point(px(x + 60.), px(h + 40.)), Left, m);
        let moved = state(cx);
        assert!(moved.0.contains(".shift(") && !moved.1 && moved.2 == 1, "{moved:?}");
        for dx in [100., 160.] {
            cx.simulate_mouse_move(point(px(x + dx), px(lane - 200.)), None, m);
            assert_eq!(state(cx), moved);
        }
        assert_eq!(
            fs::read_to_string(view.update(cx, |o, _| o.script.clone())).unwrap().lines().nth(2),
            Some(moved.0.as_str())
        );
        cx.simulate_mouse_down(point(px(x), px(ruler)), Left, m);
        let t = state(cx).3;
        assert!(state(cx).1 && t > 0.);
        cx.simulate_mouse_up(point(px(x), px(h + 40.)), Left, m);
        cx.simulate_mouse_move(point(px(x + 150.), px(ruler)), None, m);
        assert_eq!(state(cx), (moved.0.clone(), false, 1, t));
        cx.simulate_mouse_down(point(px(x), px(ruler)), Left, m);
        cx.simulate_mouse_move(point(px(x + 150.), px(ruler)), None, m);
        assert_eq!(state(cx), (moved.0.clone(), false, 1, t));
        view.update(cx, |o, _| {
            o.seize(point(px(x), px(lane)), [0.; 3], crate::motion::Pull::Zoom(1.));
            (o.pull, o.eyeing, o.picking, o.turning) = (Some(true), true, Some(Default::default()), Some(crate::knob::Turn::Wheel));
        });
        cx.simulate_mouse_up(point(px(-30.), px(-30.)), Left, m);
        let gone = view.update(cx, |o, _| {
            o.pull.is_none() && !o.eyeing && o.picking.is_none() && o.turning.is_none() && o.slip.is_none()
        });
        assert!(gone);
    }

    // moving or trimming a clip that a loop makes several times changes nothing and says why,
    // while a clip on its own line still moves
    #[gpui::test]
    fn drags_refuse_unsafe_rewrites(cx: &mut gpui::TestAppContext) {
        let shared = "stack(\n  [0, 1].map(k => text(\"a\").for(2).at(k)),\n  text(\"b\").for(2),\n)";
        let (view, cx) = window(cx, "shared", shared);
        let drag = |cx: &mut gpui::VisualTestContext, grab: Grab, z: usize, dt: f64| {
            view.update(cx, |o, _| {
                let c = o.tl.clips[z].clone();
                o.base = o.lines.clone();
                o.reshape(&grab, &c, dt);
                o.drag = Some((grab, c, 0., dt));
                o.release();
                (o.lines.join("\n"), o.past.len(), o.note.clone())
            })
        };
        let says = "text is one of 2 clips that line 2 makes, and a change there would";
        for grab in [Grab::Move, Grab::Left, Grab::Right] {
            let got = drag(cx, grab, 1, 0.5);
            assert_eq!((got.0.as_str(), got.1), (shared, 0));
            assert!(got.2.starts_with(says), "{}", got.2);
        }
        view.update(cx, |o, _| {
            (o.sel, o.note) = (Some(1), String::new());
            o.shift(0.5);
            assert_eq!((o.lines.join("\n").as_str(), o.past.len()), (shared, 0));
            assert!(o.note.starts_with(says), "{}", o.note);
            let c = o.tl.clips[2].clone();
            o.base = o.lines.clone();
            o.reshape(&Grab::Move, &c, 0.5);
            assert_eq!(o.lines[2], "  text(\"b\").for(2).shift(0.5000),");
            (o.past, o.turning) = (Default::default(), Some(crate::knob::Turn::Wheel));
            o.past.push(o.lines.clone());
            o.release();
            assert_eq!(o.past.len(), 0);
        });
    }

    // moving a clip away and back leaves the script exactly as it was written,
    // and a trim past the end of the file or a move too small to see changes nothing
    #[gpui::test]
    fn drags_back_leave_no_trace(cx: &mut gpui::TestAppContext) {
        film(&env::temp_dir().join("origami-back-test.wav"), "sine=d=2", &[]);
        let tone = "sound(\"origami-back-test.wav\")";
        let src = format!(
            "const k = 1\nstack(\n  text(\"a\").for(2).at(1),\n  {tone}.trim(0, 2),\n  text(\"b\").for(2).shift(k * 2),\n  {tone},\n)"
        );
        let (view, cx) = window(cx, "back", &src);
        let drag = |cx: &mut gpui::VisualTestContext, grab: Grab, z: usize, dt: f64| {
            view.update(cx, |o, _| {
                let c = o.tl.clips[z].clone();
                o.base = o.lines.clone();
                o.reshape(&grab, &c, dt);
                o.drag = Some((grab, c, 0., dt));
                o.release();
                (o.lines.join("\n"), o.past.len())
            })
        };
        let out = drag(cx, Grab::Move, 0, 0.5);
        assert!(
            out.0.contains("  text(\"a\").for(2).at(1).shift(0.5000),") && out.1 == 1,
            "{}",
            out.0
        );
        assert_eq!(drag(cx, Grab::Move, 0, -0.5), (src.clone(), 2));
        for (grab, z, dt) in [
            (Grab::Right, 1, 0.5),
            (Grab::Right, 3, 0.5),
            (Grab::Move, 0, 1e-9),
            (Grab::Left, 0, -1e-9),
        ] {
            assert_eq!(drag(cx, grab, z, dt), (src.clone(), 2));
        }
        view.update(cx, |o, _| {
            o.sel = Some(0);
            o.shift(0.5);
            o.shift(-0.5);
            assert_eq!((o.lines.join("\n"), o.past.len()), (src.clone(), 4));
        });
        let out = drag(cx, Grab::Move, 2, -0.5);
        assert!(out.0.contains("  text(\"b\").for(2).shift((k * 2) - 0.5000),"), "{}", out.0);
    }

    // clicking a clip selects it and scrolls the code sideways to show and outline its code
    #[gpui::test]
    fn clicks_show_the_clip_in_the_code(cx: &mut gpui::TestAppContext) {
        let words: Vec<String> = (0..40).map(|i| format!("text(\"w{i}\").for(1).at({i})")).collect();
        let src = format!("const song = text(\"la\").for(2)\nstack({}, song.at(3))", words.join(", "));
        let (view, cx) = window(cx, "show", &src);
        let click = |cx: &mut gpui::VisualTestContext, label: &str| {
            view.update(cx, |o, _| {
                let c = o.tl.clips.iter().find(|c| c.label == label).unwrap().clone();
                o.drag = Some((Grab::Move, c.clone(), 0., 0.));
                o.release();
                (o.sel == Some(c.z), o.left, o.outline(&c))
            })
        };
        let line = src.lines().nth(1).unwrap();
        let (song, first) = (line.find("song.at(3)").unwrap(), line.find("text(\"w0\")").unwrap());
        let (picked, left, outline) = click(cx, "song");
        assert!(picked && left > 0., "{left}");
        assert_eq!(outline, [(1, song..song + 10)]);
        let (picked, left, outline) = click(cx, "w0");
        assert_eq!((picked, left, outline), (true, 0., vec![(1, first..first + 23)]));
    }

    // trimming a very short sound from either end keeps a minimum length instead of crashing
    #[gpui::test]
    fn short_media_trims(cx: &mut gpui::TestAppContext) {
        let click = env::temp_dir().join("origami-click-test.wav");
        film(&click, "sine=d=0.02", &[]);
        let src = "sound(\"origami-click-test.wav\")";
        let (view, cx) = window(cx, "click", src);
        for grab in [Grab::Left, Grab::Right] {
            let line = view.update(cx, |o, _| {
                let c = o.tl.clips[0].clone();
                o.lines = vec![src.into()];
                o.reshape(&grab, &c, 0.5);
                o.lines[0].clone()
            });
            assert_eq!(line, format!("{src}.trim(0.000, 0.040)"));
        }
    }

    // on a reversed clip the left edge trims the end of its source and the right edge the start
    #[gpui::test]
    fn reversed_edges_trim_the_other_end(cx: &mut gpui::TestAppContext) {
        let tone = env::temp_dir().join("origami-turn-test.wav");
        film(&tone, "sine=d=1", &[]);
        let src = "sound(\"origami-turn-test.wav\").trim(0.2, 0.8).reverse()";
        let (view, cx) = window(cx, "turn", src);
        let lines = [Grab::Left, Grab::Right].map(|grab| {
            view.update(cx, |o, _| {
                let c = o.tl.clips[0].clone();
                o.lines = vec![src.into()];
                o.reshape(&grab, &c, 0.1);
                o.lines[0].clone()
            })
        });
        let trimmed = |trim: &str| format!("sound(\"origami-turn-test.wav\").trim({trim}).reverse()");
        assert_eq!(lines, [trimmed("0.200, 0.700") + ".shift(0.1000)", trimmed("0.100, 0.800")]);
    }

    // dragging a clip's left edge past its right edge stops just before it, and the right edge stays put
    #[gpui::test]
    fn left_edge_stops_at_the_right(cx: &mut gpui::TestAppContext) {
        let tone = env::temp_dir().join("origami-edge-test.wav");
        film(&tone, "sine=d=1", &[]);
        let (view, cx) = window(cx, "edge", "sound(\"origami-edge-test.wav\").trim(0, 0.2)");
        let line = view.update(cx, |o, _| {
            let c = o.tl.clips[0].clone();
            o.reshape(&Grab::Left, &c, 0.5);
            o.lines[0].clone()
        });
        assert_eq!(line, "sound(\"origami-edge-test.wav\").trim(0.160, 0.200).shift(0.1600)");
    }

    // a named clip used inside a group on another line can still be trimmed and moved from the timeline
    #[gpui::test]
    fn named_clips_still_drag(cx: &mut gpui::TestAppContext) {
        let (view, cx) = window(cx, "named", "const a = text(\"a\").for(2)\nstack(text(\"b\").for(4), a)");
        view.update(cx, |o, _| {
            let c = o.tl.clips.iter().find(|c| c.label == "a").unwrap().clone();
            o.reshape(&Grab::Right, &c, 0.5);
            o.reshape(&Grab::Move, &c, 0.5);
            assert_eq!(o.lines[0], "const a = text(\"a\").for(2.50).shift(0.5000)");
            let found = o.used(c, "duplicate").map(|(_, spot, item)| (spot, item));
            assert_eq!(found, Some(((1..2, Some(24..25)), "a".into())));
        });
    }

    // moving or deleting a clip while unsaved lines were added above it changes nothing and says why,
    // instead of rewriting the wrong line
    #[gpui::test]
    fn edits_wait_for_moved_lines(cx: &mut gpui::TestAppContext) {
        let src = "stack(\n  text(\"a\").for(2),\n  text(\"b\").for(2).at(1),\n)";
        let (view, cx) = window(cx, "moved-lines", src);
        view.update(cx, |o, cx| {
            o.agreed = o.lines.clone();
            o.draft(|o| o.lines.insert(1, "  text(\"new\").for(1),".into()));
            let (typed, c) = (o.lines.clone(), o.tl.clips[1].clone());
            o.base = o.lines.clone();
            o.reshape(&Grab::Move, &c, 0.5);
            o.sel = Some(c.z);
            o.shift(0.5);
            o.delete(cx);
            assert_eq!(o.lines, typed);
            assert!(o.note.starts_with("the code has unsaved lines"), "{}", o.note);
            assert_eq!(o.offset(&c), None);
            o.lines = o.agreed.clone();
            o.draft(|o| o.lines.insert(3, "  text(\"new\").for(1),".into()));
            o.reshape(&Grab::Move, &c, 0.5);
            assert_eq!(o.lines[2], "  text(\"b\").for(2).at(1).shift(0.5000),");
        });
    }

    // a clip drag interrupted by another program saving the script can still be undone
    #[gpui::test]
    fn cut_drags_can_be_undone(cx: &mut gpui::TestAppContext) {
        let path = crate::tests::scratch("drag-undo").join("edit.js");
        let src = "stack(\n  text(\"a\").for(2),\n  text(\"b\").for(2).at(1),\n)\n";
        fs::write(&path, src).unwrap();
        let (view, cx) = crate::tests::shown(cx, false, |app, cx| app.open(path.clone(), cx));
        crate::tests::settle(&view, cx);
        view.update_in(cx, |o, window, _| {
            let c = o.tl.clips.last().unwrap().clone();
            let x = px(o.lead() + (((c.start + c.end) / 2. - o.pan) / o.per_px(window)) as f32);
            o.grab(&c, x, window);
            o.drag_to(x + px(200.), window);
        });
        crate::tests::settle(&view, cx);
        fs::write(&path, src.replace("\"a\"", "\"c\"")).unwrap();
        crate::tests::settle(&view, cx);
        view.update(cx, |o, _| (o.undo(), o.undo()));
        assert_eq!(view.update(cx, |o, _| (o.text(), o.past.len())), (src.into(), 0));
    }

    // a clip being held is let go when another program saves the script or another project opens,
    // so the drag never overwrites the newer file
    #[gpui::test]
    fn drags_let_go_when_the_script_changes(cx: &mut gpui::TestAppContext) {
        let dir = crate::tests::scratch("drag-reload");
        let (path, other) = (dir.join("edit.js"), dir.join("other.js"));
        let (theirs, kept) = ("stack(\n  text(\"b\").for(2).at(1),\n)\n", "stack(text(\"other\").for(3))\n");
        fs::write(&path, "stack(\n  text(\"a\").for(2),\n  text(\"b\").for(2).at(1),\n)\n").unwrap();
        fs::write(&other, kept).unwrap();
        let (view, cx) = crate::tests::shown(cx, false, |app, cx| app.open(path.clone(), cx));
        let hold = |cx: &mut gpui::VisualTestContext| {
            view.update_in(cx, |o, window, _| {
                let c = o.tl.clips.last().unwrap().clone();
                let x = px(o.lead() + (((c.start + c.end) / 2. - o.pan) / o.per_px(window)) as f32);
                o.grab(&c, x, window);
                assert!(o.drag.is_some());
                x
            })
        };
        crate::tests::settle(&view, cx);
        let x = hold(cx);
        fs::write(&path, theirs).unwrap();
        crate::tests::settle(&view, cx);
        view.update_in(cx, |o, window, _| o.drag_to(x + px(200.), window));
        crate::tests::settle(&view, cx);
        assert_eq!(fs::read_to_string(&path).unwrap(), theirs);
        let x = hold(cx);
        view.update(cx, |o, cx| o.open(other.clone(), cx));
        crate::tests::settle(&view, cx);
        view.update_in(cx, |o, window, _| o.drag_to(x + px(200.), window));
        crate::tests::settle(&view, cx);
        assert_eq!(fs::read_to_string(&other).unwrap(), kept);
    }

    // pressing play responds at once while sound is prepared in the background,
    // and pausing, seeking or editing meanwhile never leaves stale playback running
    #[gpui::test]
    fn play_builds_the_player_aside(cx: &mut gpui::TestAppContext) {
        let media = env::temp_dir().join("origami-play-test.mp4");
        film(&media, "color=red:s=64x36:r=30:d=2", &["-f", "lavfi", "-i", "anullsrc", "-t", "2"]);
        let (view, cx) = window(cx, "play", "stack(video(\"origami-play-test.mp4\"))");
        let tick = |cx: &mut gpui::VisualTestContext| view.update_in(cx, |o, window, cx| o.tick(window, cx));
        let state = |cx: &mut gpui::VisualTestContext| {
            view.update(cx, |o, _| {
                let built = o.player.as_ref().map(|p| (p.1, p.2.is_some() || !o.note.is_empty()));
                (o.t, built, o.cued)
            })
        };
        tick(cx);
        cx.run_until_parked();
        view.update(cx, |o, _| o.toggle());
        assert_eq!(state(cx), (0., Some((0., false)), true));
        view.update(cx, |o, _| o.toggle());
        tick(cx);
        cx.run_until_parked();
        tick(cx);
        cx.run_until_parked();
        assert_eq!(state(cx).1, None);
        view.update(cx, |o, _| o.toggle());
        tick(cx);
        view.update(cx, |o, _| o.seek(1.5));
        cx.run_until_parked();
        std::thread::sleep(Duration::from_millis(100));
        tick(cx);
        assert_eq!(state(cx), (1.5, Some((1.5, false)), true));
        cx.run_until_parked();
        assert_eq!(state(cx), (1.5, Some((1.5, true)), false));
        view.update(cx, |o, _| o.seek(1.8));
        tick(cx);
        let path = view.update(cx, |o, _| o.script.clone());
        fs::write(&path, "stack(video(\"origami-play-test.mp4\").trim(0, 1))").unwrap();
        view.update(cx, |o, cx| o.watch(cx));
        cx.run_until_parked();
        tick(cx);
        cx.run_until_parked();
        assert_eq!(state(cx), (0., Some((0., true)), false));
    }

    // stepping to another frame draws it in full at once. after slow pictures a smaller one comes first,
    // and the full one follows by the time the playhead rests. a full picture never turns back into a smaller one,
    // and an edit still shows one at playback's size first
    #[gpui::test]
    fn steps_draw_in_full_unless_that_is_slow(cx: &mut gpui::TestAppContext) {
        let src = "settings({ size: [64, 36], shutter: 180 })\nstack(color(\"#000\"), rect(20, 20).depth(keys([0, 0], [1, 1]))).for(1)";
        let (view, cx) = window(cx, "step", src);
        view.update_in(cx, |o, window, cx| o.tick(window, cx));
        cx.run_until_parked();
        for (t, toil, full) in [(0.25, 0, true), (0.5, 1, false), (0.25, 0, true)] {
            let first = view.update_in(cx, |o, window, cx| {
                (o.pace, o.toil) = (0.125, Duration::from_secs(toil));
                o.seek(t);
                o.tick(window, cx);
                o.busy.then_some(o.fine.is_some())
            });
            assert_eq!(first, Some(full), "{t}");
            cx.run_until_parked();
            view.update_in(cx, |o, window, cx| {
                o.sought = o.sought.map(|s| (s.0 - Duration::from_secs(1), s.1));
                o.tick(window, cx);
            });
            cx.run_until_parked();
            assert_eq!(view.update(cx, |o, _| o.shown.map(|s| s.2)), Some((64, 36)), "{t}");
        }
        let drafts = view.update_in(cx, |o, window, cx| {
            (o.toil, o.sought) = (Duration::from_secs(1), Some((Instant::now(), true)));
            o.tick(window, cx);
            let kept = !o.busy;
            (o.toil, o.rev) = (Duration::ZERO, o.rev + 1);
            o.seek(o.t);
            o.tick(window, cx);
            (kept, o.busy && o.fine.is_none())
        });
        assert_eq!(drafts, (true, true));
        cx.run_until_parked();
        assert!(view.update(cx, |o, _| o.shown.is_some_and(|s| s.2.0 < 32)));
    }

    fn rested(view: &gpui::Entity<crate::Origami>, cx: &mut gpui::VisualTestContext) -> Vec<i64> {
        view.update(cx, |o, _| o.walls.clear());
        calm(view, cx)
    }

    fn calm(view: &gpui::Entity<crate::Origami>, cx: &mut gpui::VisualTestContext) -> Vec<i64> {
        for _ in 0..30 {
            let done = view.update_in(cx, |o, window, cx| {
                let past = Duration::from_secs(1);
                o.toil = Duration::ZERO;
                o.rest = o.rest.map(|r| r - past);
                o.sought = o.sought.map(|s| (s.0 - past, s.1));
                o.tick(window, cx);
                !o.busy && o.sharp()
            });
            cx.run_until_parked();
            if done {
                break;
            }
        }
        view.update(cx, |o, _| {
            let mut frames: Vec<i64> = o.ready.iter().map(|r| r.0.0).collect();
            frames.sort();
            assert!(!o.busy && o.ready.iter().all(|r| r.0.1 == o.rev && r.1 == o.look));
            frames
        })
    }

    fn slowly(view: &gpui::Entity<crate::Origami>, cx: &mut gpui::VisualTestContext) {
        let (held, preview) = (std::sync::mpsc::channel(), view.update(cx, |o, _| o.preview.clone()));
        let hold = std::thread::spawn(move || {
            let _preview = preview.lock().unwrap();
            held.0.send(()).unwrap();
            std::thread::sleep(crate::SLOW);
        });
        held.1.recv().unwrap();
        cx.run_until_parked();
        hold.join().unwrap();
    }

    fn fresh(o: &crate::Origami, frame: i64) -> Vec<u8> {
        let mut preview = origami_engine::Preview::default();
        (preview.look, preview.live) = (o.look, false);
        preview.frame(&o.tl, frame as f64 / o.fps(), (64, 36))
    }

    // once the playhead rests, the frames around it are drawn before they are asked for: more of them the way the
    // last step went, each the same as one drawn from scratch, and stepping onto one shows it without drawing.
    // when they are all there nothing more is drawn, and playing or leaving the window drops them
    #[gpui::test]
    fn frames_are_ready_before_a_step(cx: &mut gpui::TestAppContext) {
        film(&env::temp_dir().join("origami-ahead-test.mp4"), "testsrc2=s=64x36:r=30:d=2", &[]);
        let src = "settings({ size: [64, 36], fps: 30, shutter: 180 })\nstack(video(\"origami-ahead-test.mp4\"), \
                   rect(20, 20).depth(keys([0, 0], [1, 1])), text(\"a\", { size: 12 }))";
        let (view, cx) = window(cx, "ready-frames", src);
        view.update_in(cx, |o, window, _| {
            window.activate_window();
            o.seek(1.);
        });
        cx.run_until_parked();
        assert_eq!(rested(&view, cx), (26..=38).collect::<Vec<_>>());
        for (to, frames) in [(31., 27..=39), (30., 22..=34), (29., 21..=33), (30., 26..=38)] {
            view.update_in(cx, |o, window, cx| {
                o.seek(to / 30.);
                o.tick(window, cx);
                assert_eq!((o.shown.map(|s| s.0), o.rough), (Some(to as i64), false));
                assert_eq!(o.image.as_ref().unwrap().as_bytes(0).unwrap(), fresh(o, to as i64), "{to}");
            });
            cx.run_until_parked();
            assert_eq!(rested(&view, cx), frames.collect::<Vec<_>>());
            view.update(cx, |o, _| {
                for r in &o.ready {
                    assert_eq!(r.2.as_bytes(0).unwrap(), fresh(o, r.0.0), "{} from {to}", r.0.0);
                }
            });
        }
        view.update_in(cx, |o, window, cx| {
            o.toggle();
            o.tick(window, cx);
            assert!(o.ready.is_empty() && o.player.is_some());
            o.toggle();
        });
        cx.run_until_parked();
        assert!(!rested(&view, cx).is_empty());
        cx.deactivate_window();
        assert!(rested(&view, cx).is_empty());
    }

    // a frame drawn early is never shown once the script, a file it uses or the view has changed,
    // even when the change comes while it is being drawn
    #[gpui::test]
    fn ready_frames_never_go_stale(cx: &mut gpui::TestAppContext) {
        let name = format!("origami-stale-{}.mp4", std::process::id());
        let media = env::temp_dir().join(&name);
        film(&media, "color=red:s=64x36:r=30:d=2", &[]);
        let src = |fill: &str| {
            format!("settings({{ size: [64, 36], fps: 30 }})\nstack(video(\"{name}\"), rect(20, 20, {{ color: \"{fill}\" }}).depth(0))")
        };
        let (view, cx) = window(cx, "stale-frames", &src("#0f0"));
        view.update_in(cx, |o, window, _| {
            window.activate_window();
            o.seek(1.);
        });
        cx.run_until_parked();
        let path = view.update(cx, |o, _| o.script.clone());
        for change in 0..3 {
            for drawing in [false, true] {
                assert_eq!(rested(&view, cx).len(), 13);
                view.update_in(cx, |o, window, cx| {
                    if drawing {
                        o.ready.truncate(3);
                        o.tick(window, cx);
                        assert!(o.busy);
                    }
                    match change {
                        0 => fs::write(&path, src(if drawing { "#00f" } else { "#fff" })).unwrap(),
                        1 => film(&media, &format!("color=gray:s=64x36:r=30:d={}", 3 + drawing as u8), &[]),
                        _ => o.view(),
                    }
                    o.watch(cx);
                });
                cx.run_until_parked();
                for to in [31., 32., 31., 30.] {
                    view.update_in(cx, |o, window, cx| {
                        o.seek(to / 30.);
                        o.tick(window, cx);
                    });
                    cx.run_until_parked();
                    rested(&view, cx);
                    view.update(cx, |o, _| {
                        let image = o.image.as_ref().unwrap().as_bytes(0).unwrap();
                        assert_eq!(o.shown.map(|s| s.0), Some(to as i64));
                        assert_eq!(image, fresh(o, to as i64), "{change} {drawing} {to}");
                    });
                }
            }
        }
        let _ = fs::remove_file(media);
    }

    // when a full picture takes long, nothing is drawn early: one slow frame stops the next,
    // and a cancelled one never makes the pictures look quicker than they are. the first full picture after a jump
    // or after one of another size has its layers to rebuild, so its time does not count in full
    #[gpui::test]
    fn slow_pictures_draw_no_frames_early(cx: &mut gpui::TestAppContext) {
        let src = "settings({ size: [64, 36], fps: 30 })\nstack(color(\"#f00\"), rect(20, 20).depth(0)).for(4)";
        let (view, cx) = window(cx, "slow-frames", src);
        view.update_in(cx, |o, window, _| {
            window.activate_window();
            o.seek(2.);
        });
        cx.run_until_parked();
        rested(&view, cx);
        let slow = Duration::from_secs(1);
        let starts = |cx: &mut gpui::VisualTestContext, toil: Duration| {
            view.update_in(cx, |o, window, cx| {
                (o.toil, o.rest) = (toil, o.rest.map(|r| r - slow));
                o.ready.truncate(1);
                o.tick(window, cx);
                o.busy
            })
        };
        assert!(!starts(cx, slow));
        assert!(starts(cx, Duration::ZERO));
        slowly(&view, cx);
        let after = view.update_in(cx, |o, window, cx| {
            o.tick(window, cx);
            (o.toil >= crate::SLOW, o.busy, o.ready.len())
        });
        assert_eq!(after, (true, false, 2));
        assert!(starts(cx, Duration::ZERO));
        let tl = view.update(cx, |o, _| {
            o.toil = slow;
            o.halt.store(true, std::sync::atomic::Ordering::Relaxed);
            std::mem::take(&mut o.tl)
        });
        cx.run_until_parked();
        view.update(cx, |o, _| {
            assert!(o.toil >= slow && !o.busy);
            o.tl = tl;
            o.seek(0.);
        });
        for (was, size, counts) in [(1, (8, 8), false), (1, (64, 36), true), (9, (64, 36), false)] {
            view.update_in(cx, |o, window, cx| {
                (o.toil, o.pace, o.rev, o.ready) = (Duration::ZERO, 0.5, o.rev + 1, vec![]);
                (o.shown, o.sought) = (Some((was, o.rev, size)), Some((Instant::now(), true)));
                o.tick(window, cx);
                assert!(o.busy && o.fine.is_some());
            });
            slowly(&view, cx);
            view.update_in(cx, |o, window, cx| {
                assert_eq!(o.toil >= crate::SLOW, counts, "{was} {size:?}");
                o.tick(window, cx);
                assert_eq!(o.busy, !counts, "{was} {size:?}");
            });
            cx.run_until_parked();
        }
    }

    // a frame that took long to draw early is not started again after an edit, nor is any beyond it.
    // the ones before it and on the other side still are. once it is drawn quickly, is far away, or the size, the view
    // or the project is another, it is drawn early like the rest
    #[gpui::test]
    fn a_slow_frame_is_not_drawn_early_again(cx: &mut gpui::TestAppContext) {
        let src = "settings({ size: [64, 36], fps: 30 })\nstack(color(\"#f00\"), rect(20, 20).depth(0)).for(4)";
        let (view, cx) = window(cx, "walled-frames", src);
        view.update_in(cx, |o, window, _| {
            window.activate_window();
            o.seek(1.);
        });
        cx.run_until_parked();
        rested(&view, cx);
        view.update_in(cx, |o, window, cx| {
            o.ready.retain(|r| r.0.0 < 33);
            o.tick(window, cx);
            assert!(o.busy);
        });
        slowly(&view, cx);
        assert_eq!(view.update(cx, |o, _| o.walls.iter().map(|w| w.0).collect::<Vec<_>>()), [33]);
        assert_eq!(calm(&view, cx), (26..=38).collect::<Vec<_>>());
        let edit = |cx: &mut gpui::VisualTestContext| {
            view.update_in(cx, |o, window, cx| {
                o.took(Ok((*o.tl).clone()), cx);
                o.tick(window, cx);
            });
            cx.run_until_parked();
        };
        for _ in 0..2 {
            view.update(cx, |o, _| o.walls.retain(|w| w.0 == 33));
            edit(cx);
            assert_eq!(calm(&view, cx), (26..=32).collect::<Vec<_>>());
        }
        let step = |cx: &mut gpui::VisualTestContext, to: f64| {
            let sharp = view.update_in(cx, |o, window, cx| {
                o.toil = Duration::ZERO;
                o.seek(to / 30.);
                o.tick(window, cx);
                o.fine.is_some() || o.shown == Some(o.here())
            });
            cx.run_until_parked();
            sharp
        };
        assert!(step(cx, 32.) && !step(cx, 33.));
        assert_eq!(calm(&view, cx), (29..=41).collect::<Vec<_>>());
        step(cx, 31.);
        edit(cx);
        assert_eq!(calm(&view, cx), (27..=39).collect::<Vec<_>>());
        step(cx, 33.);
        let wall = |cx: &mut gpui::VisualTestContext| {
            view.update(cx, |o, _| {
                let f = o.here().0 + 2;
                o.ready.retain(|r| r.0.0 < f);
                o.walls = vec![(f, (64, 36), o.look)];
            });
            assert!(!calm(&view, cx).contains(&view.update(cx, |o, _| o.here().0 + 2)));
        };
        wall(cx);
        view.update(cx, |o, _| o.look = Some(crate::Look::Free(10., 0.)));
        assert_eq!(calm(&view, cx), (29..=41).collect::<Vec<_>>());
        wall(cx);
        step(cx, 80.);
        step(cx, 33.);
        assert_eq!(calm(&view, cx).len(), 13);
        wall(cx);
        let script = view.update(cx, |o, _| o.script.clone());
        view.update(cx, |o, cx| o.open(script, cx));
        assert!(view.update(cx, |o, _| o.walls.is_empty()));
    }

    // any picture tells how long a full one takes. a small one counts by its area, a rough one three times and a
    // draft of a blur six times; the first full one after a jump rebuilds its layers and counts a third.
    // a small or rough one is only a guess, so it calls slow pictures quick only with half the limit to spare,
    // and one that was cut off never does
    #[gpui::test]
    fn one_picture_tells_how_long_a_full_one_takes(cx: &mut gpui::TestAppContext) {
        let src = "settings({ size: [64, 36], fps: 30 })\nstack(color(\"#f00\").for(4), rect(20, 20).blur(4).for(2))";
        let (view, cx) = window(cx, "gauge", src);
        let (whole, small, plain, blur) = ((64, 36), (32, 18), 90, 30);
        for (f, size, [still, rough, cut], jump, was, took, toil) in [
            (plain, whole, [true, false, false], 1, 900, 60, 60),
            (plain, whole, [true, false, false], 5, 900, 90, 30),
            (plain, whole, [false, false, false], 1, 900, 60, 60),
            (plain, whole, [false, true, false], 1, 900, 10, 30),
            (plain, whole, [false, true, false], 1, 900, 20, 900),
            (blur, whole, [false, false, false], 1, 900, 20, 120),
            (blur, whole, [true, false, false], 1, 900, 20, 20),
            (plain, small, [false, false, false], 1, 900, 10, 40),
            (plain, small, [false, false, false], 1, 900, 15, 900),
            (plain, small, [false, false, false], 1, 0, 15, 60),
            (plain, small, [false, false, true], 1, 900, 10, 900),
            (plain, whole, [true, false, true], 1, 900, 60, 900),
            (plain, whole, [true, false, true], 1, 0, 120, 120),
        ] {
            let ms = Duration::from_millis;
            view.update(cx, |o, _| {
                (o.toil, o.shown) = (ms(was), Some((f - jump, o.rev, size)));
                let told = o.gauge(ms(took), ((f, o.rev, size), whole), still, rough, cut);
                assert_eq!(told, ms(toil), "{f} {size:?} {still} {rough} {cut} {jump} {was} {took}");
            });
        }
    }

    // after a slow picture a step can still be drawn at full size: without depth, or in 3D that plays at full size.
    // when that is quick, frames are drawn early again. a blur is drawn small there, so its time counts six times.
    // a busy machine can make a quick picture slow, so that one gets up to 20 tries
    #[gpui::test]
    fn quick_flat_pictures_draw_frames_early_again(cx: &mut gpui::TestAppContext) {
        let src = "settings({ size: [64, 36], fps: 30 })\nstack(color(\"#f00\").for(4), rect(20, 20).blur(4).for(2), rect(20, 20).depth(0).for(1).at(3))";
        let (view, cx) = window(cx, "flat-frames", src);
        view.update_in(cx, |o, window, _| {
            window.activate_window();
            o.seek(1.);
        });
        cx.run_until_parked();
        rested(&view, cx);
        for (t, slow) in [(1., true), (2.5, false), (3.5, false)] {
            for turn in 0..20 {
                view.update_in(cx, |o, window, cx| {
                    (o.toil, o.pace, o.ready) = (Duration::from_secs(1), 1., vec![]);
                    o.seek(t - 0.1);
                    o.seek(t);
                    o.shown = Some((o.here().0 - 1, o.rev, (64, 36)));
                    o.tick(window, cx);
                    assert!(o.busy && o.fine.is_none());
                });
                let preview = view.update(cx, |o, _| o.preview.clone());
                let held = std::thread::spawn(move || {
                    let _preview = preview.lock().unwrap();
                    std::thread::sleep(Duration::from_millis(40));
                });
                std::thread::sleep(Duration::from_millis(20));
                cx.run_until_parked();
                held.join().unwrap();
                if slow || turn > 18 || view.update(cx, |o, _| o.toil < crate::SLOW) {
                    break;
                }
            }
            view.update_in(cx, |o, window, cx| {
                assert_eq!(o.toil >= crate::SLOW, slow, "{t} {:?}", o.toil);
                o.tick(window, cx);
                assert_eq!((o.sharp(), o.busy), (true, !slow), "{t}");
            });
            cx.run_until_parked();
        }
    }

    // a 3D model replaced on disk drops the frames kept ready, even when the model is not under the playhead
    #[gpui::test]
    fn a_changed_model_drops_ready_frames(cx: &mut gpui::TestAppContext) {
        let model = env::temp_dir().join("origami-ready-model.glb");
        fs::write(&model, "one").unwrap();
        let src = "settings({ size: [64, 36], fps: 30 })\nstack(color(\"#f00\").for(4), color(\"#0f0\").for(1).at(3))";
        let (view, cx) = window(cx, "model-frames", src);
        view.update_in(cx, |o, window, _| {
            window.activate_window();
            o.seek(2.);
        });
        cx.run_until_parked();
        rested(&view, cx);
        view.update(cx, |o, _| {
            let c = std::sync::Arc::make_mut(&mut o.tl)
                .clips
                .iter_mut()
                .find(|c| c.start == 3.)
                .unwrap();
            (c.kind, c.src) = (origami_lang::Kind::Model, model.to_string_lossy().into());
            o.ready.truncate(1);
        });
        assert_eq!(rested(&view, cx).len(), 13);
        fs::write(&model, "another").unwrap();
        let kept = view.update(cx, |o, cx| {
            let rev = o.rev;
            o.watch(cx);
            o.refresh(cx);
            (o.rev > rev, o.ready.len())
        });
        assert_eq!(kept, (true, 0));
    }

    // frames kept ready stay within 60 MB however large the picture is, and within less when the mac is short of memory,
    // and a step onto one starts the next at once
    #[gpui::test]
    fn ready_frames_have_a_limit(cx: &mut gpui::TestAppContext) {
        let sizes = [
            (4, 1920, 1080, 0),
            (4, 64, 36, 12),
            (2, 1920, 1080, 1),
            (1, 3840, 2160, 1),
            (1, 1920, 1080, 7),
            (1, 64, 36, 12),
        ];
        for (level, w, h, most) in sizes {
            crate::tests::LEVEL.set(level);
            let src = format!("settings({{ size: [{w}, {h}], preview: \"full\" }})\nstack(color(\"#f00\")).for(4)");
            let (view, cx) = window(cx, "most-frames", &src);
            view.update_in(cx, |o, window, _| {
                window.activate_window();
                o.seek(2.);
            });
            cx.run_until_parked();
            assert_eq!(rested(&view, cx).len(), 1 + most, "{w}");
            let held = |r: &(_, _, std::sync::Arc<gpui::RenderImage>)| r.2.as_bytes(0).unwrap().len();
            let held = view.update(cx, |o, _| o.ready.iter().filter(|r| Some(r.0) != o.shown).map(held).sum::<usize>());
            assert!(held <= (60 << 20) >> (2 * (level - 1)), "{held}");
            view.update_in(cx, |o, window, cx| {
                o.seek(o.t + 1. / o.fps());
                o.tick(window, cx);
                assert!(most == 0 || o.sharp() && o.busy, "{w}");
            });
        }
    }

    // a clip dragged or nudged far to the left stops at the start of the timeline, whatever kind it is and
    // however the script writes it: the script, the timeline it makes and the bar being dragged all agree,
    // and a clip the script already puts before the start can still be dragged back in
    #[gpui::test]
    fn clips_stop_at_the_start(cx: &mut gpui::TestAppContext) {
        film(&env::temp_dir().join("origami-zero-test.wav"), "sine=d=2", &[]);
        film(&env::temp_dir().join("origami-zero-test.mp4"), "color=red:s=64x36:r=30:d=2", &[]);
        let (back, a) = ("color(\"#000\").for(6)", "text(\"a\").for(2).at(1)");
        let cases = [
            (format!("stack({back}, {a})"), 1, 0.5, -4000., ".at(1).shift(-1.0000))", 0.),
            (
                format!("const t = text(\"a\").for(2)\n  .at(1)\nstack({back}, t)"),
                1,
                0.5,
                -4000.,
                "  .at(1).shift(-1.0000)\n",
                0.,
            ),
            (
                format!("stack({back}, sound(\"origami-zero-test.wav\").at(1))"),
                1,
                0.5,
                -4000.,
                ".at(1).shift(-1.0000))",
                0.,
            ),
            (
                format!("stack({back}, video(\"origami-zero-test.mp4\").at(1))"),
                1,
                0.5,
                -4000.,
                ".at(1).shift(-1.0000))",
                0.,
            ),
            (
                "const v = video(\"origami-zero-test.mp4\")\ncat(v.trim(0, 1), v.trim(1, 2))".into(),
                1,
                0.5,
                -4000.,
                "v.trim(1, 2).shift(-1.0000))",
                0.,
            ),
            (
                format!("stack({back}, stack(text(\"g\").for(1).at(1), {back}).merge().at(1))"),
                2,
                0.5,
                -4000.,
                "text(\"g\").for(1).at(1).shift(-2.0000),",
                0.,
            ),
            (
                format!("stack({back}, text(\"l\").for(1).loop(2).at(1))"),
                2,
                0.5,
                -4000.,
                ".at(1).shift(-1.0000))",
                1.,
            ),
            (
                format!("stack({back}, {a})"),
                1,
                0.,
                -4000.,
                "text(\"a\").for(3.00).at(1).shift(-1.0000))",
                0.,
            ),
            (
                format!("stack({back}, sound(\"origami-zero-test.wav\").trim(1, 2).at(1))"),
                1,
                0.,
                -4000.,
                ".trim(0.000, 2.000).at(1).shift(-1.0000))",
                0.,
            ),
            (format!("stack({back}, {a}.shift(-3))"), 1, 0.5, -4000., ".at(1).shift(-3))", -2.),
        ];
        for (n, (src, z, part, by, text, start)) in cases.iter().enumerate() {
            let (view, cx) = window(cx, &format!("zero-{n}"), src);
            let (shown, path) = view.update_in(cx, |o, window, _| {
                let c = o.tl.clips[*z].clone();
                let x = o.lead() + ((c.start + (c.end - c.start) * part) / o.per_px(window)) as f32;
                o.grab(&c, px(x), window);
                o.drag_to(px(x + by), window);
                let shown = o.ahead().clips[*z].start;
                let moved = o.drag.as_ref().unwrap().0 == Grab::Move;
                o.release();
                assert!((o.lines.join("\n") + "\n").contains(text), "{n}: {:?} {}", o.lines, o.note);
                fs::write(&o.script, o.lines.join("\n")).unwrap();
                (Some(shown).filter(|_| moved), o.script.clone())
            });
            let now = origami_lang::eval(&path, false, origami_engine::footprint).unwrap();
            let starts: Vec<f64> = now.clips.iter().map(|c| c.start).collect();
            assert!(
                (starts[*z] - start).abs() < 1e-3 && starts.iter().all(|s| *s >= start.min(0.)),
                "{n}: {starts:?}"
            );
            assert!(shown.is_none_or(|s| (s - starts[*z]).abs() < 1e-3), "{n}: {shown:?} {starts:?}");
        }
        let (view, cx) = window(cx, "zero-keys", &cases[0].0);
        view.update(cx, |o, _| {
            o.sel = Some(1);
            o.shift(-0.5);
            assert_eq!(
                (o.lines[0].as_str(), o.past.len()),
                (format!("stack({back}, {a}.shift(-0.5000))").as_str(), 1)
            );
            fs::write(&o.script, &o.lines[0]).unwrap();
            o.tl = Arc::new(origami_lang::eval(&o.script, false, origami_engine::footprint).unwrap());
            o.shift(-50.);
            assert_eq!(
                (o.lines[0].as_str(), o.past.len()),
                (format!("stack({back}, {a}.shift(-1.0000))").as_str(), 2)
            );
        });
        let (view, cx) = window(cx, "zero-early", &cases[9].0);
        view.update(cx, |o, _| {
            o.sel = Some(1);
            o.shift(-0.5);
            assert_eq!((o.lines[0].as_str(), o.past.len()), (cases[9].0.as_str(), 0));
            o.shift(1.5);
            assert_eq!(o.lines[0], format!("stack({back}, {a}.shift(-1.5000))"));
        });
    }
}
