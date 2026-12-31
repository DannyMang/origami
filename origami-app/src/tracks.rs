use crate::detach::{base, owner};
use origami_lang::{Clip, Kind, Val};
use std::{
    collections::{BTreeMap, HashMap, HashSet, hash_map::DefaultHasher},
    hash::{Hash, Hasher},
};

type Spot = [Option<usize>; 2];
type Seat = (Spot, Spot);
type Mark = (bool, u64, u64, [i64; 3]);
type Rows = Vec<Vec<[f64; 6]>>;
pub type Lanes<'a> = Vec<Vec<(&'a Clip, bool)>>;

#[derive(Default)]
pub struct Tracks {
    last: Vec<(Mark, Seat)>,
    seen: HashMap<u64, Vec<Seat>>,
    steps: BTreeMap<usize, (u64, Vec<Seat>)>,
    pub back: Option<usize>,
    pub own: Option<usize>,
    rev: Option<usize>,
    aims: Vec<(Mark, usize)>,
    held: Vec<(Mark, usize)>,
}

pub fn heard(c: &Clip) -> bool {
    c.kind == Kind::Video && c.audio
}

pub fn bars(clips: &[Clip]) -> Vec<usize> {
    let quiet = |c: &Clip| c.video && heard(c) && c.gain == 0.;
    let part = |c: &Clip| (c.src_in, c.src_in + (c.end - c.start) * c.speed);
    let mut apart = HashMap::<(&str, &str), Vec<(f64, f64)>>::new();
    for c in clips.iter().filter(|c| c.kind == Kind::Sound) {
        if let (Some(name), (from, to)) = (owner(&c.label), part(c))
            && to - from > 1e-3
        {
            apart.entry((&c.src, name)).or_default().push((from, to));
        }
    }
    for all in apart.values_mut() {
        all.sort_by(|a, b| a.0.total_cmp(&b.0));
        all.iter_mut().fold(f64::MIN, |far, s| {
            s.1 = s.1.max(far);
            s.1
        });
    }
    let detached = |c: &Clip| {
        let ((from, to), name) = (part(c), base(&c.label));
        let sounds = apart.get(&(c.src.as_str(), name.as_str())).filter(|_| to - from > 1e-3);
        let far = |all: &Vec<(f64, f64)>| Some(all[all.partition_point(|s| to - s.0 > 1e-3).checked_sub(1)?].1);
        sounds.and_then(far).is_some_and(|far| far - from > 1e-3)
    };
    let shown = |c: &Clip| heard(c) && !(quiet(c) && !apart.is_empty() && detached(c));
    (0..clips.len()).filter(|i| shown(&clips[*i])).collect()
}

pub fn pictured(c: &Clip) -> bool {
    c.video || matches!(c.kind, Kind::Camera | Kind::Light)
}

pub fn footage(c: &Clip) -> bool {
    c.video && matches!(c.kind, Kind::Video | Kind::Image)
}

fn hash(of: impl Hash) -> u64 {
    let mut h = DefaultHasher::new();
    of.hash(&mut h);
    h.finish()
}

fn worth(v: &Val) -> (u64, usize) {
    match v {
        Val::Fixed(v) => (v.to_bits(), 0),
        Val::Frames(line, run, _) => (
            hash(run.iter().step_by(run.len() / 8 + 1).map(|v| v.to_bits()).collect::<Vec<_>>()),
            *line as usize,
        ),
    }
}

fn mark(c: &Clip) -> Mark {
    let ms = |t: f64| (t * 1e3).round() as i64;
    let place = c.pos.0.iter().chain(&c.pos.1).map(worth).collect::<Vec<_>>();
    let look = (
        worth(&c.opacity),
        worth(&c.scale),
        worth(&c.rotate),
        place,
        &c.color,
        &c.blend,
        c.size.to_bits(),
    );
    let sound = (heard(c), c.gain.to_bits(), c.speed.to_bits());
    (
        pictured(c),
        hash((c.kind as u8, &c.src, &c.label)),
        hash((look, sound)),
        [c.start, c.end - c.start, c.src_in].map(ms),
    )
}

fn part((pictured, name, look, [start, len, from]): Mark, level: usize) -> Mark {
    match level {
        0 => (pictured, name, look, [start, len, from]),
        1 => (pictured, name, look, [0, len, from]),
        2 => (pictured, name, 0, [0; 3]),
        _ => (pictured, 0, 0, [start, len, 0]),
    }
}

pub fn clash(a: [f64; 2], b: [f64; 2], frame: f64) -> bool {
    let over = a[1].min(b[1]) - a[0].max(b[0]);
    over > 1e-9 && over >= frame.min((a[1] - a[0]) / 2.).min((b[1] - b[0]) / 2.)
}

#[derive(PartialEq)]
enum How {
    Wish,
    Aim,
    Sink,
}

