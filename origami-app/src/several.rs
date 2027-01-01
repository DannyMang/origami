use crate::{
    Origami,
    clip::{Spot, between, clean},
    regain::carried,
    view::{BLUE, RULER},
};
use gpui::{Div, Pixels, Point, Window, div, point, prelude::*, px, rgb, rgba};
use origami_lang::{Clip, Kind, Timeline};
use std::{
    cmp::Reverse,
    collections::{HashMap, HashSet, hash_map::DefaultHasher},
    fs,
    hash::{Hash, Hasher},
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    sync::Arc,
};

pub type Stamps = HashMap<PathBuf, [u64; 7]>;

pub fn mark(lines: &[String]) -> u64 {
    let mut hash = DefaultHasher::new();
    lines.hash(&mut hash);
    hash.finish()
}

fn stamp(path: &Path) -> Option<[u64; 7]> {
    let m = fs::metadata(path).ok()?;
    let dates = [m.mtime(), m.mtime_nsec(), m.ctime(), m.ctime_nsec()].map(|n| n as u64);
    Some([m.dev(), m.ino(), m.len(), dates[0], dates[1], dates[2], dates[3]])
}

pub fn stamps(tl: &Timeline) -> Stamps {
    let files: HashSet<&PathBuf> = tl.files.iter().map(|f| &f.1).collect();
    files.into_iter().filter_map(|f| Some((f.clone(), stamp(f)?))).collect()
}

pub fn same(tl: &Timeline, seen: &Stamps) -> bool {
    tl.files.iter().all(|(_, f, _)| seen.get(f).is_some_and(|s| stamp(f) == Some(*s)))
}

fn held(clips: &[Clip], picked: &HashSet<u32>) -> HashSet<u32> {
    let owns = |c: &Clip| {
        let group = (c.kind == Kind::Group).then_some(c.id);
        group.into_iter().chain(c.matte.as_ref().map(|m| m.0))
    };
    let mut ids: HashSet<u32> = clips.iter().filter(|c| picked.contains(&c.z)).flat_map(owns).collect();
    let mut held = HashSet::new();
    loop {
        let count = held.len();
        held.extend(clips.iter().filter(|c| ids.contains(&c.into)).map(|c| c.z));
        ids.extend(clips.iter().filter(|c| held.contains(&c.z)).flat_map(owns));
        if held.len() == count {
            return held;
        }
    }
}

impl Origami {
    pub fn banded(&self) -> bool {
        let timeline = !self.motion && !self.web;
        timeline && self.many.len() > 1 && self.sel.is_some() && self.sel == self.many.last().copied()
    }

    pub fn several(&self) -> Vec<Clip> {
        let picked: HashSet<&u32> = self.many.iter().filter(|_| self.banded()).collect();
        self.tl.clips.iter().filter(|c| picked.contains(&c.z)).cloned().collect()
    }

    pub fn team(&self) -> Vec<Clip> {
        let all = self.several();
        let picked: HashSet<u32> = all.iter().map(|c| c.z).collect();
        let held = held(&self.tl.clips, &picked);
        let repeat = |c: &Clip| self.copies(c).iter().any(|o| o.z < c.z && picked.contains(&o.z));
        all.iter().filter(|c| !held.contains(&c.z) && !repeat(c)).cloned().collect()
    }

    pub fn behind(&self) -> bool {
        let read = self.read.as_ref().filter(|r| r.0 == Arc::as_ptr(&self.tl) as usize);
        !self.dirty && read.is_some_and(|r| r.1 != mark(&self.lines))
    }

    pub fn prime(&mut self, z: u32) {
        match self.banded() && self.many.contains(&z) {
            true => self.many.sort_by_key(|m| *m == z),
            false => self.many.clear(),
        }
        self.single(z);
    }

    pub fn repick(&mut self) {
        self.strange |= self.stale.take().is_some() && self.behind();
        (self.laid, self.lent) = (None, false);
    }

    pub fn single(&mut self, z: u32) {
        self.repick();
        (self.sel, self.unpicked, self.whole) = (Some(z), false, false);
    }

    pub fn unpick(&mut self) {
        if self.sel.take().is_some() {
            self.unpicked = true;
            self.many.clear();
        }
    }

    pub fn await_clip(&mut self, row: usize, at: usize) {
        (self.sel, self.unpicked, self.follow) = (None, true, None);
        self.many.clear();
        self.laid = Some((self.lines.clone(), (row, at)));
    }

    pub fn landed(&self, lines: &[String], tl: &Timeline) -> Option<u32> {
        let (was, spot) = self.laid.as_ref()?;
        let (row, at) = carried(was, lines, *spot)?;
        let home = (row as u32 + 1, lines[row][..at].chars().count() as u32 + 1);
        tl.clips.iter().find(|c| (c.home, c.col) == home).map(|c| c.z)
    }

    pub fn also(&mut self, c: &Clip) {
        if !self.mouse {
            return;
        }
        self.repick();
        if !self.banded() {
            self.many = self.sel.into_iter().collect();
        }
        match self.many.iter().position(|z| *z == c.z) {
            Some(i) => {
                self.many.remove(i);
                self.sel = self.sel.filter(|z| *z != c.z).or(self.many.last().copied());
            }
            None => {
                self.many.push(c.z);
                self.sel = Some(c.z);
            }
        }
        self.unpicked = self.sel.is_none();
        self.whole = self.unpicked;
        if let Some(main) = self.opened().cloned() {
            self.show(&main);
        }
    }

