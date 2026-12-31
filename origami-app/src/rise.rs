use crate::{
    Origami,
    clip::between,
    mouse::Grab,
    ripple::kin,
    site::{args, blank, lists, word},
    tracks::{clash, footage, pictured},
};
use gpui::Context;
use origami_engine::footprint;
use origami_lang::{Clip, Timeline, peek};
use std::{
    mem,
    path::{Path, PathBuf},
    sync::Arc,
};

fn moved(text: &str, code: &[u8], args: &[(usize, usize)], from: usize, to: usize) -> String {
    let first = from.min(to);
    let args = &args[first..=from.max(to)];
    let row = |(a, b): &(usize, usize)| {
        let head = text[..*a].rfind('\n').map_or(0, |i| i + 1);
        let tail = text[*b..].find('\n').map_or(text.len(), |i| b + i);
        let rest = code[*b..tail].trim_ascii();
        (text[head..*a].trim().is_empty() && (rest.is_empty() || rest == b",")).then_some((head, tail, rest.is_empty()))
    };
    let rows: Option<Vec<(usize, usize, bool)>> = args.iter().map(row).collect();
    let cuts: Vec<(usize, usize)> = match &rows {
        Some(rows) => rows.iter().map(|r| (r.0, r.1)).collect(),
        None => args.to_vec(),
    };
    let part = |n: usize| {
        let mut part = text[cuts[n].0..cuts[n].1].to_string();
        if rows.as_ref().is_some_and(|r| r[n].2) {
            part.insert(args[n].1 - cuts[n].0, ',');
        }
        part
    };
    let mut parts: Vec<String> = (0..cuts.len()).map(part).collect();
    match from < to {
        true => parts.rotate_left(1),
        false => parts.rotate_right(1),
    }
    let mut out = text[..cuts[0].0].to_string();
    for (n, part) in parts.iter().enumerate() {
        out += part;
        out += &text[cuts[n].1..cuts.get(n + 1).map_or(text.len(), |c| c.0)];
    }
    out
}

type Plan = Option<(usize, usize, usize, Option<Vec<usize>>)>;

const TAG: u32 = 1 << 20;

fn marked(text: &str, args: &[(usize, usize)], ids: &[usize]) -> String {
    let mut out = text.to_string();
    for ((a, b), id) in args.iter().zip(ids).rev() {
        let id = TAG as usize + id;
        let mark = format!("(function m(d) {{ d.col = {id}; (d.kids || []).forEach(c => m(c.$)); if (d.matte) m(d.matte[0]) }})(c.$)");
        out.insert_str(*b, &format!("].flat().map(c => ({mark}, c))"));
        out.insert_str(*a, "...[");
    }
    out
}

fn paired(old: &[Option<usize>], new: &[Option<usize>]) -> Option<Vec<usize>> {
    let sorted = |ids: &[Option<usize>]| {
        let mut order: Vec<usize> = (0..ids.len()).collect();
        order.sort_by_key(|n| ids[*n]);
        order
    };
    let (from, to) = (sorted(old), sorted(new));
    let same = from.len() == to.len() && from.iter().zip(&to).all(|(a, b)| old[*a] == new[*b]);
    let mut at = vec![0; old.len()];
    from.iter().zip(&to).for_each(|(a, b)| at[*a] = *b);
    same.then_some(at)
}

fn stacks(code: &[u8]) -> impl Iterator<Item = (usize, usize)> + '_ {
    lists(code).into_iter().rev().filter(move |l| word(code, l.0).ends_with(b"stack"))
}

fn restack(script: &Path, text: &str, clips: &[Clip], i: usize, under: &[usize], above: &[usize]) -> Result<Plan, String> {
    let (code, name) = (blank(text), clips[i].name());
    let read = |src: &str| {
        let tl = peek(script, src, footprint).ok()?;
        Some(
            tl.clips
                .iter()
                .map(|c| c.col.checked_sub(TAG).map(|n| n as usize))
                .collect::<Vec<_>>(),
        )
    };
    let own = kin(clips, clips[i].z);
    for (nth, list) in stacks(&code).enumerate() {
        let args = args(&code, list);
        let mut order: Vec<usize> = (0..args.len()).collect();
        let Some(arg) = read(&marked(text, &args, &order)) else {
            continue;
        };
        if arg.len() != clips.len() {
            return Err("the timeline is still behind the code, no track changed: save it and try again".into());
        }
        let Some(k) = arg[i] else { continue };
        if (0..arg.len()).any(|n| arg[n] == Some(k) && !own.contains(&clips[n].z)) {
            return Err(format!(
                "{name} comes into its stack( ) together with other clips, so no track changed: give it a place of its own"
            ));
        }
        let place = |n: &usize| arg[*n].ok_or(format!("the clips around {name} are outside its stack( ), so no track changed"));
        let under = under.iter().map(place).collect::<Result<Vec<usize>, _>>()?;
        let above = above.iter().map(place).collect::<Result<Vec<usize>, _>>()?;
        let low = under.into_iter().filter(|j| *j != k).max();
        let high = above.into_iter().filter(|j| *j != k).min();
        let to = match (low, high) {
            (Some(low), Some(high)) if low >= high => {
                return Err(format!(
                    "the stack( ) has no place that puts {name} on that track, so no track changed"
                ));
            }
            (Some(low), _) if k < low => low,
            (_, Some(high)) if k > high => high,
            _ => return Ok(None),
        };
        let span = &args[k.min(to)..=k.max(to)];
        if span.iter().any(|(a, _)| text[*a..].starts_with("dissolve(")) {
            return Err(format!("{name} would cross a dissolve( ), so no track changed"));
        }
        let item = order.remove(k);
        order.insert(to, item);
        let next = moved(text, &code, &args, k, to);
        let code = blank(&next);
        let list = stacks(&code).nth(nth).map(|list| crate::site::args(&code, list));
        let now = list
            .filter(|l| l.len() == order.len())
            .and_then(|l| read(&marked(&next, &l, &order)));
        return Ok(Some((nth, k, to, now.and_then(|now| paired(&arg, &now)))));
    }
    Err(format!(
        "{name} is not in a stack( ), and only the order in a stack( ) says which track is on top"
    ))
}

fn items(lines: &[String], nth: usize) -> Option<(usize, Vec<String>)> {
    let text = lines.join("\n");
    let code = blank(&text);
    let all: Vec<(usize, usize)> = stacks(&code).collect();
    let items = args(&code, *all.get(nth)?).iter().map(|(a, b)| text[*a..*b].to_string()).collect();
    Some((all.len(), items))
}

fn turned(lines: &[String], nth: usize, from: usize, to: usize) -> Option<Vec<String>> {
    let text = lines.join("\n");
    let code = blank(&text);
    let args = args(&code, stacks(&code).nth(nth)?);
    Some(moved(&text, &code, &args, from, to).split('\n').map(String::from).collect())
}