fn seat(rows: &mut Rows, c: &Clip, want: usize, frame: f64, how: How) -> usize {
    let cuts = [c.start + c.handles.0, c.end - c.handles.1];
    let hits = |row: &Vec<[f64; 6]>, k: usize, span: [f64; 2]| {
        let mut near = row[row.partition_point(|o| o[1] <= c.start)..].iter().take_while(|o| o[0] < c.end);
        near.any(|o| clash([o[k], o[k + 1]], span, frame))
    };
    let over = |row: &Vec<[f64; 6]>| c.video && hits(row, 2, cuts) || footage(c) && hits(row, 4, cuts);
    let under = rows.iter().rposition(over).map_or(0, |i| i + 1);
    let free = |i: &usize| *i >= under && rows.get(*i).is_none_or(|r| !hits(r, 0, [c.start, c.end]));
    let lane = match how {
        How::Sink => {
            let floor = (0..want.min(rows.len())).rev().find(|i| over(&rows[*i]));
            let open = |i: &usize| rows.get(*i).is_none_or(|r| !hits(r, 0, [c.start, c.end]));
            (floor.map_or(0, |i| i + 1)..want).find(open).unwrap_or(want)
        }
        How::Aim => {
            let tops = (0..rows.len()).filter(|i| over(&rows[*i])).map(|i| i + 1);
            let open = |from: usize| (from..).find(|i| rows.get(*i).is_none_or(|r| !hits(r, 0, [c.start, c.end])));
            let lands = [0].into_iter().chain(tops).filter_map(open);
            lands.min_by_key(|i| (i.abs_diff(want), *i < want)).unwrap()
        }
        How::Wish => [want].into_iter().chain(under..).find(free).unwrap(),
    };
    rows.resize(rows.len().max(lane + 1), vec![]);
    let at = rows[lane].partition_point(|o| o[0] <= c.start);
    let [film, art] = [footage(c), c.video && !footage(c)].map(|on| if on { cuts } else { [0.; 2] });
    rows[lane].insert(at, [c.start, c.end, film[0], film[1], art[0], art[1]]);
    lane
}

impl Tracks {
    fn wants(&self, new: &[Mark]) -> Vec<(u8, Seat)> {
        let (now, back) = (hash(new), self.back.and_then(|s| self.steps.get(&s)));
        let known = back.filter(|s| s.0 == now).map(|s| &s.1).or_else(|| self.seen.get(&now));
        if let Some(seats) = known.filter(|_| self.own.is_none()) {
            return seats.iter().map(|s| (0, *s)).collect();
        }
        let (mut a, mut b): (Vec<usize>, Vec<usize>) = ((0..new.len()).collect(), (0..self.last.len()).collect());
        let mut got: Vec<Option<(u8, Seat)>> = vec![None; new.len()];
        for level in 0..4 {
            let (mine, old) = (|i: usize| part(new[i], level), |j: usize| part(self.last[j].0, level));
            let (n, short) = (a.len(), a.len().min(b.len()));
            let head = match n == b.len() {
                true => n,
                false => (0..short).take_while(|k| mine(a[*k]) == old(b[*k])).count(),
            };
            let back = a[head..].iter().rev().zip(b[head..].iter().rev());
            let tail = back.take_while(|(i, j)| mine(**i) == old(**j));
            let mut pairs: Vec<(usize, usize)> = a[..head].iter().zip(&b[..head]).chain(tail).map(|(i, j)| (*i, *j)).collect();
            pairs.retain(|(i, j)| mine(*i) == old(*j));
            let taken: HashSet<usize> = pairs.iter().map(|p| p.1).collect();
            b.retain(|j| !taken.contains(j));
            pairs
                .iter()
                .for_each(|(i, j)| got[*i] = Some((level.min(2) as u8, self.last[*j].1)));
            a.retain(|i| got[*i].is_none());
            let mut free: HashMap<Mark, Vec<usize>> = HashMap::new();
            b.iter().rev().for_each(|j| free.entry(old(*j)).or_default().push(*j));
            for i in &a {
                let from = free.get_mut(&mine(*i)).and_then(Vec::pop);
                got[*i] = from.map(|j| (level.min(2) as u8, self.last[j].1));
            }
            a.retain(|i| got[*i].is_none());
            b = free.into_values().flatten().collect();
            b.sort_unstable();
        }
        let mut near: HashMap<Mark, Spot> = HashMap::new();
        for (m, g) in new.iter().zip(&mut got) {
            let name = part(*m, 2);
            *g = g.or_else(|| near.get(&name).map(|s| (2, (*s, Spot::default()))));
            near.extend(g.map(|g| (name, g.1.0)));
        }
        got.into_iter().map(|g| g.unwrap_or((3, Seat::default()))).collect()
    }

    fn aimed(&self, m: &Mark) -> Option<usize> {
        let same = |a: &Mark| (a.0, a.1, a.2) == (m.0, m.1, m.2) && (a.3[0] - m.3[0]).abs() < 3;
        self.aims.iter().chain(&self.held).find(|a| same(&a.0)).map(|a| a.1)
    }

