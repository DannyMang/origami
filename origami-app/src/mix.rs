use crate::{
    Origami,
    clip::{Spot, between, block, clean, named, short, split, takes},
    mouse::down,
    site::{amend, args, blank, every, lists, word},
};
use gpui::Context;
use origami_engine::{cut, footprint};
use origami_lang::{Clip, Timeline, peek};
use std::{
    collections::{HashMap, HashSet},
    mem,
    path::Path,
    sync::Arc,
    time::{Duration, Instant},
};

type Span = (usize, usize);
type Cut = (u32, u32, f64);
type Row = Vec<(u32, f64, f64)>;
type Made = (Vec<usize>, String, Timeline, Vec<usize>);

struct Join {
    at: [usize; 2],
    pair: (Clip, Clip),
    mix: String,
}

struct Batch {
    lines: Vec<String>,
    tl: Arc<Timeline>,
    dirty: bool,
    cuts: Vec<Cut>,
    size: usize,
    done: usize,
    skipped: usize,
    why: String,
    since: Instant,
    held: (Option<u32>, Vec<u32>),
    to: Vec<usize>,
    failed: HashSet<(u32, u32)>,
}

impl Batch {
    fn skip(&mut self, why: String) {
        self.skipped += 1;
        if self.why.is_empty() {
            self.why = why;
        }
    }

    fn take(&mut self, tried: usize, made: Result<Made, String>) {
        match made {
            Ok((taken, text, tl, to)) => {
                self.to = self.to.iter().map(|z| to[*z]).collect();
                let (old, on) = (self.cuts.len(), |z: u32| to[z as usize]);
                let left = mem::take(&mut self.cuts)
                    .into_iter()
                    .enumerate()
                    .filter(|(i, _)| !taken.contains(i));
                let left = left.map(|(_, (a, b, len))| (on(a) as u32, on(b) as u32, len));
                self.failed = self
                    .failed
                    .iter()
                    .filter_map(|(a, b)| Some((*to.get(*a as usize)? as u32, *to.get(*b as usize)? as u32)))
                    .collect();
                self.cuts = left
                    .filter(|(a, b, _)| !mixed(&tl.clips[*a as usize], &tl.clips[*b as usize]))
                    .collect();
                (self.done, self.size) = (self.done + old - self.cuts.len(), tried * 2);
                (self.lines, self.tl, self.dirty) = (split(&text), Arc::new(tl), false);
            }
            Err(_) if tried > 1 => self.size = tried / 2,
            Err(why) => {
                let (a, b, _) = self.cuts.remove(0);
                self.failed.insert((a, b));
                self.skip(why);
            }
        }
    }

    fn tally(&self) -> String {
        let count = |n: usize, what: &str| format!("{n} {what}{}", if n == 1 { "" } else { "s" });
        let added = format!("{} added", count(self.done, "dissolve"));
        let skipped = match self.skipped {
            0 => added,
            n => format!("{added}, {} skipped", count(n, "cut")),
        };
        match (self.done, self.cuts.len()) {
            (0, 0) => format!("{skipped} \u{b7} {}", self.why),
            (_, 0) => skipped,
            (_, n) => format!("{skipped}, {} left \u{b7} {SLOW}", count(n, "cut")),
        }
    }
}

fn mixed(a: &Clip, b: &Clip) -> bool {
    a.dissolves.iter().any(|v| b.dissolves.iter().any(|w| w.5 == v.5))
}

fn start(lines: &[String], (rows, span): &Spot) -> usize {
    let row = &lines[rows.start];
    let col = span.as_ref().map_or(row.len() - row.trim_start().len(), |s| s.start);
    lines[..rows.start].iter().map(|l| l.len() + 1).sum::<usize>() + col
}

fn next(row: &Row, end: f64, near: f64) -> Option<u32> {
    let after = row[row.partition_point(|o| o.1 <= end - near)..].iter();
    let mut after = after.take_while(|o| o.1 < end + near);
    after.find(|o| o.2 > end + near).map(|o| o.0)
}

const PATIENCE: Duration = Duration::from_secs(10);
const SLOW: &str = "the script takes long to read, press \u{2318}T again for the rest";
const CHANGED: &str = "the script changed meanwhile, so nothing was dissolved";

fn lone(text: &str, at: usize) -> bool {
    text[..at].rsplit('\n').next().is_some_and(|l| l.trim().is_empty())
}

fn pad(text: &str, at: usize) -> &str {
    let row = &text[text[..at].rfind('\n').map_or(0, |i| i + 1)..at];
    &row[..row.len() - row.trim_start().len()]
}

fn homes(lines: &[String], text: &str, pos: usize) -> Vec<usize> {
    let (rows, code, mut out) = (clean(lines), blank(text), vec![pos]);
    let part = |c: &u8| c.is_ascii_alphanumeric() || b"_$.".contains(c);
    while let Some(row) = out.last().map(|at| text[..*at].matches('\n').count()) {
        let def = (0..=row)
            .rev()
            .find_map(|r| Some((r, named(&rows[r]).filter(|_| block(&rows, r).contains(&row))?)));
        let Some((def, name)) = def else { break };
        let from: usize = lines[..def].iter().map(|l| l.len() + 1).sum();
        let own = from..from + lines[def].find('=').unwrap_or(0);
        let ends = |i: usize| {
            !code
                .get(i + name.len())
                .is_some_and(|c| c.is_ascii_alphanumeric() || b"_$".contains(c))
        };
        let hit = |i: &usize| code[*i..].starts_with(name.as_bytes()) && (*i == 0 || !part(&code[i - 1])) && ends(*i) && !own.contains(i);
        let uses: Vec<usize> = (0..code.len()).filter(hit).collect();
        let [at] = uses[..] else { break };
        if out.contains(&at) {
            break;
        }
        out.push(at);
    }
    out
}

fn shared(code: &[u8], a: &[usize], b: &[usize]) -> Option<(usize, Span, Span)> {
    let pairs = a.iter().flat_map(|a| b.iter().map(move |b| (*a, *b)));
    pairs.into_iter().find_map(|(a, b)| {
        let holds = |(open, shut): &Span| (*open..*shut).contains(&a) && (*open..*shut).contains(&b);
        let list = lists(code).into_iter().filter(holds).max_by_key(|l| l.0)?;
        let all = args(code, list);
        let on = |at: usize| all.iter().copied().find(|(from, to)| (*from..*to).contains(&at));
        let (a, b) = (on(a)?, on(b)?);
        (a != b).then_some((list.0, a, b))
    })
}