    pub fn party(&self, c: &Clip) -> Vec<Clip> {
        let mut all = self.team();
        if !self.many.contains(&c.z) || all.is_empty() {
            return vec![c.clone()];
        }
        all.sort_by_key(|c| Reverse((c.line, c.z)));
        all
    }

    pub fn usages(&mut self, verb: &str) -> Option<Vec<(Clip, Spot, String)>> {
        let all = self.team();
        if all.is_empty() {
            return self.usage(verb).map(|one| vec![one]);
        }
        self.note.clear();
        if self.reading || self.behind() {
            self.note = self.unread(verb);
            return None;
        }
        let code = clean(&self.lines);
        all.iter().map(|c| self.using(between(c), verb, &code)).collect()
    }

    pub fn sweep(&mut self, to: Point<Pixels>, window: &Window) {
        let Some((from, _)) = self.lasso else { return };
        let (w, h) = (f32::from(window.viewport_size().width), f32::from(window.viewport_size().height));
        let (floor, edge) = (h - 28., (w - self.side - 12.).max(self.lead()));
        let roof = floor - self.dock + RULER;
        let to = point(px(f32::from(to.x).clamp(self.lead(), edge)), px(f32::from(to.y).clamp(roof, floor)));
        self.lasso = Some((from, to));
        if (to - from).magnitude() <= 3. {
            return;
        }
        self.gap = None;
        let (x, y) = (
            [from.x, to.x].map(f32::from),
            [from.y, to.y].map(|y| f32::from(y) - roof + self.climb.0),
        );
        let (a, b) = (self.at(px(x[0].min(x[1])), window), self.at(px(x[0].max(x[1])), window));
        let (high, low) = (y[0].min(y[1]), y[0].max(y[1]));
        let hit = |(z, top, bottom): &(u32, f32, f32)| {
            let c = self.tl.clips.iter().find(|c| c.z == *z)?;
            (*top < low && high < *bottom && c.start < b && a < c.end).then_some(*z)
        };
        let mut many: Vec<u32> = self.rungs.iter().filter_map(hit).collect();
        many.sort();
        many.dedup();
        self.gather(many);
    }

    fn gather(&mut self, many: Vec<u32>) {
        self.repick();
        (self.sel, self.unpicked) = (many.last().copied(), many.is_empty());
        self.whole = many.is_empty();
        self.many = many;
    }

    pub fn every(&mut self) {
        self.note.clear();
        if self.motion || self.web {
            return self.note = "every clip can be selected at once in the Timeline tab".into();
        }
        let main = self.opened().or(self.beneath()).map(|c| c.z);
        let mut many: Vec<u32> = self.tl.clips.iter().map(|c| c.z).collect();
        many.sort_by_key(|z| Some(*z) == main);
        self.gap = None;
        self.gather(many);
    }