    pub fn aim(&mut self, to: Option<(&Clip, usize)>) {
        if to.is_some() || !self.aims.is_empty() {
            (self.aims, self.rev) = (to.map(|(c, lane)| (mark(c), lane)).into_iter().collect(), None);
        }
    }

    pub fn fork(&mut self, step: usize) {
        self.steps.split_off(&step);
    }

    pub fn aimed_at(&self) -> Option<usize> {
        self.aims.first().map(|a| a.1)
    }

    pub fn hold(&mut self) {
        self.held.splice(0..0, self.aims.drain(..));
    }

    pub fn free(&mut self) {
        if !self.held.is_empty() {
            self.held.clear();
            self.rev = None;
        }
    }

    pub fn on(&self, clips: &[Clip], fps: f64) -> Vec<usize> {
        let seats = self.seats(clips, 1. / fps - 1e-6).0;
        seats.iter().map(|s| s.1.0[0].unwrap()).collect()
    }

    fn seats(&self, clips: &[Clip], frame: f64) -> (Vec<(Mark, Seat)>, [Rows; 2]) {
        let marks: Vec<Mark> = clips.iter().map(mark).collect();
        let aims: Vec<Option<usize>> = marks.iter().map(|m| self.aimed(m)).collect();
        let (mut wants, mut rows) = (self.wants(&marks), [vec![], vec![]]);
        let linked = bars(clips).into_iter().map(|i| (i, 1));
        let mut order: Vec<(usize, usize)> = linked.chain((0..clips.len()).map(|i| (i, 0))).collect();
        let films = clips.iter().scan(0, |n, c| {
            *n += footage(c) as usize;
            Some(*n)
        });
        let films: Vec<usize> = films.collect();
        let rank = |i: usize, k: usize| wants[i].1.0[k].map_or(3, |_| wants[i].0);
        let aimed = |i: usize, k: usize| aims[i].filter(|_| k == 0);
        let any = aims.iter().any(Option::is_some);
        let loose = |k: usize| k == 1 && any;
        let last = self.last.iter().map(|l| part(l.0, 2));
        let free = !self.aims.is_empty() || marks.iter().map(|m| part(*m, 2)).eq(last);
        order.sort_by_key(|(i, k)| match aimed(*i, *k) {
            Some(_) => (usize::MAX, 1),
            None if loose(*k) => (usize::MAX, 0),
            None if *k == 0 && pictured(&clips[*i]) => (films[*i], if footage(&clips[*i]) { 0 } else { rank(*i, *k) }),
            None if self.last.is_empty() => (0, 0),
            None => (0, [[0, 2, 3, 4], [1, 1, 1, 4]][*k][rank(*i, *k) as usize]),
        });
        for (i, k) in order {
            let sound = k == 1 || !pictured(&clips[i]);
            let (rank, (lane, home)) = &mut wants[i];
            let want = if *rank == 1 { home[k] } else { lane[k] };
            let want = aimed(i, k).or(want.filter(|_| !loose(k))).unwrap_or(0);
            let how = if free && aimed(i, k).is_some() { How::Aim } else { How::Wish };
            lane[k] = Some(seat(&mut rows[sound as usize], &clips[i], want, frame, how));
            home[k] = home[k].filter(|_| aimed(i, k).is_none() && !loose(k)).or(lane[k]);
        }
        for x in (0..clips.len()).filter(|i| aims[*i].is_some() && pictured(&clips[*i])) {
            let near = |c: &Clip| pictured(c) && clash([c.start, c.end], [clips[x].start, clips[x].end], frame);
            let mut all: Vec<usize> = (0..clips.len()).filter(|j| *j == x || near(&clips[*j])).collect();
            all.sort_by_key(|j| wants[*j].1.0[0]);
            for j in all {
                let (c, (lane, home)) = (&clips[j], &mut wants[j].1);
                let from = lane[0].unwrap();
                rows[0][from].retain(|o| o[0] != c.start || o[1] != c.end);
                lane[0] = Some(seat(&mut rows[0], c, from, frame, How::Sink));
                home[0] = lane[0];
            }
        }
        for (s, rows) in rows.iter_mut().enumerate().filter(|_| any) {
            let empty: Vec<usize> = (0..rows.len()).filter(|i| rows[*i].is_empty()).collect();
            rows.retain(|r| !r.is_empty());
            for (i, (_, (lane, home))) in wants.iter_mut().enumerate() {
                for k in (0..2).filter(|k| (*k == 1 || !pictured(&clips[i])) as usize == s) {
                    for l in [&mut lane[k], &mut home[k]] {
                        *l = l.map(|l| l - empty.iter().filter(|e| **e < l).count());
                    }
                }
            }
        }
        (marks.into_iter().zip(wants.into_iter().map(|w| w.1)).collect(), rows)
    }