fn reason(x: &Clip, other: Option<&Clip>, up: bool) -> String {
    match other {
        _ if !pictured(x) => "sounds take the lowest free track".into(),
        Some(o) if !footage(x) && !footage(o) => "titles and shapes take the lowest free track among themselves".into(),
        Some(o) if !up => format!("{0} is there at that time, drag {0} up to put it on top", o.name()),
        Some(o) => format!("{} is there at that time, drag it further up", o.name()),
        _ if up => "a higher track needs a clip under it at that time".into(),
        _ => "there is no lower track for it".into(),
    }
}

pub struct Lift {
    i: usize,
    under: Vec<usize>,
    above: Vec<usize>,
    tl: Arc<Timeline>,
    script: PathBuf,
    base: Vec<String>,
    lines: Vec<String>,
    steps: usize,
    ends: [Clip; 2],
    sent: bool,
    off: bool,
    plan: Option<Result<Plan, String>>,
    pressed: Option<Vec<String>>,
    edits: Vec<[Vec<String>; 2]>,
}

impl Origami {
    pub fn rise(&mut self) -> Option<u32> {
        let Some((Grab::Move, c, ..)) = &self.drag else { return None };
        let (tl, fps, was) = (self.ahead(), self.fps(), between(c));
        let goal = self.tracks.aimed_at()?;
        let i = tl.clips.iter().position(|o| o.z == was.z)?;
        let (on, x) = (self.tracks.on(&tl.clips, fps), &tl.clips[i]);
        let meets = |j: &usize| {
            let o = &tl.clips[*j];
            *j != i && o.video && (footage(x) || footage(o)) && clash([o.start, o.end], [x.start, x.end], 1. / fps - 1e-6)
        };
        let met: Vec<usize> = (0..tl.clips.len()).filter(|j| x.video && meets(j)).collect();
        let under: Vec<usize> = met.iter().copied().filter(|j| on[*j] < on[i]).collect();
        let above: Vec<usize> = met.iter().copied().filter(|j| on[*j] > on[i]).collect();
        if self.risen.is_some() {
            self.note = format!(
                "the track change before this one is still being written, so {} kept its track: drag it again",
                x.name()
            );
            self.tracks.aim(None);
            return None;
        }
        if under.iter().any(|j| *j > i) || above.iter().any(|j| *j < i) {
            if self.locked() {
                self.tracks.aim(None);
                return None;
            }
            let steps = self.past.len() + (self.lines != self.base) as usize;
            let (base, lines, ends) = (self.base.clone(), self.lines.clone(), [was.clone(), between(x)]);
            let (tl, script) = (self.tl.clone(), self.script.clone());
            self.risen = Some(Lift {
                i,
                under,
                above,
                tl,
                script,
                base,
                lines,
                steps,
                ends,
                sent: false,
                off: false,
                plan: None,
                pressed: None,
                edits: vec![],
            });
            self.checks += 1;
        } else if self.hop.is_some_and(|hop| hop.2 == on[i]) {
            let shares = |o: &&Clip| o.z != x.z && o.dissolves.iter().any(|v| x.dissolves.iter().any(|w| w.5 == v.5));
            let there = |j: &usize| on[*j] == goal && *j != i && pictured(&tl.clips[*j]) == pictured(x);
            let clear = |o: &Clip| !clash([o.start, o.end], [x.start, x.end], 1. / fps - 1e-6);
            let other = (0..on.len()).filter(there).map(|j| &tl.clips[j]).find(|o| !clear(o));
            self.note = match tl.clips.iter().find(shares) {
                Some(o) => format!(
                    "{} and {} share a dissolve( ), which takes two tracks, so no track changed",
                    x.name(),
                    o.name()
                ),
                None => format!("{} kept its track: {}", x.name(), reason(x, other, goal > on[i])),
            };
        }
        self.tracks.hold();
        Some(was.z)
    }

    pub fn reseat(&mut self, cx: &mut Context<Self>) {
        let Some(lift) = self.risen.as_mut().filter(|l| !l.sent) else {
            return;
        };
        lift.sent = true;
        let (script, text, tl, i) = (lift.script.clone(), lift.lines.join("\n"), lift.tl.clone(), lift.i);
        let (under, above) = (mem::take(&mut lift.under), mem::take(&mut lift.above));
        let work = async move { restack(&script, &text, &tl.clips, i, &under, &above) };
        Self::job(cx, work, |this, made, cx| {
            if let Some(lift) = &mut this.risen {
                lift.plan = Some(made);
            }
            this.retrack(cx);
        });
    }

    pub fn pinned(&mut self) {
        if let Some(lift) = &mut self.risen {
            lift.pressed = Some(self.lines.clone());
        }
    }

    pub fn retrack(&mut self, cx: &mut Context<Self>) {
        if let Some(lift) = self.risen.as_mut().filter(|_| !self.down)
            && let Some(was) = lift.pressed.take()
        {
            lift.edits.push([was, self.lines.clone()]);
        }
        if !self.down && self.risen.as_ref().is_some_and(|l| l.plan.is_some()) {
            self.restacked();
            cx.notify();
        }
    }

    fn restacked(&mut self) {
        let Some(lift) = self.risen.take() else { return };
        self.checks -= 1;
        let (nth, from, to, at) = match lift.plan {
            Some(Ok(Some(plan))) if !lift.off && lift.script == self.script && !self.locked() => plan,
            Some(Ok(None)) if !lift.off => return,
            Some(Err(why)) if !lift.off => {
                self.note = why;
                return self.tracks.free();
            }
            _ => return self.tracks.free(),
        };
        let since = self.past.len().saturating_sub(lift.steps);
        let mut old: Vec<Vec<String>> = (0..since).filter_map(|_| self.past.pop()).collect();
        old.reverse();
        let whole = self.past.len() == lift.steps;
        let (first, edits) = (
            items(&lift.lines, nth),
            lift.edits.iter().filter_map(|[a, b]| items(a, nth).zip(items(b, nth))),
        );
        let made: Vec<(usize, String)> = edits
            .flat_map(|(a, b)| b.1.into_iter().enumerate().filter(move |(n, item)| a.1.get(*n) != Some(item)))
            .collect();
        let kept = |lines: &Vec<String>| {
            let ((stacks, was), (count, now)) = first.clone().zip(items(lines, nth))?;
            let known = |(n, item): (usize, &String)| was[n] == *item || made.contains(&(n, item.clone()));
            (stacks == count && was.len() == now.len() && now.iter().enumerate().all(known)).then(|| turned(lines, nth, from, to))?
        };
        let new: Option<Vec<Vec<String>>> = old.iter().chain([&self.lines]).map(kept).collect();
        let Some(mut new) = new.filter(|_| whole) else {
            old.into_iter().for_each(|l| self.past.push(l));
            self.note = format!(
                "the script changed before the new track of {} was written, so it kept its track",
                lift.ends[0].name()
            );
            return self.tracks.free();
        };
        let now = |z: u32| at.as_ref().and_then(|at| at.get(z as usize)).map(|n| *n as u32);
        self.sel = self.sel.and_then(now);
        self.many = self.many.iter().map(|z| now(*z)).collect::<Option<_>>().unwrap_or_default();
        let [was, held] = lift.ends;
        if let Some(z) = now(held.z) {
            self.cuts
                .push(([(lift.base.clone(), was), (new[0].clone(), Clip { z, ..held })], false));
        }
        if lift.base == lift.lines {
            self.log(lift.base);
        }
        self.lines = new.pop().unwrap_or_default();
        new.into_iter().for_each(|l| self.past.push(l));
        self.future.clear();
        self.ours = Some(self.ours != Some(false));
        self.store();
    }

