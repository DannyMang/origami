use crate::{
    Origami,
    clip::{Spot, between, cut, short},
    keys::secs,
    several::{mark, same},
    site::{amend, args, blank, chain, lists, outer},
    tracks::{bars, pictured},
};
use gpui::Context;
use origami_engine::footprint;
use origami_lang::{Clip, Kind, peek};
use std::{
    cmp::Reverse,
    collections::{BTreeMap, HashMap, HashSet},
    mem,
    path::Path,
    sync::Arc,
};

const NEAR: f64 = 1e-4;

#[derive(Clone, Copy)]
pub struct Gap {
    pub sound: bool,
    pub next: u32,
    pub from: f64,
    pub to: f64,
}

pub type Hole = (Vec<u32>, f64, f64);
type Goals = HashMap<u32, (f64, f64)>;
pub type Cut = (u32, f64, f64);

pub fn kin(clips: &[Clip], z: u32) -> HashSet<u32> {
    let owns = |c: &Clip| {
        (c.kind == Kind::Group)
            .then_some(c.id)
            .into_iter()
            .chain(c.matte.as_ref().map(|m| m.0))
    };
    let (mut all, mut ids) = (HashSet::from([z]), HashSet::new());
    loop {
        let count = all.len();
        ids.extend(clips.iter().filter(|c| all.contains(&c.z)).flat_map(owns));
        all.extend(clips.iter().filter(|c| ids.contains(&c.into)).map(|c| c.z));
        if all.len() == count {
            return all;
        }
    }
}

fn nudge(item: &mut String, by: f64) {
    let at = outer(item, "at").and_then(|r| secs(item[r].trim().trim_matches(['"', '\''])));
    if let Some(at) = at.filter(|at| at + by > -NEAR) {
        return amend(item, "at", |_| short((at + by).max(0.)));
    }
    amend(item, "shift", |old| match secs(old.trim().trim_matches(['"', '\''])) {
        Some(was) if (was + by).abs() < NEAR => String::new(),
        Some(was) => short(was + by),
        None if old.is_empty() => short(by),
        None => format!("({old}) {} {}", if by < 0. { '-' } else { '+' }, short(by.abs())),
    });
}

fn order(was: &str, text: &str) -> Vec<usize> {
    let cut = was.bytes().zip(text.bytes()).take_while(|(a, b)| a == b).count();
    let all = lists(&blank(text));
    let mut order: Vec<usize> = (0..all.len()).collect();
    order.sort_by_key(|i| {
        let (open, shut) = all[*i];
        let root = all.iter().filter(|l| l.0 <= open && shut <= l.1).map(|l| l.0).min();
        match open < cut && cut <= shut && was != text {
            true => (false, Reverse(Some(open)), 0),
            false => (true, Reverse(root), open),
        }
    });
    order
}

fn tagged(text: &str, args: &[(usize, usize)]) -> String {
    let mut out = text.to_string();
    for (i, (a, b)) in args.iter().enumerate().rev() {
        let by = (i + 1) as f64 * NEAR;
        out.insert_str(*b, &format!("].flat().map(c => c.$.mix == null ? c.shift({by:.4}) : c)"));
        out.insert_str(*a, "...[");
    }
    out
}

fn shut(
    script: &Path,
    (was, mut text): (&str, String),
    clips: &[Clip],
    gone: &HashSet<u32>,
    goals: &Goals,
    trim: Option<Cut>,
    current: bool,
) -> Result<String, String> {
    let read = |src: &str| {
        let tl = peek(script, src, footprint).map_err(|e| format!("nothing changed, the script would stop: {e}"))?;
        Ok::<_, String>(tl.clips.iter().map(|c| (between(c).start, c.end - c.start)).collect::<Vec<_>>())
    };
    let near = |a: f64, b: f64| (a - b).abs() < NEAR;
    let old: Vec<f64> = clips.iter().map(|c| between(c).start).collect();
    if !current {
        let seen = read(was)?;
        if seen.len() != old.len() || !seen.iter().zip(&old).all(|(a, b)| near(a.0, *b)) {
            return Err("the timeline is still behind the code, nothing changed: save it and try again".into());
        }
    }
    let (kept, starts): (Vec<&Clip>, Vec<f64>) = clips.iter().zip(old).filter(|(c, _)| !gone.contains(&c.z)).unzip();
    let says = |c: &Clip, why: &str| format!("{} on line {} {why}, so nothing changed", c.name(), c.line);
    let whole = |now: Vec<(f64, f64)>| {
        if now.len() != kept.len() {
            return Err("closing the gap would add or remove other clips, so nothing changed".into());
        }
        match kept.iter().zip(&now).find(|(c, n)| n.1 < NEAR && c.end - c.start > NEAR) {
            Some((c, _)) => Err(says(c, "would have no length left")),
            None => Ok(now.into_iter().map(|n| n.0).collect::<Vec<f64>>()),
        }
    };
    let goal = |i: usize| goals.get(&kept[i].z).copied();
    let first = read(&text)?;
    if let Some((one, (z, len, _))) = trim.and_then(|t| Some((clips.iter().find(|c| c.z == t.0)?, t))) {
        let odd = |(c, n): (&&Clip, &(f64, f64))| {
            let by = if c.z == z { cut(c).1 - len } else { 0. };
            (one.home, one.col, one.kind) == (c.home, c.col, c.kind) && !near(n.1, c.end - c.start - by)
        };
        if first.len() == kept.len() && kept.iter().zip(&first).any(odd) {
            return Err(format!(
                "{} on line {} cannot be trimmed here, edit the script to trim it",
                one.name(),
                one.line
            ));
        }
    }
    let mut now = whole(first)?;
    let back = goals.values().any(|g| g.0 < 0.);
    let mut want: Vec<f64> = (0..now.len())
        .map(|i| goal(i).map_or(now[i], |g| if back { starts[i] - g.0 } else { now[i].min(starts[i] - g.0) }))
        .collect();
    let (order, mut idle) = (order(was, &text), 0);
    for n in order.iter().cycle().take(order.len() * 8) {
        let late = |i: &usize, want: &[f64]| goal(*i).is_some() && !near(now[*i], want[*i]);
        if idle == order.len() || !(0..now.len()).any(|i| late(&i, &want)) {
            break;
        }
        idle += 1;
        let code = blank(&text);
        let args = args(&code, lists(&code)[*n]);
        let moved = read(&tagged(&text, &args)).unwrap_or_default();
        if moved.len() != now.len() {
            continue;
        }
        let mut units = vec![];
        for (k, arg) in args.iter().enumerate() {
            let mut with = (0..now.len()).collect::<Vec<usize>>();
            with.retain(|i| (moved[*i].0 - now[*i] - (k + 1) as f64 * NEAR).abs() < NEAR / 100.);
            let Some(first) = with.iter().copied().find(|i| late(i, &want)) else {
                continue;
            };
            let (need, (by, edge)) = (want[first] - now[first], goal(first).unwrap_or_default());
            let free = |i: &usize| starts[*i] >= edge && goal(*i).is_none_or(|_| near(want[*i] - now[*i], need));
            units.push((*arg, need, by, with.iter().all(free), with));
        }
        if units.iter().any(|u| !u.3) {
            continue;
        }
        for ((a, b), need, by, _, with) in units.into_iter().rev().filter(|u| chain(&code, u.0.0) == u.0.1) {
            with.iter().for_each(|i| want[*i] = starts[*i] - goal(*i).map_or(by, |g| g.0));
            let mut item = text[a..b].to_string();
            nudge(&mut item, need);
            text.replace_range(a..b, &item);
            idle = 0;
        }
        if idle == 0 {
            now = whole(read(&text)?)?;
        }
    }
    let off = |i: &usize| !near(now[*i], want[*i]);
    let stuck = (0..now.len()).filter(off).min_by_key(|i| goal(*i).is_none());
    match stuck {
        Some(i) if goal(i).is_some() => Err(says(kept[i], "cannot be moved from the timeline")),
        Some(i) => Err(says(kept[i], "would move too")),
        None => Ok(text),
    }
}