    pub fn keep(&mut self, clips: &[Clip], fps: f64, rev: usize, step: Option<usize>) {
        if self.rev == Some(rev) {
            return;
        }
        (self.rev, self.last) = (Some(rev), self.seats(clips, 1. / fps - 1e-6).0);
        if self.seen.len() > 200 {
            self.seen.clear();
        }
        let (marks, seats): (Vec<Mark>, Vec<Seat>) = self.last.iter().copied().unzip();
        if marks.iter().any(|m| self.aimed(m).is_some()) {
            self.aims.clear();
            self.held.clear();
        }
        let now = hash(marks);
        self.own = self.own.filter(|r| *r == rev);
        if let Some(step) = step {
            self.back = None;
            self.steps.insert(step, (now, seats.clone()));
            if self.steps.len() > 200 {
                let (first, last) = (*self.steps.keys().next().unwrap(), *self.steps.keys().last().unwrap());
                self.steps.remove(if step - first < last - step { &last } else { &first });
            }
        }
        self.seen.insert(now, seats);
    }

    pub fn lay<'a>(&self, clips: &'a [Clip], linked: &'a [Clip], ghosts: impl Iterator<Item = &'a Clip>, fps: f64) -> [Lanes<'a>; 2] {
        let frame = 1. / fps - 1e-6;
        let (seats, mut rows) = self.seats(clips, frame);
        let mut lanes: [Lanes; 2] = [vec![vec![]; rows[0].len()], vec![vec![]; rows[1].len()]];
        let sources = bars(clips).into_iter().map(|i| &seats[i]);
        for (c, (_, (lane, _))) in linked.iter().zip(sources) {
            lanes[1][lane[1].unwrap()].push((c, false));
        }
        for (c, (_, (lane, _))) in clips.iter().zip(&seats) {
            lanes[!pictured(c) as usize][lane[0].unwrap()].push((c, false));
        }
        for c in ghosts {
            let k = !pictured(c) as usize;
            let lane = seat(&mut rows[k], c, 0, frame, How::Wish);
            lanes[k].resize(rows[k].len(), vec![]);
            lanes[k][lane].push((c, true));
        }
        lanes
    }
}

#[cfg(test)]
mod tests {
    use crate::{Origami, tests};
    use gpui::{Entity, Modifiers, MouseButton, TestAppContext, VisualTestContext, point, px, size};
    use origami_lang::{Clip, Kind};