    pub fn unrise(&mut self) {
        let steps = self.past.len();
        let Some(lift) = self.risen.as_mut().filter(|l| !l.off && l.steps == steps && l.lines == self.lines) else {
            return;
        };
        lift.off = true;
        let back = lift.base != lift.lines;
        self.tracks.free();
        if back {
            self.unwind();
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::{Origami, tests, tracks::Tracks, view::RULER};
    use gpui::{Entity, Modifiers, MouseButton, Pixels, Point, TestAppContext, VisualTestContext, point, px, size};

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

    fn ends(view: &Entity<Origami>, cx: &mut VisualTestContext, z: u32, secs: f64, up: f32) -> [Point<Pixels>; 2] {
        let (x, y, by, high) = view.update_in(cx, |o, window, _| {
            let (c, per) = (&o.tl.clips[z as usize], o.per_px(window));
            let top = f32::from(window.viewport_size().height) - 28. - o.dock + RULER - o.climb.0;
            let rung = o.rungs.iter().find(|r| r.0 == z).unwrap();
            let x = o.lead() + (((c.start + c.end) / 2. - o.pan) / per) as f32;
            (x, top + (rung.1 + rung.2) / 2., (secs / per) as f32, rung.2 - rung.1)
        });
        [point(px(x), px(y)), point(px(x + by), px(y - up * high))]
    }

    fn drag(view: &Entity<Origami>, cx: &mut VisualTestContext, z: u32, secs: f64, up: f32) {
        let [from, to] = ends(view, cx, z, secs, up);
        cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
        tests::settle(view, cx);
        cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
        (0..3).for_each(|_| tests::settle(view, cx));
    }

    fn second(view: &Entity<Origami>, cx: &mut VisualTestContext) -> (f64, usize) {
        (0..3).for_each(|_| tests::settle(view, cx));
        view.update(cx, |o, _| (o.tl.clips[1].start, o.tracks.on(&o.tl.clips, 30.)[1]))
    }

    fn state(view: &Entity<Origami>, cx: &mut VisualTestContext) -> (String, Vec<(f64, usize)>, usize) {
        view.update(cx, |o, _| {
            let on = o.tracks.on(&o.tl.clips, 30.);
            let seen = |on: &[usize]| o.tl.clips.iter().filter(|c| c.video).map(|c| on[c.z as usize]).collect::<Vec<_>>();
            assert_eq!(seen(&on), seen(&Tracks::default().on(&o.tl.clips, 30.)), "{}", o.lines.join("\n"));
            let linked: Vec<_> = crate::tracks::bars(&o.tl.clips)
                .into_iter()
                .map(|i| o.tl.clips[i].clone())
                .collect();
            let lanes = o.tracks.lay(&o.tl.clips, &linked, [].iter(), 30.);
            assert!(lanes.iter().flatten().all(|l| !l.is_empty()), "{}", o.lines.join("\n"));
            let seats = o.tl.clips.iter().map(|c| (c.start, on[c.z as usize])).collect();
            (o.lines.join("\n"), seats, o.past.len())
        })
    }

    // a video dragged up past the one over it lands on top of it: the script swaps the two, the tracks are the ones
    // a reload gives, no track is left empty, and one undo puts everything back. While it is held it shows on the
    // track it will land on, and Escape puts it back. The two videos' sounds trade places with them, and the
    // voice-over stays where it was. The video that is now underneath comes down to the first track, as it would when
    // the project is opened again, though a title elsewhere on that track keeps the track from closing up
    #[gpui::test]
    fn videos_change_track(cx: &mut TestAppContext) {
        let src = "stack(\n  video('a.mp4'),\n  video('a.mp4').at(1).opacity(0.5),\n  sound('voice.wav'),\n  text('end').for(1).at(9)\n)";
        let (view, cx) = open(cx, "rise-swap", src);
        let was = state(&view, cx);
        assert_eq!(was.1, [(0., 0), (1., 1), (0., 2), (9., 0)]);
        drag(&view, cx, 0, 0., 1.);
        let now = state(&view, cx);
        assert_eq!(
            now.0,
            "stack(\n  video('a.mp4').at(1).opacity(0.5),\n  video('a.mp4'),\n  sound('voice.wav'),\n  text('end').for(1).at(9)\n)"
        );
        assert_eq!((&now.1[..], now.2), (&[(1., 0), (0., 1), (0., 2), (9., 0)][..], was.2 + 1));
        view.update(cx, |o, _| {
            let linked: Vec<_> = crate::tracks::bars(&o.tl.clips)
                .into_iter()
                .map(|i| o.tl.clips[i].clone())
                .collect();
            let [_, sounds] = o.tracks.lay(&o.tl.clips, &linked, [].iter(), 30.);
            let heard: Vec<(&str, f64)> = sounds.iter().map(|l| (&*l[0].0.label, l[0].0.start)).collect();
            assert_eq!(heard, [("a", 1.), ("a", 0.), ("voice", 0.)]);
        });
        view.update(cx, |o, _| o.undo());
        tests::settle(&view, cx);
        assert_eq!(state(&view, cx).0, src);
        assert_eq!(state(&view, cx).1, was.1);
        let [from, to] = ends(&view, cx, 0, 0., 1.);
        cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
        let held = view.update(cx, |o, _| o.tracks.on(&o.ahead().clips, 30.));
        assert_eq!(held[..2], [1, 0]);
        view.update_in(cx, |o, window, _| window.focus(&o.focus));
        cx.simulate_keystrokes("escape");
        cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
        tests::settle(&view, cx);
        assert_eq!(state(&view, cx), was);
    }

    // a video brought down to the lower track stays there when the space before it is closed, also when it once lay at that very
    // time on the upper one; undo and redo give each step the track it had
    #[gpui::test]
    fn closing_a_gap_keeps_the_track(cx: &mut TestAppContext) {
        let src = "stack(\n  video('a.mp4'),\n  video('a.mp4').at(1),\n  sound('voice.wav').at(5),\n)";
        let (view, cx) = open(cx, "rise-gap", src);
        let now = |cx: &mut VisualTestContext| {
            (0..3).for_each(|_| tests::settle(&view, cx));
            view.update(cx, |o, _| {
                (o.tl.clips[1].start, o.tracks.on(&o.tl.clips, 30.)[..2].to_vec(), o.note.clone())
            })
        };
        let on = |t: f64, lane: usize| (t, vec![0, lane], String::new());
        drag(&view, cx, 1, 1., 0.);
        assert_eq!(now(cx), on(2., 1));
        drag(&view, cx, 1, 2., -1.);
        assert_eq!(now(cx), on(4., 0));
        view.update(cx, |o, _| o.undo());
        assert_eq!(now(cx), on(2., 1));
        view.update(cx, |o, _| o.redo());
        assert_eq!(now(cx), on(4., 0));
        view.update(cx, |o, cx| {
            (o.sel, o.unpicked) = (None, true);
            o.pick_gap(false, 0, 3.);
            o.delete(cx);
        });
        assert_eq!(now(cx), on(2., 0));
        for _ in 0..2 {
            for want in [on(4., 0), on(2., 1), on(1., 1)] {
                view.update(cx, |o, _| o.undo());
                assert_eq!(now(cx), want);
            }
            for want in [on(2., 1), on(4., 0), on(2., 0)] {
                view.update(cx, |o, _| o.redo());
                assert_eq!(now(cx), want);
            }
        }
    }

    // code typed right after an edit, before the script is read again, leaves every undo step the track it had
    #[gpui::test]
    fn typing_after_an_edit_keeps_the_tracks(cx: &mut TestAppContext) {
        let src = "stack(\n  video('a.mp4'),\n  video('a.mp4').at(1),\n  sound('voice.wav').at(5),\n)";
        let (view, cx) = open(cx, "rise-typed", src);
        drag(&view, cx, 1, 1., 0.);
        drag(&view, cx, 1, 2., -1.);
        view.update(cx, |o, cx| {
            (o.sel, o.unpicked) = (None, true);
            o.pick_gap(false, 0, 3.);
            o.delete(cx);
        });
        assert_eq!(second(&view, cx), (2., 0));
        view.update(cx, |o, _| {
            o.change(|o| o.lines.insert(1, String::new()));
            o.draft(|o| o.lines[1].push(' '));
        });
        assert_eq!(second(&view, cx), (2., 0));
        view.update(cx, |o, _| o.store());
        assert_eq!(second(&view, cx), (2., 0));
        for want in [(2., 0), (2., 0), (4., 0), (2., 1)] {
            view.update(cx, |o, _| o.undo());
            assert_eq!(second(&view, cx), want);
        }
    }

    // an edit made after an undo, with code typed right behind it, keeps its own track and not the one of the step it replaced
    #[gpui::test]
    fn a_replaced_step_is_forgotten(cx: &mut TestAppContext) {
        let src = "stack(\n  video('a.mp4'),\n  video('a.mp4').at(1),\n  sound('voice.wav').at(5),\n)";
        let (view, cx) = open(cx, "rise-replaced", src);
        drag(&view, cx, 1, 3., 0.);
        assert_eq!(second(&view, cx), (4., 1));
        view.update(cx, |o, _| o.undo());
        assert_eq!(second(&view, cx), (1., 1));
        let [from, to] = ends(&view, cx, 1, 3., -1.);
        cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
        tests::settle(&view, cx);
        cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
        view.update(cx, |o, _| o.draft(|o| o.lines[0].push(' ')));
        assert_eq!(second(&view, cx), (4., 0));
        view.update(cx, |o, _| o.store());
        assert_eq!(second(&view, cx), (4., 0));
        view.update(cx, |o, _| o.undo());
        assert_eq!(second(&view, cx), (4., 0));
    }

    // dragged by hand along the lower track to where it once lay on the upper one, a video stays on the lower track, while it is
    // held and afterwards
    #[gpui::test]
    fn a_drag_along_a_track_stays_on_it(cx: &mut TestAppContext) {
        let src = "stack(\n  video('a.mp4'),\n  video('a.mp4').at(1),\n  sound('voice.wav').at(5),\n)";
        let (view, cx) = open(cx, "rise-along", src);
        for (secs, up) in [(1., 0.), (2., -1.)] {
            drag(&view, cx, 1, secs, up);
        }
        view.update(cx, |o, _| o.tracks.own = None);
        let [from, to] = ends(&view, cx, 1, -2., 0.);
        cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
        let held = view.update(cx, |o, _| (o.ahead().clips[1].start, o.tracks.on(&o.ahead().clips, 30.)[1]));
        assert_eq!(held, (2., 0));
        cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
        (0..3).for_each(|_| tests::settle(&view, cx));
        let left = view.update(cx, |o, _| (o.tl.clips[1].start, o.tracks.on(&o.tl.clips, 30.)[1]));
        assert_eq!(left, (2., 0));
    }

    // a video left on an upper track comes down when it is dropped on a free stretch of the lower one, in the same
    // drag that moves it in time, while a drag along its own track leaves it up there
    #[gpui::test]
    fn videos_come_down(cx: &mut TestAppContext) {
        let src = "stack(\n  video('a.mp4'),\n  video('a.mp4').at(1),\n  text('end').for(1).at(9),\n)";
        let (view, cx) = open(cx, "rise-down", src);
        drag(&view, cx, 1, 3., 0.);
        let along = view.update(cx, |o, _| (o.tl.clips[1].start, o.tracks.on(&o.tl.clips, 30.)));
        assert_eq!(along, (4., vec![0, 1, 0]));
        view.update(cx, |o, _| o.undo());
        tests::settle(&view, cx);
        let was = state(&view, cx);
        drag(&view, cx, 1, 3., -1.);
        let now = state(&view, cx);
        assert!(
            now.0.starts_with("stack(\n  video('a.mp4'),\n  video('a.mp4').at(1).shift(3"),
            "{}",
            now.0
        );
        assert_eq!((now.1[1].1, now.2), (0, was.2 + 1));
    }

    // a dissolve takes two tracks, so either of its clips dragged to another track keeps its own and the status bar says why,
    // also when the same drag moves the clip in time
    #[gpui::test]
    fn dissolved_clips_say_why_they_stay(cx: &mut TestAppContext) {
        let src = "cat(\n  video('a.mp4').trim(0, 1.5),\n  dissolve(0.5),\n  video('a.mp4').trim(0.5, 2),\n)";
        let (view, cx) = open(cx, "rise-dissolved", src);
        let was = view.update(cx, |o, _| o.tracks.on(&o.tl.clips, 30.));
        assert_eq!(was, [0, 1]);
        for (z, secs, up) in [(1, 0., -1.), (0, 0., 1.), (1, 0.1, -1.)] {
            drag(&view, cx, z, secs, up);
            view.update(cx, |o, _| {
                assert_eq!(o.tracks.on(&o.tl.clips, 30.), was);
                assert_eq!(o.note, "a and a share a dissolve( ), which takes two tracks, so no track changed");
                assert_eq!(o.lines.join("\n") == src, secs == 0.);
                o.note.clear();
            });
        }
    }

    // a drag to another track and a dissolve leave a script that reads, with every clip in it, when its lines are indented,
    // have comments behind them or hold several statements; one that cannot be done says why
    #[gpui::test]
    fn any_layout_reads_after_a_drag_or_dissolve(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "rise-any", "stack()");
        let path = view.update(cx, |o, _| o.script.clone());
        for made in [
            "const a = video('a.mp4')\n  const b = video('a.mp4').at(T)\n    ",
            "const a = video('a.mp4'); const b = video('a.mp4').at(T); ",
        ] {
            for shown in [
                "stack(a, b)",
                "stack(a, b,); // end",
                "stack(a, /* two */ b)",
                "stack(\n  a, // one\n  b // two\n)",
                "stack(\n  a // one\n  , b)",
                "stack(\n      a,\n      b /* two */)",
                "stack(\n  a,\n  // about b\n  b,\n)\nfunction late() {}",
                "stack(a, // one\n  b // two\n)",
                "stack(\n  /* one */ a,\n  b,\n  /* old\n  c */)",
            ] {
                for (mix, at) in [(false, "1"), (true, "2")] {
                    let src = (made.to_string() + shown).replace('T', at);
                    std::fs::write(&path, &src).unwrap();
                    view.update(cx, |o, cx| o.open(path.clone(), cx));
                    (0..3).for_each(|_| tests::settle(&view, cx));
                    match mix {
                        true => {
                            view.update(cx, |o, cx| {
                                o.sel = Some(0);
                                o.mix(cx)
                            });
                            (0..3).for_each(|_| tests::settle(&view, cx));
                        }
                        false => drag(&view, cx, 0, 0., 1.),
                    }
                    view.update(cx, |o, _| {
                        let now = o.lines.join("\n");
                        assert_eq!((o.tl.clips.len(), o.err.as_str()), (2, ""), "{src}\n--\n{now}");
                        assert!(now != src || !o.note.is_empty(), "{src}");
                        let mixed = o.tl.clips.iter().any(|c| !c.dissolves.is_empty());
                        assert_eq!(mixed, mix && now != src, "{}\n{now}", o.note);
                    });
                }
            }
        }
    }

    // a video dragged over a title covers it and shows above it in the timeline, and a title dragged over a video goes
    // back on top. A drag that cannot change the track leaves the script alone and says why
    #[gpui::test]
    fn titles_change_track(cx: &mut TestAppContext) {
        let src = "stack(\n  video('a.mp4'),\n  text('hi').for(1),\n)";
        let (view, cx) = open(cx, "rise-title", src);
        let was = state(&view, cx);
        for (z, up, why) in [
            (1, 1., "hi kept its track: a higher track needs a clip under it"),
            (1, -1., "hi kept its track: a is there at that time, drag a up"),
            (0, -1., "a kept its track: there is no lower track"),
        ] {
            drag(&view, cx, z, 0., up);
            assert_eq!(state(&view, cx), was);
            view.update(cx, |o, _| assert!(o.note.starts_with(why), "{}", o.note));
        }
        drag(&view, cx, 0, 0., 1.);
        let now = state(&view, cx);
        assert_eq!(now.0, "stack(\n  text('hi').for(1),\n  video('a.mp4'),\n)");
        assert_eq!(now.1, [(0., 0), (0., 1)]);
        drag(&view, cx, 0, 0., 1.);
        assert_eq!(state(&view, cx).0, src);
        assert_eq!(state(&view, cx).1, was.1);
    }

    // a video dragged up onto the track of a picture with a colour on the track above keeps its track and names the picture, and
    // dragged further up it lands on top
    #[gpui::test]
    fn a_full_track_is_named(cx: &mut TestAppContext) {
        let src = "stack(\n  video('a.mp4'),\n  image('p.png').for(2),\n  color('#111').for(2),\n)";
        let (view, cx) = open(cx, "rise-full", "stack(video('a.mp4'))");
        let script = view.update(cx, |o, _| o.script.clone());
        tests::film(&script.with_file_name("p.png"), "color=blue:s=64x36", &["-frames:v", "1"]);
        view.update(cx, |o, _| o.change(|o| o.lines = src.lines().map(String::from).collect()));
        tests::settle(&view, cx);
        let was = state(&view, cx);
        drag(&view, cx, 0, 0., 1.);
        assert_eq!(state(&view, cx), was);
        view.update(cx, |o, _| {
            assert!(o.note.ends_with("p is there at that time, drag it further up"), "{}", o.note)
        });
        drag(&view, cx, 0, 0., 2.);
        assert_eq!(
            state(&view, cx).0,
            "stack(\n  image('p.png').for(2),\n  color('#111').for(2),\n  video('a.mp4'),\n)"
        );
    }

    // a merged group dragged over a video leaves no empty track behind, also after a later edit
    #[gpui::test]
    fn merged_groups_close_their_track(cx: &mut TestAppContext) {
        let src = "stack(\n  color('#111').for(6),\n  stack(\n    text('m').for(2),\n    text('q').for(2),\n  ).merge().at(1),\n  video('a.mp4').at(1.5),\n)";
        let (view, cx) = open(cx, "rise-merged", src);
        drag(&view, cx, 1, 0., 2.);
        for _ in 0..2 {
            view.update(cx, |o, _| {
                let mut on = o.tracks.on(&o.tl.clips, 30.);
                assert_eq!(o.tl.clips[1].kind, origami_lang::Kind::Video, "{}", o.note);
                assert!(on[1] < on[2], "{on:?}");
                on.sort();
                assert_eq!(on, [0, 1, 2, 3, 4]);
                o.change(|o| o.lines.push("// note".into()));
            });
            tests::settle(&view, cx);
        }
    }

    // the two clips of a dissolve, a sound and two titles that overlap keep their tracks and say why
    #[gpui::test]
    fn refused_drags_say_why(cx: &mut TestAppContext) {
        let src = "stack(\n  cat(\n    video('a.mp4').trim(0, 1),\n    dissolve(0.5),\n    video('a.mp4').trim(1, 2),\n  ),\n  sound('voice.wav'),\n  text('b').for(2).at(5),\n  text('c').for(2).at(6),\n)";
        let (view, cx) = open(cx, "rise-why", src);
        let seen = |cx: &mut VisualTestContext| view.update(cx, |o, _| (o.lines.join("\n"), o.tracks.on(&o.tl.clips, 30.)));
        let was = seen(cx);
        for (z, up, why) in [
            (1, -1., "share a dissolve"),
            (2, -1., "sounds take"),
            (4, -1., "titles and shapes take"),
        ] {
            drag(&view, cx, z, 0., up);
            assert_eq!(seen(cx), was, "{z}");
            view.update(cx, |o, _| assert!(o.note.contains(why), "{z} {}", o.note));
        }
    }

    // a video goes over a cat( ) in the same stack and under one named by a const on a single line, while a clip
    // inside the cat( ) stays on its track and says why
    #[gpui::test]
    fn layouts_change_track(cx: &mut TestAppContext) {
        let src = "stack(\n  video('a.mp4').at(1), // one\n  cat(video('a.mp4'), video('a.mp4')),\n)";
        let (view, cx) = open(cx, "rise-cat", src);
        drag(&view, cx, 0, 0., 2.);
        let now = state(&view, cx);
        assert_eq!(
            now.0,
            "stack(\n  cat(video('a.mp4'), video('a.mp4')),\n  video('a.mp4').at(1), // one\n)"
        );
        assert_eq!(now.1, [(0., 0), (2., 0), (1., 1)]);
        drag(&view, cx, 0, 0., 1.);
        let held = state(&view, cx);
        assert_eq!((&held.0, &held.1), (&now.0, &now.1));
        view.update(cx, |o, _| assert!(o.note.contains("together with other clips"), "{}", o.note));
        let src = "const top = video('a.mp4').at(1)\nstack(video('a.mp4'), top)";
        view.update(cx, |o, _| o.change(|o| o.lines = src.lines().map(String::from).collect()));
        tests::settle(&view, cx);
        view.update(cx, |o, _| o.tracks = Default::default());
        drag(&view, cx, 0, 0., 1.);
        let now = state(&view, cx);
        assert_eq!(now.0, "const top = video('a.mp4').at(1)\nstack(top, video('a.mp4'))");
        assert_eq!(now.1, [(1., 0), (0., 1)]);
    }

    // with 300 clips on the timeline, laying out the tracks for each move of the pointer costs about the same across
    // tracks as along one
    #[gpui::test]
    fn many_clips_drag_fast(cx: &mut TestAppContext) {
        let titles: String = (0..300).map(|i| format!("  text('a').for(2).at({}),\n", i as f64 * 1.5)).collect();
        let src = format!("stack(\n  video('a.mp4'),\n{titles}  video('a.mp4').at(1),\n)");
        let (view, cx) = open(cx, "rise-many", &src);
        view.update(cx, |o, _| o.zoom = 64.);
        tests::settle(&view, cx);
        let mut took = |up: f32| {
            let [from, to] = ends(&view, cx, 301, 0.7, up);
            let (mut laid, by) = (0., (to.x - from.x) / 40.);
            cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
            for k in 1..=40 {
                let at = point(from.x + by * k as f32, to.y);
                cx.simulate_mouse_move(at, MouseButton::Left, Modifiers::default());
                let from = tests::spent();
                view.update(cx, |o, _| assert!(o.tracks.lay(&o.ahead().clips, &[], [].iter(), 30.)[0].len() > 1));
                laid += tests::spent() - from;
            }
            assert_eq!(view.update(cx, |o, _| o.tracks.aimed_at().is_some()), up != 0.);
            cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
            tests::settle(&view, cx);
            view.update(cx, |o, _| o.undo());
            tests::settle(&view, cx);
            laid / 40.
        };
        let (along, across) = (took(0.), took(-2.));
        assert!(across < along * 3. + 0.001, "{along} {across}");
    }

    fn lift(view: &Entity<Origami>, cx: &mut VisualTestContext, z: u32, secs: f64, up: f32) {
        let [from, to] = ends(view, cx, z, secs, up);
        cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
        view.update(cx, |o, _| o.release());
    }

    // the script is read for the new order away from the window: once the read has been started the script is as it was,
    // no answer is there yet and the clip is drawn where it was dropped, a key pressed meanwhile waits and then acts on
    // the dragged clip, and Escape or a change to the stack from outside meanwhile leaves the order alone
    #[gpui::test]
    fn drops_reorder_in_the_background(cx: &mut TestAppContext) {
        let src = "stack(\n  video('a.mp4'),\n  video('a.mp4').at(1).opacity(0.5),\n  text('end').for(1).at(9),\n)";
        let (view, cx) = open(cx, "rise-job", src);
        let shown = |cx: &mut VisualTestContext| view.update(cx, |o, _| (o.lines.join("\n"), o.checks, o.tracks.on(&o.tl.clips, 30.)));
        let rest = |cx: &mut VisualTestContext| (0..4).for_each(|_| tests::settle(&view, cx));
        lift(&view, cx, 0, 0., 1.);
        view.update(cx, |o, cx| {
            o.reseat(cx);
            assert!(o.risen.as_ref().is_some_and(|l| l.sent && l.plan.is_none()));
        });
        assert_eq!(shown(cx), (src.into(), 1, vec![1, 0, 0]));
        view.update(cx, |o, cx| o.act(crate::later::Act::Delete, cx));
        assert_eq!(shown(cx).0, src);
        rest(cx);
        let gone = "stack(\n  video('a.mp4').at(1).opacity(0.5),\n  text('end').for(1).at(9),\n)";
        assert_eq!(shown(cx), (gone.into(), 0, vec![0, 0]));
        view.update(cx, |o, _| o.undo());
        rest(cx);
        view.update(cx, |o, _| o.undo());
        rest(cx);
        assert_eq!(shown(cx), (src.into(), 0, vec![0, 1, 0]));
        view.update_in(cx, |o, window, _| window.focus(&o.focus));
        lift(&view, cx, 0, 0., 1.);
        cx.simulate_keystrokes("escape");
        rest(cx);
        assert_eq!(shown(cx), (src.into(), 0, vec![0, 1, 0]));
        lift(&view, cx, 0, 0., 1.);
        let path = view.update(cx, |o, _| o.script.clone());
        std::fs::write(&path, src.replace("end", "fin")).unwrap();
        rest(cx);
        assert_eq!(shown(cx), (src.replace("end", "fin"), 0, vec![0, 1, 0]));
    }

    // while a conflict with the file on disk is open, a drop on another track leaves the script alone and says so
    #[gpui::test]
    fn conflicts_keep_the_order(cx: &mut TestAppContext) {
        let src = "stack(\n  video('a.mp4'),\n  video('a.mp4').at(1).opacity(0.5),\n)";
        let (view, cx) = open(cx, "rise-locked", src);
        view.update(cx, |o, _| o.rifts = vec![(0, 1, 1)]);
        lift(&view, cx, 0, 0., 1.);
        view.update(cx, |o, _| assert_eq!(o.checks, 0));
        (0..4).for_each(|_| tests::settle(&view, cx));
        view.update(cx, |o, _| {
            assert_eq!((o.lines.join("\n"), o.checks), (src.into(), 0));
            assert!(o.note.contains("accept one side"), "{}", o.note);
        });
    }

    // a drop on another track lands whatever is pressed before its read ends. A click on another clip selects that clip
    // also after the new order renumbers it. A drag of another clip in time is kept too, and the drop is its own undo
    // step before it. A second drag to another track meanwhile keeps its time, leaves the track and says why
    #[gpui::test]
    fn drops_land_under_the_next_press(cx: &mut TestAppContext) {
        let src = "stack(\n  video('a.mp4'),\n  video('a.mp4').at(1).opacity(0.5),\n  text('end').for(1).at(9),\n)";
        let swapped = "stack(\n  video('a.mp4').at(1).opacity(0.5),\n  video('a.mp4'),\n  text('end').for(1).at(9),\n)";
        let (view, cx) = open(cx, "rise-press", src);
        let rest = |cx: &mut VisualTestContext| (0..4).for_each(|_| tests::settle(&view, cx));
        let back = |cx: &mut VisualTestContext| {
            view.update(cx, |o, _| o.undo());
            rest(cx);
            view.update(cx, |o, _| o.lines.join("\n"))
        };
        let steps = view.update(cx, |o, _| o.past.len());
        lift(&view, cx, 0, 0., 1.);
        let [at, _] = ends(&view, cx, 1, 0., 0.);
        cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
        view.update(cx, |o, _| assert_eq!((o.lines.join("\n"), o.checks), (src.into(), 1)));
        cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
        rest(cx);
        let now = view.update(cx, |o, _| (o.lines.join("\n"), o.sel, o.checks, o.past.len()));
        assert_eq!(now, (swapped.into(), Some(0), 0, steps + 1));
        assert_eq!(back(cx), src);
        lift(&view, cx, 0, 0., 1.);
        let [from, to] = ends(&view, cx, 1, 3., 0.);
        cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
        rest(cx);
        view.update(cx, |o, _| {
            let lines = o.lines.join("\n");
            assert!(
                lines.starts_with("stack(\n  video('a.mp4').at(1).opacity(0.5).") && lines.contains("\n  video('a.mp4'),\n"),
                "{lines}"
            );
            assert_eq!(
                (o.tl.clips[0].start, o.sel, o.checks, o.past.len()),
                (4., Some(0), 0, steps + 2),
                "{lines}"
            );
        });
        assert_eq!(back(cx), swapped);
        assert_eq!(back(cx), src);
        lift(&view, cx, 0, 0., 1.);
        lift(&view, cx, 1, 0., 2.);
        view.update(cx, |o, _| assert!(o.note.contains("still being written"), "{}", o.note));
        rest(cx);
        view.update(cx, |o, _| assert_eq!((o.lines.join("\n"), o.checks), (swapped.into(), 0)));
    }

    // a video left on an upper track and then dropped on the free track below stays there when another clip is
    // pressed straight away
    #[gpui::test]
    fn lower_drops_outlast_a_press(cx: &mut TestAppContext) {
        let src = "stack(\n  video('a.mp4'),\n  video('a.mp4').at(1),\n  text('end').for(1).at(9),\n)";
        let (view, cx) = open(cx, "rise-hold", src);
        drag(&view, cx, 1, 3., 0.);
        assert_eq!(view.update(cx, |o, _| o.tracks.on(&o.tl.clips, 30.)), [0, 1, 0]);
        lift(&view, cx, 1, 0.5, -1.);
        let [at, _] = ends(&view, cx, 0, 0., 0.);
        cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
        (0..4).for_each(|_| tests::settle(&view, cx));
        assert_eq!(
            view.update(cx, |o, _| (o.tracks.on(&o.tl.clips, 30.), o.sel)),
            (vec![0, 0, 0], Some(0))
        );
    }

    // an upright project that takes its size from its first video stays upright after a drag to another track, a delete, a
    // cut and paste and a closed gap, and after undo and redo. The size goes into the script only when it would change
    #[gpui::test]
    fn edits_keep_the_size(cx: &mut TestAppContext) {
        let src = "stack(\n  video('up.mp4'),\n  video('a.mp4').at(1),\n  video('a.mp4').at(2.5),\n  video('a.mp4').at(6),\n)";
        let (view, cx) = open(cx, "rise-size", "stack(\n)");
        let path = view.update(cx, |o, _| o.script.clone());
        tests::film(&path.with_file_name("up.mp4"), "color=blue:s=36x64:r=30:d=2", &[]);
        type Edit = fn(&Entity<Origami>, &mut VisualTestContext);
        let edits: [(&str, bool, Edit); 9] = [
            ("track", true, |view, cx| drag(view, cx, 0, 0., 1.)),
            ("track and time", true, |view, cx| drag(view, cx, 0, 0.3, 1.)),
            ("track above the first", false, |view, cx| drag(view, cx, 1, 0., 1.)),
            ("time", false, |view, cx| drag(view, cx, 0, 0.3, 0.)),
            ("delete", true, |view, cx| {
                view.update(cx, |o, cx| {
                    o.sel = Some(0);
                    o.delete(cx)
                })
            }),
            ("delete another", false, |view, cx| {
                view.update(cx, |o, cx| {
                    o.sel = Some(1);
                    o.delete(cx)
                })
            }),
            ("cut and paste", true, |view, cx| {
                view.update(cx, |o, cx| {
                    (o.sel, o.t) = (Some(0), 8.);
                    o.copy(true, cx)
                });
                (0..4).for_each(|_| tests::settle(view, cx));
                view.update(cx, |o, cx| o.lay(cx))
            }),
            ("delete and close", true, |view, cx| {
                view.update(cx, |o, cx| {
                    o.sel = Some(0);
                    o.excise(cx)
                })
            }),
            ("close a gap", false, |view, cx| {
                view.update(cx, |o, cx| {
                    (o.sel, o.unpicked) = (None, true);
                    o.pick_gap(false, 0, 5.);
                    let gap = o.gap().unwrap();
                    o.close_gap(gap, cx)
                })
            }),
        ];
        let rest = |cx: &mut VisualTestContext| (0..4).for_each(|_| tests::settle(&view, cx));
        for (name, pinned, edit) in edits {
            view.update(cx, |o, cx| {
                std::fs::write(&path, src).unwrap();
                o.open(path.clone(), cx)
            });
            rest(cx);
            edit(&view, cx);
            rest(cx);
            let seen = |cx: &mut VisualTestContext| view.update(cx, |o, _| (o.tl.size, o.lines.join("\n")));
            let now = seen(cx);
            assert_ne!(now.1, src, "{name}");
            assert_eq!(
                (now.0, now.1.starts_with("settings({ size: [36, 64] })\n")),
                ((36, 64), pinned),
                "{name} {}",
                now.1
            );
            assert_eq!(now.1.contains("settings"), pinned, "{name}");
            let steps = view.update(cx, |o, _| o.past.len());
            for _ in 0..steps {
                view.update(cx, |o, _| o.undo());
                rest(cx);
                assert_eq!(seen(cx).0, (36, 64), "{name}");
            }
            assert_eq!(seen(cx).1, src, "{name}");
            for _ in 0..steps {
                view.update(cx, |o, _| o.redo());
                rest(cx);
                assert_eq!(seen(cx).0, (36, 64), "{name}");
            }
            assert_eq!(seen(cx), now, "{name}");
        }
    }

    // Escape before the read of a drop ends takes back the whole drag, the move in time as well as the track
    #[gpui::test]
    fn escape_takes_back_the_drop(cx: &mut TestAppContext) {
        let src = "stack(\n  video('a.mp4'),\n  video('a.mp4').at(1).opacity(0.5),\n  text('end').for(1).at(9),\n)";
        let (view, cx) = open(cx, "rise-escape", src);
        let was = view.update_in(cx, |o, window, _| {
            window.focus(&o.focus);
            o.past.len()
        });
        lift(&view, cx, 0, 0.5, 1.);
        view.update(cx, |o, _| {
            assert!(o.lines.join("\n") != src && o.checks == 1 && o.past.len() == was + 1)
        });
        cx.simulate_keystrokes("escape");
        (0..4).for_each(|_| tests::settle(&view, cx));
        let now = view.update(cx, |o, _| {
            (o.lines.join("\n"), o.checks, o.past.len(), o.tracks.on(&o.tl.clips, 30.))
        });
        assert_eq!(now, (src.into(), 0, was, vec![0, 1, 0]));
    }

    // after a drop the dragged clip is the selected one however the script is laid out: with a second stack after
    // the first in a cat( ), a stack in a stack, a list spread into the stack, a matte, and a const used three times.
    // A clip pressed in the second stack while the drop is being written stays the selected one too
    #[gpui::test]
    fn selection_follows_in_any_layout(cx: &mut TestAppContext) {
        let two = "cat(\n  stack(\n    video('a.mp4').at(0.2),\n    video('a.mp4').at(1),\n  ),\n  stack(\n    video('a.mp4').opacity(0.4),\n    video('a.mp4').opacity(0.3),\n  ),\n)";
        let layouts = [
            two,
            "stack(\n  text('t').for(1).at(8),\n  stack(\n    video('a.mp4').at(0.2),\n    video('a.mp4').at(1),\n  ),\n  text('u').for(1).at(9),\n)",
            "const more = [0, 1].map(n => text('m').for(1).at(6 + n))\nstack(\n  ...more,\n  video('a.mp4').at(0.2),\n  video('a.mp4').at(1),\n  text('u').for(1).at(9),\n)",
            "stack(\n  video('a.mp4').at(0.2).matte(text('x')),\n  video('a.mp4').at(1),\n  text('u').for(1).at(9),\n)",
            "const v = video('a.mp4')\ncat(\n  stack(\n    v.at(0.2),\n    v.at(1),\n  ),\n  text('u').for(1),\n  v,\n)",
        ];
        let (view, cx) = open(cx, "rise-follow", two);
        let rest = |cx: &mut VisualTestContext| (0..4).for_each(|_| tests::settle(&view, cx));
        let mine = |c: &origami_lang::Clip| c.src.ends_with("a.mp4") && c.video && (c.start - 0.2).abs() < 1e-6;
        for src in layouts {
            view.update(cx, |o, _| o.change(|o| o.lines = src.lines().map(String::from).collect()));
            rest(cx);
            view.update(cx, |o, _| o.tracks = Default::default());
            rest(cx);
            let z = view.update(cx, |o, _| o.tl.clips.iter().find(|c| mine(c)).unwrap().z);
            drag(&view, cx, z, 0., 1.);
            view.update(cx, |o, _| {
                let lines = o.lines.join("\n");
                assert!(
                    lines != src && o.sel.is_some_and(|z| mine(&o.tl.clips[z as usize])),
                    "{:?} {} {lines}",
                    o.sel,
                    o.note
                );
            });
        }
        view.update(cx, |o, _| o.change(|o| o.lines = two.lines().map(String::from).collect()));
        rest(cx);
        view.update(cx, |o, _| o.tracks = Default::default());
        rest(cx);
        lift(&view, cx, 0, 0., 1.);
        let [at, _] = ends(&view, cx, 3, 0., 0.);
        cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
        rest(cx);
        view.update(cx, |o, _| assert_eq!((o.sel, o.lines.join("\n") != two), (Some(3), true)));
    }

    // a change to the stack from outside while a drop is being written leaves the order alone and says so, also when
    // the stack keeps as many items: another item put first, two items swapped, or a stack of as many items put in
    // the last item. A change to the dragged clip's own line during a drop that also moved it in time does the same
    #[gpui::test]
    fn changed_stacks_keep_the_order(cx: &mut TestAppContext) {
        let src = "stack(\n  video('a.mp4'),\n  video('a.mp4').at(1).opacity(0.5),\n  text('end').for(1).at(9),\n)";
        let others = [
            "stack(\n  text('new').for(1).at(5),\n  video('a.mp4'),\n  video('a.mp4').at(1).opacity(0.5),\n)",
            "stack(\n  video('a.mp4').at(1).opacity(0.5),\n  video('a.mp4'),\n  text('end').for(1).at(9),\n)",
            "stack(\n  video('a.mp4'),\n  video('a.mp4').at(1).opacity(0.5),\n  stack(text('p').for(1).at(9), text('q').for(1).at(10), text('r').for(1).at(11)),\n)",
            "stack(\n  video('a.mp4').opacity(0.9),\n  video('a.mp4').at(1).opacity(0.5),\n  text('end').for(1).at(9),\n)",
        ];
        let (view, cx) = open(cx, "rise-outside", src);
        let rest = |cx: &mut VisualTestContext| (0..4).for_each(|_| tests::settle(&view, cx));
        let path = view.update(cx, |o, _| o.script.clone());
        for (n, other) in others.into_iter().enumerate() {
            std::fs::write(&path, src).unwrap();
            rest(cx);
            view.update(cx, |o, _| {
                assert_eq!(o.lines.join("\n"), src);
                (o.tracks, o.note) = Default::default();
            });
            rest(cx);
            lift(&view, cx, 0, if n == 3 { 0.5 } else { 0. }, 1.);
            view.update(cx, |o, _| assert_eq!(o.checks, 1));
            std::fs::write(&path, other).unwrap();
            rest(cx);
            view.update(cx, |o, _| {
                assert_eq!((o.lines.join("\n"), o.checks), (other.into(), 0));
                assert!(o.note.contains("script changed before"), "{}", o.note);
            });
        }
    }
}