impl Origami {
    fn laid(&self, sound: bool) -> Vec<Vec<(u32, f64, f64)>> {
        let linked: Vec<Clip> = bars(&self.tl.clips).into_iter().map(|i| self.tl.clips[i].clone()).collect();
        let lanes = self.tracks.lay(&self.tl.clips, &linked, [].iter(), self.tl.fps.max(1) as f64);
        let row = |lane: &Vec<(&Clip, bool)>| {
            let mut row: Vec<_> = lane.iter().map(|(c, _)| (c.z, c.start, c.end)).collect();
            row.sort_by(|a, b| a.1.total_cmp(&b.1));
            row
        };
        lanes[sound as usize].iter().map(row).collect()
    }

    pub fn joined_up(&self, sound: bool) -> Vec<Vec<(u32, f64, f64)>> {
        let rows = self.laid(sound);
        let mut on: HashMap<u32, usize> = HashMap::new();
        on.extend(rows.iter().enumerate().flat_map(|(i, row)| row.iter().map(move |c| (c.0, i))));
        let mut mixes: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
        for c in self.tl.clips.iter().filter(|c| !sound && pictured(c)) {
            c.dissolves
                .iter()
                .filter(|d| d.4)
                .for_each(|d| mixes.entry(d.5).or_default().push(c.z));
        }
        let pairs: Vec<(u32, u32)> = mixes
            .values()
            .filter_map(|m| <[u32; 2]>::try_from(&m[..]).ok())
            .map(|[a, b]| (a, b))
            .collect();
        while let Some((a, b)) = pairs.iter().find(|(a, b)| on[a] != on[b]) {
            let home = on[a].min(on[b]);
            on.extend([(*a, home), (*b, home)]);
        }
        let mut out = vec![vec![]; rows.len()];
        rows.into_iter().flatten().for_each(|c| out[on[&c.0]].push(c));
        out.iter_mut().for_each(|row| row.sort_by(|a, b| a.1.total_cmp(&b.1)));
        out
    }

    pub fn gap(&self) -> Option<Gap> {
        self.gap.filter(|_| self.sel.is_none() && self.unpicked)
    }

    pub fn pick_gap(&mut self, sound: bool, lane: usize, t: f64) {
        let mut end = None;
        for (next, start, stop) in self.laid(sound).into_iter().nth(lane).unwrap_or_default() {
            if let Some(from) = end.filter(|from| *from <= t && t < start && start - from > 0.5 / self.fps()) {
                self.gap = Some(Gap {
                    sound,
                    next,
                    from,
                    to: start,
                });
            }
            end = Some(end.map_or(stop, |e: f64| e.max(stop)));
        }
        let row = self.joined_up(sound).into_iter().nth(lane).unwrap_or_default();
        self.gap = self.gap.filter(|g| !row.iter().any(|c| c.1 < g.to - NEAR && g.from + NEAR < c.2));
    }

    fn stuck(&mut self, sound: bool, after: &[u32]) -> bool {
        let tied = self.tl.clips.iter().find(|c| sound && c.video && after.contains(&c.z));
        if let Some(c) = tied {
            self.note = format!(
                "the sound of {} on line {} only moves with its video, so nothing changed",
                c.name(),
                c.line
            );
        }
        tied.is_some()
    }