    fn open<'a>(cx: &'a mut TestAppContext, name: &str, src: &str) -> (Entity<Origami>, &'a mut VisualTestContext) {
        let path = tests::scratch(name).join("edit.js");
        tests::film(
            &path.with_file_name("a.mp4"),
            "color=red:s=64x36:r=30:d=2",
            &["-f", "lavfi", "-i", "sine=d=2"],
        );
        tests::film(&path.with_file_name("voice.wav"), "sine=d=4", &[]);
        std::fs::write(&path, src).unwrap();
        let (view, cx) = tests::shown(cx, false, |app, cx| app.open(path, cx));
        cx.simulate_resize(size(px(1512.), px(900.)));
        tests::settle(&view, cx);
        (view, cx)
    }

    fn rows(view: &Entity<Origami>, cx: &mut VisualTestContext) -> Vec<Vec<i32>> {
        let spots = view.update_in(cx, |o, window, _| {
            let x = |t: f64| px(o.lead() + ((t - o.pan) / o.per_px(window)) as f32);
            o.tl.clips.iter().map(|c| (c.z, x((c.start + c.end) / 2.))).collect::<Vec<_>>()
        });
        let mut found = vec![vec![]; spots.len()];
        for (i, (z, x)) in spots.into_iter().enumerate() {
            for y in (690..870).step_by(10) {
                cx.simulate_mouse_down(point(x, px(y as f32)), MouseButton::Left, Modifiers::default());
                let held = view.update(cx, |o, _| o.drag.as_ref().map(|d| d.1.z));
                cx.simulate_mouse_up(point(x, px(y as f32)), MouseButton::Left, Modifiers::default());
                if held == Some(z) {
                    found[i].push(y);
                }
            }
        }
        found
    }

    fn act(view: &Entity<Origami>, cx: &mut VisualTestContext, z: u32, t: f64, f: impl FnOnce(&mut Origami)) -> Vec<Vec<i32>> {
        view.update(cx, |o, _| {
            (o.sel, o.t) = (Some(z), t);
            f(o);
        });
        tests::settle(view, cx);
        rows(view, cx)
    }

    // clips dropped end to end share a track even when the drop is a few milliseconds early,
    // and splitting one keeps both halves and every other clip where they were
    #[gpui::test]
    fn touching_clips_share_a_track(cx: &mut TestAppContext) {
        let src = "stack(\n  color('#111').for(6),\n  color('#222').for(8).at(5.99),\n  color('#333').for(10).at(13.96),\n)";
        let (view, cx) = open(cx, "tracks-touch", src);
        let was = rows(&view, cx);
        assert!(!was[0].is_empty() && was.iter().all(|r| *r == was[0]), "{was:?}");
        let now = act(&view, cx, 1, 9., |o| o.split());
        assert!(now.len() == 4 && now.iter().all(|r| *r == was[0]), "{now:?}");
    }

    // splitting, trimming, moving or deleting a clip never moves another one to a different track, and undo puts all back
    #[gpui::test]
    fn edits_leave_other_tracks_alone(cx: &mut TestAppContext) {
        let src = "stack(\n  color('#111').for(6),\n  color('#222').for(6).at(4),\n  color('#333').for(4).at(12),\n)";
        let (view, cx) = open(cx, "tracks-still", src);
        let was = rows(&view, cx);
        assert!(was[0] == was[2] && was[0] != was[1] && !was[1].is_empty(), "{was:?}");
        let cut = act(&view, cx, 1, 8., |o| o.split());
        assert_eq!(cut, [&was[0], &was[1], &was[1], &was[2]].map(Vec::clone));
        assert_eq!(act(&view, cx, 0, 0., |o| o.undo()), was);
        let line = |i: usize, to: &'static str| move |o: &mut Origami| o.change(|o| o.lines[i] = to.into());
        assert_eq!(act(&view, cx, 0, 0., line(1, "  color('#111').for(3),")), was);
        assert_eq!(act(&view, cx, 0, 0., line(1, "  color('#111').for(3).at(0.5),")), was);
        assert_eq!(act(&view, cx, 0, 0., line(1, "")), was[1..]);
        assert_eq!(act(&view, cx, 0, 0., |o| o.undo()), was);
    }

    // a voice-over split past the end of the sound above it keeps both halves on its track
    #[gpui::test]
    fn split_sound_keeps_its_track(cx: &mut TestAppContext) {
        let src = "stack(\n  video('a.mp4'),\n  sound('voice.wav'),\n)";
        let (view, cx) = open(cx, "tracks-sound", src);
        let was = rows(&view, cx);
        let now = act(&view, cx, 1, 3., |o| o.split());
        assert_eq!(now, [&was[0], &was[1], &was[1]].map(Vec::clone));
    }

    // splitting or duplicating a video that another video overlaps later keeps every sound on its track
    #[gpui::test]
    fn split_videos_keep_their_sound_tracks(cx: &mut TestAppContext) {
        let src = "stack(\n  video('a.mp4').speed(0.25),\n  video('a.mp4').at(5),\n)";
        let (view, cx) = open(cx, "tracks-halves", src);
        for halve in [Origami::split, Origami::twin] {
            view.update(cx, |o, _| (o.sel, o.t) = (Some(0), 3.));
            view.update(cx, |o, _| halve(o));
            tests::settle(&view, cx);
            view.update(cx, |o, _| {
                let linked: Vec<_> = super::bars(&o.tl.clips).into_iter().map(|i| o.tl.clips[i].clone()).collect();
                let [_, audio] = o.tracks.lay(&o.tl.clips, &linked, [].iter(), 30.);
                let on: Vec<Vec<u32>> = audio.iter().map(|l| l.iter().map(|c| c.0.z).collect()).collect();
                assert_eq!(on, [vec![0, 1], vec![2]], "{}", o.lines.join("\n"));
                o.undo()
            });
            tests::settle(&view, cx);
        }
    }

    // a video dropped after a title in the stack is drawn over it, so it goes on the track above it, and a title that
    // comes after the video stays on top, also when the project is opened again
    #[gpui::test]
    fn titles_and_videos_lie_as_drawn(cx: &mut TestAppContext) {
        let src = "stack(\n  color('#111').for(1),\n  text('hi').for(3),\n)";
        let (view, cx) = open(cx, "tracks-drawn", src);
        let on = |cx: &mut VisualTestContext| view.update(cx, |o, _| o.tracks.on(&o.tl.clips, 30.));
        assert_eq!(on(cx), [0, 1]);
        for (line, want) in [(3, vec![0, 1, 2]), (2, vec![0, 1, 2]), (1, vec![0, 1, 2])] {
            view.update(cx, |o, _| o.change(|o| o.lines.insert(line, "  video('a.mp4').at(0.5),".into())));
            tests::settle(&view, cx);
            assert_eq!(on(cx), want, "{line}");
            view.update(cx, |o, _| o.tracks = Default::default());
            assert_eq!(on(cx), want, "{line}");
            view.update(cx, |o, _| o.undo());
            tests::settle(&view, cx);
        }
    }

    // adding a video with sound leaves a voice-over that was there on its track
    #[gpui::test]
    fn new_sound_goes_below(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "tracks-below", "stack(\n  sound('voice.wav'),\n)");
        view.update(cx, |o, _| o.change(|o| o.lines.insert(2, "  video('a.mp4').at(1),".into())));
        tests::settle(&view, cx);
        view.update(cx, |o, _| {
            let linked: Vec<_> = super::bars(&o.tl.clips).into_iter().map(|i| o.tl.clips[i].clone()).collect();
            let [_, audio] = o.tracks.lay(&o.tl.clips, &linked, [].iter(), 30.);
            let names: Vec<_> = audio.iter().map(|l| &*l[0].0.label).collect();
            assert_eq!(names, ["voice", "a"]);
        });
    }

    // of two copies of one file on top of each other, moving, trimming or deleting the lower one leaves the upper one alone,
    // also when they come from a loop or lines are added above them
    #[gpui::test]
    fn stacked_copies_keep_their_tracks(cx: &mut TestAppContext) {
        let dim = "stack(\n  video('a.mp4').opacity(0.5),\n  video('a.mp4'),\n  text('end').for(1).at(9),\n)";
        let (view, cx) = open(cx, "tracks-copies", dim);
        let write = |cx: &mut VisualTestContext, src: &str| {
            let lines = src.lines().map(String::from).collect();
            view.update(cx, |o, _| o.change(|o| o.lines = lines));
            tests::settle(&view, cx);
            view.update(cx, |o, _| {
                let [video, _] = o.tracks.lay(&o.tl.clips, &[], [].iter(), 30.);
                let on = |z: u32| video.iter().position(|l| l.iter().any(|c| c.0.z == z)).unwrap();
                o.tl.clips.iter().map(|c| on(c.z)).collect::<Vec<_>>()
            })
        };
        assert_eq!(write(cx, dim), [0, 1, 0]);
        for lower in ["video('a.mp4').opacity(0.5).at(2)", "video('a.mp4').opacity(0.5).trim(0, 1)"] {
            assert_eq!(write(cx, &dim.replace("video('a.mp4').opacity(0.5)", lower)), [0, 1, 0]);
            assert_eq!(
                write(
                    cx,
                    &format!("// one\n// two\n{}", dim.replace("video('a.mp4').opacity(0.5)", lower))
                ),
                [0, 1, 0]
            );
            assert_eq!(write(cx, dim), [0, 1, 0]);
        }
        assert_eq!(write(cx, &dim.replace("  video('a.mp4').opacity(0.5),\n", "")), [1, 0]);
        assert_eq!(write(cx, dim), [0, 1, 0]);
        let twins = dim.replace(".opacity(0.5)", "");
        assert_eq!(write(cx, &twins), [0, 1, 0]);
        assert_eq!(write(cx, &twins.replacen("video('a.mp4')", "video('a.mp4').at(3)", 1)), [0, 1, 0]);
        let looped = "stack(...[0, 0, 0].map((at, i) => video('a.mp4').at(at)))";
        assert_eq!(write(cx, looped), [0, 1, 2]);
        assert_eq!(write(cx, &looped.replace("0, 0, 0", "3, 0, 5")), [0, 1, 2]);
        assert_eq!(write(cx, &format!("// one\n{}", looped.replace("0, 0, 0", "3, 0, 5"))), [0, 1, 2]);
    }

    // a muted video keeps its sound on its track, with the voice-over below it, before and after it is unmuted
    #[gpui::test]
    fn muted_videos_keep_their_sound_bar(cx: &mut TestAppContext) {
        let quiet = "stack(\n  video('a.mp4').volume(0),\n  sound('voice.wav'),\n)";
        let (view, cx) = open(cx, "tracks-unmute", quiet);
        for (src, want) in [
            (quiet.replace("volume(0)", "volume(1)"), vec!["a", "voice"]),
            (quiet.into(), vec!["a", "voice"]),
            (quiet.replace("volume(0)", "mute()"), vec!["a", "voice"]),
        ] {
            view.update(cx, |o, _| o.change(|o| o.lines = src.lines().map(String::from).collect()));
            tests::settle(&view, cx);
            view.update(cx, |o, _| {
                let linked: Vec<_> = super::bars(&o.tl.clips).into_iter().map(|i| o.tl.clips[i].clone()).collect();
                let [_, audio] = o.tracks.lay(&o.tl.clips, &linked, [].iter(), 30.);
                assert_eq!(audio.iter().map(|l| &*l[0].0.label).collect::<Vec<_>>(), want);
            });
        }
    }

    // which sound bars hide is found quickly for thousands of videos and sounds, and as comparing each pair would say
    #[test]
    fn many_detached_sounds_stay_quick() {
        let path = tests::scratch("tracks-apart").join("edit.js");
        std::fs::write(&path, "text('v').for(1)").unwrap();
        let one = origami_lang::eval(&path, false, origami_engine::footprint).unwrap().clips.remove(0);
        let clip = |kind, label: &str, from: f64, to: f64| Clip {
            kind,
            label: label.into(),
            src: "v.mp4".into(),
            audio: true,
            gain: 0.,
            src_in: from,
            end: to - from,
            ..one.clone()
        };
        let mut seed = 7_u64;
        let mut roll = |n: u64| {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            ((seed >> 33) % n) as f64
        };
        for _ in 0..200 {
            let mut part = |kind, label: &str| {
                let from = roll(40) / 2.;
                clip(kind, label, from, from + [0., 0.0005, 0.5, 1., 4.][roll(5) as usize])
            };
            let films: Vec<Clip> = (0..12).map(|_| part(Kind::Video, "v")).collect();
            let sounds: Vec<Clip> = (0..5).map(|i| part(Kind::Sound, ["v_sound", "v_sound_2"][i % 2])).collect();
            let over = |a: &Clip, b: &Clip| (a.src_in + a.end).min(b.src_in + b.end) - a.src_in.max(b.src_in) > 1e-3;
            let want: Vec<usize> = (0..12).filter(|i| !sounds.iter().any(|s| over(&films[*i], s))).collect();
            assert_eq!(super::bars(&[films, sounds].concat()), want);
        }
        let many = |kind, label: &str, by: f64| {
            (0..20000)
                .map(|i| clip(kind, label, i as f64 + by, i as f64 + by + 0.4))
                .collect::<Vec<_>>()
        };
        let all = [many(Kind::Video, "v", 0.), many(Kind::Sound, "v_sound", 0.5)].concat();
        let at = tests::spent();
        assert_eq!(super::bars(&all).len(), 20000);
        assert!(tests::spent() - at < 0.05);
    }

    // trimming a clip that is looped thousands of times costs about twice as much for twice the copies
    #[test]
    fn long_loops_stay_quick() {
        let path = tests::scratch("tracks-loop").join("edit.js");
        let took = |n: usize| {
            let made = |len: f64| {
                std::fs::write(
                    &path,
                    format!("stack(...Array.from({{ length: {n} }}, (_, i) => text('a').for({len}).at(i)))"),
                )
                .unwrap();
                origami_lang::eval(&path, false, origami_engine::footprint).unwrap().clips
            };
            let (was, now) = (made(1.), made(0.8));
            let mut tracks = super::Tracks::default();
            tracks.keep(&was, 30., 1, None);
            let at = tests::spent();
            assert_eq!(tracks.lay(&now, &[], [].iter(), 30.)[0].len(), 1);
            tests::spent() - at
        };
        let (few, many) = (took(1000), took(8000));
        assert!(many < few.max(0.001) * 24., "{few} {many}");
    }

    // of two videos on screen together the one drawn on top is on the higher track, while shapes and text stay packed
    #[gpui::test]
    fn footage_on_top_is_higher(cx: &mut TestAppContext) {
        let src = "stack(\n  video('a.mp4'),\n  video('a.mp4').at(1.8),\n  video('a.mp4').at(3.6),\n)";
        let (view, cx) = open(cx, "tracks-top", src);
        let lanes = |cx: &mut VisualTestContext| view.update(cx, |o, _| o.tracks.lay(&o.tl.clips, &[], [].iter(), 30.)[0].len());
        assert_eq!(lanes(cx), 3);
        let was = rows(&view, cx);
        assert!(was[2][0] < was[1][0] && was[1][0] < was[0][0], "{was:?}");
        view.update(cx, |o, _| {
            let shapes = src.replace("video('a.mp4')", "color('#111').for(2)");
            o.change(|o| o.lines = shapes.lines().map(String::from).collect())
        });
        tests::settle(&view, cx);
        view.update(cx, |o, _| o.tracks = Default::default());
        assert_eq!(lanes(cx), 2);
    }

    // a clip dragged over its neighbour is the only one to change track, and it goes back once it is clear or undone
    #[gpui::test]
    fn dragged_clips_come_back(cx: &mut TestAppContext) {
        let src = "stack(\n  color('#111').for(2),\n  color('#222').for(4).at(5),\n  color('#333').for(1).at(11),\n)";
        let (view, cx) = open(cx, "tracks-drag", src);
        let was = rows(&view, cx);
        let drag = |cx: &mut VisualTestContext, y: i32, times: &[f64]| {
            let (from, per) = view.update_in(cx, |o, window, _| (o.lead(), o.per_px(window)));
            let at = |t: f64| point(px(from + (t / per) as f32), px(y as f32));
            cx.simulate_mouse_down(at(times[0]), MouseButton::Left, Modifiers::default());
            for t in &times[1..] {
                cx.simulate_mouse_move(at(*t), MouseButton::Left, Modifiers::default());
                tests::settle(&view, cx);
            }
            cx.simulate_mouse_up(at(times[times.len() - 1]), MouseButton::Left, Modifiers::default());
            tests::settle(&view, cx);
            rows(&view, cx)
        };
        let over = drag(cx, was[0][1], &[1., 3., 5.]);
        assert!(over[0] != over[1] && over[1] == over[2] && over[0][0] < over[1][0], "{over:?}");
        assert_eq!(drag(cx, over[0][1], &[5., 4., 1.]), was);
        assert_eq!(drag(cx, was[0][1], &[1., 4., 7., 10.]), was);
        assert_eq!(act(&view, cx, 0, 0., |o| o.undo()), was);
        assert_eq!(act(&view, cx, 0, 0., |o| o.undo()), over);
        assert_eq!(act(&view, cx, 0, 0., |o| o.undo()), was);
    }

    // a script edited by hand or by an agent, with lines added above or a clip renamed, leaves clips on their tracks
    #[gpui::test]
    fn script_edits_keep_tracks(cx: &mut TestAppContext) {
        let whole = "const one = color('#111').for(4)\nconst two = color('#222').for(4)\nconst three = color('#333').for(2)\nstack(\n  one,\n  two.at(2),\n  three.at(7),\n)";
        let (view, cx) = open(cx, "tracks-script", whole);
        let write = |cx: &mut VisualTestContext, src: String| {
            let path = view.update(cx, |o, _| o.script.clone());
            std::fs::write(&path, src).unwrap();
            tests::settle(&view, cx);
            rows(&view, cx)
        };
        let was = rows(&view, cx);
        assert!(was[0] == was[2] && was[0] != was[1], "{was:?}");
        let apart = whole.replacen("for(4)", "for(1)", 1);
        assert_eq!(write(cx, apart.clone()), was);
        assert_eq!(write(cx, format!("// notes\nconst gap = 1\n\n{apart}")), was);
        assert_eq!(write(cx, apart.replace("two", "title")), was);
    }

    // an empty track goes when it is the last one, is filled by the next new clip otherwise,
    // and hundreds of edits never leave more tracks than twice what the clips needed at once
    #[test]
    fn empty_tracks_are_used_again() {
        let path = tests::scratch("tracks-long").join("edit.js");
        let mut tracks = super::Tracks::default();
        let mut lay = |rev: usize, items: &[(usize, f64, f64)]| {
            let item = |(n, at, len): &(usize, f64, f64)| format!("text('{n}').for({len}).at({at})");
            let src = items.iter().map(item).collect::<Vec<_>>().join(", ");
            std::fs::write(&path, format!("stack({src})")).unwrap();
            let clips = origami_lang::eval(&path, false, origami_engine::footprint).unwrap().clips;
            tracks.keep(&clips, 30., rev, None);
            let [lanes, _] = tracks.lay(&clips, &[], [].iter(), 30.);
            let names = |l: &Vec<(&origami_lang::Clip, bool)>| l.iter().map(|c| c.0.label.clone()).collect::<String>();
            lanes.iter().map(names).collect::<Vec<_>>()
        };
        let (a, b, c) = ((1, 0., 4.), (2, 2., 4.), (3, 1., 2.));
        assert_eq!(lay(1, &[a, b]), ["1", "2"]);
        assert_eq!(lay(2, &[b]), ["", "2"]);
        assert_eq!(lay(3, &[b, c]), ["3", "2"]);
        assert_eq!(lay(4, &[c]), ["3"]);
        let (mut items, mut seed, mut most): (Vec<(usize, f64, f64)>, usize, usize) = (vec![], 7, 0);
        for rev in 5..400 {
            let mut roll = |n: usize| {
                seed = (seed * 1103515245 + 12345) % (1 << 31);
                (seed >> 8) % n
            };
            let i = roll(items.len().max(1));
            match (items.len(), roll(4)) {
                (n, 0) if n > 4 => drop(items.remove(i)),
                (n, 1 | 2) if n > 4 => items[i].1 = roll(20) as f64,
                (n, _) if n < 12 => items.push((rev, roll(20) as f64, 1. + roll(5) as f64)),
                _ => items[i].2 = 1. + roll(5) as f64,
            }
            let busy = |t: f64| items.iter().filter(|x| x.1 < t && t < x.1 + x.2).count();
            most = (0..60).map(|t| busy(t as f64 / 2. + 0.25)).max().unwrap().max(most);
            let n = lay(rev, &items).len();
            assert!(n <= 2 * most, "{n} {most}");
        }
    }

    // a file held over the timeline previews on the first free track of its kind, or on a new one when none is free
    #[test]
    fn held_files_take_the_first_free_track() {
        let path = tests::scratch("tracks-held").join("edit.js");
        std::fs::write(&path, "color('#000').for(1)").unwrap();
        let base = origami_lang::eval(&path, false, origami_engine::footprint).unwrap().clips[0].clone();
        let at = |video: bool, start: f64, end: f64| origami_lang::Clip {
            kind: if video {
                origami_lang::Kind::Video
            } else {
                origami_lang::Kind::Sound
            },
            video,
            start,
            end,
            ..base.clone()
        };
        let real = [at(false, 0., 3.), at(true, 0., 3.)];
        let held = [at(false, 3.5, 5.), at(false, 1., 3.), at(true, 1., 2.)];
        let lanes = super::Tracks::default().lay(&real, &[], held.iter(), 30.);
        let shape = lanes.map(|l| l.iter().map(|l| l.iter().map(|c| c.1).collect()).collect::<Vec<Vec<bool>>>());
        assert_eq!(shape, [[vec![false], vec![true]], [vec![false, true], vec![true]]]);
    }
}