fn untimed(item: &str) -> (String, String) {
    let (mut item, mut tail) = (item.to_string(), String::new());
    for op in ["at", "shift"] {
        for arg in every(&item, op).into_iter().map(|r| item[r].to_string()).collect::<Vec<_>>() {
            tail += &format!(".{op}({arg})");
            amend(&mut item, op, |_| String::new());
        }
    }
    (item, tail)
}

fn inside(item: &str) -> Option<&str> {
    let code = blank(item);
    let list = lists(&code).into_iter().find(|l| l.0 == 3 && l.1 + 1 == item.len())?;
    item.starts_with("cat(").then(|| &item[list.0 + 1..list.1])
}

fn rows(item: &str, pad: &str) -> String {
    let item = item.trim_end();
    let mut out = match item.trim_start_matches(' ').strip_prefix('\n') {
        Some(rows) => rows.to_string(),
        None => {
            let deeper = if item.contains('`') { "\n" } else { "\n  " };
            format!("{pad}  {}", item.trim_start().replace('\n', deeper))
        }
    };
    let last = blank(&out).iter().rposition(|c| !c.is_ascii_whitespace()).unwrap_or(0);
    if out.as_bytes()[last] != b',' {
        out.insert(last + 1, ',');
    }
    out + "\n"
}

fn patched(text: &str, mut edits: Vec<(Span, Option<String>)>) -> Option<String> {
    edits.sort_by_key(|e| e.0);
    edits.dedup_by_key(|e| e.0);
    if edits.windows(2).any(|e| e[0].0.1 > e[1].0.0) {
        return None;
    }
    let mut out = text.to_string();
    for ((mut from, mut to), new) in edits.into_iter().rev() {
        let Some(new) = new else {
            let (code, row) = (blank(&out), lone(&out, from));
            let after = to + code[to..].iter().take_while(|c| c.is_ascii_whitespace()).count();
            if code.get(after) == Some(&b',') {
                to = after + 1 + out[after + 1..].len() - out[after + 1..].trim_start_matches(' ').len();
            } else if let Some(head) = out[..from].trim_end().strip_suffix(',').filter(|_| !row) {
                from = head.len();
            }
            if row && out[to..].starts_with('\n') {
                (from, to) = (out[..from].rfind('\n').map_or(0, |i| i + 1), to + 1);
            }
            out.replace_range(from..to, "");
            continue;
        };
        out.replace_range(from..to, &new);
    }
    Some(out)
}

fn beside(text: &str, code: &[u8], (from, to): Span) -> (usize, [Span; 2]) {
    let empty = |c: &u8| c.is_ascii_whitespace();
    let last = code[..from].iter().rposition(|c| !empty(c)).map_or(0, |i| i + 1);
    let line = text[last..from].find('\n').map_or(from, |i| last + i + 1);
    let lead = text[line..from].trim_start();
    let lead = if lead.starts_with("//") || lead.starts_with("/*") {
        from - lead.len()
    } else {
        from
    };
    let comma = to + code[to..].iter().take_while(|c| empty(c)).count();
    let end = if code.get(comma) == Some(&b',') { comma + 1 } else { to };
    let stop = text[end..].find('\n').map_or(end, |i| end + i);
    let tail = text[end..stop].trim();
    let own = tail.starts_with("//") || tail.starts_with("/*") && tail.ends_with("*/");
    let gap = if end > to && !text[to..comma].trim().is_empty() {
        comma
    } else {
        to
    };
    let stop = if own && code[end..stop].iter().all(empty) { stop } else { end };
    (lead, [(to, gap), (end, stop)])
}

fn joined(
    text: &str,
    code: &[u8],
    spots: &[Span],
    items: &[&str],
    mixes: &[&str],
    place: usize,
    tail: &str,
) -> Vec<(Span, Option<String>)> {
    let pad = pad(text, spots[place].0);
    let near: Vec<(usize, [Span; 2])> = spots.iter().map(|s| beside(text, code, *s)).collect();
    let noted = near.iter().any(|(_, [gap, _])| gap.0 < gap.1);
    let tall = noted || near.iter().all(|n| lone(text, n.0)) || items.iter().any(|i| i.contains('\n'));
    let near: Vec<(usize, [Span; 2])> = near
        .into_iter()
        .zip(spots)
        .map(|(n, s)| if tall { n } else { (s.0, [(s.1, s.1); 2]) })
        .collect();
    let mut new = String::from(if tall { "cat(\n" } else { "cat(" });
    for (i, item) in items.iter().enumerate() {
        let mix = i.checked_sub(1).map(|i| mixes[i]);
        match tall {
            true => {
                let (lead, notes) = near[i];
                let above = if i == place { "" } else { &text[lead..spots[i].0] };
                new += &mix.map_or(String::new(), |mix| format!("{pad}  {mix},\n"));
                new.extend(
                    above
                        .lines()
                        .map(str::trim)
                        .filter(|l| !l.is_empty())
                        .map(|l| format!("{pad}  {l}\n")),
                );
                new += rows(item, pad).trim_end();
                for (from, to) in notes {
                    new += format!(" {}", text[from..to].trim()).trim_end();
                }
                new.push('\n');
            }
            false => new += &(mix.map_or(String::new(), |mix| format!(", {mix}, ")) + item.trim().trim_end_matches(',')),
        }
    }
    new += &format!("{}){tail}", if tall { pad } else { "" });
    let edit = |(i, spot): (usize, &Span)| match i == place {
        true => (*spot, Some(new.clone())),
        false => ((near[i].0, spot.1), None),
    };
    let notes = near.iter().flat_map(|n| n.1).filter(|n| n.0 < n.1);
    let notes = notes.map(|n| (n, Some(String::new())));
    spots.iter().enumerate().map(edit).chain(notes).collect()
}

fn met(tl: &Timeline, a: &Clip, b: &Clip) -> Option<(Clip, Clip)> {
    let same = |c: &Clip, o: &Clip| (c.kind, &c.src, &c.label) == (o.kind, &o.src, &o.label) && (c.src_in - o.src_in).abs() < 0.02;
    let all: Vec<Clip> = tl.clips.iter().map(between).collect();
    let mixed = |p: &Clip, q: &Clip| {
        p.dissolves
            .iter()
            .any(|v| v.3 > 0. && q.dissolves.iter().any(|w| w.2 > 0. && w.5 == v.5))
    };
    let firsts = all.iter().filter(|c| same(c, a));
    let mut pairs = firsts.flat_map(|p| all.iter().filter(|q| same(q, b)).map(move |q| (p, q)));
    pairs.find(|(p, q)| mixed(p, q)).map(|(p, q)| (p.clone(), q.clone()))
}