    pub fn close_gap(&mut self, gap: Gap, cx: &mut Context<Self>) {
        self.note.clear();
        let row = self.laid(gap.sound).into_iter().find(|r| r.iter().any(|c| c.0 == gap.next));
        let row = row.unwrap_or_default().into_iter().map(|c| c.0);
        let after: Vec<u32> = row.skip_while(|z| *z != gap.next).collect();
        if !self.stuck(gap.sound, &after) {
            self.draw_in(self.lines.clone(), HashSet::new(), &[(after, gap.from, gap.to)], None, cx);
        }
    }

    pub fn excise(&mut self, cx: &mut Context<Self>) {
        if self.gap().is_some() {
            return self.delete(cx);
        }
        if self.cull() {
            return;
        }
        let Some(all) = self.usages("remove") else { return };
        let all: Vec<(Clip, Spot)> = all.into_iter().map(|(c, spot, _)| (c, spot)).collect();
        let gone: HashSet<u32> = all.iter().flat_map(|(c, _)| kin(&self.tl.clips, c.z)).collect();
        let spans: Vec<Clip> = all.iter().map(|a| a.0.clone()).collect();
        let Some(holes) = self.holes(&spans, &gone) else { return };
        if holes.is_empty() {
            return self.remove(all, cx);
        }
        self.draw_in(self.pared(&all), gone, &holes, None, cx);
    }

    pub fn holes(&mut self, spans: &[Clip], gone: &HashSet<u32>) -> Option<Vec<Hole>> {
        let into: HashMap<u32, u32> = self.tl.clips.iter().map(|c| (c.z, c.into)).collect();
        let mut holes = vec![];
        for sound in [false, true] {
            for row in self.joined_up(sound) {
                let mut end = f64::MIN;
                for (i, (z, ..)) in row.iter().enumerate() {
                    let Some(c) = spans.iter().find(|c| c.z == *z && pictured(c) != sound) else {
                        continue;
                    };
                    let from = c.start.max(end);
                    end = end.max(c.end);
                    let mut after: Vec<u32> = row[i + 1..].iter().map(|o| o.0).collect();
                    after.retain(|o| !gone.contains(o) && [0, c.into].contains(&into[o]));
                    if self.stuck(sound, &after) {
                        return None;
                    }
                    if !after.is_empty() && end > from {
                        holes.push((after, from, end));
                    }
                }
            }
        }
        Some(holes)
    }

    pub fn draw_in(&mut self, lines: Vec<String>, gone: HashSet<u32>, holes: &[Hole], cut: Option<Cut>, cx: &mut Context<Self>) {
        let (mut goals, frame) = (Goals::new(), 1. / self.fps());
        for (after, from, to) in holes {
            let moving: Vec<&Clip> = self.tl.clips.iter().filter(|c| after.contains(&c.z)).collect();
            let left = |c: &&Clip| between(c).start - goals.get(&c.z).map_or(0., |g| g.0);
            let first = moving.iter().map(left).fold(f64::MAX, f64::min);
            for c in moving {
                let goal = goals.entry(c.z).or_insert((0., f64::MIN));
                *goal = (goal.0 + (to - from).min(first), goal.1.max(to - frame));
            }
        }
        let (script, was, clips) = (self.script.clone(), self.lines.clone(), self.tl.clone());
        let (old, new) = (was.join("\n"), lines.join("\n"));
        let held = (cut.is_none() && self.banded()).then(|| (self.sel, mem::take(&mut self.many)));
        if held.is_some() {
            (self.sel, self.unpicked) = (None, true);
        }
        let told = (Arc::as_ptr(&self.tl) as usize, mark(&self.lines));
        let unsure = ["model", "random", "Date", "catch"].iter().any(|w| old.contains(w));
        let seen = self.read.as_ref().filter(|r| (r.0, r.1) == told && !unsure);
        let seen = seen.map(|r| r.2.clone());
        let (work, sel) = (
            async move {
                let current = seen.is_some_and(|s| same(&clips, &s)) && clips.found(&script);
                shut(&script, (&old, new), &clips.clips, &gone, &goals, cut, current)
            },
            self.sel,
        );
        self.checks += 1;
        Self::job(cx, work, move |this, made, cx| {
            this.checks -= 1;
            match made {
                _ if this.lines != was => {
                    let done = if cut.is_some() { "trimmed" } else { "closed" };
                    this.note = format!("the script changed meanwhile, so nothing was {done}");
                }
                Ok(text) => {
                    let lines = text.split('\n').map(String::from).collect();
                    match cut {
                        Some((.., home)) => {
                            this.change(|this| this.lines = lines);
                            this.home = Some(home);
                        }
                        None => this.drop_clips(lines, sel),
                    }
                }
                Err(why) => {
                    this.note = why;
                    if let Some(held) = held.filter(|_| this.sel.is_none() && this.unpicked) {
                        (this.sel, this.many) = held;
                    }
                }
            }
            cx.notify();
        });
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        Origami,
        tests::{film, scratch, settle, shown},
    };
    use gpui::{Entity, Modifiers, MouseButton, Pixels, Point, TestAppContext, VisualTestContext, point, px, size};