    pub fn band(&self) -> Option<Div> {
        let (from, to) = self.lasso.filter(|(from, to)| (*to - *from).magnitude() > 3.)?;
        let (x, y) = ([from.x, to.x].map(f32::from), [from.y, to.y].map(f32::from));
        let band = div().absolute().left(px(x[0].min(x[1]))).top(px(y[0].min(y[1])));
        let band = band.w(px((x[0] - x[1]).abs())).h(px((y[0] - y[1]).abs()));
        Some(band.border_1().border_color(rgb(BLUE)).bg(rgba(BLUE << 8 | 0x30)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{settle, window};
    use gpui::{Context, Entity, Modifiers, MouseButton, TestAppContext, VisualTestContext};

    const SRC: &str = "const t = text(\"t\").for(1)
stack(
  cat(text(\"a\").for(2), text(\"b\").for(2)),
  text(\"c\").for(1).at(6),
  t.at(8),
  [0, 1].map(() => text(\"d\").for(1).at(10)),
)";

    fn pick(view: &Entity<Origami>, cx: &mut VisualTestContext, starts: &[f64]) {
        settle(view, cx);
        view.update(cx, |o, _| {
            let z = |t: &f64| o.tl.clips.iter().find(|c| c.start == *t).unwrap().z;
            o.many = starts.iter().map(z).collect();
            (o.sel, o.note) = (o.many.last().copied(), String::new());
        });
    }

    // when the script is reordered outside the app, or typed over and saved, the picked clip stays picked wherever it went,
    // also one of several pieces of a video, one of two copies and a selection of several, and delete takes that one; when
    // it is gone, or both moved and changed, nothing is picked and delete removes nothing
    #[gpui::test]
    fn picks_survive_a_reorder(cx: &mut TestAppContext) {
        let a = "  text(\"a\").for(2),";
        let (b, c, far) = (
            "  text(\"b\").for(2).at(3),",
            "  text(\"c\").for(1).at(6),",
            "  text(\"a\").for(2).at(9),",
        );
        let low = "  text(\"a\").for(2).pos(0.1, 0.9),";
        let src = |rows: &[&str]| format!("stack(\n{}\n)", rows.join("\n"));
        let (view, cx) = window(cx, "several-reorder", &src(&[a]));
        for typed in [false, true] {
            for (old, picked, new, left) in [
                (vec![a, b, c], vec![0], vec![b, c, a], vec![b, c]),
                (vec![a, b, c], vec![1], vec![c, a, b], vec![c, a]),
                (vec![a, b, c], vec![0], vec![c, b], vec![c, b]),
                (vec![a, far], vec![1], vec![far, a], vec![a]),
                (vec![a, low], vec![0], vec![low, a], vec![low]),
                (vec![a, far], vec![0], vec![far], vec![far]),
                (vec![a, b], vec![1], vec![c, a, b], vec![c, a]),
                (vec![a, b, c], vec![0, 1], vec![c, b, a], vec![c]),
                (vec![a, b, c], vec![0, 1], vec![c, a], vec![c]),
                (
                    vec![a, "  text(\"b\").for(2),"],
                    vec![0],
                    vec!["  text(\"b\").for(2),", "  text(\"a\").for(4),"],
                    vec!["  text(\"b\").for(2),", "  text(\"a\").for(4),"],
                ),
            ] {
                settle(&view, cx);
                view.update(cx, |o, _| {
                    o.lines = src(&old).lines().map(String::from).collect();
                    (o.many, o.sel, o.t) = (vec![], None, 0.5);
                    o.store();
                });
                settle(&view, cx);
                view.update(cx, |o, _| {
                    (o.sel, o.unpicked) = (picked.last().copied(), false);
                    o.many = if picked.len() > 1 { picked.clone() } else { vec![] };
                    match typed {
                        true => {
                            o.draft(|o| o.lines = src(&new).lines().map(String::from).collect());
                            o.store();
                        }
                        false => std::fs::write(&o.script, src(&new)).unwrap(),
                    }
                });
                settle(&view, cx);
                view.update(cx, |o, cx| o.delete(cx));
                settle(&view, cx);
                view.update(cx, |o, _| {
                    assert_eq!(o.lines.join("\n"), src(&left), "{typed} {old:?} {picked:?} {new:?} {}", o.note)
                });
            }
        }
    }

    // shift+click adds a clip to the selection or takes it out, a drag from an empty part of the timeline selects the
    // clips its box touches, a plain click selects one clip, a click on an empty part selects none and a right-click
    // on a selected clip keeps the others
    #[gpui::test]
    fn selects_several(cx: &mut TestAppContext) {
        let src = "stack(\n  text(\"a\").for(2),\n  text(\"b\").for(2).at(1),\n  text(\"c\").for(1).at(6),\n)";
        let (view, cx) = window(cx, "several-select", src);
        view.update(cx, |_, cx| cx.notify());
        cx.run_until_parked();
        let [a, b, c] = ["clip-0", "clip-1", "clip-2"].map(|name| cx.debug_bounds(name).unwrap());
        let click = |cx: &mut VisualTestContext, at: Point<Pixels>, shift: bool| {
            let held = Modifiers {
                shift,
                ..Default::default()
            };
            cx.simulate_mouse_move(at, None, held);
            cx.simulate_mouse_down(at, MouseButton::Left, held);
            cx.simulate_mouse_up(at, MouseButton::Left, held);
        };
        let drag = |cx: &mut VisualTestContext, from: Point<Pixels>, to: Point<Pixels>| {
            cx.simulate_mouse_move(from, None, Modifiers::default());
            cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
            cx.simulate_mouse_move(to, Some(MouseButton::Left), Modifiers::default());
            let boxed = view.update(cx, |o, _| o.band().is_some());
            cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
            assert!(boxed && view.update(cx, |o, _| o.band().is_none()));
        };
        let picked = |cx: &mut VisualTestContext| {
            view.update(cx, |o, _| {
                let mut all: Vec<u32> = o.several().iter().map(|c| c.z).collect();
                all.sort();
                (o.sel, all)
            })
        };
        click(cx, a.center(), false);
        assert_eq!(picked(cx), (Some(0), vec![]));
        click(cx, b.center(), true);
        assert_eq!(picked(cx), (Some(1), vec![0, 1]));
        click(cx, c.center(), true);
        assert_eq!(picked(cx), (Some(2), vec![0, 1, 2]));
        click(cx, c.center(), true);
        assert_eq!(picked(cx), (Some(1), vec![0, 1]));
        click(cx, b.center(), true);
        assert_eq!(picked(cx), (Some(0), vec![]));
        let free = point((b.right() + c.left()) / 2., b.center().y);
        drag(cx, free, point(a.left() + px(4.), a.center().y));
        assert_eq!(picked(cx), (Some(1), vec![0, 1]));
        click(cx, b.center(), false);
        assert_eq!(picked(cx), (Some(1), vec![]));
        drag(cx, point(free.x, a.center().y), point(c.center().x, b.center().y));
        assert_eq!(picked(cx), (Some(2), vec![]));
        drag(cx, free, point(a.center().x, b.center().y - px(2.)));
        assert_eq!(picked(cx), (Some(1), vec![]));
        drag(cx, free, free + point(px(20.), px(4.)));
        assert_eq!(picked(cx), (None, vec![]));
        click(cx, c.center(), false);
        click(cx, free, false);
        assert_eq!(picked(cx), (None, vec![]));
        click(cx, a.center(), false);
        click(cx, b.center(), true);
        cx.simulate_mouse_down(a.center(), MouseButton::Right, Modifiers::default());
        assert_eq!((picked(cx), view.update(cx, |o, _| o.menu)), ((Some(0), vec![0, 1]), "clip"));
    }

    // with pieces of one film, which all share a name, a group action only changes the outlined clips: no group is
    // left after a delete, an undo or a cut, pasted clips are the group only when they are certain, a moved group
    // stays, and a piece added by another program leaves the group on the same pieces
    #[gpui::test]
    fn follows_pieces(cx: &mut TestAppContext) {
        let dir = crate::tests::scratch("several-pieces");
        crate::tests::film(&dir.join("v.mp4"), "color=black:s=64x64:r=30:d=10", &[]);
        let piece = |i: usize| format!("  v.trim({i}, {}),", i + 1);
        let src = |pieces: &[usize]| {
            let rows: Vec<String> = pieces.iter().map(|i| piece(*i)).collect();
            format!("const v = video(\"v.mp4\")\ncat(\n{}\n)", rows.join("\n"))
        };
        let script = dir.join("edit.js");
        std::fs::write(&script, src(&[0, 1, 2, 3, 4, 5])).unwrap();
        let (view, cx) = crate::tests::shown(cx, true, |o, cx| o.open(script.clone(), cx));
        let fresh = |cx: &mut VisualTestContext| {
            settle(&view, cx);
            view.update(cx, |o, _| {
                (o.lines, o.past) = (src(&[0, 1, 2, 3, 4, 5]).lines().map(String::from).collect(), Default::default());
                o.store();
            });
            pick(&view, cx, &[1., 2.]);
        };
        let group = |cx: &mut VisualTestContext| view.update(cx, |o, _| o.several().iter().map(|c| c.src_in).collect::<Vec<f64>>());
        let left = |cx: &mut VisualTestContext| {
            settle(&view, cx);
            view.update(cx, |o, _| o.tl.clips.iter().map(|c| c.src_in).collect::<Vec<f64>>())
        };
        fresh(cx);
        view.update(cx, |o, cx| {
            o.delete(cx);
            o.delete(cx);
        });
        assert_eq!((left(cx), group(cx)), (vec![0., 3., 4., 5.], vec![]));
        view.update(cx, |o, cx| o.delete(cx));
        assert_eq!(left(cx), [0., 3., 4., 5.]);
        fresh(cx);
        view.update(cx, |o, cx| {
            o.delete(cx);
            o.undo();
        });
        assert_eq!((left(cx), group(cx)), (vec![0., 1., 2., 3., 4., 5.], vec![]));
        view.update(cx, |o, cx| o.delete(cx));
        assert_eq!(left(cx), [0., 1., 2., 3., 4., 5.]);
        for wait in [true, false] {
            fresh(cx);
            view.update(cx, |o, cx| o.copy(true, cx));
            if wait {
                settle(&view, cx);
            }
            view.update(cx, |o, cx| {
                o.t = 0.5;
                o.lay(cx);
            });
            assert_eq!(left(cx), [0., 3., 4., 5., 1., 2.], "{wait}");
            assert_eq!(group(cx), if wait { vec![1., 2.] } else { vec![] });
            view.update(cx, |o, cx| o.delete(cx));
            assert_eq!(left(cx), if wait { vec![0., 3., 4., 5.] } else { vec![0., 3., 4., 5., 1., 2.] });
        }
        fresh(cx);
        view.update_in(cx, |o, window, _| {
            let c = o.tl.clips[2].clone();
            let x = px(o.lead() + (2.5 / o.per_px(window)) as f32);
            o.grab(&c, x, window);
            o.drag_to(x + px((1. / o.per_px(window)) as f32), window);
            o.release();
        });
        assert_eq!((left(cx), group(cx)), (vec![0., 1., 2., 3., 4., 5.], vec![1., 2.]));
        view.update(cx, |o, _| o.undo());
        assert_eq!((left(cx), group(cx)), (vec![0., 1., 2., 3., 4., 5.], vec![1., 2.]));
        view.update(cx, |o, cx| o.delete(cx));
        assert_eq!(left(cx), [0., 3., 4., 5.]);
        fresh(cx);
        std::fs::write(&script, src(&[6, 0, 1, 2, 3, 4, 5])).unwrap();
        assert_eq!((left(cx), group(cx)), (vec![6., 0., 1., 2., 3., 4., 5.], vec![1., 2.]));
    }

    // duplicating one clip selects the copy, so each further press adds a copy after the last one, in a stack, in a
    // cat and for a video with sound; a press before the script is read again waits, and undo takes one copy back
    #[gpui::test]
    fn copies_line_up(cx: &mut TestAppContext) {
        let dir = crate::tests::scratch("several-twin");
        crate::tests::film(
            &dir.join("v.mp4"),
            "color=black:s=64x64:r=30:d=4",
            &["-f", "lavfi", "-i", "anullsrc", "-t", "4"],
        );
        let script = dir.join("edit.js");
        let (view, cx) = crate::tests::shown(cx, true, |o, cx| o.open(script.clone(), cx));
        for (src, len) in [
            ("stack(\n  text(\"Hello\").at(0).for(3),\n)", 3.),
            ("cat(\n  text(\"a\").for(2),\n  text(\"b\").for(1),\n)", 2.),
            ("stack(\n  video(\"v.mp4\").trim(0, 2),\n)", 2.),
        ] {
            settle(&view, cx);
            view.update(cx, |o, _| {
                (o.lines, o.past) = (src.lines().map(String::from).collect(), Default::default());
                o.store();
            });
            settle(&view, cx);
            view.update(cx, |o, _| (o.sel, o.t) = (Some(0), 0.));
            for n in 1..4 {
                view.update(cx, |o, _| {
                    o.twin();
                    o.twin();
                    assert!(o.note.contains("again in a moment"), "{}", o.note);
                });
                settle(&view, cx);
                view.update(cx, |o, _| {
                    let starts: Vec<f64> = o.tl.clips.iter().take(n + 1).map(|c| c.start).collect();
                    let want: Vec<f64> = (0..=n).map(|i| i as f64 * len).collect();
                    assert_eq!((starts, o.sel, o.past.len()), (want, Some(n as u32), n), "{src}");
                });
            }
            view.update(cx, |o, _| o.undo());
            settle(&view, cx);
            assert_eq!(
                view.update(cx, |o, _| (o.tl.clips.len(), o.sel)),
                (src.lines().count(), Some(2)),
                "{src}"
            );
        }
    }

    // every group action changes each piece of code once: the repeats of a looped clip count as one, a clip inside a
    // selected matte or merged group goes with it, and so do two uses of one name and two clips on one line; undo
    // gives the exact text back, a nudge towards the start stops for all clips together, and a looped or matted clip,
    // which cannot be removed or copied from the timeline, keeps the others in place too
    #[gpui::test]
    fn pieces_of_code_change_once(cx: &mut TestAppContext) {
        let looped = "stack(\n  text(\"a\").for(1).loop(3),\n  text(\"c\").for(1).at(6),\n)";
        let held = "const g = stack(\n  text(\"x\").for(2),\n  text(\"y\").for(2).at(1),\n).merge()\nstack(\n  \
                    text(\"t\").for(1).at(4),\n  g.at(1),\n)";
        let matted = "stack(\n  color(\"#111111\").for(2).matte(rect(9, 9)),\n  text(\"t\").for(1).at(4),\n)";
        let named = "const a = text(\"a\").for(1)\nstack(\n  a.at(1),\n  a.at(3),\n)";
        let paired = "stack(\n  text(\"a\").for(2).at(1), text(\"b\").for(2).at(4),\n)";
        let script = crate::tests::scratch("several-once").join("edit.js");
        std::fs::write(&script, looped).unwrap();
        let (view, cx) = crate::tests::shown(cx, true, |o, cx| o.open(script.clone(), cx));
        let acts: [(&str, fn(&mut Origami, &mut Window, &mut Context<Origami>)); 8] = [
            ("delete", |o, _, cx| o.delete(cx)),
            ("close", |o, _, cx| o.excise(cx)),
            ("cut", |o, _, cx| o.copy(true, cx)),
            ("paste", |o, _, cx| {
                o.copy(false, cx);
                o.lay(cx);
            }),
            ("duplicate", |o, _, _| o.twin()),
            ("nudge", |o, _, _| o.shift(1. / 30.)),
            ("back", |o, _, _| o.shift(-2.)),
            ("drag", |o, window, _| {
                let c = o.opened().unwrap().clone();
                let x = px(o.lead() + ((c.start + c.end) / 2. / o.per_px(window)) as f32);
                o.grab(&c, x, window);
                o.drag_to(x + px((1. / o.per_px(window)) as f32), window);
                o.release();
            }),
        ];
        let all = [
            (looped, &[1, 2][..], "holds more than a"),
            (matted, &[1, 2], "holds more than #111111"),
            (held, &[5, 6], ""),
            (named, &[2, 3], ""),
            (paired, &[], ""),
        ];
        for (src, rows, stays) in all {
            let lines: Vec<String> = src.lines().map(String::from).collect();
            for (verb, act) in acts {
                settle(&view, cx);
                view.update(cx, |o, _| {
                    (o.lines, o.past, o.t) = (lines.clone(), Default::default(), 0.);
                    o.store();
                });
                settle(&view, cx);
                view.update_in(cx, |o, window, cx| {
                    o.many = o.tl.clips.iter().map(|c| c.z).collect();
                    (o.sel, o.note) = (o.many.last().copied(), String::new());
                    act(o, window, cx);
                });
                settle(&view, cx);
                view.update(cx, |o, _| {
                    let (text, said) = (o.lines.join("\n"), format!("{verb} {src}: {:?} {}", o.lines, o.note));
                    let n = if rows.is_empty() { 2 } else { rows.len() };
                    let moved: Vec<&str> = text.split(".shift(").skip(1).map(|s| s.split(')').next().unwrap()).collect();
                    if !stays.is_empty() && !["nudge", "back", "drag"].contains(&verb) {
                        let told = verb == "paste" || o.note.contains(stays);
                        return assert!(o.lines == lines && told, "{said}");
                    }
                    match verb {
                        "delete" | "close" | "cut" if rows.is_empty() => assert!(!text.contains("text("), "{said}"),
                        "delete" | "close" | "cut" => {
                            let kept = (0..lines.len()).filter(|i| !rows.contains(i)).map(|i| lines[i].clone());
                            assert_eq!(o.lines, kept.collect::<Vec<_>>(), "{said}");
                        }
                        "paste" | "duplicate" => assert_eq!(o.lines.len(), lines.len() + n, "{said}"),
                        "back" if o.lines == lines => {
                            return assert!(o.tl.clips.iter().any(|c| c.start == 0.) && o.note.is_empty(), "{said}");
                        }
                        "back" => {
                            let first = o.tl.clips.iter().map(|c| c.start).fold(f64::MAX, f64::min);
                            assert!(first.abs() < 1e-9, "{said}");
                            assert!(moved.len() == n && moved.iter().all(|m| *m == moved[0]), "{said}");
                        }
                        _ => assert!(moved.len() == n && moved.iter().all(|m| *m == moved[0]), "{said}"),
                    }
                    assert_eq!(o.past.len(), 1, "{said}");
                    o.undo();
                    assert_eq!(o.lines, lines, "{said}");
                });
            }
        }
    }

    // a group made in the timeline ends when the Motion or Graph tab opens and when a clip is picked there, and clips
    // pasted there are a group only back in the timeline
    #[gpui::test]
    fn groups_end_in_motion(cx: &mut TestAppContext) {
        let (view, cx) = window(cx, "several-motion", SRC);
        view.update(cx, |o, cx| {
            (o.many, o.sel) = (vec![0, 1], Some(1));
            cx.notify();
        });
        cx.run_until_parked();
        let page = cx.debug_bounds("page-Motion").unwrap().center();
        cx.simulate_mouse_down(page, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_up(page, MouseButton::Left, Modifiers::default());
        view.update(cx, |o, _| {
            assert!(o.motion && o.many.is_empty());
            (o.many, o.sel) = (vec![0, 1], Some(1));
            o.pick(2);
            assert!(o.many.is_empty());
            (o.many, o.sel) = (vec![0, 1], Some(1));
            assert!(o.several().is_empty());
            o.motion = false;
            assert_eq!(o.several().len(), 2);
        });
    }

    // with the playhead resting on the last frame, where End puts it, a paste of one clip or several starts exactly
    // at the end of the timeline, also when the end is not on a whole frame; one frame earlier and in an empty
    // project it starts at the playhead
    #[gpui::test]
    fn pastes_append_at_the_end(cx: &mut TestAppContext) {
        let one = vec![(0., "text(\"b\").for(1)".to_string())];
        let two = vec![one[0].clone(), (1.5, "text(\"c\").for(1)".into())];
        for (len, back, copied, want) in [
            ("2", 0., &one, vec!["  text(\"b\").for(1).at(2),"]),
            ("2", 1., &one, vec!["  text(\"b\").for(1).at(1.93),"]),
            ("23.009", 0., &one, vec!["  text(\"b\").for(1).at(23.009),"]),
            (
                "23.009",
                0.,
                &two,
                vec!["  text(\"b\").for(1).at(23.009),", "  text(\"c\").for(1).at(24.509),"],
            ),
            ("23.009", 1., &one, vec!["  text(\"b\").for(1).at(22.93),"]),
        ] {
            let src = format!("stack(\n  text(\"a\").for({len}),\n)");
            let (view, cx) = window(cx, "several-append", &src);
            view.update(cx, |o, cx| {
                o.seek(o.tl.duration);
                o.seek(o.t - back / 30.);
                o.copied = copied.clone();
                o.lay(cx);
                assert_eq!(o.lines[2..o.lines.len() - 1], want, "{len} {back}");
            });
        }
        let (view, cx) = crate::tests::shown(cx, true, |o, _| o.script = crate::tests::scratch("several-empty").join("edit.js"));
        view.update(cx, |o, cx| {
            o.copied = one.clone();
            o.lay(cx);
            assert_eq!(o.lines, ["text(\"b\").for(1).at(0)"]);
        });
    }

    fn begin<'a>(cx: &'a mut TestAppContext, name: &str, src: &str) -> (Entity<Origami>, &'a mut VisualTestContext) {
        let script = crate::tests::scratch(name).join("edit.js");
        std::fs::write(&script, src).unwrap();
        let (view, cx) = crate::tests::shown(cx, true, |o, cx| o.open(script, cx));
        settle(&view, cx);
        (view, cx)
    }

    fn reset(view: &Entity<Origami>, cx: &mut VisualTestContext, src: &str) {
        settle(view, cx);
        view.update(cx, |o, _| {
            (o.lines, o.past, o.t) = (src.lines().map(String::from).collect(), Default::default(), 0.);
            o.store();
        });
        settle(view, cx);
        view.update(cx, |o, _| (o.sel, o.many, o.unpicked) = (Some(0), vec![], false));
    }

    // right after a paste, a duplicate or an undo, while the timeline is still behind the code, delete, cut, copy,
    // split, duplicate and the nudge keys wait with a note; once it is read they act on the outlined clip
    #[gpui::test]
    fn waits_for_the_read(cx: &mut TestAppContext) {
        let src = "stack(\n  text(\"a\").for(1),\n  text(\"b\").for(1).at(2),\n  text(\"c\").for(1).at(4),\n)";
        let (view, cx) = begin(cx, "several-wait", src);
        let acts: [fn(&mut Origami, &mut Context<Origami>); 6] = [
            |o, cx| o.delete(cx),
            |o, cx| o.copy(true, cx),
            |o, cx| o.copy(false, cx),
            |o, _| o.split(),
            |o, _| o.twin(),
            |o, _| o.shift(1. / 30.),
        ];
        for before in ["paste", "duplicate", "undo"] {
            for act in acts {
                reset(&view, cx, src);
                view.update(cx, |o, cx| match before {
                    "paste" => {
                        o.copy(false, cx);
                        o.t = 2.5;
                        o.lay(cx);
                    }
                    _ => o.twin(),
                });
                if before == "undo" {
                    settle(&view, cx);
                    view.update(cx, |o, _| o.undo());
                }
                view.update(cx, |o, cx| {
                    let was = o.lines.clone();
                    o.t = 2.5;
                    act(o, cx);
                    assert!(
                        o.lines == was && o.note.contains("again in a moment"),
                        "{before}: {:?} {}",
                        o.lines,
                        o.note
                    );
                });
            }
        }
        settle(&view, cx);
        view.update(cx, |o, _| {
            o.twin();
            assert_eq!(o.lines[1..3], ["  text(\"a\").for(1),", "  text(\"a\").for(1).at(1),"]);
        });
    }

    // deleting a merged group selected with its contents leaves nothing selected, and duplicating or pasting one
    // together with another clip selects every clip of the copies, with a whole copy as the main clip
    #[gpui::test]
    fn merged_groups_stay_whole(cx: &mut TestAppContext) {
        let src = "const g = stack(\n  text(\"x\").for(2),\n  text(\"y\").for(2).at(1),\n).merge()\nstack(\n  \
                   text(\"t\").for(1).at(4),\n  g.at(1),\n)";
        let (view, cx) = begin(cx, "several-merged", src);
        let lines: Vec<String> = src.lines().map(String::from).collect();
        view.update(cx, |o, cx| {
            o.many = o.tl.clips.iter().filter(|c| c.label != "t").map(|c| c.z).collect();
            o.sel = o.many.last().copied();
            o.delete(cx);
            assert_eq!((o.sel, o.lines.len()), (None, lines.len() - 1), "{:?}", o.lines);
        });
        settle(&view, cx);
        view.update(cx, |o, cx| {
            let was = o.lines.clone();
            o.delete(cx);
            assert_eq!(o.lines, was);
        });
        for paste in [false, true] {
            reset(&view, cx, src);
            let count = view.update(cx, |o, cx| {
                o.many = o.tl.clips.iter().map(|c| c.z).collect();
                o.sel = o.many.last().copied();
                match paste {
                    true => {
                        o.copy(false, cx);
                        o.lay(cx);
                    }
                    false => o.twin(),
                }
                o.tl.clips.len() as u32
            });
            settle(&view, cx);
            view.update(cx, |o, _| {
                let picked: Vec<u32> = o.several().iter().map(|c| c.z).collect();
                let whole: Vec<u32> = o.team().iter().map(|c| c.z).collect();
                assert_eq!(picked, (count..2 * count).collect::<Vec<_>>(), "{paste}");
                assert_eq!((whole.len(), o.sel), (2, whole.last().copied()), "{paste}");
            });
        }
    }

    // delete, cut, copy, paste, duplicate and a drag change every selected clip in one undo step and keep the time
    // between them, and when one of them cannot be changed none is and the note names it
    #[gpui::test]
    fn edits_several(cx: &mut TestAppContext) {
        let (view, cx) = window(cx, "several-edit", SRC);
        let lines: Vec<String> = SRC.lines().map(String::from).collect();
        let undo = |cx: &mut VisualTestContext| {
            view.update(cx, |o, _| {
                assert_eq!(o.past.len(), 1, "{:?}", o.lines);
                o.undo();
                assert_eq!(o.lines, lines);
            })
        };
        let gone = SRC.replace("text(\"a\").for(2), ", "").replace("  text(\"c\").for(1).at(6),\n", "");
        for cut in [false, true] {
            pick(&view, cx, &[0., 6.]);
            view.update(cx, |o, cx| if cut { o.copy(true, cx) } else { o.delete(cx) });
            assert_eq!(view.update(cx, |o, _| o.lines.join("\n")), gone);
            undo(cx);
        }
        let held = vec![(0., "text(\"a\").for(2)".to_string()), (6., "text(\"c\").for(1).at(6)".into())];
        assert_eq!(view.update(cx, |o, _| o.copied.clone()), held);
        pick(&view, cx, &[0.]);
        view.update(cx, |o, cx| {
            o.t = 1.;
            o.lay(cx);
            let at = o.lines.len() - 3;
            assert_eq!(o.lines[at..at + 2], ["  text(\"a\").for(2).at(1),", "  text(\"c\").for(1).at(7),"]);
            assert_eq!((o.many.clone(), o.sel, o.note.as_str()), (vec![6, 7], Some(7), "pasted 2 clips"));
        });
        undo(cx);
        pick(&view, cx, &[2., 6.]);
        view.update(cx, |o, _| {
            o.twin();
            let at = o.lines.len() - 3;
            assert_eq!(o.lines[at..at + 2], ["  text(\"b\").for(2).at(7),", "  text(\"c\").for(1).at(11),"]);
        });
        undo(cx);
        pick(&view, cx, &[6., 8.]);
        view.update_in(cx, |o, window, _| {
            let c = o.tl.clips.iter().find(|c| c.start == 6.).unwrap().clone();
            let x = px(o.lead() + (6.5 / o.per_px(window)) as f32);
            o.grab(&c, x, window);
            o.drag_to(x + px((1. / o.per_px(window)) as f32), window);
            let by = o.drag.as_ref().unwrap().3;
            let starts: Vec<f64> = o.ahead().clips.iter().map(|c| c.start).collect();
            assert!(by > 0.5 && starts[2..4] == [6. + by, 8. + by], "{by} {starts:?}");
            o.release();
            assert!(o.lines[3].contains(".shift(") && o.lines[4].contains(".shift("), "{:?}", o.lines);
        });
        undo(cx);
        pick(&view, cx, &[6., 10.]);
        view.update_in(cx, |o, window, cx| {
            let c = o.tl.clips.iter().find(|c| c.start == 6.).unwrap().clone();
            let x = px(o.lead() + (6.5 / o.per_px(window)) as f32);
            o.grab(&c, x, window);
            o.drag_to(x + px((1. / o.per_px(window)) as f32), window);
            o.release();
            assert!(o.note.contains("d") && o.note.ends_with("nothing moved"), "{}", o.note);
            for verb in ["delete", "copy", "twin"] {
                match verb {
                    "delete" => o.delete(cx),
                    "copy" => o.copy(false, cx),
                    _ => o.twin(),
                }
                assert!(o.note.contains("holds more than"), "{verb}: {}", o.note);
            }
            assert_eq!((&o.lines, o.past.len()), (&lines, 0));
        });
    }

    // cmd+a selects every clip and keeps the clicked one, or the one under the playhead, as the main one; one delete then
    // takes them all in one step, in the order the keys were pressed; in the code, the search line and the command line it
    // is not for the clips, and the Motion tab keeps its clip
    #[gpui::test]
    fn select_all_takes_every_clip(cx: &mut TestAppContext) {
        let (view, cx) = window(cx, "several-all", SRC);
        settle(&view, cx);
        view.update_in(cx, |o, window, _| window.focus(&o.focus));
        let picked = |cx: &mut VisualTestContext| {
            view.update(cx, |o, _| {
                let mut all = o.many.clone();
                all.sort();
                (o.sel, all.len(), o.several().len(), o.unpicked)
            })
        };
        let count = view.update(cx, |o, _| o.tl.clips.len());
        view.update(cx, |o, _| (o.t, o.sel) = (2.5, Some(0)));
        cx.simulate_keystrokes("cmd-a");
        assert_eq!(picked(cx), (Some(0), count, count, false));
        cx.simulate_keystrokes("right");
        assert_eq!(picked(cx), (Some(0), count, count, false));
        cx.simulate_keystrokes("escape");
        assert_eq!(picked(cx), (None, 0, 0, true));
        cx.simulate_keystrokes("cmd-a");
        assert_eq!(picked(cx).0, Some(1));
        for field in ["code", "search", "command", "motion"] {
            view.update(cx, |o, _| {
                (o.sel, o.many) = (Some(0), vec![]);
                match field {
                    "code" => o.cursor = Some((0, 3)),
                    "search" => (o.finding, o.away) = (Some("t".into()), false),
                    "command" => o.mode = crate::Mode::Command("2".into()),
                    _ => o.motion = true,
                }
            });
            cx.simulate_keystrokes("cmd-a");
            assert_eq!(picked(cx), (Some(0), 0, 0, false), "{field}");
            view.update(cx, |o, _| {
                assert_eq!(o.anchor.is_some(), field == "code");
                (o.cursor, o.anchor, o.finding, o.mode, o.motion) = (None, None, None, crate::Mode::Normal, false);
            });
        }
        let src = "stack(\n  cat(text(\"a\").for(2), text(\"b\").for(2)),\n  text(\"c\").for(1).at(6),\n)";
        view.update(cx, |o, _| {
            (o.lines, o.past, o.sel) = (src.lines().map(String::from).collect(), Default::default(), None);
            o.store();
        });
        settle(&view, cx);
        view.update(cx, |o, _| o.sel = Some(2));
        cx.simulate_keystrokes("cmd-d cmd-a backspace");
        for _ in 0..8 {
            settle(&view, cx);
        }
        view.update(cx, |o, _| {
            assert!(o.tl.clips.is_empty() && o.past.len() == 2, "{:?} {}", o.lines, o.note);
        });
    }
}