fn kept(old: &Timeline, new: &Timeline, pairs: &[(&Clip, &Clip)]) -> Option<Vec<usize>> {
    let half = 0.5 / old.fps.max(1) as f64;
    let near = |a: f64, b: f64| (a - b).abs() < half;
    let (was, now): (Vec<Clip>, Vec<Clip>) = (old.clips.iter().map(between).collect(), new.clips.iter().map(between).collect());
    if was.len() != now.len() || !near(old.duration, new.duration) {
        return None;
    }
    let mut free = vec![true; now.len()];
    let mut to = vec![];
    for c in &was {
        let same = |o: &Clip| {
            (c.kind, &c.src, &c.label, c.gain, &c.color) == (o.kind, &o.src, &o.label, o.gain, &o.color)
                && near(c.start, o.start)
                && near(c.end, o.end)
                && near(c.src_in, o.src_in)
        };
        let i = (0..now.len()).find(|i| free[*i] && same(&now[*i]))?;
        free[i] = false;
        to.push(i);
    }
    let over = |c: &Clip, o: &Clip| c.video && o.video && c.end.min(o.end) - c.start.max(o.start) > half;
    let turned = |i: usize| (0..i).any(|j| to[j] > to[i] && over(&was[i], &was[j]));
    if (0..was.len()).any(turned) {
        return None;
    }
    let at = |c: &Clip| was.iter().position(|o| o.z == c.z).map(|i| &now[to[i]]);
    let all = pairs.iter().all(|(a, b)| at(a).zip(at(b)).is_some_and(|(p, q)| mixed(p, q)));
    all.then_some(to)
}

fn ahead(text: &str, at: usize, mix: &str) -> (Span, Option<String>) {
    let gap = if lone(text, at) {
        format!(",\n{}", pad(text, at))
    } else {
        ", ".into()
    };
    ((at, at), Some(format!("{mix}{gap}")))
}

fn blended(script: &Path, text: &str, old: &Timeline, Join { at, pair: (a, b), mix }: &Join) -> Result<Made, String> {
    let code = blank(text);
    let stays = || {
        format!(
            "{} and {} cannot be mixed from the timeline without changing other clips, so nothing changed",
            a.name(),
            b.name()
        )
    };
    let lines = split(text);
    let at = at.map(|at| homes(&lines, text, at));
    let (open, x, y) = shared(&code, &at[0], &at[1]).ok_or_else(stays)?;
    let read = |src: &str| peek(script, src, footprint);
    let fits = |new: String, tl: Timeline| kept(old, &tl, &[(a, b)]).map(|to| (vec![0], new, tl, to));
    if word(&code, open) == b"cat" {
        let new = patched(text, vec![ahead(text, y.0, mix)]).ok_or_else(stays)?;
        let tl = read(&new).map_err(|e| format!("nothing changed, the script would stop: {e}"))?;
        return fits(new, tl).ok_or_else(stays);
    }
    let ((one, tail), (two, _)) = (untimed(&text[x.0..x.1]), untimed(&text[y.0..y.1]));
    let made = |one: &str, two: &str, place: usize, tail: &str| {
        let edits = joined(text, &code, &[x, y], &[one, two], &[mix], place, tail);
        let new = patched(text, edits)?;
        let tl = read(&new).ok()?;
        Some((new, tl))
    };
    let flat = (inside(&one).unwrap_or(&one), inside(&two).unwrap_or(&two));
    for (one, two) in [flat, (&one[..], &two[..])] {
        for place in [0, 1] {
            if let Some(got) = made(one, two, place, &tail).and_then(|(new, tl)| fits(new, tl)) {
                return Ok(got);
            }
        }
    }
    let placed = |item: &str, t: f64| {
        let mut item = item.to_string();
        amend(&mut item, "at", |_| short(t));
        item
    };
    for place in [0, 1] {
        let made = |cat: f64, next: f64| made(&placed(&one, 0.), &placed(&two, next), place, &format!(".at({})", short(cat)));
        let (cat, next) = (a.start, a.end - a.start);
        let Some((p, q)) = made(cat, next).and_then(|(_, tl)| met(&tl, a, b)) else {
            continue;
        };
        let by = a.start - p.start;
        let new = made(cat + by, next + b.start - q.start - by);
        if let Some(got) = new.and_then(|(new, tl)| fits(new, tl)) {
            return Ok(got);
        }
    }
    Err(stays())
}

fn together(script: &Path, text: &str, old: &Timeline, joins: &[Join]) -> Result<Made, String> {
    if let [one] = joins {
        return blended(script, text, old, one);
    }
    let (code, lines) = (blank(text), split(text));
    let known: HashMap<usize, Vec<usize>> = joins.iter().flat_map(|j| j.at).map(|at| (at, homes(&lines, text, at))).collect();
    let spots = joins.iter().map(|j| shared(&code, &known[&j.at[0]], &known[&j.at[1]]));
    let found: Vec<(usize, (usize, Span, Span))> = spots.enumerate().filter_map(|(i, s)| Some((i, s?))).collect();
    let (cats, stacks): (Vec<_>, Vec<_>) = found.into_iter().partition(|(_, s)| word(&code, s.0) == b"cat");
    let mut runs: Vec<(usize, Vec<Span>, Vec<usize>)> = vec![];
    for (i, (open, x, y)) in stacks {
        match runs.last_mut().filter(|r| r.0 == open && r.1.last() == Some(&x)) {
            Some(run) => {
                run.1.push(y);
                run.2.push(i);
            }
            None => runs.push((open, vec![x, y], vec![i])),
        }
    }
    let tries = if cats.is_empty() { vec![false, true] } else { vec![false] };
    for last in tries {
        let run = |(_, spots, on): &(usize, Vec<Span>, Vec<usize>)| {
            let items: Vec<(String, String)> = spots.iter().map(|s| untimed(&text[s.0..s.1])).collect();
            let flat: Vec<&str> = items.iter().map(|i| inside(&i.0).unwrap_or(&i.0)).collect();
            let mixes: Vec<&str> = on.iter().map(|i| joins[*i].mix.as_str()).collect();
            joined(text, &code, spots, &flat, &mixes, if last { on.len() } else { 0 }, &items[0].1)
        };
        let (taken, edits): (Vec<usize>, Vec<_>) = match cats.is_empty() {
            true => (runs.iter().flat_map(|r| r.2.clone()).collect(), runs.iter().flat_map(run).collect()),
            false => {
                let edit = |(i, (_, _, y)): &(usize, (usize, Span, Span))| ahead(text, y.0, &joins[*i].mix);
                (cats.iter().map(|c| c.0).collect(), cats.iter().map(edit).collect())
            }
        };
        let pairs: Vec<(&Clip, &Clip)> = taken.iter().map(|i| (&joins[*i].pair.0, &joins[*i].pair.1)).collect();
        if let Some(new) = patched(text, edits).filter(|_| !taken.is_empty())
            && let Ok(tl) = peek(script, &new, footprint)
            && let Some(to) = kept(old, &tl, &pairs)
        {
            return Ok((taken, new, tl, to));
        }
    }
    Err(String::new())
}