    fn open<'a>(cx: &'a mut TestAppContext, name: &str) -> (Entity<Origami>, &'a mut VisualTestContext) {
        let path = scratch(&format!("ripple-{name}")).join("edit.js");
        film(
            &path.with_file_name("v.mp4"),
            "color=red:s=64x36:r=30:d=4",
            &["-f", "lavfi", "-i", "sine=d=4"],
        );
        film(&path.with_file_name("s.wav"), "sine=d=4", &[]);
        std::fs::write(&path, crate::menu::STARTER).unwrap();
        let (view, cx) = shown(cx, true, |app, cx| app.open(path, cx));
        cx.simulate_resize(size(px(1512.), px(900.)));
        settle(&view, cx);
        (view, cx)
    }

    fn write(view: &Entity<Origami>, cx: &mut VisualTestContext, src: &str) {
        view.update(cx, |o, _| {
            (o.sel, o.unpicked, o.gap) = (None, false, None);
            o.tracks = Default::default();
            std::fs::write(&o.script, src).unwrap();
        });
        settle(view, cx);
        settle(view, cx);
        view.update(cx, |o, _| {
            assert_eq!((o.lines.join("\n").as_str(), o.err.as_str()), (src, ""));
            o.note.clear();
        });
    }

    fn state(view: &Entity<Origami>, cx: &mut VisualTestContext) -> (String, String) {
        settle(view, cx);
        view.update(cx, |o, _| (o.lines.join("\n"), o.note.clone()))
    }

    fn spot(view: &Entity<Origami>, cx: &mut VisualTestContext, lane: &'static str, t: f64) -> Point<Pixels> {
        settle(view, cx);
        let y = cx.debug_bounds(lane).unwrap().center().y;
        view.update_in(cx, |o, window, _| point(px(o.lead() + ((t - o.pan) / o.per_px(window)) as f32), y))
    }

    const T: &str = "text('t').for(9)";

    // shift+delete removes a clip and moves what follows on its track, whatever way the script is laid out, in one undo
    // step; music, titles on other tracks and clips before it stay
    #[gpui::test]
    fn removes_and_closes(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "layouts");
        let c = |n: u32, more: &str| format!("color('#{n}{n}{n}').for(2){more}");
        let (a, b, d) = (c(1, ""), c(2, ".at(2)"), c(3, ".at(6)"));
        let music = "sound('s.wav').at(3)";
        for (src, z, want) in [
            (
                format!("stack(\n  {a},\n  {b},\n  {d},\n  {T},\n  {music},\n)"),
                0,
                format!("stack(\n  {},\n  {},\n  {T},\n  {music},\n)", c(2, ".at(0)"), c(3, ".at(4)")),
            ),
            (
                format!("stack(\n  {a},\n  {b},\n  {},\n)", c(3, ".at(3.5)")),
                1,
                format!("stack(\n  {a},\n  {},\n)", c(3, ".at(3.5)")),
            ),
            (
                format!("stack({a}, {b}, {d}, {T})"),
                1,
                format!("stack({a}, {}, {T})", c(3, ".at(4)")),
            ),
            (format!("cat(\n  {a},\n  {a},\n  {a},\n)"), 1, format!("cat(\n  {a},\n  {a},\n)")),
            (
                format!("stack(\n  cat(\n    {a},\n    {a},\n  ),\n  {d},\n  {T},\n)"),
                0,
                format!("stack(\n  cat(\n    {a},\n  ),\n  {},\n  {T},\n)", c(3, ".at(4)")),
            ),
            (
                format!("stack(\n  {a},\n  cat({a}, {a}).at(2),\n  {T},\n)"),
                0,
                format!("stack(\n  cat({a}, {a}).at(0),\n  {T},\n)"),
            ),
            (
                format!(
                    "const x = {a}\nconst y = {b}\nconst g = stack({a}, text('n').for(1)).at(5) // end\nstack(\n  x,\n  y,\n  g,\n  {T},\n)"
                ),
                0,
                format!(
                    "const x = {a}\nconst y = {b}\nconst g = stack({a}, text('n').for(1)).at(5) // end\nstack(\n  y.shift(-2),\n  g.shift(-2),\n  {T},\n)"
                ),
            ),
            (
                format!(
                    "const n = 1\nstack(\n  {a},\n  {},\n  {},\n  {}\n    .at('0:08')\n    .opacity(0.5), // last\n  {T},\n)",
                    c(2, ".at(n + 1)"),
                    c(3, ".shift(6)"),
                    c(4, "")
                ),
                0,
                format!(
                    "const n = 1\nstack(\n  {},\n  {},\n  {}\n    .at(6)\n    .opacity(0.5), // last\n  {T},\n)",
                    c(2, ".at(n + 1).shift(-2)"),
                    c(3, ".shift(4)"),
                    c(4, "")
                ),
            ),
            (
                format!("cat(\n  stack({a}, {b}),\n  {},\n)", c(3, "")),
                0,
                format!("cat(\n  stack({}),\n  {},\n)", c(2, ".at(0)"), c(3, "")),
            ),
            (
                format!("const m = rect(1, 1)\nstack(\n  {a}.matte(m),\n  {b}.matte(m),\n)"),
                1,
                format!("const m = rect(1, 1)\nstack(\n  {}.matte(m),\n)", c(2, ".at(0)")),
            ),
            (
                format!("stack(\n  cat({a}, dissolve(1), {a}, {a}),\n  {},\n)", c(3, ".at(7)")),
                0,
                format!("stack(\n  cat({a}, {a}),\n  {},\n)", c(3, ".at(5)")),
            ),
            (
                format!("const clips = [{a}, {b}]\nstack(...clips, {d}, {T})"),
                2,
                format!("const clips = [{a}, {b}]\nstack(...clips, {T})"),
            ),
            (
                format!("const g = cat({a}, {a})\nstack(\n  {a},\n  g.at(2),\n  text('m').for(1).at(2),\n  {T},\n)"),
                0,
                format!("const g = cat({a}, {a})\nstack(\n  g.at(0),\n  text('m').for(1).at(2),\n  {T},\n)"),
            ),
            (
                format!("stack(\n  {a},\n  stack({b}, text('m').for(3).at(1)),\n  {d},\n  {T},\n)"),
                0,
                format!(
                    "stack(\n  stack({}, text('m').for(3).at(1)),\n  {},\n  {T},\n)",
                    c(2, ".at(0)"),
                    c(3, ".at(4)")
                ),
            ),
            (
                format!("stack(\n  {a},\n  cat({a}, stack({a}, {})),\n  {T},\n)", c(4, ".at(3)")),
                1,
                format!("stack(\n  {a},\n  cat(stack({a}, {})),\n  {T},\n)", c(4, ".at(3)")),
            ),
        ] {
            write(&view, cx, &src);
            view.update(cx, |o, _| o.sel = Some(z));
            cx.simulate_keystrokes("shift-backspace");
            assert_eq!(state(&view, cx), (want, String::new()), "{src}");
            view.update(cx, |o, _| o.undo());
            assert_eq!(state(&view, cx).0, src);
        }
    }

    // plain delete leaves the hole, and a video takes its own sound along while a voice-over on that sound track stays
    #[gpui::test]
    fn sound_follows_its_video(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "sound");
        let (v, s) = ("video('v.mp4').trim(0, 2)", "sound('s.wav').trim(0, 1)");
        let src = format!("stack(\n  {v},\n  {s}.at(3),\n  {v}.at(5),\n)");
        for (key, z, want, note) in [
            ("backspace", 0, format!("stack(\n  {s}.at(3),\n  {v}.at(5),\n)"), ""),
            ("shift-backspace", 0, format!("stack(\n  {s}.at(3),\n  {v}.at(3),\n)"), ""),
            (
                "shift-backspace",
                1,
                src.clone(),
                "the sound of v on line 4 only moves with its video, so nothing changed",
            ),
        ] {
            write(&view, cx, &src);
            view.update(cx, |o, _| o.sel = Some(z));
            cx.simulate_keystrokes(key);
            assert_eq!(state(&view, cx), (want, note.to_string()), "{key} {z}");
        }
    }

    // when one clip that has to move comes from a loop, or a title would be left with no length, nothing changes and the
    // status line names it
    #[gpui::test]
    fn all_or_nothing(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "refused");
        let a = "color('#111').for(2)";
        for (src, note) in [
            (
                format!("stack(\n  {a},\n  {a}.at(2),\n  ...[4, 7].map(t => text('n').for(1).at(t)),\n)"),
                "n on line 4 cannot be moved from the timeline, so nothing changed",
            ),
            (
                format!("stack(\n  {a},\n  {a}.at(2),\n  text('late').at(3),\n)"),
                "late on line 4 would have no length left, so nothing changed",
            ),
        ] {
            write(&view, cx, &src);
            view.update(cx, |o, _| o.sel = Some(0));
            cx.simulate_keystrokes("shift-backspace");
            assert_eq!(state(&view, cx), (src, note.to_string()));
        }
    }

    // a click between two clips selects the space there without playing, delete closes it on that track only, and escape,
    // a click elsewhere or the space after the last clip selects no gap
    #[gpui::test]
    fn gaps_close(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "gaps");
        let a = "color('#111').for(2)";
        let src = format!("stack(\n  {a},\n  {a}.at(5),\n  cat({a}, {a}).at(8),\n  text('t').for(15),\n)");
        write(&view, cx, &src);
        let (gap, after, clip) = (
            spot(&view, cx, "clip-0", 3.),
            spot(&view, cx, "clip-0", 14.),
            spot(&view, cx, "clip-0", 1.),
        );
        let click = |cx: &mut VisualTestContext, at| {
            cx.simulate_click(at, Modifiers::default());
            settle(&view, cx);
            let drawn = cx.debug_bounds("gap").is_some();
            view.update(cx, |o, _| {
                assert!(o.player.is_none());
                assert!(drawn || o.gap().is_none());
                (o.sel, o.gap().map(|g| (g.from, g.to)))
            })
        };
        let none = (None, None);
        assert_eq!(click(cx, clip), (Some(0), None));
        assert_eq!(click(cx, gap), (None, Some((2., 5.))));
        assert_eq!(click(cx, after), none);
        click(cx, gap);
        assert_eq!(click(cx, clip), (Some(0), None));
        click(cx, gap);
        cx.simulate_keystrokes("escape");
        assert!(view.update(cx, |o, _| o.gap().is_none()));
        cx.simulate_keystrokes("delete");
        assert_eq!(state(&view, cx), (src.clone(), "click a clip to remove it".into()));
        click(cx, gap);
        cx.simulate_keystrokes("delete");
        assert_eq!(
            state(&view, cx),
            (src.replace("at(5)", "at(2)").replace("at(8)", "at(5)"), String::new())
        );
        assert!(view.update(cx, |o, _| o.gap().is_none()));
        view.update(cx, |o, _| o.undo());
        assert_eq!(state(&view, cx).0, src);
    }

    // the space inside a nested stack closes with what follows it in the cat around it, and the space between two sounds
    // closes without moving the picture
    #[gpui::test]
    fn nested_gaps_close(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "nested");
        let a = "color('#111').for(2)";
        let s = "sound('s.wav').trim(0, 1)";
        for (src, lane, t, want) in [
            (
                format!("cat(\n  stack({a}, {a}.at(4)),\n  {a},\n)"),
                "clip-0",
                3.,
                format!("cat(\n  stack({a}, {a}.at(2)),\n  {a},\n)"),
            ),
            (
                format!("stack(\n  {s},\n  {s}.at(3),\n  {a}.at(4),\n)"),
                "clip-0",
                2.,
                format!("stack(\n  {s},\n  {s}.at(1),\n  {a}.at(4),\n)"),
            ),
        ] {
            write(&view, cx, &src);
            let at = spot(&view, cx, lane, t);
            cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
            cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
            assert!(view.update(cx, |o, _| o.gap().is_some()));
            cx.simulate_keystrokes("delete");
            assert_eq!(state(&view, cx), (want, String::new()));
        }
    }

    // several selected clips go at once and each hole closes on its own track, in one undo step; when one clip that
    // follows cannot be moved, none is removed
    #[gpui::test]
    fn several_close_together(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "several");
        let c = |n: u32, at: &str| format!("color('#{n}{n}{n}').for(2){at}");
        let (v, s) = ("video('v.mp4').trim(0, 2)", "sound('s.wav').trim(0, 1)");
        let row = |all: &[String]| format!("stack(\n  {},\n)", all.join(",\n  "));
        let sized = |all: &[String]| format!("settings({{ size: [64, 36] }})\n{}", row(all));
        let four = [c(1, ""), c(2, ".at(2)"), c(3, ".at(5)"), c(4, ".at(8)"), T.into()];
        let two = [
            c(1, ""),
            "text('u').for(3).at(1)".into(),
            c(2, ".at(4)"),
            "text('w').for(3).at(5)".into(),
            c(3, ".at(7)"),
        ];
        let heard = [v.into(), format!("{s}.at(3)"), format!("{s}.at(5)"), format!("{v}.at(7)")];
        let tied = "the sound of v on line 6 only moves with its video, so nothing changed";
        let loops = [c(1, ""), c(2, ".at(2)"), "...[5, 8].map(t => text('n').for(1).at(t))".into()];
        for (src, many, want, note) in [
            (row(&four), vec![0, 1], row(&[c(3, ".at(1)"), c(4, ".at(4)"), T.into()]), ""),
            (row(&four), vec![2, 0], row(&[c(2, ".at(0)"), c(4, ".at(4)"), T.into()]), ""),
            (
                row(&two),
                vec![0, 1],
                row(&[c(2, ".at(2)"), "text('w').for(3).at(2)".into(), c(3, ".at(5)")]),
                "",
            ),
            (
                format!("cat({0}, {0}, {0}, {0})", c(1, "")),
                vec![0, 2],
                format!("cat({0}, {0})", c(1, "")),
                "",
            ),
            (
                row(&loops),
                vec![0, 1],
                row(&loops),
                "n on line 4 cannot be moved from the timeline, so nothing changed",
            ),
            (sized(&heard), vec![0, 3], sized(&heard[1..3]), ""),
            (sized(&heard), vec![1, 3], sized(&[v.into(), format!("{s}.at(4)")]), ""),
            (sized(&heard), vec![0, 1], sized(&heard), tied),
        ] {
            write(&view, cx, &src);
            view.update(cx, |o, _| (o.sel, o.many) = (many.last().copied(), many.clone()));
            let steps = view.update(cx, |o, _| o.past.len());
            cx.simulate_keystrokes("shift-backspace");
            assert_eq!(state(&view, cx), (want.clone(), note.to_string()), "{src} {many:?}");
            assert_eq!(view.update(cx, |o, _| (o.banded(), o.sel.is_some())), (want == src, want == src));
            if want != src {
                assert_eq!(view.update(cx, |o, _| o.past.len()), steps + 1);
                view.update(cx, |o, _| o.undo());
                assert_eq!(state(&view, cx).0, src);
            }
        }
    }

    // a box drag that starts in a gap selects the clips it touches and leaves no gap selected, also when it touches none
    #[gpui::test]
    fn box_drags_select_no_gap(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "box");
        write(&view, cx, "stack(\n  text('a').for(2),\n  text('b').for(2).at(5),\n)");
        let from = spot(&view, cx, "clip-0", 3.);
        for (t, want) in [(6., Some(1)), (4., None)] {
            let to = spot(&view, cx, "clip-0", t) + point(px(0.), px(8.));
            cx.simulate_mouse_move(from, None, Modifiers::default());
            cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
            assert!(view.update(cx, |o, _| o.gap().is_some()));
            cx.simulate_mouse_move(to, Some(MouseButton::Left), Modifiers::default());
            cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
            assert!(view.update(cx, |o, _| o.gap().is_none() && o.sel == want));
        }
        cx.simulate_click(from, Modifiers::default());
        assert!(view.update(cx, |o, _| o.gap().is_some()));
    }

    // shift+delete pressed again, before the first press is done, before the script is read again or after it, removes
    // only the two selected pieces of a film whose pieces all share a name; while it is being read nothing is removed
    #[gpui::test]
    fn pressing_twice_removes_no_more(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "twice");
        let src = |all: &[f64]| {
            let all: Vec<String> = all.iter().map(|t| format!("v.trim({t}, {})", t + 0.5)).collect();
            format!("settings({{ size: [64, 36] }})\nconst v = video('v.mp4')\ncat({})", all.join(", "))
        };
        let (six, four) = (src(&[0., 0.5, 1., 1.5, 2., 2.5]), src(&[0., 1.5, 2., 2.5]));
        for wait in 0..3 {
            write(&view, cx, &six);
            view.update(cx, |o, cx| {
                (o.sel, o.many, o.reading) = (Some(2), vec![1, 2], true);
                o.excise(cx);
                assert!(o.note.contains("still being read") && o.banded(), "{}", o.note);
                o.reading = false;
                o.excise(cx);
                if wait == 0 {
                    o.excise(cx);
                }
            });
            cx.run_until_parked();
            assert_eq!(view.update(cx, |o, _| o.lines.join("\n")), four);
            if wait == 2 {
                settle(&view, cx);
            }
            view.update(cx, |o, cx| o.excise(cx));
            assert_eq!(state(&view, cx), (four.clone(), "click a clip to remove it".into()), "{wait}");
        }
    }

    // two clips with a dissolve between them count as on one track, so what follows them moves by the length of those
    // removed and no more; every dissolve beside a removed clip goes with it, at the start, middle and end of a cat;
    // plain delete leaves the same cat, and undo brings back the exact text
    #[gpui::test]
    fn dissolved_pairs_close(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "dissolved");
        let (a, b, mix) = ("v.trim(0.5, 2)", "v.trim(2, 3.5)", "dissolve(1)");
        let (one, two) = ("color('#111').for(1)", "color('#222').for(1)");
        let head = "settings({ size: [64, 36] })\nconst v = video('v.mp4')\n";
        let cat = |all: &[&str]| format!("cat(\n    {},\n  )", all.join(",\n    "));
        let more = "text('t').for(20),\n  sound('s.wav').at(2)";
        for (all, many, left, by) in [
            (vec![a, mix, b, one], vec![0, 1], vec![one], 3.),
            (vec![a, mix, b, one], vec![0], vec![b, one], 1.5),
            (vec![a, mix, b, one], vec![1], vec![a, one], 1.5),
            (vec![one, a, mix, b, two], vec![1, 2], vec![one, two], 3.),
            (vec![one, a, mix, b, two], vec![2], vec![one, a, two], 1.5),
            (vec![one, a, mix, b], vec![1, 2], vec![one], 3.),
            (vec![one, a, mix, b], vec![1], vec![one, b], 1.5),
            (vec![one, a, mix, b], vec![2], vec![one, a], 1.5),
            (vec![mix, a, mix, b, mix, two], vec![0, 1], vec![two], 3.),
            (vec![a, mix, b, mix, a, one], vec![0, 1], vec![a, one], 3.),
            (vec![a, mix, b, mix, a, one], vec![0, 2], vec![b, one], 3.),
        ] {
            let alone = |all: &[&str]| format!("{head}{}", cat(all));
            let within = |all: &[&str], at: f64| format!("{head}stack(\n  {},\n  {two}.at({at}),\n  {more},\n)", cat(all));
            for (src, closed, holed) in [
                (alone(&all), alone(&left), alone(&left)),
                (within(&all, 9.), within(&left, 9. - by), within(&left, 9.)),
            ] {
                for (key, want) in [("shift-backspace", closed), ("backspace", holed)] {
                    write(&view, cx, &src);
                    view.update(cx, |o, _| (o.sel, o.many) = (many.last().copied(), many.clone()));
                    cx.simulate_keystrokes(key);
                    assert_eq!(state(&view, cx), (want, String::new()), "{key} {many:?} {src}");
                    view.update(cx, |o, _| o.undo());
                    assert_eq!(state(&view, cx).0, src);
                }
            }
        }
        write(&view, cx, &format!("{head}{}", cat(&[a, mix, b, one])));
        let under = spot(&view, cx, "clip-0", 2.5);
        cx.simulate_click(under, Modifiers::default());
        assert!(view.update(cx, |o, _| o.gap().is_none() && o.sel.is_none()));
    }

    // a trim that also shortens the other clips the same call makes, or does not reach the length it should, is refused;
    // a clip beside it that fills the video follows
    #[test]
    fn trims_only_what_was_asked() {
        let script = scratch("ripple-only").join("edit.js");
        std::fs::write(&script, "").unwrap();
        let check = |was: &str, new: &str, len: f64| {
            let clips = origami_lang::peek(&script, was, origami_engine::footprint).unwrap().clips;
            let cut = Some((clips[0].z, len, 0.));
            super::shut(
                &script,
                (was, new.into()),
                &clips,
                &Default::default(),
                &Default::default(),
                cut,
                false,
            )
        };
        let twice = "const a = text('a').for(2)\nstack(a, a.at(2))";
        let odd = |got: Result<String, String>| got.unwrap_err().contains("cannot be trimmed here");
        assert!(odd(check(twice, &twice.replace("for(2)", "for(1)"), 1.)));
        assert!(odd(check(twice, &twice.replace("(a,", "(a.for(1.5),"), 1.)));
        let alone = twice.replace("(a,", "(a.for(1),");
        assert_eq!(check(twice, &alone, 1.), Ok(alone));
        let beside = "stack(text('a').for(4), text('b'))";
        let new = beside.replace("for(4)", "for(1)");
        assert_eq!(check(beside, &new, 1.), Ok(new));
    }

    // the old code is read again only when the timeline may not come from it
    #[test]
    fn reads_the_old_code_only_in_doubt() {
        let script = scratch("ripple-doubt").join("edit.js");
        std::fs::write(&script, "").unwrap();
        let new = "stack(text('a').for(1))";
        let clips = origami_lang::peek(&script, new, origami_engine::footprint).unwrap().clips;
        let close = |was: &str, current| {
            let none = (&Default::default(), &Default::default());
            super::shut(&script, (was, new.into()), &clips, none.0, none.1, None, current)
        };
        assert!(
            close("stack(text('a').for(1).at(3))", false)
                .unwrap_err()
                .contains("still behind the code")
        );
        assert!(close("stop(", false).is_err());
        assert_eq!(close("stop(", true), Ok(new.into()));
    }

    // when a film is replaced by a longer one, a gap is not closed by the old lengths: not before the script is read
    // again, and not when typing that was taken back kept it from being read
    #[gpui::test]
    fn a_replaced_film_closes_no_gap(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "replaced");
        let src = "cat(video('v.mp4'), text('b').for(1), text('c').for(1))";
        for typed in [false, true] {
            let film = |cx: &mut VisualTestContext, long: u32| {
                let path = view.update(cx, |o, _| o.script.with_file_name("v.mp4"));
                film(&path, &format!("color=red:s=64x36:r=30:d={long}"), &[]);
            };
            film(cx, 4);
            write(&view, cx, &format!("{src} "));
            write(&view, cx, src);
            if typed {
                view.update(cx, |o, _| o.draft(|o| o.lines.push("// more".into())));
                settle(&view, cx);
                film(cx, 7);
                settle(&view, cx);
                view.update(cx, |o, _| o.undo());
                settle(&view, cx);
            } else {
                film(cx, 7);
            }
            view.update(cx, |o, cx| {
                o.note.clear();
                (o.sel, o.many) = (Some(1), vec![1]);
                o.excise(cx);
            });
            cx.run_until_parked();
            let (text, note) = view.update(cx, |o, _| (o.lines.join("\n"), o.note.clone()));
            assert_eq!(text, src, "{typed}");
            assert!(note.contains("still behind the code"), "{typed}: {note}");
        }
    }

    // a film named without its extension may turn into another file, so the script is read again before a gap is closed
    #[gpui::test]
    fn short_names_are_read_again(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "short-names");
        let dir = view.update(cx, |o, _| o.script.parent().unwrap().to_path_buf());
        film(&dir.join("long.mp4"), "color=red:s=64x36:r=30:d=7", &[]);
        for films in ["video('v')", "video('v.mp4').for(1), video('v')"] {
            let src = format!("cat({films}, text('b').for(1), text('c').for(1))");
            write(&view, cx, &format!("{src} "));
            write(&view, cx, &src);
            std::fs::copy(dir.join("long.mp4"), dir.join("v")).unwrap();
            view.update(cx, |o, cx| {
                let b = o.tl.clips.iter().find(|c| c.src == "b").unwrap().z;
                (o.sel, o.many) = (Some(b), vec![b]);
                o.excise(cx);
            });
            cx.run_until_parked();
            let (text, note) = view.update(cx, |o, _| (o.lines.join("\n"), o.note.clone()));
            assert_eq!(text, src);
            assert!(note.contains("still behind the code"), "{films}: {note}");
            std::fs::remove_file(dir.join("v")).unwrap();
        }
    }

    // a script that goes on without a missing file is read again before a gap is closed, as the file may have come since
    #[gpui::test]
    fn caught_files_are_looked_for_again(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "caught");
        let src = "let a\ntry { a = video('late.mp4') } catch { a = color('#111').for(4) }\ncat(a, text('b').for(1), text('c').for(1))";
        write(&view, cx, &format!("{src} "));
        write(&view, cx, src);
        let late = view.update(cx, |o, _| o.script.with_file_name("late.mp4"));
        film(&late, "color=red:s=64x36:r=30:d=7", &[]);
        view.update(cx, |o, cx| {
            (o.sel, o.many) = (Some(1), vec![1]);
            o.excise(cx);
        });
        cx.run_until_parked();
        let (text, note) = view.update(cx, |o, _| (o.lines.join("\n"), o.note.clone()));
        assert_eq!(text, src);
        assert!(note.contains("still behind the code"), "{note}");
    }

    // a font named without its extension still leaves the script read only once: this one hides a clock from the check above, and a
    // second read of the old code would see another time and refuse
    #[gpui::test]
    fn named_fonts_are_read_once(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "named-fonts");
        for font in ["Helvetica", "Helvetica Neue"] {
            let late = "2 + globalThis['Da' + 'te'].now() % 1000 / 1000";
            let src = format!("stack(text('a', {{ font: '{font}' }}).for(1), text('b').for(1).at({late}), text('c').for(1).at(6))");
            write(&view, cx, &format!("{src} "));
            write(&view, cx, &src);
            view.update(cx, |o, cx| {
                (o.sel, o.many) = (Some(1), vec![1]);
                o.excise(cx);
            });
            cx.run_until_parked();
            let (text, note) = view.update(cx, |o, _| (o.lines.join("\n"), o.note.clone()));
            assert!(!text.contains("text('b')"), "{font}: {note}");
        }
    }

    // a script that draws random numbers, or reads the clock, is always read again before a gap is closed
    #[gpui::test]
    fn unsure_scripts_are_read_again(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "unsure");
        for at in ["2 + Math.random()", "2 + Date.now() % 1000 / 1000"] {
            let src = format!("stack(text('a').for(1), text('b').for(1).at({at}), text('c').for(1).at(6))");
            write(&view, cx, &src);
            view.update(cx, |o, cx| {
                (o.sel, o.many) = (Some(1), vec![1]);
                o.excise(cx);
            });
            cx.run_until_parked();
            let (text, note) = view.update(cx, |o, _| (o.lines.join("\n"), o.note.clone()));
            assert_eq!(text, src);
            assert!(note.contains("still behind the code"), "{note}");
        }
    }

    // every kind of file a script reads counts: after any one of them is written again, or is gone, the timeline is not
    // current, and a later read makes it current
    #[gpui::test]
    fn every_file_read_counts(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "kinds");
        let dir = view.update(cx, |o, _| o.script.parent().unwrap().to_path_buf());
        film(&dir.join("i.png"), "color=red:s=64x36:d=1", &["-frames:v", "1"]);
        std::fs::copy("/System/Library/Fonts/Supplemental/Arial.ttf", dir.join("f.ttf")).unwrap();
        std::fs::write(dir.join("c.srt"), "1\n00:00:00,000 --> 00:00:01,000\nhi\n").unwrap();
        let cube: String = (0..8).map(|i| format!("{} {} {}\n", i & 1, i >> 1 & 1, i >> 2)).collect();
        std::fs::write(dir.join("l.cube"), format!("LUT_3D_SIZE 2\n{cube}")).unwrap();
        let src = "stack(video('v.mp4').look('l.cube'), image('i.png').for(1), sound('s.wav'), captions('c.srt'), \
                   text('t', { font: 'f.ttf' }).for(1))";
        write(&view, cx, src);
        let same = |cx: &mut VisualTestContext| view.update(cx, |o, _| crate::several::same(&o.tl, &o.read.as_ref().unwrap().2));
        assert!(!same(cx));
        for (i, name) in ["v.mp4", "l.cube", "i.png", "s.wav", "c.srt", "f.ttf"].into_iter().enumerate() {
            write(&view, cx, &format!("{src}{}", " ".repeat(i % 2 + 1)));
            assert!(same(cx), "{name}");
            let (path, aside) = (dir.join(name), dir.join("aside"));
            std::fs::rename(&path, &aside).unwrap();
            assert!(!same(cx), "{name} gone");
            std::fs::copy(&aside, &path).unwrap();
            assert!(!same(cx), "{name}");
        }
    }
}