impl Origami {
    fn rows_by_cut(&self) -> Vec<Row> {
        let bare = |(z, ..): (u32, f64, f64)| {
            let c = &self.tl.clips[z as usize];
            let (start, len) = cut(c);
            c.video.then_some((z, start, start + len))
        };
        let sorted = |row: Row| {
            let mut row: Row = row.into_iter().filter_map(bare).collect();
            row.sort_by(|a, b| a.1.total_cmp(&b.1));
            row
        };
        self.joined_up(false).into_iter().map(sorted).collect()
    }

    fn overlap(&self, c: &Clip, b: &Clip, lead: f64) -> Result<f64, String> {
        let room = (cut(c).1 - takes(c).0 - lead).min(cut(b).1 - takes(b).1);
        let len = down((2. * room).min(1.), 100.);
        match len < 2. / self.fps() {
            true => Err(format!("{} and {} are too short to dissolve", c.name(), b.name())),
            false => Ok(len),
        }
    }

    pub fn pair(&self, c: &Clip) -> Result<(Clip, f64), String> {
        if !c.video {
            return Err(format!(
                "{} has no picture to dissolve: drag the dots at its ends to fade it",
                c.name()
            ));
        }
        let rows = self.rows_by_cut();
        let after = |row: &Row| next(row, row.iter().find(|o| o.0 == c.z)?.2, 0.5 / self.fps());
        let Some(b) = rows.iter().find_map(after).map(|z| &self.tl.clips[z as usize]) else {
            return Err(format!(
                "no clip follows {} directly on its track, so there is nothing to dissolve into",
                c.name()
            ));
        };
        if mixed(c, b) {
            return Err(format!("{} already dissolves into {}", c.name(), b.name()));
        }
        self.overlap(c, b, 0.).map(|len| (b.clone(), len))
    }

    fn batch(&self) -> Result<Batch, String> {
        let picked: HashSet<u32> = self.several().iter().map(|c| c.z).collect();
        let mut now = Batch {
            lines: self.lines.clone(),
            tl: self.tl.clone(),
            dirty: self.dirty,
            cuts: vec![],
            size: usize::MAX,
            done: 0,
            skipped: 0,
            why: String::new(),
            since: Instant::now(),
            held: (self.sel, self.many.clone()),
            to: (0..self.tl.clips.len()).collect(),
            failed: self.tried.clone(),
        };
        let mut why = "no two selected clips follow each other directly, so there is nothing to dissolve";
        for row in self.rows_by_cut() {
            let mut lead = HashMap::new();
            for (z, _, end) in row.iter().filter(|o| picked.contains(&o.0)) {
                let Some(to) = next(&row, *end, 0.5 / self.fps()).filter(|to| picked.contains(to)) else {
                    continue;
                };
                let (c, b) = (&self.tl.clips[*z as usize], &self.tl.clips[to as usize]);
                if mixed(c, b) {
                    why = "the selected clips already dissolve into each other";
                    continue;
                }
                match self.overlap(c, b, lead.get(z).copied().unwrap_or(0.)) {
                    Ok(len) => {
                        lead.insert(to, len / 2.);
                        now.cuts.push((*z, to, len));
                    }
                    Err(why) => now.skip(why),
                }
            }
        }
        now.cuts.sort_by_key(|(a, b, _)| self.tried.contains(&(*a, *b)));
        match now.cuts.is_empty() && now.skipped == 0 {
            true => Err(why.into()),
            false => Ok(now),
        }
    }

    pub fn mixes(&self) -> bool {
        match self.banded() {
            true => self.batch().is_ok_and(|b| !b.cuts.is_empty()),
            false => self.focused().is_some_and(|c| self.pair(c).is_ok()),
        }
    }

    fn lend(&mut self, now: &mut Batch) {
        mem::swap(&mut self.lines, &mut now.lines);
        mem::swap(&mut self.tl, &mut now.tl);
        mem::swap(&mut self.dirty, &mut now.dirty);
    }

    fn joins(&mut self, now: &mut Batch) -> Vec<Join> {
        let (code, mut known, mut joins) = (clean(&now.lines), HashMap::new(), vec![]);
        self.lend(now);
        for (a, b, len) in mem::take(&mut now.cuts) {
            if joins.len() >= now.size {
                now.cuts.push((a, b, len));
                continue;
            }
            let pair = [a, b].map(|z| between(&self.tl.clips[z as usize]));
            let at = [&pair[0], &pair[1]].map(|c| {
                *known.entry(c.z).or_insert_with(|| {
                    let found = self.using(c.clone(), "dissolve", &code);
                    found.map(|(_, spot, _)| start(&self.lines, &spot))
                })
            });
            let [Some(one), Some(two)] = at else {
                now.skip(mem::take(&mut self.note));
                continue;
            };
            let [a_clip, b_clip] = pair;
            joins.push(Join {
                at: [one, two],
                pair: (a_clip, b_clip),
                mix: format!("dissolve({})", short(len)),
            });
            now.cuts.push((a, b, len));
        }
        self.lend(now);
        joins
    }

    fn blend(&mut self, was: Vec<String>, mut now: Batch, cx: &mut Context<Self>) {
        let late = now.since.elapsed() > PATIENCE && now.done + now.skipped > 0;
        let joins = if late { vec![] } else { self.joins(&mut now) };
        if joins.is_empty() {
            self.checks -= 1;
            self.tried = mem::take(&mut now.failed);
            if now.done > 0 {
                self.drop_drag();
                self.change(|this| this.lines = now.lines.clone());
                if self.lines == was {
                    return;
                }
                match now.cuts.is_empty() && self.sel == now.held.0 && self.many == now.held.1 {
                    true => (self.sel, self.unpicked, self.many) = (None, true, vec![]),
                    false => self.carry = Some((self.lines.clone(), now.to.clone())),
                }
            }
            return self.note = now.tally();
        }
        let (script, text, old, tried) = (self.script.clone(), now.lines.join("\n"), now.tl.clone(), joins.len());
        let work = async move { together(&script, &text, &old, &joins) };
        Self::job(cx, work, move |this, made, cx| {
            if this.lines != was {
                this.checks -= 1;
                this.note = CHANGED.into();
            } else {
                now.take(tried, made);
                this.blend(was, now, cx);
            }
            cx.notify();
        });
    }

    pub fn mix(&mut self, cx: &mut Context<Self>) {
        if self.banded() {
            self.note.clear();
            if self.behind() {
                return self.note = self.unread("dissolve");
            }
            if self.locked() {
                return;
            }
            return match self.batch() {
                Ok(now) => {
                    self.checks += 1;
                    self.blend(self.lines.clone(), now, cx)
                }
                Err(why) => self.note = why,
            };
        }
        let found = self.focused().map(|c| self.pair(c));
        let Some((a, spot, _)) = self.usage("dissolve") else { return };
        let (b, len) = match found {
            Some(Ok(found)) => found,
            Some(Err(why)) => return self.note = why,
            None => return,
        };
        let b = between(&b);
        let Some((_, next, _)) = self.used(b.clone(), "dissolve") else {
            return;
        };
        let a = self.tl.clips.iter().find(|c| c.z == a.z).map_or(a.clone(), between);
        let (was, text, old, script) = (self.lines.clone(), self.lines.join("\n"), self.tl.clone(), self.script.clone());
        let join = Join {
            at: [&spot, &next].map(|s| start(&was, s)),
            pair: (a.clone(), b),
            mix: format!("dissolve({})", short(len)),
        };
        let work = async move { blended(&script, &text, &old, &join) };
        self.checks += 1;
        Self::job(cx, work, move |this, made, cx| {
            this.checks -= 1;
            match made {
                _ if this.lines != was => this.note = CHANGED.into(),
                Err(why) => this.note = why,
                Ok((_, text, tl, to)) => {
                    this.drop_drag();
                    let new = between(&tl.clips[to[a.z as usize]]);
                    this.change(|this| this.lines = split(&text));
                    if this.lines != was {
                        this.carry = Some((this.lines.clone(), to));
                        this.cuts.push(([(was, a), (this.lines.clone(), new)], false));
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
        clip::between,
        tests::{film, scratch, settle, shown},
    };
    use gpui::{Entity, TestAppContext, VisualTestContext};

    const DEF: &str = "const v = video(\"v.mp4\")\n";

    fn open<'a>(cx: &'a mut TestAppContext, name: &str) -> (Entity<Origami>, &'a mut VisualTestContext) {
        let path = scratch(&format!("mix-{name}")).join("edit.js");
        film(
            &path.with_file_name("v.mp4"),
            "color=red:s=64x36:r=30:d=9",
            &["-f", "lavfi", "-i", "sine=d=9"],
        );
        std::fs::write(&path, "stack()").unwrap();
        shown(cx, true, |o, cx| o.open(path, cx))
    }

    type Spans = Vec<(String, i64, i64, usize)>;

    fn mixed(view: &Entity<Origami>, cx: &mut VisualTestContext, src: &str, z: u32) -> (String, usize, String, [Spans; 2], bool) {
        settle(view, cx);
        view.update(cx, |o, _| {
            (o.lines, o.past, o.tracks) = (src.lines().map(String::from).collect(), Default::default(), Default::default());
            o.store();
        });
        settle(view, cx);
        let spans = |o: &Origami| {
            assert!(o.err.is_empty(), "{src}: {}", o.err);
            let near = |t: f64| (t * 1e3).round() as i64;
            let row = |c| (between(c), c.dissolves.len());
            let mut all: Spans =
                o.tl.clips
                    .iter()
                    .map(row)
                    .map(|(c, n)| (c.label, near(c.start), near(c.end), n))
                    .collect();
            all.sort_by_key(|s| (s.1, s.0.clone()));
            all
        };
        let picked = |o: &Origami| o.opened().map(|c| (c.label.clone(), between(c).start));
        let (was, held) = view.update(cx, |o, _| {
            (o.sel, o.many, o.note) = (Some(z), vec![], String::new());
            (spans(o), picked(o))
        });
        cx.simulate_keystrokes("cmd-t");
        settle(view, cx);
        settle(view, cx);
        view.update(cx, |o, _| {
            (o.lines.join("\n"), o.past.len(), o.note.clone(), [was, spans(o)], picked(o) == held)
        })
    }

    fn bare(spans: &Spans) -> Vec<(String, i64, i64)> {
        spans.iter().map(|s| (s.0.clone(), s.1, s.2)).collect()
    }

    // cmd+t writes a dissolve of a second between two clips that follow each other, in a cat and in a stack, where the two
    // go into a cat of their own; names, nested lists, comments, several rows and one row all work, each clip stays where it
    // was, the first clip stays selected, and one undo takes it back
    #[gpui::test]
    fn neighbours_dissolve(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "neighbours");
        let (a, b) = ("text(\"a\").for(4)", "text(\"b\").for(5)");
        for (src, z, want) in [
            (
                format!("cat(\n  {a},\n  {b},\n)"),
                0,
                format!("cat(\n  {a},\n  dissolve(1),\n  {b},\n)"),
            ),
            (format!("cat({a}, {b})"), 0, format!("cat({a}, dissolve(1), {b})")),
            (
                format!("{DEF}cat(\n  v.trim(0, 0.4), // one\n  v\n    .trim(2, 6),\n)"),
                0,
                format!("{DEF}cat(\n  v.trim(0, 0.4), // one\n  dissolve(0.8),\n  v\n    .trim(2, 6),\n)"),
            ),
            (
                format!("cat(\n  {a},\n  dissolve(1),\n  text(\"m\").for(0.8),\n  {b},\n)"),
                1,
                format!("cat(\n  {a},\n  dissolve(1),\n  text(\"m\").for(0.8),\n  dissolve(0.6),\n  {b},\n)"),
            ),
            (
                format!("stack(\n  {a}.at(1), // one\n  {b}.at(5),\n  text(\"c\").for(9),\n)"),
                0,
                format!("stack(\n  cat(\n    {a}, // one\n    dissolve(1),\n    {b},\n  ).at(1),\n  text(\"c\").for(9),\n)"),
            ),
            (
                format!("stack({b}.at(4), {a}, text(\"c\").for(9))"),
                1,
                format!("stack(cat({a}, dissolve(1), {b}), text(\"c\").for(9))"),
            ),
            (
                format!("const t = 1\nstack(\n  {a}.at(t).shift(1),\n  text(\"b\")\n    .for(5)\n    .at(6),\n)"),
                0,
                format!("const t = 1\nstack(\n  cat(\n    {a},\n    dissolve(1),\n    text(\"b\")\n      .for(5),\n  ).at(t).shift(1),\n)"),
            ),
            (
                format!("stack(\n  cat(\n    {a},\n    dissolve(1),\n    {b},\n  ).at(1),\n  text(\"c\").for(2).at(10),\n)"),
                1,
                format!("stack(\n  cat(\n    {a},\n    dissolve(1),\n    {b},\n    dissolve(1),\n    text(\"c\").for(2),\n  ).at(1),\n)"),
            ),
            (
                format!("const a = {a}.at(2)\nconst b = {b}.at(6)\nstack(\n  a,\n  b,\n  text(\"c\").for(12),\n)"),
                0,
                format!(
                    "const a = {a}.at(2)\nconst b = {b}.at(6)\nstack(\n  cat(\n    a,\n    dissolve(1),\n    b,\n  ),\n  text(\"c\").for(12),\n)"
                ),
            ),
            (
                format!("const a = {a}.at(2)\nstack(\n  a,\n  {b}.at(6),\n)"),
                0,
                format!("const a = {a}.at(2)\nstack(\n  cat(\n    a.at(0),\n    dissolve(1),\n    {b}.at(4),\n  ).at(2),\n)"),
            ),
            (
                format!("const a = cat(text(\"x\").for(1), {a})\nstack(\n  a,\n  {b}.at(5),\n)"),
                1,
                format!("const a = cat(text(\"x\").for(1), {a})\nstack(\n  cat(\n    a,\n    dissolve(1),\n    {b},\n  ),\n)"),
            ),
            (
                format!("stack(\n  {a}, // one\n  {b}.at(4) /* note */,\n)"),
                0,
                format!("stack(\n  cat(\n    {a}, // one\n    dissolve(1),\n    {b}, /* note */\n  ),\n)"),
            ),
            (
                format!("stack({a} /* first */, {b}.at(4) /* note */, text(\"c\").for(9))"),
                0,
                format!("stack(cat(\n  {a}, /* first */\n  dissolve(1),\n  {b}, /* note */\n), text(\"c\").for(9))"),
            ),
            (
                format!("{DEF}stack(\n  v.trim(0, 4).volume(0.5),\n  v.trim(5, 9).at(4), // two\n)"),
                0,
                format!("{DEF}stack(\n  cat(\n    v.trim(0, 4).volume(0.5),\n    dissolve(1),\n    v.trim(5, 9), // two\n  ),\n)"),
            ),
            (
                format!("cat(\n  cat(text(\"x\").for(1), {a}),\n  {b},\n)"),
                1,
                format!("cat(\n  cat(text(\"x\").for(1), {a}),\n  dissolve(1),\n  {b},\n)"),
            ),
        ] {
            let (text, past, note, [was, now], stays) = mixed(&view, cx, &src, z);
            assert_eq!((text.as_str(), past, note.as_str()), (want.as_str(), 1, ""), "{src}");
            assert_eq!(bare(&was), bare(&now), "{src}");
            let mixes = |spans: &Spans| spans.iter().map(|s| s.3).sum::<usize>();
            assert!(mixes(&now) >= mixes(&was) + 2 && stays, "{src}");
            view.update(cx, |o, _| o.undo());
            assert_eq!(view.update(cx, |o, _| o.lines.join("\n")), src);
        }
    }

    // a clip with nothing right after it, one that dissolves already, a sound, clips made in a loop and a text that lies
    // between the two in depth are left alone with a reason
    #[gpui::test]
    fn others_are_left_alone(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "alone");
        let (a, b) = ("text(\"a\").for(4)", "text(\"b\").for(5)");
        for (src, z, why) in [
            (format!("stack(\n  {a},\n  {b}.at(4.5),\n)"), 0, "no clip follows a directly"),
            (format!("cat(\n  {a},\n  {b},\n)"), 1, "no clip follows b directly"),
            (
                format!("cat(\n  {a},\n  dissolve(0.5),\n  {b},\n)"),
                0,
                "a already dissolves into b",
            ),
            (
                "stack(\n  sound(\"v.mp4\").trim(0, 1),\n  sound(\"v.mp4\").trim(1, 2).at(1),\n)".into(),
                0,
                "has no picture",
            ),
            ("cat(...[1, 2].map(t => text(\"t\").for(t)))".into(), 0, "holds more than t"),
            (
                format!("stack(\n  {a},\n  color(\"#111\").for(4).at(2),\n  {b}.at(4),\n)"),
                0,
                "without changing other clips",
            ),
        ] {
            let (text, past, note, ..) = mixed(&view, cx, &src, z);
            assert!(text == src && past == 0 && note.contains(why), "{src}\n{text}\n{note}");
        }
    }

    // cmd+t does nothing with the type tool or a caret in the code, and pressed right after another edit it waits its turn
    #[gpui::test]
    fn the_key_keeps_out_of_text(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "key");
        let src = "cat(\n  text(\"a\").for(4),\n  text(\"b\").for(5),\n)";
        mixed(&view, cx, src, 1);
        view.update(cx, |o, _| (o.sel, o.pen) = (Some(0), true));
        cx.simulate_keystrokes("cmd-t");
        view.update(cx, |o, _| (o.pen, o.cursor) = (false, Some((1, 2))));
        cx.simulate_keystrokes("cmd-t");
        settle(&view, cx);
        assert_eq!(view.update(cx, |o, _| o.lines.join("\n")), src);
        view.update(cx, |o, _| (o.cursor, o.sel) = (None, Some(0)));
        cx.simulate_keystrokes("cmd-d cmd-t");
        for _ in 0..6 {
            settle(&view, cx);
        }
        let want = src.replace("  text(\"b\")", "  text(\"a\").for(4),\n  dissolve(1),\n  text(\"b\")");
        assert_eq!(view.update(cx, |o, _| (o.lines.join("\n"), o.past.len())), (want, 2));
    }

    fn all(view: &Entity<Origami>, cx: &mut VisualTestContext, src: &str, pick: Option<&[u32]>) -> (String, usize, String) {
        settle(view, cx);
        view.update(cx, |o, _| {
            (o.lines, o.past, o.tracks) = (src.lines().map(String::from).collect(), Default::default(), Default::default());
            o.store();
        });
        settle(view, cx);
        let cuts = |o: &Origami| {
            assert!(o.err.is_empty(), "{src}: {}", o.err);
            let near = |t: f64| (t * 1e3).round() as i64;
            let mut all: Vec<_> =
                o.tl.clips
                    .iter()
                    .map(between)
                    .map(|c| (near(c.start), near(c.end), c.label))
                    .collect();
            all.sort();
            all
        };
        let was = view.update(cx, |o, _| {
            (o.sel, o.many, o.unpicked) = (None, vec![], false);
            if let Some(pick) = pick {
                (o.sel, o.many) = (pick.last().copied(), pick.to_vec());
            }
            cuts(o)
        });
        cx.simulate_keystrokes(if pick.is_some() { "cmd-t" } else { "cmd-a cmd-t" });
        for _ in 0..200 {
            settle(view, cx);
            if view.update(cx, |o, _| !o.waits()) {
                break;
            }
        }
        view.update(cx, |o, _| {
            assert!(!o.waits() && cuts(o) == was, "{src}");
            (o.lines.join("\n"), o.past.len(), o.note.clone())
        })
    }

    // cmd+a then cmd+t dissolves every cut between the clips in one undo step, however the script lists them; a cut that
    // cannot be dissolved is skipped and counted, clips that are not selected or do not touch are left alone, and when
    // nothing could be dissolved the reason is given
    #[gpui::test]
    fn selected_cuts_dissolve(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "all");
        let (a, b, c) = ("text(\"a\").for(4)", "text(\"b\").for(5)", "text(\"c\").for(3)");
        let tall = |pad: &str, mixes: [&str; 2]| {
            let mix = |m: &str| if m.is_empty() { String::new() } else { format!("{pad}{m},\n") };
            format!("{pad}{a},\n{}{pad}{b},\n{}{pad}{c},\n", mix(mixes[0]), mix(mixes[1]))
        };
        let one = "dissolve(1)";
        let loops = "text(\"t\").for(2)";
        for (src, pick, want, note) in [
            (
                format!("cat(\n{})", tall("  ", ["", ""])),
                None,
                format!("cat(\n{})", tall("  ", [one, one])),
                "2 dissolves added",
            ),
            (
                format!("cat({a}, {b}, {c})"),
                None,
                format!("cat({a}, {one}, {b}, {one}, {c})"),
                "2 dissolves added",
            ),
            (
                format!("cat({a}, {b}, {c})"),
                Some(&[1, 2][..]),
                format!("cat({a}, {b}, {one}, {c})"),
                "1 dissolve added",
            ),
            (
                format!("const a = {a}\nconst b = {b}\nconst c = {c}\nstack(\n  cat(a, b, c),\n  text(\"title\").for(2).at(1),\n)"),
                None,
                format!(
                    "const a = {a}\nconst b = {b}\nconst c = {c}\nstack(\n  cat(a, {one}, b, {one}, c),\n  text(\"title\").for(2).at(1),\n)"
                ),
                "2 dissolves added",
            ),
            (
                format!("stack(\n  {a}.at(1),\n  {b}.at(5),\n  {c}.at(10), // last\n)"),
                None,
                format!(
                    "stack(\n  cat(\n{}  ).at(1),\n)",
                    tall("    ", [one, one]).replace(&format!("{c},"), &format!("{c}, // last"))
                ),
                "2 dissolves added",
            ),
            (
                format!(
                    "stack(\n  // first\n  {a}, // one\n  // second,\n  // of two rows\n  {b}.at(4) /* gap */, /* two */\n  /* three */ {c}.at(9)\n)"
                ),
                None,
                format!(
                    "stack(\n  // first\n  cat(\n    {a}, // one\n    {one},\n    // second,\n    // of two rows\n    {b}, /* gap */ /* two */\n    {one},\n    /* three */\n    {c},\n  ),\n)"
                ),
                "2 dissolves added",
            ),
            (
                format!("stack({c}.at(9), {a}, {b}.at(4))"),
                None,
                format!("stack(cat({a}, {one}, {b}, {one}, {c}))"),
                "2 dissolves added",
            ),
            (
                format!("stack(cat({a}, {b}), {c}.at(9))"),
                None,
                format!("stack(cat({a}, {one}, {b}, {one}, {c}))"),
                "2 dissolves added",
            ),
            (
                format!("{DEF}stack(\n  v.trim(0, 4),\n  v.trim(4, 8).at(4),\n  sound(\"v.mp4\").at(1),\n)"),
                None,
                format!("{DEF}stack(\n  cat(\n    v.trim(0, 4),\n    {one},\n    v.trim(4, 8),\n  ),\n  sound(\"v.mp4\").at(1),\n)"),
                "1 dissolve added",
            ),
            (
                format!("cat(\n  {a},\n  {b},\n  ...[1, 2].map(() => {loops}),\n)"),
                None,
                format!("cat(\n  {a},\n  {one},\n  {b},\n  ...[1, 2].map(() => {loops}),\n)"),
                "1 dissolve added, 2 cuts skipped",
            ),
            (
                format!("cat({a}, text(\"m\").for(0.8), {b}, text(\"n\").for(0.03), {c})"),
                None,
                format!("cat({a}, {one}, text(\"m\").for(0.8), dissolve(0.6), {b}, text(\"n\").for(0.03), {c})"),
                "2 dissolves added, 2 cuts skipped",
            ),
            (
                format!("cat({a}, dissolve(0.5), {b}, {c})"),
                None,
                format!("cat({a}, dissolve(0.5), {b}, {one}, {c})"),
                "1 dissolve added",
            ),
        ] {
            let (text, past, said) = all(&view, cx, &src, pick);
            assert_eq!((text.as_str(), past, said.as_str()), (want.as_str(), 1, note), "{src}");
            view.update(cx, |o, _| {
                assert!(o.sel.is_none() && o.many.is_empty() && o.focused().is_none());
                o.undo();
                assert_eq!(o.lines.join("\n"), src);
            });
        }
        for (src, why) in [
            (
                format!("cat({a}, {one}, {b})"),
                "the selected clips already dissolve into each other",
            ),
            (format!("stack({a}, {b}.at(6))"), "no two selected clips follow each other directly"),
            (
                "cat(...[1, 2].map(t => text(\"t\").for(t)))".into(),
                "0 dissolves added, 1 cut skipped \u{b7} line 1 holds more than t",
            ),
        ] {
            let (text, past, note) = all(&view, cx, &src, None);
            assert!(text == src && past == 0 && note.starts_with(why), "{src}\n{text}\n{note}");
        }
    }

    // clips clicked while the cuts are being dissolved stay selected, one or several, and the rest of the edit is still one
    // undo step
    #[gpui::test]
    fn a_click_during_the_dissolves_counts(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "click");
        let src = "cat(\n  text(\"a\").for(4),\n  text(\"b\").for(5),\n  text(\"c\").for(3),\n)";
        for pick in [vec![1], vec![0, 1]] {
            mixed(&view, cx, src, 2);
            view.update(cx, |o, cx| {
                o.every();
                o.mix(cx);
                assert_eq!(o.checks, 1);
                o.single(1);
                o.many = pick.clone();
            });
            for _ in 0..6 {
                settle(&view, cx);
            }
            view.update(cx, |o, _| {
                assert_eq!((o.note.as_str(), o.past.len()), ("2 dissolves added", 1));
                assert_eq!((o.sel, o.many.clone()), (Some(1), pick));
            });
        }
        for pick in [vec![2], vec![1, 2]] {
            mixed(&view, cx, src, 2);
            view.update(cx, |o, cx| {
                o.single(0);
                o.mix(cx);
                (o.sel, o.many) = (Some(2), pick.clone());
            });
            settle(&view, cx);
            settle(&view, cx);
            view.update(cx, |o, _| {
                assert_eq!(
                    (o.sel, o.several().len(), o.past.len()),
                    (Some(2), pick.len() / 2 * 2, 1),
                    "{}",
                    o.note
                );
            });
        }
    }

    // when reading the script takes too long the cuts done so far are written, the note counts the ones never tried apart
    // from the skipped ones and says how to go on, and the clips stay selected so that cmd+t does the rest
    #[gpui::test]
    fn cuts_left_over_are_done_next(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "slow");
        let row = |s: &str| format!("text(\"{s}\").for(4)");
        let (a, b, c) = (row("a"), row("b"), row("c"));
        let more = "the script takes long to read, press \u{2318}T again for the rest";
        for (src, last, half, want) in [
            (
                format!("cat({a}, {b}, {c})"),
                2,
                format!("cat({a}, dissolve(1), {b}, {c})"),
                format!("cat({a}, dissolve(1), {b}, dissolve(1), {c})"),
            ),
            (
                format!("stack({c}.at(8), {a}, {b}.at(4))"),
                0,
                format!("stack({c}.at(8), cat({a}, dissolve(1), {b}))"),
                format!("stack(cat({a}, dissolve(1), {b}, dissolve(1), {c}))"),
            ),
        ] {
            mixed(&view, cx, &src, last);
            view.update(cx, |o, cx| {
                o.every();
                let mut now = o.batch().ok().unwrap();
                (now.since, now.size) = (now.since.checked_sub(super::PATIENCE * 2).unwrap(), 1);
                o.checks += 1;
                o.blend(o.lines.clone(), now, cx);
            });
            for _ in 0..4 {
                settle(&view, cx);
            }
            view.update(cx, |o, _| {
                assert_eq!(o.lines.join("\n"), half);
                assert_eq!(o.note, format!("1 dissolve added, 1 cut left \u{b7} {more}"));
                assert_eq!(o.several().len(), 3);
            });
            cx.simulate_keystrokes("cmd-t");
            for _ in 0..4 {
                settle(&view, cx);
            }
            view.update(cx, |o, _| {
                assert_eq!((o.lines.join("\n"), o.note.as_str(), o.sel), (want, "1 dissolve added", None));
            });
        }
    }

    // a cut that cannot be dissolved comes last when cmd+t is pressed again, so the ones not tried yet get their turn
    #[gpui::test]
    fn failed_cuts_wait_their_turn(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "turn");
        let src = "stack(\n  text(\"a\").for(4),\n  text(\"o\").for(2).at(3),\n  text(\"b\").for(4).at(4),\n  text(\"c\").for(4).at(8),\n)";
        mixed(&view, cx, src, 3);
        for want in ["0 dissolves added, 1 cut skipped, 1 cut left", "1 dissolve added, 1 cut left"] {
            view.update(cx, |o, cx| {
                o.every();
                let mut now = o.batch().ok().unwrap();
                (now.since, now.size) = (now.since.checked_sub(super::PATIENCE * 2).unwrap(), 1);
                o.checks += 1;
                o.blend(o.lines.clone(), now, cx);
            });
            for _ in 0..4 {
                settle(&view, cx);
            }
            view.update(cx, |o, _| assert!(o.note.starts_with(want), "{}", o.note));
        }
    }

    // a clip held with the mouse when the dissolves land is let go first, so moving the mouse on neither takes the dissolves
    // out again nor moves the clips
    #[gpui::test]
    fn a_drag_ends_when_dissolves_land(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "drag");
        let src = "stack(\n  text(\"a\").for(4),\n  text(\"b\").for(4).at(4),\n)";
        for every in [true, false] {
            mixed(&view, cx, src, 1);
            let at = cx.debug_bounds("clip-0").unwrap().center();
            view.update_in(cx, |o, window, cx| {
                match every {
                    true => o.every(),
                    false => o.single(0),
                }
                o.mix(cx);
                let c = o.tl.clips[0].clone();
                o.grab(&c, at.x, window);
                assert!(o.drag.is_some() && o.checks == 1);
            });
            settle(&view, cx);
            cx.simulate_mouse_move(
                at + gpui::point(gpui::px(200.), gpui::px(0.)),
                gpui::MouseButton::Left,
                Default::default(),
            );
            cx.simulate_mouse_up(at, gpui::MouseButton::Left, Default::default());
            settle(&view, cx);
            view.update(cx, |o, _| {
                assert!(o.drag.is_none() && o.lines.join("\n").contains("dissolve(1)"), "{:?}", o.lines);
                assert_eq!((o.past.len(), between(&o.tl.clips[0]).start), (1, 0.));
            });
        }
    }

    // a script of two hundred clips is dissolved in a moment, from a cat, from a stack and with a cut in the middle that
    // cannot be
    #[gpui::test]
    fn many_cuts_dissolve_at_once(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "crowd");
        let row = |i: usize| format!("  text(\"c{i}\").for({})", if i == 100 { 0.04 } else { 2. });
        let cat = (0..200).map(|i| row(i) + ",\n").collect::<String>();
        let at = |i: usize| i as f64 * 2. - if i > 100 { 1.96 } else { 0. };
        let stack = (0..200).map(|i| format!("{}.at({:.2}),\n", row(i), at(i))).collect::<String>();
        for src in [format!("cat(\n{cat})"), format!("stack(\n{stack})")] {
            let (_, past, note) = all(&view, cx, &src, None);
            assert_eq!((past, note.as_str()), (1, "198 dissolves added, 1 cut skipped"));
        }
    }
}
