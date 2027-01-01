use crate::{
    Origami,
    carry::packed,
    fold::depth,
    keys::{secs, stamp},
    later::Act,
    look::Style,
    mouse::down,
    pen::onset,
    site::{amend, blank, kind, outer, word},
    tracks::bars,
    tune,
    view::{BORDER, DIM, RED},
    voice::{defined, last, placed},
};
use gpui::{AnyElement, ClipboardItem, Context, Window, div, prelude::*, px, rgb};
use origami_engine::{Preview, footprint, opens};
pub use origami_engine::{between, cut};
use origami_lang::{Clip, Kind};
use serde::{Deserialize, Serialize};
use std::{
    cmp::Reverse,
    ops::Range,
    path::{Path, PathBuf},
};

const OUTSIDE: &str = "put the playhead inside the clip to split it";

pub fn nest(src: &str) -> Option<bool> {
    let (code, mut open) = (blank(src), vec![]);
    for (i, c) in code.iter().enumerate() {
        match c {
            b'(' | b'[' | b'{' => open.push(i),
            b')' | b']' | b'}' => drop(open.pop()),
            _ => {}
        }
    }
    match word(&code, open.pop()?).rsplit(|c| *c == b'.').next()? {
        b"cat" => Some(true),
        b"stack" => Some(false),
        _ => None,
    }
}

pub fn whole(item: &str) -> bool {
    let (mut depth, mut quote) = (0, None);
    for c in item.chars() {
        match (quote, c) {
            (Some(q), _) if c == q => quote = None,
            (Some(_), _) => {}
            (_, '"' | '\'' | '`') => quote = Some(c),
            (_, '(' | '[' | '{') => depth += 1,
            (_, ')' | ']' | '}') => depth -= 1,
            _ if depth == 0 && !(c.is_alphanumeric() || "_$.".contains(c)) => return false,
            _ => {}
        }
        if depth < 0 {
            return false;
        }
    }
    depth == 0 && item.starts_with(char::is_alphabetic) && !["cat(", "stack("].iter().any(|k| item.starts_with(k))
}

#[derive(Serialize, Deserialize)]
pub struct Held(pub PathBuf, pub Result<Vec<(f64, String)>, String>, pub Result<Style, String>);

pub type Spot = (Range<usize>, Option<Range<usize>>);

pub fn takes(c: &Clip) -> (f64, f64) {
    let side = |into: bool| {
        let all = c.dissolves.iter().filter(|v| (v.2 > 0.) == into);
        all.map(|v| if into { v.2 - c.handles.0 } else { v.3 - c.handles.1 })
            .sum::<f64>()
            .max(0.)
    };
    (side(true), side(false))
}

fn passed<'a>(line: &'a str, name: &'a str) -> impl Iterator<Item = Range<usize>> + 'a {
    let word = |c: char| c.is_alphanumeric() || "_$".contains(c);
    let starts = line
        .match_indices(name)
        .map(|m| m.0)
        .filter(move |i| !line[i + name.len()..].starts_with(word) && line[..*i].trim_end().ends_with([',', '(']));
    starts.filter_map(move |start| {
        let mut depth = 0;
        let end = start
            + line[start..].find(|c| {
                depth += match c {
                    '(' | '[' | '{' => 1,
                    ')' | ']' | '}' => -1,
                    _ => 0,
                };
                depth < 0 || depth == 0 && c == ','
            })?;
        Some(start..start + line[start..end].trim_end().len())
    })
}

pub fn short(v: f64) -> String {
    exact(v).trim_end_matches('0').trim_end_matches('.').into()
}

fn gap(line: &str, item: Range<usize>) -> Range<usize> {
    let head = line[..item.start].trim_end().len();
    match line[..head].ends_with(',') {
        true => head - 1..item.end,
        false => item.start..line.len() - line[item.end..].trim_start_matches([',', ' ']).len(),
    }
}

fn mixer(item: &str) -> bool {
    let item = plain(item);
    item.starts_with("dissolve(") && item.ends_with(')') && item.matches('(').count() == 1
}

fn meant<'a>(lines: &'a [String], line: &'a str) -> &'a str {
    let item = plain(line.split("//").next().unwrap_or_default());
    let body = lines.iter().find(|l| named(l) == Some(item)).and_then(|l| l.split_once('='));
    body.map_or(item, |b| plain(b.1))
}

pub fn joined(lines: &[String], (rows, span): Spot) -> Vec<Spot> {
    let Some(s) = span else {
        let item = |i: &usize| {
            let item = meant(lines, &lines[*i]);
            !item.is_empty() && !item.starts_with("sound(")
        };
        let mixes = |i: usize| mixer(meant(lines, &lines[i])).then_some((i..i + 1, None));
        let before = (0..rows.start).rev().find(item).and_then(mixes);
        let after = (rows.end..lines.len()).find(item).and_then(mixes);
        return after.into_iter().chain([(rows, None)]).chain(before).collect();
    };
    let line = &lines[rows.start];
    let head = line[..s.start].trim_end().strip_suffix(',').map_or("", str::trim_end);
    let before = head
        .rfind("dissolve(")
        .filter(|i| mixer(&head[*i..]) && head[..*i].trim_end().ends_with([',', '(']));
    let tail = line[s.end..].trim_start().strip_prefix(',').map_or("", str::trim_start);
    let after = tail
        .find(')')
        .filter(|i| mixer(&tail[..=*i]))
        .map(|i| line.len() - tail.len() + i + 1);
    vec![(rows, Some(before.unwrap_or(s.start)..after.unwrap_or(s.end)))]
}

pub fn put(lines: &mut Vec<String>, (rows, span): &Spot, items: Vec<Vec<String>>) {
    match span {
        Some(s) if items.is_empty() => {
            let cut = gap(&lines[rows.start], s.clone());
            lines[rows.start].replace_range(cut, "");
        }
        Some(s) => lines[rows.start].replace_range(s.clone(), &items.concat().join(", ")),
        None => {
            let n = items.len();
            let mut flat = vec![];
            for (i, mut item) in items.into_iter().enumerate() {
                if let Some(last) = item.last_mut().filter(|l| i + 1 < n && !l.trim_end().ends_with(',')) {
                    last.push(',');
                }
                flat.extend(item);
            }
            lines.splice(rows.clone(), flat);
        }
    }
}

fn merged(mut spots: Vec<Spot>) -> Vec<Spot> {
    spots.sort_by_key(|(rows, span)| Reverse((rows.start, span.as_ref().map_or(0, |s| s.start))));
    let mut out: Vec<Spot> = vec![];
    for (rows, span) in spots {
        let apart = |(r, s): &Spot| match (s, &span) {
            (Some(s), Some(span)) if *r == rows => span.end <= s.start,
            _ => rows.end <= r.start,
        };
        match out.last_mut().filter(|last| !apart(last)) {
            Some((r, s)) => {
                *s = s.take().zip(span).map(|(s, span)| span.start..s.end.max(span.end));
                *r = rows.start..r.end.max(rows.end);
            }
            None => out.push((rows, span)),
        }
    }
    out
}

fn apart(all: &[(Clip, Spot, String)]) -> Vec<(f64, String)> {
    let first = all.iter().map(|a| a.0.start).fold(f64::MAX, f64::min);
    let by = |c: &Clip| ((c.start - first) * 1e3).round() / 1e3;
    all.iter().map(|(c, _, item)| (by(c), item.clone())).collect()
}

fn places(v: f64) -> usize {
    (3..9)
        .find(|d| ((v * 10f64.powi(*d)).round() / 10f64.powi(*d) - v).abs() < 1e-9)
        .unwrap_or(9) as usize
}

fn exact(v: f64) -> String {
    format!("{:.*}", places(v), v)
}

pub fn plain(line: &str) -> &str {
    let line = line.trim();
    line.strip_suffix(',').unwrap_or(line)
}

pub fn named(line: &str) -> Option<&str> {
    let rest = defined(line.trim_start())?;
    Some(rest.split_once('=')?.0.trim())
}

pub fn split(text: &str) -> Vec<String> {
    text.split('\n').map(String::from).collect()
}

pub fn clean(lines: &[String]) -> Vec<String> {
    split(&tune::blank(&lines.join("\n")))
}

pub fn block(code: &[String], row: usize) -> Range<usize> {
    let tally = |l: &String| {
        l.bytes().fold((0, 0), |(low, net): (i32, i32), c| match c {
            b'(' | b'[' | b'{' => (low, net + 1),
            b')' | b']' | b'}' => (low.min(net - 1), net - 1),
            _ => (low, net),
        })
    };
    let ((mut low, mut net), mut rows) = (tally(&code[row]), row..row + 1);
    while rows.start > 0 && (low < 0 || code[rows.start].trim_start().starts_with('.')) {
        rows.start -= 1;
        let (least, by) = tally(&code[rows.start]);
        (low, net) = (least.min(by + low), by + net);
    }
    while rows.end < code.len() && net > 0 {
        net += tally(&code[rows.end]).1;
        rows.end += 1;
    }
    rows
}

pub fn uneven(c: &Clip, verb: &str) -> String {
    format!(
        "the code has unsaved lines added or removed, cmd+s saves it so you can {verb} {}",
        c.label
    )
}

fn told(lines: &[String], code: &[String]) -> String {
    let clear = lines.iter().zip(code).all(|(l, c)| l.trim_end().len() == c.trim_end().len());
    let text = match clear && code[1..].iter().all(|l| l.trim_start().starts_with('.')) {
        true => lines.iter().map(|l| l.trim()).collect(),
        false => lines.join("\n"),
    };
    plain(&text).into()
}

fn poured(lines: &mut Vec<String>, items: &[String]) -> usize {
    let (first, rest) = items.split_at(items.len().min(2));
    let mut row = 0;
    for item in first {
        row = placed(lines, item, &["stack("]);
        *lines = split(&lines.join("\n"));
    }
    if !rest.is_empty() {
        let line = &lines[row];
        let pad = &line[..line.len() - line.trim_start().len()];
        let alone = format!("{},", first[1]).split('\n').next() == Some(&line[pad.len()..]);
        let breaks = rest[..rest.len() - 1].iter().map(|i| i.matches('\n').count()).sum::<usize>();
        let (gap, more) = match alone {
            true => (format!(",\n{pad}"), breaks + rest.len() - 1),
            false => (", ".into(), breaks),
        };
        row = placed(lines, &rest.join(&gap), &["stack("]) + more;
        *lines = split(&lines.join("\n"));
    }
    row
}

fn brief(item: &str) -> String {
    item.split_once('\n').map_or(item.into(), |(head, _)| format!("{head} \u{2026}"))
}

impl Origami {
    pub fn usage(&mut self, verb: &str) -> Option<(Clip, Spot, String)> {
        self.usage_of(self.focused().map(between), verb)
    }

    fn usage_of(&mut self, c: Option<Clip>, verb: &str) -> Option<(Clip, Spot, String)> {
        self.note.clear();
        let Some(c) = c else {
            self.note = format!("click a clip to {verb} it");
            return None;
        };
        if self.behind() {
            self.note = self.unread(verb);
            return None;
        }
        self.used(c, verb)
    }

    pub fn used(&mut self, c: Clip, verb: &str) -> Option<(Clip, Spot, String)> {
        self.using(c, verb, &clean(&self.lines))
    }

    pub fn using(&mut self, c: Clip, verb: &str, code: &[String]) -> Option<(Clip, Spot, String)> {
        if c.line as usize > self.sure() {
            self.note = uneven(&c, verb);
            return None;
        }
        let (line, label) = (c.line, c.name());
        let made = |call: &str| code.get(c.home.max(1) as usize - 1).is_some_and(|l| l.contains(call));
        let filed = c.kind == Kind::Text && made("captions(") && !made("caption(") && !made("text(");
        let found = self.seated(c, verb, code);
        if found.is_none() {
            self.note = match filed {
                true => {
                    format!("line {line} reads its subtitles from a file: edit that file to {verb} one, or the script to {verb} them all")
                }
                false => format!("line {line} holds more than {label}, edit the script to {verb} it"),
            };
        }
        found
    }

    pub fn seat(&self, c: Clip, verb: &str) -> Option<(Clip, Spot, String)> {
        self.seated(c, verb, &clean(&self.lines))
    }

    pub fn seated(&self, mut c: Clip, verb: &str, code: &[String]) -> Option<(Clip, Spot, String)> {
        let line = (c.line as usize).checked_sub(1).filter(|i| *i < self.lines.len())?;
        let first = (0..=line).rev().find(|i| !self.lines[*i].trim_start().starts_with('.'))?;
        let rows = block(code, line);
        let item: String = code[rows.clone()].iter().map(|l| l.trim()).collect();
        let item = plain(&item);
        let body = item.split_once('=').filter(|_| named(item).is_some()).map(|p| p.1.trim());
        let twins: Vec<u32> = self.tl.clips.iter().filter(|o| o.line == c.line).map(|o| o.z).collect();
        let head = body.unwrap_or(item).split(['(', '.']).next().unwrap_or_default();
        let made = [&kind(&c), "caption"].contains(&head) && c.home as usize == rows.start + 1;
        let own = rows.start == first || whole(body.unwrap_or(item)) && (made || head == c.label);
        let name = named(item).filter(|_| own);
        let used = name.and_then(|name| {
            let uses: Vec<usize> = (0..code.len()).filter(|i| plain(&code[*i]) == name).collect();
            let nth = twins.iter().position(|z| *z == c.z)?;
            (uses.len() == twins.len()).then(|| (uses[nth], name.len()))
        });
        if let Some((row, len)) = used {
            let l = &self.lines[row];
            let lead = l.len() - l.trim_start().len();
            let noted = (code[row].trim_end().len() < l.trim_end().len()).then_some(lead..lead + len);
            c.line = row as u32 + 1;
            return Some((c, (row..row + 1, noted), name?.into()));
        }
        let tied = ["move", "trim"].contains(&verb);
        let body = body.filter(|_| tied).unwrap_or(item);
        let inner = self
            .lines
            .get(rows.end)
            .is_some_and(|l| l.trim_start().starts_with('.') && !l.trim_start().starts_with(".."));
        let chained = rows == (first..line + 1);
        let (head, tail) = (rows.start, rows.end - 1);
        let clear = code[head].trim_start().len() == self.lines[head].trim_start().len()
            && code[tail].trim_end().len() == self.lines[tail].trim_end().len();
        if own && clear && twins.len() <= 1 && whole(body) && !inner && (chained || !tied) {
            let item = told(&self.lines[rows.clone()], &code[rows.clone()]);
            c.line = rows.end as u32;
            return Some((c, (rows, None), item));
        }
        if let Some((row, span)) = self.inline(&c).or_else(|| self.among(&c)) {
            let item = self.lines[row][span.clone()].to_string();
            c.line = row as u32 + 1;
            return Some((c, (row..row + 1, Some(span)), item));
        }
        None
    }

    pub fn outline(&self, c: &Clip) -> Vec<(usize, Range<usize>)> {
        let Some((_, (rows, span), _)) = self.seat(c.clone(), "show").filter(|_| c.line as usize <= self.sure()) else {
            return vec![];
        };
        let cols = |l: &str, s: Range<usize>| l[..s.start].chars().count()..l[..s.end].chars().count();
        let row = |r: usize| {
            let l = &self.lines[r];
            let lead = l.len() - l.trim_start().len();
            (r, cols(l, span.clone().unwrap_or(lead..lead + plain(l).len())))
        };
        rows.map(row).collect()
    }

    pub fn show(&mut self, c: &Clip) {
        let Some((row, cols)) = self.outline(c).first().cloned() else {
            return self.reveal((c.line as usize).saturating_sub(1));
        };
        self.reveal(row);
        let (g, room) = (self.glyph(), self.side - self.gutter());
        let (a, b) = (cols.start as f32 * g, cols.end as f32 * g);
        if a < self.left || b > self.left + room {
            self.left = if b <= room { 0. } else { a - 4. * g };
            self.sway(0.);
        }
    }

    fn inline(&self, c: &Clip) -> Option<(usize, Range<usize>)> {
        let lone = self.tl.clips.iter().filter(|o| o.label == c.label).count() == 1;
        let known = self.lines.iter().any(|l| named(l) == Some(c.label.as_str()));
        let mut uses = self
            .lines
            .iter()
            .enumerate()
            .flat_map(|(i, l)| passed(l, &c.label).map(move |span| (i, span)));
        let one = uses
            .next()
            .filter(|(i, span)| lone && known && self.sure() == usize::MAX && whole(&self.lines[*i][span.clone()]))?;
        uses.next().is_none().then_some(one)
    }

    pub fn lift(&self, (rows, span): &Spot) -> Vec<String> {
        match span {
            Some(s) => vec![self.lines[rows.start][s.clone()].to_string()],
            None => self.lines[rows.clone()].to_vec(),
        }
    }

    pub fn before(&self, (rows, span): &Spot) -> String {
        let head = span.as_ref().map_or("", |s| &self.lines[rows.start][..s.start]);
        format!("{}\n{head}", self.lines[..rows.start].join("\n"))
    }

    fn cuts(&self, c: &Clip, seq: bool) -> Option<(f64, f64, f64, f64)> {
        let (a, b) = (c.src_in, c.src_in + (c.end - c.start) * c.speed);
        let past = if c.reverse { c.end - self.t } else { self.t - c.start };
        let m = ((a + past * c.speed) * 1e3).round() / 1e3;
        let by = if c.reverse { b - m } else { m - a } / c.speed;
        let inside = c.start < self.t && self.t < c.end;
        match c.kind {
            Kind::Video if inside => Preview::seam(c, self.t, self.tl.fps, seq),
            Kind::Sound if inside => Some((m, m, (by * 1e3).round() / 1e3, b)),
            _ => None,
        }
        .filter(|(m, s, _, end)| m - a >= 0.04 - 1e-9 && end - s >= 0.04 - 1e-9)
    }

    fn part(&self, c: &Clip) -> Option<f64> {
        let still = matches!(
            c.kind,
            Kind::Image | Kind::Text | Kind::Color | Kind::Rect | Kind::Line | Kind::Path | Kind::Star
        );
        let by = ((self.t * self.fps()).round() - opens(c, self.fps())) / self.fps();
        Some(by).filter(|by| still && *by >= 0.04 && c.end - c.start - by >= 0.04)
    }

    fn echo(&mut self, c: &Clip, spot: Spot, by: f64, verb: &str, shape: impl FnOnce(&mut String, &mut String)) {
        let (was, rows, mut first) = (self.lines.clone(), spot.0.clone(), self.lift(&spot).join("\n"));
        let (mut next, code) = (first.clone(), clean(&self.lines));
        let def = (c.home as usize).saturating_sub(1).min(rows.start);
        let made = block(&code, def).end - def;
        let chain = |(i, l): &(usize, &String)| *i < made || l.trim_start().starts_with('.');
        let fixed = code[def..rows.start]
            .iter()
            .enumerate()
            .take_while(chain)
            .any(|(_, l)| l.contains(".at("));
        let timed = outer(&next, "at").map(|r| secs(next[r].trim().trim_matches(['"', '\''])));
        let old = timed.unwrap_or(Some(0.).filter(|_| !fixed));
        let (Some(cat), Some(old)) = (nest(&self.before(&spot)), old) else {
            return self.note = format!(
                "{} is not a plain item of cat( ) or stack( ), edit the script to {verb} it",
                c.label
            );
        };
        self.change(|this| {
            shape(&mut first, &mut next);
            if !(cat && c.video && timed.is_none()) {
                let at = match verb {
                    "split" => old + by,
                    _ => down(old + by, 1e3),
                };
                amend(&mut next, "at", |_| short(at));
            }
            put(&mut this.lines, &spot, vec![split(&first), split(&next)]);
        });
        if self.lines != was {
            let half = Clip {
                start: c.start + by,
                end: c.end + if verb == "split" { 0. } else { by },
                ..c.clone()
            };
            let picked = self.opened().filter(|o| o.z != c.z).map(between);
            self.follow = Some((self.sel, picked.unwrap_or(half.clone())));
            self.borrow();
            let freed = self.lent && verb != "split";
            self.lent &= !freed;
            self.cuts.push(([(was, c.clone()), (self.lines.clone(), half)], freed));
        }
    }

    pub fn struck(&self) -> Option<&Clip> {
        let held = |c: &&Clip| self.within(c) && self.banded() && self.many.contains(&c.z);
        let on = self.opened().filter(|c| self.within(c)).or(self.tl.clips.iter().find(held));
        on.or(self.beneath().filter(|_| self.laid.is_none())).or(self.opened())
    }

    pub fn split(&mut self) {
        self.cleave(self.struck().cloned());
    }

    pub fn cleave(&mut self, c: Option<Clip>) {
        self.unpicked = false;
        let (lead, tail) = c.as_ref().map_or((0., 0.), takes);
        let Some((c, spot, _)) = self.usage_of(c.as_ref().map(between), "split") else {
            return;
        };
        let item = self.lift(&spot).join("\n");
        let seq = c.video && outer(&item, "at").is_none() && nest(&self.before(&spot)) == Some(true);
        let len = c.end - c.start;
        let mixed = |by: f64| by < lead - 1e-9 || len - by < tail - 1e-9;
        let held = format!("a dissolve uses that part of {}: split it outside the dissolve", c.label);
        if let Some(by) = self.part(&c) {
            if mixed(by) {
                return self.note = held;
            }
            return self.echo(&c, spot, by, "split", |first, next| {
                amend(first, "for", |_| short(by));
                amend(next, "for", |_| short(len - by));
            });
        }
        let Some((m, s, by, end)) = self.cuts(&c, seq) else {
            let turned = c.reverse && c.start < self.t && self.t < c.end;
            return self.note = match turned {
                true => "a reversed clip can't be split here, move the playhead a little and split again",
                false => OUTSIDE,
            }
            .into();
        };
        if outer(&item, "for").is_some() {
            return self.note = format!("{} is held with .for( ), edit the script to split it", c.label);
        }
        if mixed(by) {
            return self.note = held;
        }
        let open = places(end) > 3 && (end - c.total).abs() < 1e-9;
        let tail = if open { exact(s) } else { format!("{}, {}", exact(s), exact(end)) };
        let head = format!("{}, {}", exact(c.src_in), exact(m));
        let (one, two) = if c.reverse { (tail, head) } else { (head, tail) };
        self.echo(&c, spot, by, "split", |first, next| {
            amend(next, "trim", |_| two.clone());
            amend(first, "trim", |_| one.clone());
        });
        let at = c.start + by;
        if self.note.is_empty() && ((at - self.t) * self.tl.fps as f64).abs() >= 1. {
            self.note = format!("split at {}, the nearest cut that keeps every frame", stamp(at));
        }
    }

    pub fn twin(&mut self) {
        if self.several().len() > 1 {
            let Some(all) = self.usages("duplicate").filter(|_| !self.locked()) else {
                return;
            };
            let end = all.iter().map(|a| a.0.end).fold(0., f64::max);
            self.strew(apart(&all), end, "duplicated");
            return self.hint();
        }
        let unread = self.follow.as_ref().is_some_and(|f| self.like(&f.1) == f.1.z);
        if unread && self.cuts.last().is_some_and(|cut| cut.0[1].0 == self.lines) {
            return self.note = "the script is still being read, duplicate again in a moment".into();
        }
        if let Some((c, spot, _)) = self.usage("duplicate") {
            self.echo(&c, spot, c.end - c.start, "duplicate", |_, _| {});
            if self.note.is_empty() {
                self.note = "duplicated".into();
            }
            self.hint();
        }
    }

    fn hint(&mut self) {
        let key = self.prefs.said("dissolve");
        if self.note.starts_with("duplicated") && !key.is_empty() {
            self.note += &format!(" \u{b7} dissolve is {key}");
        }
    }

    pub fn pared(&self, all: &[(Clip, Spot)]) -> Vec<String> {
        let mut lines = self.lines.clone();
        let spots = all.iter().flat_map(|(c, spot)| match c.video {
            true => joined(&self.lines, spot.clone()),
            false => vec![spot.clone()],
        });
        for spot in merged(spots.collect()) {
            let bare = last(&lines) == Some(spot.0.start) && depth(&String::from_utf8_lossy(&blank(&self.before(&spot)))) == 0;
            let left = if bare { vec![vec!["stack()".into()]] } else { vec![] };
            put(&mut lines, &spot, left);
        }
        lines
    }

    pub fn drop_clips(&mut self, lines: Vec<String>, held: Option<u32>) {
        self.change(|this| {
            this.strange |= this.sel != held;
            (this.lines, this.stale) = (lines, held.filter(|_| this.sel == held));
        });
    }

    pub fn remove(&mut self, all: Vec<(Clip, Spot)>, cx: &mut Context<Self>) {
        if all.len() > 1 || self.banded() {
            (self.sel, self.unpicked) = (None, true);
        }
        self.many.clear();
        let (was, lines, held) = (self.lines.clone(), self.pared(&all), self.sel);
        let (stays, it) = match &all[..] {
            [one] => (format!("{} stays", one.0.name()), "it"),
            all => (format!("{} clips stay", all.len()), "them"),
        };
        if self.tl.clips.iter().all(|c| c.dissolves.is_empty()) {
            return self.drop_clips(lines, held);
        }
        let (script, src) = (self.script.clone(), lines.join("\n"));
        let stops = async move { origami_lang::peek(&script, &src, footprint).err() };
        self.checks += 1;
        Self::job(cx, stops, move |this, stops, cx| {
            this.checks -= 1;
            match stops.map(|e| e.to_string()).filter(|e| e.contains("dissolve")) {
                _ if this.lines == lines => {}
                _ if this.lines != was => this.note = format!("{stays}, the script changed meanwhile"),
                Some(why) => this.note = format!("{stays}, the script would stop without {it}: {why}"),
                None => this.drop_clips(lines, held),
            }
            cx.notify();
        });
    }

    pub fn copy(&mut self, cut: bool, cx: &mut Context<Self>) {
        let verb = if cut { "cut" } else { "copy" };
        let look = self.focused().filter(|_| !self.behind()).cloned().map(|c| self.look_of(&c));
        let Some(all) = self.usages(verb) else {
            if let Some(Ok(style)) = &look {
                let dir = self.script.parent().unwrap_or(Path::new(""));
                let held = Held(self.script.clone(), Err(self.note.clone()), self.portable(Ok(style.clone()), dir));
                cx.write_to_clipboard(ClipboardItem::new_string_with_json_metadata(self.note.clone(), held));
            }
            self.style = look;
            return self.copied.clear();
        };
        let (items, dir) = (apart(&all), self.script.parent().unwrap_or(Path::new("")));
        let packed: Result<Vec<_>, String> = items.iter().map(|(by, item)| Ok((*by, packed(&self.lines, item, dir)?))).collect();
        let text = items.iter().map(|i| i.1.as_str()).collect::<Vec<_>>().join("\n");
        let whole = look.clone().unwrap_or(Err(String::new()));
        let held = Held(self.script.clone(), packed, self.portable(whole, dir));
        cx.write_to_clipboard(ClipboardItem::new_string_with_json_metadata(text, held));
        self.note = match &items[..] {
            [one] => format!("copied {}", brief(&one.1)),
            all => format!("copied {} clips", all.len()),
        };
        (self.copied, self.style) = (items, look);
        if cut {
            self.remove(all.into_iter().map(|(c, spot, _)| (c, spot)).collect(), cx);
        }
    }

    pub fn elsewhere(&self, cx: &Context<Self>) -> Option<Held> {
        let held: Option<Held> = cx.read_from_clipboard().and_then(|i| serde_json::from_str(i.metadata()?).ok());
        held.filter(|h| h.0 != self.script)
    }

    pub fn lay(&mut self, cx: &mut Context<Self>) {
        if self.locked() {
            return;
        }
        let copied = match self.elsewhere(cx) {
            Some(Held(_, Err(why), _)) => return self.note = why,
            Some(Held(_, Ok(items), _)) => {
                let dir = self.script.parent().unwrap_or(Path::new("")).to_string_lossy();
                let local = |(by, item): (f64, String)| (by, item.replace(&format!("\"{dir}/"), "\""));
                items.into_iter().map(local).collect()
            }
            None if self.copied.is_empty() => return self.note = "nothing copied yet: select a clip and press cmd+c".into(),
            None => {
                let lost = self.copied.iter().find_map(|(_, item)| {
                    let name: String = item.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
                    let gone = !item[name.len()..].starts_with('(') && !self.lines.iter().any(|l| named(l) == Some(&name));
                    gone.then_some(name)
                });
                if let Some(name) = lost {
                    return self.note = format!("{name} is no longer defined in the script, nothing pasted");
                }
                self.copied.clone()
            }
        };
        let at = Some(self.tail()).filter(|t| *t > self.t).unwrap_or(onset(self.t));
        self.strew(copied, at, "pasted");
    }

    fn strew(&mut self, items: Vec<(f64, String)>, at: f64, verb: &str) {
        let timed = |(by, mut item): (f64, String)| {
            for op in ["at", "shift"] {
                while outer(&item, op).is_some() {
                    amend(&mut item, op, |_| String::new());
                }
            }
            let code = |c: &u8| !c.is_ascii_whitespace() && *c != b',';
            item.truncate(blank(&item).iter().rposition(code).map_or(0, |i| i + 1));
            amend(&mut item, "at", |_| short(at + by));
            item.trim_start().into()
        };
        let (items, mut row): (Vec<String>, _) = (items.into_iter().map(timed).collect(), 0);
        let grown = self.graft(|this| {
            row = poured(&mut this.lines, &items);
        });
        if !grown {
            return;
        }
        let first = self.tl.clips.len() as u32;
        self.many = (first..first + items.len() as u32).collect();
        (self.sel, self.lent) = (self.many.last().copied(), false);
        self.reveal(row);
        self.note = match &items[..] {
            [one] => format!("{verb} {}", brief(one)),
            all => format!("{verb} {} clips", all.len()),
        };
    }

    pub fn actions(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let c = self.focused().filter(|_| self.menu == "clip")?;
        let row =
            |label: &'static str, key: &'static str, tone: Option<u32>, cx: &mut Context<Self>, f: fn(&mut Self, &mut Context<Self>)| {
                let hint = div().text_color(rgb(DIM)).child(key);
                let line = div().flex_1().flex().justify_between().gap_4();
                let label = div().when_some(tone, |d, tone| d.text_color(rgb(tone))).child(label);
                let line = line.child(label).child(hint);
                self.tool(line, cx, move |t, _, cx| f(t, cx))
            };
        let within = c.start < self.t && self.t < c.end && matches!(c.kind, Kind::Video | Kind::Sound);
        let whole = !within && self.part(c).is_none();
        let alone = !self.mixes();
        let silent = (c.gain == 0.).then_some(DIM);
        let detach = (c.video && bars(&self.tl.clips).contains(&(c.z as usize)))
            .then(|| row("Detach sound", "", silent, cx, |t, cx| t.act(Act::Detach, cx)).debug_selector(|| "menu-detach".into()));
        let mut items = vec![
            row("Split at playhead", "S", whole.then_some(DIM), cx, |t, cx| {
                match t.focused().is_some_and(|c| t.within(c)) {
                    true => t.act(Act::Split, cx),
                    false => t.note = OUTSIDE.into(),
                }
            })
            .debug_selector(|| "menu-split".into()),
            row("Cut", "\u{2318}X", None, cx, |t, cx| t.act(Act::Copy(true), cx)),
            row("Copy", "\u{2318}C", None, cx, |t, cx| t.act(Act::Copy(false), cx)),
            row("Paste at playhead", "\u{2318}V", None, cx, |t, cx| t.act(Act::Lay, cx)),
            row("Paste look", "\u{2325}\u{2318}V", None, cx, |t, cx| t.act(Act::Dress, cx)).debug_selector(|| "menu-look".into()),
            row("Duplicate", "\u{2318}D", None, cx, |t, cx| t.act(Act::Twin, cx)),
            div().id("rule").h(px(1.)).my_1().bg(rgb(BORDER)),
            row("Dissolve into next", "\u{2318}T", alone.then_some(DIM), cx, |t, cx| {
                t.act(Act::Mix, cx)
            }),
            row("Adjust", "", None, cx, |t, cx| t.adjusting(cx)).debug_selector(|| "menu-adjust".into()),
            div().id("rule").h(px(1.)).my_1().bg(rgb(BORDER)),
            row("Delete", "\u{232b}", Some(RED), cx, |t, cx| t.act(Act::Delete, cx)),
            row("Delete and close gap", "\u{21e7}\u{232b}", Some(RED), cx, |t, cx| {
                t.act(Act::Excise, cx)
            }),
        ];
        items.splice(8..8, detach);
        let (w, h) = (f32::from(window.viewport_size().width), f32::from(window.viewport_size().height));
        let (x, y) = (f32::from(self.pin.x).min(w - 228.), f32::from(self.pin.y));
        let list = Self::list(items).w(px(220.)).left(px(x)).bottom(px(h - y));
        Some(self.unroll(list, "clip"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::view::RULER;
    use gpui::{Entity, Modifiers, MouseButton, Pixels, Point, TestAppContext, VisualTestContext, point};
    use std::{fs, sync::Arc};

    const DEF: &str = "const v = video(\"v.mp4\")\nconst a = sound(\"a.wav\")\n";
    const SRC: &str = "stack(
  cat(
    v.trim(0, 4),
    v
      .trim(4, 8)
      .exposure(0.3),
  ),
  a.trim(0, 6).at(1),
  text(\"hi\").at(2).for(3),
)";
    const NEST: &str = "cat(
  video(\"v.mp4\"),
  stack(
    v.speed(2).shift(1),
    a.trim(0, 6).at(\"0:01\").shift(0.5)
  )
)";

    fn open<'a>(cx: &'a mut TestAppContext, name: &str) -> (Entity<Origami>, &'a mut VisualTestContext) {
        let dir = crate::tests::scratch(&format!("clip-{name}"));
        for (file, src) in [("a.wav", "sine=d=10"), ("v.mp4", "color=black:s=64x64:r=30:d=10")] {
            crate::tests::film(&dir.join(file), src, &[]);
        }
        crate::tests::shown(cx, true, |app, _| app.script = dir.join("edit.js"))
    }

    fn sync(view: &Entity<Origami>, cx: &mut VisualTestContext) -> Vec<(f64, f64)> {
        let near = |t: f64| (t * 1000.).round() / 1000.;
        view.update(cx, |o, _| {
            fs::write(&o.script, o.lines.join("\n")).unwrap();
            o.tl = Arc::new(origami_lang::eval(&o.script, false, origami_engine::footprint).unwrap());
            o.tl.clips.iter().map(|c| (near(c.start), near(c.end))).collect()
        })
    }

    fn act(o: &mut Origami, verb: &str, cx: &mut Context<Origami>) {
        match verb {
            "split" => o.split(),
            "twin" => o.twin(),
            "copy" => o.copy(false, cx),
            "cut" => o.copy(true, cx),
            "lay" => o.lay(cx),
            _ => o.delete(cx),
        }
    }

    // many clips pasted at once are written as if they were pasted one by one, in any script, and quickly
    #[test]
    fn many_clips_are_pasted_at_once() {
        let one = |i: usize| match i % 3 {
            2 => format!("text(\"{i}\", {{\n    size: 9,\n  }}).for(1).at({i})"),
            _ => format!("text(\"{i}\").for(1).at({i})"),
        };
        let items = |n: usize| (0..n).map(one).collect::<Vec<_>>();
        for src in [
            "",
            "const a = 1",
            "settings({ fps: 30 })",
            "v.trim(0, 1)",
            "v.trim(0, 1); // one",
            "cat(a, b)",
            "stack()",
            "stack(a, b)",
            "stack(a, b, )",
            "stack(\n  a,\n  b,\n)",
            "stack(\n  a,\n  b // last\n)",
            "stack(\n    a,\n    b)",
            "  stack(\n    a,\n  )\nconst z = 2",
            "stack(\n  a,\n).fade(1)",
            "stack(\n  a,\n).at(1)",
        ] {
            for n in [1, 2, 3, 5, 6] {
                let (mut one, mut all, mut row) = (split(src), split(src), 0);
                for item in items(n) {
                    row = placed(&mut one, &item, &["stack("]);
                    one = split(&one.join("\n"));
                }
                assert_eq!((super::poured(&mut all, &items(n)), all), (row, one), "{src} {n}");
            }
        }
        let at = crate::tests::spent();
        super::poured(&mut split("stack(\n  a,\n)"), &items(4000));
        assert!(crate::tests::spent() - at < 0.5);
    }

    // clips removed together take each shared line or stretch of a line out once, last one first
    #[test]
    fn removals_join() {
        let rows = vec![(2..3, None), (3..4, None), (4..5, None), (3..4, None), (7..8, Some(4..9))];
        assert_eq!(merged(rows), [(7..8, Some(4..9)), (4..5, None), (3..4, None), (2..3, None)]);
        let spans = vec![(1..2, Some(4..20)), (1..2, Some(30..40)), (1..2, Some(10..28))];
        assert_eq!(merged(spans), [(1..2, Some(30..40)), (1..2, Some(4..28))]);
    }

    // a clip copied in one window pastes in another with the values and files it names, and one that needs more of its
    // own script is refused with a reason
    #[gpui::test]
    fn clips_paste_in_another_window(cx: &mut TestAppContext) {
        let dir = crate::tests::scratch("carry");
        for d in ["one/clips", "two"] {
            fs::create_dir_all(dir.join(d)).unwrap();
        }
        crate::tests::film(&dir.join("one/clips/v.mp4"), "color=red:s=64x36:r=30:d=9", &[]);
        let film = format!("video({:?})", dir.join("one/clips/v.mp4"));
        let (from, cx) = crate::tests::window(cx, "carry-from", "color(\"#000\").for(1)");
        let to = cx.update(|_, cx| {
            cx.open_window(Default::default(), |_, cx| {
                cx.new(|cx| {
                    let mut app = crate::fresh(cx.focus_handle(), vec![]);
                    app.script = dir.join("two/edit.js");
                    app
                })
            })
        });
        let to = to.unwrap();
        for (src, z, want) in [
            (
                "const v = video(\"clips/v.mp4\")\nstack(\n  v.trim(0, 4),\n  v.trim(4, 8).at(1),\n)",
                1,
                format!("{film}.trim(4, 8).at(2)"),
            ),
            (
                "const size = 40, x = 1\nconst K = \"#ff0\" // yellow\nconst w = 3\nstack(\n  text(\"clips/v\", { color: K }).for(w),\n  color(\"#000\").for(9),\n)",
                0,
                "text(\"clips/v\", { color: \"#ff0\" }).for(3).at(2)".into(),
            ),
            (
                "const size = 40\nstack(\n  text(\"a\", { size }).pos(t => t * 0.1, 0).for(3),\n  color(\"#000\").for(9),\n)",
                0,
                "text(\"a\", { size: 40 }).pos(t => t * 0.1, 0).for(3).at(2)".into(),
            ),
            (
                "const v = video(\"clips/v\")\n  .trim(0, 4)\nstack(\n  v.speed(2),\n  color(\"#000\").for(9),\n)",
                0,
                format!("{film}.trim(0, 4).speed(2).at(2)"),
            ),
            (
                "const v = video(\"clips/v\")\n\n  // graded\n  .trim(0, 4)\nstack(\n  v.speed(2),\n  color(\"#000\").for(9),\n)",
                0,
                format!("{film}.trim(0, 4).speed(2).at(2)"),
            ),
            (
                "const w = 2 +\n  1\nstack(\n  text(\"a\").for(w),\n  color(\"#000\").for(9),\n)",
                0,
                "text(\"a\").for((2 +1)).at(2)".into(),
            ),
            (
                "const files = { a: \"clips/v.mp4\" }\nstack(\n  video(files.a).trim(0, 4),\n  color(\"#000\").for(9),\n)",
                0,
                "this clip's file or font name is put together from other values in its script, nothing pasted".into(),
            ),
            (
                "const files = [\"clips/v.mp4\"]\nstack(\n  video(files[0]).trim(0, 4),\n  color(\"#000\").for(9),\n)",
                0,
                "this clip's file or font name is put together from other values in its script, nothing pasted".into(),
            ),
            (
                "const dir = \"clips\"\nstack(\n  video(dir + \"/v.mp4\").trim(0, 4),\n  color(\"#000\").for(9),\n)",
                0,
                "this clip's file or font name is put together from other values in its script, nothing pasted".into(),
            ),
            (
                "const t = 3\nstack(\n  text(\"a\").pos(t => t * 0.1, 0).for(t),\n  color(\"#000\").for(9),\n)",
                0,
                "t is a value in that script and also a name inside this clip, nothing pasted".into(),
            ),
            (
                "const t = 3\nconst k = t * 0.1\nstack(\n  text(\"a\").pos(t => t * k, 0).for(3),\n  color(\"#000\").for(9),\n)",
                0,
                "t is a value in that script and also a name inside this clip, nothing pasted".into(),
            ),
            (
                "const { w } = { w: 3 }\nstack(\n  text(\"a\").for(w),\n  color(\"#000\").for(9),\n)",
                0,
                "w is only in the script you copied from, nothing pasted: copy its code over first".into(),
            ),
        ] {
            from.update(cx, |o, cx| {
                o.script = dir.join("one/edit.js");
                fs::write(&o.script, src).unwrap();
                o.lines = src.lines().map(String::from).collect();
                o.tl = Arc::new(origami_lang::eval(&o.script, false, origami_engine::footprint).unwrap());
                (o.agreed, o.sel) = (o.lines.clone(), Some(z));
                o.copy(false, cx);
                assert!(o.note.starts_with("copied "), "{}", o.note);
            });
            let first = "stack(\n  color(\"#000\").for(9),\n)";
            let (text, note) = to
                .update(cx, |o, _, cx| {
                    (o.lines, o.t) = (first.lines().map(String::from).collect(), 2.);
                    o.lay(cx);
                    (o.lines.join("\n"), o.note.clone())
                })
                .unwrap();
            match want.contains("nothing pasted") {
                true => assert_eq!((text.as_str(), note), (first, want)),
                false => {
                    assert!(text.contains(&want), "{want}\n{text}\n{note}");
                    let tl = origami_lang::eval(&dir.join("two/edit.js"), false, origami_engine::footprint).unwrap();
                    assert_eq!(tl.clips.len(), 2);
                }
            }
        }
    }

    // clips on the clipboard that end in a comma, a new line or a comment are pasted like any other, and code nested too
    // deep to read is refused
    #[gpui::test]
    fn odd_clips_are_pasted(cx: &mut TestAppContext) {
        let src = "stack(color(\"#000\").for(9))";
        let (view, cx) = crate::tests::window(cx, "clip-odd", src);
        let mut paste = |items: &[String]| {
            let items = items.iter().map(|i| (0., i.clone())).collect();
            let held = super::Held("/elsewhere.js".into(), Ok(items), Err(String::new()));
            cx.write_to_clipboard(gpui::ClipboardItem::new_string_with_json_metadata("a".into(), held));
            view.update(cx, |o, cx| {
                (o.lines, o.t) = (split(src), 0.);
                o.lay(cx);
                o.lines.join("\n")
            })
        };
        let clean = paste(&["a()", "b()", "c()", "d()", "e()"].map(String::from));
        assert!(clean.contains("a().at(0), b().at(0), c().at(0), d().at(0), e().at(0)"), "{clean}");
        assert_eq!(paste(&["a()", " b()", "c() // c", "d(),", "e()\n"].map(String::from)), clean);
        let deep = format!("rect({}1{})", "[".repeat(20_000), "]".repeat(20_000));
        assert_eq!(paste(&[deep]), src);
        let deep = format!("rect({}1)", "!".repeat(200_000));
        assert!(paste(std::slice::from_ref(&deep)).contains(&deep));
    }

    // pasting a clip or dropping a file while a conflict is open says it was refused, not that it worked
    #[gpui::test]
    fn conflicts_refuse_new_clips(cx: &mut TestAppContext) {
        let (view, cx) = crate::tests::window(cx, "clip-rift", "color(\"#000\").for(1)");
        view.update(cx, |o, cx| {
            (o.rifts, o.clash, o.copied) = (vec![(0, 1, 0)], true, vec![(0., "text(\"a\")".into())]);
            let adds: [fn(&mut Origami, &mut Context<Origami>); 2] = [Origami::lay, |o, _| o.land(&["a.srt"], None, 0., &[])];
            for add in adds {
                o.note.clear();
                add(o, cx);
                assert_eq!((o.lines.len(), o.sel), (1, None));
                assert!(o.note.starts_with("the file changed on disk"), "{}", o.note);
            }
        });
    }

    // split, duplicate, copy, cut, paste and delete change the script the way you would by hand and keep clip times,
    // a clip that cannot be changed safely is left alone with a reason, and a removed clip takes the dissolves beside it
    // along, past comments, blank lines and sounds, while a removed sound leaves the dissolve beside it; beside one, a
    // film that does not state its length splits where any other does; the check runs off the main thread, and a line
    // typed while it runs is kept and the clip stays
    #[gpui::test]
    fn shapes(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "shapes");
        let run = |cx: &mut VisualTestContext, src: &str, steps: &[(&str, u32, f64)]| {
            let src = if src.starts_with("const") {
                src.to_string()
            } else {
                format!("{DEF}{src}")
            };
            view.update(cx, |o, _| {
                (o.lines, o.past) = (src.lines().map(String::from).collect(), Default::default())
            });
            for (verb, z, t) in steps {
                sync(&view, cx);
                view.update(cx, |o, cx| {
                    (o.sel, o.t) = (Some(*z), *t);
                    act(o, verb, cx);
                });
                cx.run_until_parked();
            }
            let spans = sync(&view, cx);
            view.update(cx, |o, _| (o.lines[2..].join("\n"), spans, o.past.len(), o.note.clone()))
        };
        let same = |got: (String, Vec<(f64, f64)>, usize, String), src: &str, says: &str| {
            assert_eq!((got.0.as_str(), got.2), (src, 0));
            assert!(got.3.contains(says), "{}", got.3);
        };
        let got = run(cx, SRC, &[("split", 1, 6.)]);
        let want = SRC.replace(
            "      .trim(4, 8)\n      .exposure(0.3),",
            "      .trim(4.000, 6.000)\n      .exposure(0.3),\n    v\n      .trim(6.000, 8.000)\n      .exposure(0.3),",
        );
        assert_eq!((got.0, got.2), (want, 1));
        assert_eq!(got.1, [(0., 4.), (4., 6.), (6., 8.), (1., 7.), (2., 5.)]);
        assert!(view.update(cx, |o, _| o.tl.clips[1..3].iter().all(|c| c.grade.is_some())));
        let got = run(cx, SRC, &[("split", 2, 3.)]);
        assert!(
            got.0.contains("  a.trim(0.000, 2.000).at(1),\n  a.trim(2.000, 6.000).at(3),\n"),
            "{}",
            got.0
        );
        assert_eq!((&got.1[2..4], got.2), (&[(1., 3.), (3., 7.)][..], 1));
        let got = run(cx, SRC, &[("twin", 0, 0.)]);
        assert!(got.0.contains("    v.trim(0, 4),\n    v.trim(0, 4),\n    v\n"), "{}", got.0);
        assert_eq!((&got.1[..3], got.2), (&[(0., 4.), (4., 8.), (8., 12.)][..], 1));
        let got = run(cx, SRC, &[("twin", 2, 0.)]);
        assert!(got.0.contains("  a.trim(0, 6).at(1),\n  a.trim(0, 6).at(7),\n"), "{}", got.0);
        assert_eq!((&got.1[2..4], got.2), (&[(1., 7.), (7., 13.)][..], 1));
        let got = run(cx, SRC, &[("twin", 3, 0.)]);
        assert!(
            got.0.contains("  text(\"hi\").at(2).for(3),\n  text(\"hi\").at(5).for(3),\n)"),
            "{}",
            got.0
        );
        assert_eq!((&got.1[3..], got.2), (&[(2., 5.), (5., 8.)][..], 1));
        let gone = SRC.replace("    v\n      .trim(4, 8)\n      .exposure(0.3),\n", "");
        let got = run(cx, SRC, &[("delete", 1, 0.)]);
        assert_eq!((got.0, got.1, got.2), (gone.clone(), vec![(0., 4.), (1., 7.), (2., 5.)], 1));
        let got = run(cx, SRC, &[("cut", 1, 0.), ("lay", 0, 2.5)]);
        let want = gone.replace(".for(3),\n", ".for(3),\n  v.trim(4, 8).exposure(0.3).at(2.5),\n");
        assert_eq!((got.0, got.2), (want, 2));
        assert_eq!(got.1, [(0., 4.), (1., 7.), (2., 5.), (2.5, 6.5)]);
        assert_eq!(
            view.update(cx, |o, _| (o.copied.clone(), o.sel)),
            (vec![(0., "v.trim(4, 8).exposure(0.3)".into())], Some(3))
        );
        assert_eq!(
            cx.read_from_clipboard().and_then(|i| i.text()).unwrap(),
            "v.trim(4, 8).exposure(0.3)"
        );

        let got = run(cx, NEST, &[("split", 0, 3.)]);
        assert!(
            got.0
                .contains("  video(\"v.mp4\").trim(0.000, 3.000),\n  video(\"v.mp4\").trim(3.000, 10.000),\n"),
            "{}",
            got.0
        );
        assert_eq!(got.1, [(0., 3.), (3., 10.), (11., 16.), (11.5, 17.5)]);
        let got = run(cx, NEST, &[("split", 1, 13.)]);
        let want = "    v.speed(2).shift(1).trim(0.000, 4.000),\n    v.speed(2).shift(1).trim(4.000, 10.000).at(2),\n";
        assert!(got.0.contains(want), "{}", got.0);
        assert_eq!(got.1, [(0., 10.), (11., 13.), (13., 16.), (11.5, 17.5)]);
        let got = run(cx, NEST, &[("split", 2, 14.5)]);
        let want = "    a.trim(0.000, 3.000).at(\"0:01\").shift(0.5),\n    a.trim(3.000, 6.000).at(4).shift(0.5)\n  )";
        assert!(got.0.contains(want), "{}", got.0);
        assert_eq!((&got.1[2..], got.2), (&[(11.5, 14.5), (14.5, 17.5)][..], 1));
        let got = run(cx, NEST, &[("twin", 2, 0.)]);
        assert!(got.0.contains("\n    a.trim(0, 6).at(7).shift(0.5)\n"), "{}", got.0);
        assert_eq!(got.1[2..], [(11.5, 17.5), (17.5, 23.5)]);
        let got = run(cx, NEST, &[("copy", 2, 0.), ("lay", 0, 2.5)]);
        assert_eq!(got.0, format!("stack({NEST}, a.trim(0, 6).at(2.5))"));
        assert_eq!((&got.1[2..], got.2), (&[(11.5, 17.5), (2.5, 8.5)][..], 1));
        let got = run(cx, "cat(\n  v.trim(0, 4).at(2),\n  v.trim(4, 6)\n)", &[("split", 0, 3.)]);
        assert!(
            got.0.contains("  v.trim(0.000, 1.000).at(2),\n  v.trim(1.000, 4.000).at(3),\n"),
            "{}",
            got.0
        );
        assert_eq!(got.1, [(2., 3.), (3., 6.), (4., 6.)]);

        let got = run(cx, "cat(\n  v.trim(0, 3),\n  v.trim(5, 6),\n)", &[("split", 0, 38. / 30.)]);
        let want = "  v.trim(0.000, 1.266),\n  v.trim(1.266, 3.000),\n  v.trim(5, 6),";
        assert!(got.0.contains(want), "{}", got.0);
        assert_eq!(got.1, [(0., 1.266), (1.266, 3.), (3., 4.)]);
        let mixed = "cat(\n  v.trim(0, 4),\n  dissolve(),\n  v.trim(4, 6),\n)";
        let got = run(cx, mixed, &[("split", 1, 5.)]);
        let want = "cat(\n  v.trim(0, 4),\n  dissolve(),\n  v.trim(4.000, 5.000),\n  v.trim(5.000, 6.000),\n)";
        assert_eq!((got.0.as_str(), got.3.as_str()), (want, ""));
        assert_eq!(got.1, [(0., 4.5), (3.5, 5.), (5., 6.)]);
        let piped = [
            "-v",
            "error",
            "-f",
            "lavfi",
            "-i",
            "color=black:s=64x64:r=30:d=10",
            "-f",
            "matroska",
            "-",
        ];
        let piped = origami_lang::output(origami_lang::ffmpeg().args(piped)).unwrap().stdout;
        fs::write(view.update(cx, |o, _| o.script.with_file_name("v.mkv")), piped).unwrap();
        let bare = DEF.replace(".mp4", ".mkv");
        let got = run(cx, &format!("{bare}{mixed}"), &[("split", 1, 5.)]);
        assert_eq!(view.update(cx, |o, _| o.tl.clips[0].total), 0.);
        assert_eq!((got.0.as_str(), got.3.as_str()), (want, ""));
        let got = run(cx, mixed, &[("twin", 0, 1.)]);
        let want = "cat(\n  v.trim(0, 4),\n  v.trim(0, 4),\n  dissolve(),\n  v.trim(4, 6),\n)";
        assert_eq!((got.0.as_str(), got.3.as_str()), (want, "duplicated \u{b7} dissolve is \u{2318}T"));
        assert_eq!(got.1, [(0., 4.), (4., 8.5), (7.5, 10.)]);
        let got = run(cx, mixed, &[("delete", 0, 1.)]);
        assert_eq!((got.0.as_str(), got.3.as_str()), ("cat(\n  v.trim(4, 6),\n)", ""));
        assert_eq!(got.1, [(0., 2.)]);
        let three = "cat(\n  v.trim(0, 2),\n  dissolve(),\n  v.trim(2, 4),\n  dissolve(0.5),\n  v.trim(4, 6),\n)";
        for verb in ["delete", "cut"] {
            let got = run(cx, three, &[(verb, 1, 3.)]);
            assert_eq!(got.0, "cat(\n  v.trim(0, 2),\n  v.trim(4, 6),\n)", "{verb}");
            assert_eq!(got.1, [(0., 2.), (2., 4.)], "{verb}");
            let got = run(cx, three, &[(verb, 2, 5.)]);
            assert_eq!(got.0, "cat(\n  v.trim(0, 2),\n  dissolve(),\n  v.trim(2, 4),\n)", "{verb}");
            let flat = "cat(v.trim(0, 2), dissolve(), v.trim(2, 4), dissolve(0.5), v.trim(4, 6))";
            let got = run(cx, flat, &[(verb, 1, 3.)]);
            assert_eq!(got.0, "cat(v.trim(0, 2), v.trim(4, 6))", "{verb}");
            let got = run(cx, flat, &[(verb, 0, 1.)]);
            assert_eq!(got.0, "cat(v.trim(2, 4), dissolve(0.5), v.trim(4, 6))", "{verb}");
            let got = run(cx, flat, &[(verb, 2, 5.)]);
            assert_eq!(got.0, "cat(v.trim(0, 2), dissolve(), v.trim(2, 4))", "{verb}");
        }
        let gone = "cat(\n  v.trim(0, 2),\n  v.trim(4, 6),\n)";
        for (src, z, want) in [
            (
                three.replace("  v.trim(2, 4)", "  // b-roll\n  v.trim(2, 4)"),
                1,
                gone.replace("  v.trim(4", "  // b-roll\n  v.trim(4"),
            ),
            (
                three.replace("  v.trim(2, 4)", "\n  v.trim(2, 4)"),
                1,
                gone.replace("  v.trim(4", "\n  v.trim(4"),
            ),
            (
                three
                    .replace("dissolve(),", "dissolve(), // soft")
                    .replace("(0.5),", "(0.5), // softer"),
                1,
                gone.into(),
            ),
            (
                three.replace("  v.trim(2, 4)", "  a,\n  v.trim(2, 4)"),
                2,
                gone.replace("  v.trim(4", "  a,\n  v.trim(4"),
            ),
            (
                three.replace("  dissolve(0.5),\n  v.trim(4, 6)", "  a"),
                1,
                "cat(\n  v.trim(0, 2),\n  a,\n)".into(),
            ),
            (
                three
                    .replace("dissolve(0.5)", "d")
                    .replace("dissolve()", "d")
                    .replace("cat(", "const v = video(\"v.mp4\")\nconst d = dissolve()\ncat("),
                1,
                gone.into(),
            ),
        ] {
            let got = run(cx, &src, &[("delete", z, 3.)]);
            assert_eq!((got.0, got.2, got.3.as_str()), (want, 1, ""), "{src}");
        }
        for (src, want) in [
            (three.replace("  v.trim(2, 4)", "  a,\n  v.trim(2, 4)"), three),
            (three.replace("  v.trim(4, 6)", "  a,\n  v.trim(4, 6)"), three),
            (
                "cat(v.trim(0, 2), dissolve(), a, v.trim(2, 4))".into(),
                "cat(v.trim(0, 2), dissolve(), v.trim(2, 4))",
            ),
        ] {
            run(cx, &src, &[]);
            let z = view.update(cx, |o, _| o.tl.clips.iter().find(|c| !c.video).unwrap().z);
            let got = run(cx, &src, &[("delete", z, 1.)]);
            assert_eq!((got.0.as_str(), got.2, got.3.as_str()), (want, 1, ""), "{src}");
        }
        run(cx, three, &[]);
        view.update(cx, |o, cx| {
            o.sel = Some(1);
            act(o, "delete", cx);
            o.lines.push("// typed".into());
        });
        cx.run_until_parked();
        view.update(cx, |o, _| {
            assert_eq!(o.lines[2..].join("\n"), format!("{three}\n// typed"));
            assert_eq!(o.note, "v stays, the script changed meanwhile");
        });
        let short = "cat(\n  v.trim(0, 2),\n  dissolve(),\n  cat(\n    v.trim(2, 2.3),\n    v.trim(3, 3.6),\n    v.trim(4, 4.3),\n  ),\n  dissolve(),\n  v.trim(4, 6),\n)";
        for verb in ["delete", "cut"] {
            let got = run(cx, short, &[(verb, 2, 2.5)]);
            assert_eq!((got.0.as_str(), got.2), (short, 0), "{verb}");
            assert!(
                got.3
                    .contains(" stays, the script would stop without it: line 10: dissolve(1) takes 0.5 seconds of a group"),
                "{}",
                got.3
            );
        }
        let stills = "cat(\n  v.trim(0, 2),\n  dissolve(),\n  text(\"b\").for(2),\n  dissolve(),\n  v.trim(4, 6),\n)";
        for at in [2.3, 3.7] {
            let got = run(cx, stills, &[("split", 1, at)]);
            assert_eq!(
                (got.0.as_str(), got.3.as_str()),
                (stills, "a dissolve uses that part of b: split it outside the dissolve")
            );
        }
        let got = run(cx, stills, &[("split", 1, 3.)]);
        assert!(
            got.0.contains("  text(\"b\").for(1),\n  text(\"b\").for(1),\n") && got.3.is_empty(),
            "{} {}",
            got.0,
            got.3
        );
        let got = run(cx, mixed, &[("split", 1, 4.25)]);
        assert_eq!(
            (got.0.as_str(), got.3.as_str()),
            (mixed, "a dissolve uses that part of v: split it outside the dissolve")
        );
        let got = run(
            cx,
            "cat(\n  v.trim(0, 2).speed(0.5),\n  v.trim(5, 6),\n)",
            &[("split", 0, 31. / 30.)],
        );
        assert_eq!(got.1, [(0., 1.), (1., 4.), (4., 5.)]);
        assert_eq!(got.3, "split at 0:01.00, the nearest cut that keeps every frame");
        let got = run(cx, "cat(\n  v.trim(0, 4).reverse(),\n  v.trim(5, 6),\n)", &[("split", 0, 1.)]);
        let want = "  v.trim(3.000, 4.000).reverse(),\n  v.trim(0.000, 3.000).reverse(),\n  v.trim(5, 6),";
        assert!(got.0.contains(want), "{}", got.0);
        assert_eq!(got.1, [(0., 1.), (1., 4.), (4., 5.)]);
        let got = run(
            cx,
            "cat(\n  v.trim(1, 5).reverse(),\n  dissolve(),\n  v.trim(5, 9).reverse(),\n)",
            &[("split", 0, 1.), ("split", 2, 6.)],
        );
        let want = "  v.trim(4.000, 5.000).reverse(),\n  v.trim(1.000, 4.000).reverse(),\n  dissolve(),\n  v.trim(7.000, 9.000).reverse(),\n  v.trim(5.000, 7.000).reverse(),";
        assert!(got.0.contains(want) && got.3.is_empty(), "{} {}", got.0, got.3);
        let got = run(cx, "stack(\n  a.trim(0, 6).reverse().at(1),\n  v\n)", &[("split", 0, 3.)]);
        let want = "  a.trim(4.000, 6.000).reverse().at(1),\n  a.trim(0.000, 4.000).reverse().at(3),";
        assert!(got.0.contains(want), "{}", got.0);
        let back = "stack(\n  a.trim(0, 6).reverse().at(1),\n  v\n)";
        let moved = "a reversed clip can't be split here, move the playhead a little and split again";
        same(run(cx, back, &[("split", 0, 1.02)]), back, moved);
        let bare = "cat(\n  v.trim(0, 2),\n  v\n)";
        let got = run(cx, bare, &[("split", 1, 6.)]);
        assert_eq!(
            (got.0.as_str(), got.2),
            ("cat(\n  v.trim(0, 2),\n  v.trim(0.000, 4.000),\n  v.trim(4.000, 10.000)\n)", 1)
        );
        assert_eq!(got.1, [(0., 2.), (2., 6.), (6., 12.)]);
        let pair = "cat(\n  v,\n  v,\n)";
        let got = run(cx, pair, &[("split", 1, 13.)]);
        assert_eq!(
            (got.0.as_str(), got.2),
            ("cat(\n  v,\n  v.trim(0.000, 3.000),\n  v.trim(3.000, 10.000),\n)", 1)
        );
        assert_eq!(got.1, [(0., 10.), (10., 13.), (13., 20.)]);
        let got = run(cx, pair, &[("delete", 0, 0.)]);
        assert_eq!((got.0.as_str(), got.1, got.2), ("cat(\n  v,\n)", vec![(0., 10.)], 1));
        let got = run(cx, "stack(\n  v,\n  a\n)", &[("twin", 1, 0.)]);
        assert_eq!((got.0.as_str(), got.2), ("stack(\n  v,\n  a,\n  a.at(10)\n)", 1));
        assert_eq!(got.1, [(0., 10.), (0., 10.), (10., 20.)]);
        same(
            run(cx, "cat(v, v,\n  v\n)", &[("split", 2, 23.)]),
            "cat(v, v,\n  v\n)",
            "line 1 holds more than v, edit",
        );

        let more = "holds more than";
        let flat = "cat(v, a.trim(0, 2).at(1))";
        for (z, left) in [(0, "cat(a.trim(0, 2).at(1))"), (1, "cat(v)")] {
            let got = run(cx, flat, &[("delete", z, 1.)]);
            assert_eq!((got.0.as_str(), got.2, got.3.as_str()), (left, 1, ""));
        }
        let wrapped = "stack(cat(v, v), a)";
        let got = run(cx, wrapped, &[("delete", 2, 1.)]);
        assert_eq!((got.0.as_str(), got.2), ("stack(cat(v, v))", 1));
        same(run(cx, wrapped, &[("delete", 0, 1.)]), wrapped, more);
        let shared = [
            (
                "split",
                0,
                1.,
                "cat(v.trim(0.000, 1.000), v.trim(1.000, 10.000), a.trim(0, 2).at(1))",
            ),
            ("split", 1, 1.5, "cat(v, a.trim(0.000, 0.500).at(1), a.trim(0.500, 2.000).at(1.5))"),
            ("twin", 0, 1., "cat(v, v, a.trim(0, 2).at(1))"),
            ("twin", 1, 1.5, "cat(v, a.trim(0, 2).at(1), a.trim(0, 2).at(3))"),
            ("cut", 1, 1.5, "cat(v)"),
        ];
        for (verb, z, t, want) in shared {
            let got = run(cx, flat, &[(verb, z, t)]);
            assert_eq!((got.0.as_str(), got.2), (want, 1), "{verb} {z}");
            assert!(!got.3.contains(more), "{}", got.3);
        }
        assert_eq!(view.update(cx, |o, _| o.copied.clone()), [(0., "a.trim(0, 2).at(1)".into())]);
        let song = "stack(stack(v).for(8), a.at(1))";
        let got = run(cx, song, &[("split", 1, 3.)]);
        let halves = "stack(stack(v).for(8), a.at(1).trim(0.000, 2.000), a.at(3).trim(2.000, 10.000))";
        assert_eq!((got.0.as_str(), got.1, got.2), (halves, vec![(0., 8.), (1., 3.), (3., 11.)], 1));
        let got = run(cx, song, &[("split", 1, 3.), ("twin", 2, 0.)]);
        assert!(
            got.0.ends_with("a.at(3).trim(2.000, 10.000), a.at(11).trim(2.000, 10.000))"),
            "{}",
            got.0
        );
        let got = run(cx, song, &[("split", 1, 3.), ("twin", 1, 0.)]);
        let again = "a.at(1).trim(0.000, 2.000), a.at(3).trim(0.000, 2.000), a.at(3).trim(2.000, 10.000))";
        assert!(got.0.ends_with(again), "{}", got.0);
        let words = "stack(text(\"a\").for(2), text(\"b\").for(2).at(1))";
        let got = run(cx, words, &[("split", 1, 2.)]);
        let want = "stack(text(\"a\").for(2), text(\"b\").for(1).at(1), text(\"b\").for(1).at(2))";
        assert_eq!((got.0.as_str(), &got.1[1..], got.2), (want, &[(1., 2.), (2., 3.)][..], 1));
        let note = "stack(text(\"a\").for(2), caption(\"b\").for(2).at(1))";
        let got = run(cx, note, &[("twin", 1, 0.)]);
        assert_eq!(got.0, note.replace("at(1)", "at(1), caption(\"b\").for(2).at(3)"));
        let got = run(cx, SRC, &[("split", 3, 3.)]);
        assert!(
            got.0.contains("  text(\"hi\").at(2).for(1),\n  text(\"hi\").at(3).for(2),\n)"),
            "{}",
            got.0
        );
        let got = run(cx, "stack(v.trim(0, 4))", &[("twin", 0, 1.)]);
        assert_eq!((got.0.as_str(), got.2), ("stack(v.trim(0, 4), v.trim(0, 4).at(4))", 1));
        for (verb, src, left) in [
            ("delete", "stack(v.trim(0, 4))", "stack()"),
            ("cut", "stack(\n  cat(\n    v.trim(0, 4),\n  ),\n)", "stack(\n  cat(\n  ),\n)"),
            ("delete", "v.trim(0, 4)", "stack()"),
            ("delete", "text(\"a\")\n  .for(2)", "stack()"),
            ("delete", "stack(...[\n  v.trim(0, 4),\n])", "stack(...[\n])"),
            (
                "delete",
                "const l = []\nconst n = 2\nl.push(text(\"a\").for(2))\nstack(...l)",
                "stack(...l)",
            ),
        ] {
            let got = run(cx, src, &[(verb, 0, 1.)]);
            assert_eq!((got.0.as_str(), got.1.len()), (left, 0));
        }
        let got = run(cx, "stack(\n  a.trim(0, 5.0667),\n)", &[("twin", 0, 1.)]);
        assert!(got.0.contains(".at(5.066)"), "{}", got.0);
        let tall = "stack(\n  text('hi', {\n    size: 40,\n  })\n    .at(1)\n    .for(3),\n)";
        let got = run(cx, tall, &[("copy", 0, 1.), ("lay", 0, 2.), ("twin", 1, 2.)]);
        assert!(got.1 == [(1., 4.), (2., 5.), (5., 8.)] && !got.0.contains("\n\n"), "{got:?}");
        let noted = "stack(\n  v.trim(0, 4), // intro\n  a,\n)";
        let got = run(cx, noted, &[("cut", 0, 1.)]);
        assert_eq!((got.0.as_str(), got.2), ("stack(\n  // intro\n  a,\n)", 1));
        let plain = "is not a plain item of cat( ) or stack( ), edit the script to";
        let list = "stack(...[\n  v.trim(0, 4),\n])";
        same(run(cx, list, &[("split", 0, 1.)]), list, plain);
        let late = "const k = 1\nconst v = video(\"v.mp4\")\nstack(\n  v.trim(0, 4).at(k),\n)";
        same(run(cx, late, &[("twin", 0, 1.)]), &late[late.find("stack").unwrap()..], plain);
        let set = "const v = video(\"v.mp4\")\n  .at(2)\nstack(\n  v.trim(0, 4),\n)";
        same(run(cx, set, &[("split", 0, 3.)]), &set[set.find("stack").unwrap()..], plain);
        let inside = "put the playhead inside the clip to split it";
        for (z, t) in [(0, 4.), (0, 0.)] {
            same(run(cx, SRC, &[("split", z, t)]), SRC, inside);
        }
        let held = "stack(\n  v.for(3),\n)";
        same(
            run(cx, held, &[("split", 0, 1.)]),
            held,
            "v is held with .for( ), edit the script to split it",
        );
        view.update(cx, |o, _| o.copied.clear());
        same(run(cx, SRC, &[("lay", 0, 1.)]), SRC, "nothing copied yet");
        view.update(cx, |o, _| o.copied = vec![(0., "voice_9.at(1)".into())]);
        same(
            run(cx, SRC, &[("lay", 0, 1.)]),
            SRC,
            "voice_9 is no longer defined in the script, nothing pasted",
        );
        let spread = "stack(\n  v.trim(\n    0, 4),\n  v.trim(4, 8).at(\n    1),\n)";
        let got = run(cx, spread, &[("split", 0, 2.)]);
        let want = "stack(\n  v.trim(0.000, 2.000),\n  v.trim(2.000, 4.000).at(2),\n  v.trim(4, 8).at(\n    1),\n)";
        assert_eq!((got.0.as_str(), got.2), (want, 1));
        let got = run(cx, spread, &[("twin", 1, 2.)]);
        let want = "stack(\n  v.trim(\n    0, 4),\n  v.trim(4, 8).at(\n    1),\n  v.trim(4, 8).at(5),\n)";
        assert_eq!((got.0.as_str(), got.2), (want, 1));
    }

    // a drawn shape, written over several lines and named or not, is copied, cut, pasted, duplicated, split and deleted
    // where the script places it, with a comment beside it or not, and a refused copy leaves nothing older to paste
    #[gpui::test]
    fn drawn_shapes_edit_like_any_clip(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "drawn");
        let drawn = "path([\n  [0.1, 0.2], [0.3, 0.2], [0.3, 0.7], // right\n  [0.1, 0.7],\n], { curve: false }).pos(0.4, 0.2)";
        let run = |cx: &mut VisualTestContext, src: &str, steps: &[(&str, u32, f64)]| {
            view.update(cx, |o, _| {
                (o.lines, o.past) = (src.lines().map(String::from).collect(), Default::default());
                o.copied = vec![(0., "color(\"#000\")".into())];
            });
            for (verb, z, t) in steps {
                sync(&view, cx);
                view.update(cx, |o, cx| {
                    (o.sel, o.t) = (Some(*z), *t);
                    act(o, verb, cx);
                });
                cx.run_until_parked();
            }
            let spans = sync(&view, cx);
            view.update(cx, |o, _| (o.lines.join("\n"), spans.len(), o.note.clone()))
        };
        let back = "stack(\n  color(\"#1e1e2e\").for(5),\n";
        for (def, item, copied) in [
            (format!("const shape = {drawn}\n\n"), "  shape,\n".to_string(), "shape"),
            (format!("const shape = {drawn}\n\n"), "  shape, // card\n".to_string(), "shape"),
            (String::new(), format!("  {drawn},\n"), drawn),
        ] {
            let src = format!("{def}{back}{item})");
            let with = |new: String| format!("{def}{back}{new})");
            let line = |new: &str| item.replace(copied, new);
            let (gone, two) = match item.contains("card") {
                true => ("  // card\n".into(), line("shape, shape.at(5)")),
                false => (String::new(), format!("{item}{}.at(5),\n", item.trim_end_matches(",\n"))),
            };
            let said = "duplicated \u{b7} dissolve is \u{2318}T";
            for (verb, want, note) in [("delete", with(gone), ""), ("twin", with(two), said)] {
                let got = run(cx, &src, &[(verb, 1, 0.)]);
                assert_eq!((got.0, got.2.as_str()), (want, note), "{verb}");
            }
            let got = run(cx, &src, &[("split", 1, 2.)]);
            assert_eq!((got.1, got.2.as_str()), (3, ""), "{}", got.0);
            assert!(got.0.contains(".for(2)") && got.0.contains(".for(3).at(2)"), "{}", got.0);
            let got = run(cx, &src, &[("copy", 1, 0.), ("lay", 1, 1.)]);
            assert_eq!(got.0, with(format!("{item}  {copied}.at(1),\n")));
            let got = run(cx, &src, &[("cut", 1, 0.), ("lay", 0, 1.)]);
            assert_eq!(
                (got.1, got.2),
                (2, format!("pasted {}", brief(&format!("{copied}.at(1)")))),
                "{}",
                got.0
            );
        }
        let pair = format!("const both = (a, b) => stack(a, b)\nconst two = both({drawn}, {drawn})\n{back}  two,\n)");
        for (verb, z) in [("copy", 1), ("cut", 2), ("twin", 1), ("delete", 2)] {
            let got = run(cx, &pair, &[(verb, z, 0.)]);
            assert_eq!((got.0.as_str(), got.1), (pair.as_str(), 3));
            assert!(got.2.contains(" holds more than "), "{}", got.2);
        }
        let got = run(cx, &pair, &[("copy", 1, 0.), ("lay", 1, 1.)]);
        assert_eq!((got.0, got.2.starts_with("nothing copied yet")), (pair, true));
    }

    // duplicate, split, copy and paste keep the lines of an item as they are written and change only its own calls, not
    // those of a clip inside it, with code, comments and brackets in strings between, and refuse what they cannot read
    #[gpui::test]
    fn items_keep_their_lines_and_inner_clips(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "inner");
        let each = "text('hi').for(3).each('char', i => {\n    const d = i * 0.1\n    return { y: d } // (up\n  })";
        let late = "text('hi').each('char', i => {\n    const d = i * 0.1\n    return { y: d }\n  })\n    .for(3)";
        let matte = "color('#fff').matte(\n    text('HI').at(1).for(1),\n  )";
        let quoted = "text(`a ) (\n  b [ .at(9) // `).for(3)";
        let noted = "text('hi', {\n    /* ( .for(9) // */\n    size: 40, // it's )\n  }).for(3)";
        let deep = "color('#fff')\n    .matte(\n      stack(\n        text('A').at(1).for(1),\n        cat(text('B').for(1), text('C').for(1)),\n      ),\n    )\n    .for(4)";
        let made = |o: &Origami| o.tl.clips.iter().map(|c| c.z).max();
        for (item, secs, halves) in [
            (each, 3., [each.replace("for(3)", "for(2)"), each.replace("for(3)", "for(1)")]),
            (late, 3., [late.replace("for(3)", "for(2)"), late.replace("for(3)", "for(1)")]),
            (matte, 9., [format!("{matte}.for(2)"), format!("{matte}.for(7)")]),
            (quoted, 3., [quoted.replace("for(3)", "for(2)"), quoted.replace("for(3)", "for(1)")]),
            (noted, 3., [noted.replace("for(3)", "for(2)"), noted.replace("for(3)", "for(1)")]),
            (deep, 4., [deep.replace("for(4)", "for(2)"), deep.replace("for(4)", "for(2)")]),
        ] {
            for end in [",", ""] {
                let src = format!("stack(\n  color('#000').for(9),\n  {item}{end}\n)");
                let with = |a: &str, b: &str| format!("stack(\n  color('#000').for(9),\n  {a},\n  {b}{end}\n)");
                for (verb, t, want, spans) in [
                    (
                        "twin",
                        0.,
                        with(item, &format!("{item}.at({secs})")),
                        [(0., secs), (secs, 2. * secs)],
                    ),
                    (
                        "split",
                        2.,
                        with(&halves[0], &format!("{}.at(2)", halves[1])),
                        [(0., 2.), (2., secs)],
                    ),
                    (
                        "copy",
                        1.,
                        with(item, &format!("{item}.at(1)")).replace(".at(1)\n)", ".at(1),\n)"),
                        [(0., secs), (1., 1. + secs)],
                    ),
                ] {
                    view.update(cx, |o, _| o.lines = src.lines().map(String::from).collect());
                    sync(&view, cx);
                    view.update(cx, |o, cx| {
                        (o.sel, o.t) = (made(o), t);
                        act(o, verb, cx);
                        if verb == "copy" {
                            act(o, "lay", cx);
                        }
                        assert_eq!(o.lines.join("\n"), want, "{verb}: {}", o.note);
                    });
                    let all = sync(&view, cx);
                    assert!(item == matte || spans.iter().all(|s| all.contains(s)), "{want}: {all:?}");
                }
            }
        }
        for item in [
            "text('hi', {\n    size: 40,\n  }).for(3), // it's )",
            "/* one */ text('hi', {\n    size: 40,\n  }).for(3),",
            "color('#fff').matte(text('HI').at(1).for(1)),",
            "...['a'].map(s => {\n    const d = 3\n    return text(s).for(d)\n  }),",
        ] {
            let src = format!("stack(\n  color('#000').for(9),\n  {item}\n)");
            for verb in ["twin", "split", "copy"] {
                view.update(cx, |o, _| o.lines = src.lines().map(String::from).collect());
                sync(&view, cx);
                view.update(cx, |o, cx| {
                    (o.sel, o.t) = (made(o), 2.);
                    act(o, verb, cx);
                    assert_eq!(o.lines.join("\n"), src);
                    assert!(o.note.contains(" holds more than "), "{}", o.note);
                });
            }
        }
    }

    // the clip menu closes when another program changes the script, so its commands cannot hit the wrong clip
    #[gpui::test]
    fn reload_closes_menu(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "reload");
        let src = format!("{DEF}{SRC}");
        let script = view.update(cx, |o, cx| {
            fs::write(&o.script, &src).unwrap();
            o.watch(cx);
            o.script.clone()
        });
        cx.run_until_parked();
        view.update(cx, |o, _| (o.sel, o.menu) = (Some(1), "clip"));
        fs::write(&script, src.replace("    v.trim(0, 4),\n", "")).unwrap();
        view.update(cx, |o, cx| o.watch(cx));
        cx.run_until_parked();
        assert_eq!(view.update(cx, |o, _| (o.menu, o.lines.len())), ("", src.lines().count() - 1));
    }

    // right-clicking a clip opens a menu whose items and shortcut keys make the same undoable edits,
    // and escape or a click elsewhere closes it
    #[gpui::test]
    fn menu(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "menu");
        let lines: Vec<String> = format!("{DEF}{SRC}").lines().map(String::from).collect();
        view.update(cx, |o, _| o.lines = lines.clone());
        sync(&view, cx);
        cx.run_until_parked();
        let spot = |cx: &mut VisualTestContext, t: f64, lane: f32| {
            view.update_in(cx, |o, window, cx| {
                cx.notify();
                let h = f32::from(window.viewport_size().height);
                point(px(o.lead() + (t / o.per_px(window)) as f32), px(h - 28. - o.dock + RULER + lane))
            })
        };
        let (first, word, moved, far) = (spot(cx, 1., 84.), spot(cx, 3., 28.), spot(cx, 4., 28.), point(px(600.), px(10.)));
        let click = |cx: &mut VisualTestContext, at: Point<Pixels>, count: usize| {
            let button = if count == 2 { MouseButton::Right } else { MouseButton::Left };
            cx.simulate_mouse_move(at, None, Modifiers::default());
            cx.simulate_mouse_down(at, button, Modifiers::default());
            cx.simulate_mouse_up(at, button, Modifiers::default());
        };
        let twice = |cx: &mut VisualTestContext| {
            view.update(cx, |o, _| (o.t, o.sel) = (2., None));
            click(cx, first, 1);
            click(cx, first, 2);
            assert_eq!(
                view.update(cx, |o, _| (o.menu, o.sel, o.pin, o.past.len())),
                ("clip", Some(0), first, 0)
            );
        };
        let state = |cx: &mut VisualTestContext| view.update(cx, |o, _| (o.lines.join("\n"), o.past.len(), o.menu));
        let undo = |cx: &mut VisualTestContext| {
            cx.simulate_keystrokes("cmd-z");
            assert_eq!(view.update(cx, |o, _| (o.lines.clone(), o.past.len())), (lines.clone(), 0));
        };
        let all = lines.join("\n");
        let cut = all.replace("    v.trim(0, 4),\n", "");
        let wants = [
            (all.replace("v.trim(0, 4),", "v.trim(0.000, 2.000),\n    v.trim(2.000, 4.000),"), 1),
            (cut.clone(), 1),
            (all.clone(), 0),
            (all.replace(".for(3),\n", ".for(3),\n  v.trim(0, 4).at(2),\n"), 1),
            (all.replace("v.trim(0, 4),", "v.trim(0, 4),\n    v.trim(0, 4),"), 1),
            (cut.clone(), 1),
            (cut, 1),
        ];

        click(cx, first, 1);
        assert_eq!(
            view.update(cx, |o, _| (o.sel, o.menu, o.lines.clone())),
            (Some(0), "", lines.clone())
        );
        cx.simulate_mouse_move(word, None, Modifiers::default());
        cx.simulate_mouse_down(word, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_move(moved, Some(MouseButton::Left), Modifiers::default());
        cx.simulate_mouse_up(moved, MouseButton::Left, Modifiers::default());
        let got = state(cx);
        assert!(
            got.0.contains("  text(\"hi\").at(2).for(3).shift(1.0000),") && got.1 == 1,
            "{}",
            got.0
        );
        cx.run_until_parked();
        undo(cx);
        sync(&view, cx);

        twice(cx);
        cx.simulate_keystrokes("escape");
        assert_eq!(
            view.update(cx, |o, _| (o.menu, o.mouse, o.lines.clone())),
            ("", true, lines.clone())
        );
        twice(cx);
        click(cx, far, 1);
        assert_eq!(state(cx), (all.clone(), 0, ""));

        for (i, want) in wants.iter().enumerate() {
            twice(cx);
            let y = 26. * i as f32
                - match i {
                    0..4 => 270.,
                    4 => 244.,
                    _ => 174.,
                };
            click(cx, point(first.x + px(30.), first.y + px(y)), 1);
            assert_eq!(state(cx), (want.0.clone(), want.1, ""), "item {i}");
            if i == 1 || i == 2 {
                assert_eq!(view.update(cx, |o, _| o.copied.clone()), [(0., "v.trim(0, 4)".into())]);
                assert_eq!(cx.read_from_clipboard().and_then(|i| i.text()).unwrap(), "v.trim(0, 4)");
            }
            if i == 1 {
                cx.write_to_clipboard(ClipboardItem::new_string(String::new()));
                view.update(cx, |o, _| o.copied.clear());
            }
            if want.1 == 1 {
                undo(cx);
            }
        }
        for (key, i) in [
            ("s", 0),
            ("shift-s", 0),
            ("cmd-x", 1),
            ("cmd-c", 2),
            ("cmd-v", 3),
            ("cmd-d", 4),
            ("backspace", 5),
            ("delete", 5),
        ] {
            view.update(cx, |o, _| (o.t, o.sel) = (2., Some(0)));
            cx.simulate_keystrokes(key);
            assert_eq!(state(cx), (wants[i].0.clone(), wants[i].1, ""), "{key}");
            if wants[i].1 == 1 {
                undo(cx);
            }
        }
        assert_eq!(cx.read_from_clipboard().and_then(|i| i.text()).unwrap(), "v.trim(0, 4)");

        view.update(cx, |o, _| o.sel = Some(3));
        cx.simulate_keystrokes("s");
        assert_eq!(state(cx), (all.clone(), 0, ""));
        assert!(view.update(cx, |o, _| o.note.starts_with("put the playhead inside")));
        view.update(cx, |o, _| (o.mouse, o.sel) = (false, Some(0)));
        cx.simulate_keystrokes("s cmd-d");
        assert_eq!(state(cx), (all.clone(), 0, ""));

        view.update(cx, |o, _| (o.mouse, o.anchor, o.cursor) = (true, Some((4, 6)), Some((4, 10))));
        cx.simulate_keystrokes("cmd-c cmd-d");
        assert_eq!(cx.read_from_clipboard().and_then(|i| i.text()).unwrap(), "trim");
        assert_eq!(
            view.update(cx, |o, _| (o.lines.clone(), o.copied.clone())),
            (lines.clone(), vec![(0., "v.trim(0, 4)".into())])
        );
        cx.simulate_keystrokes("cmd-x");
        assert_eq!(view.update(cx, |o, _| o.lines[4].clone()), "    v.(0, 4),");
        cx.simulate_keystrokes("cmd-v");
        assert_eq!(view.update(cx, |o, _| o.lines.clone()), lines);
        cx.simulate_keystrokes("s");
        assert_eq!(view.update(cx, |o, _| o.lines[4].clone()), "    v.trims(0, 4),");
    }

    // footage can be split where a piece is exactly 0.04 seconds of it, the shortest a split may leave: the first
    // piece, and either piece of a reversed clip
    #[gpui::test]
    fn splits_leave_the_shortest_piece(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "shortest");
        let dir = view.update(cx, |o, _| o.script.parent().unwrap().to_path_buf());
        crate::tests::film(&dir.join("w.mp4"), "color=black:s=64x64:r=25:d=10", &[]);
        for (z, frame, whole, cut) in [
            (
                0,
                1.,
                "w.trim(0.2, 3.95).speed(1.5)",
                "w.trim(0.200, 0.240).speed(1.5),\n  w.trim(0.240, 3.950).speed(1.5)",
            ),
            (
                1,
                10.,
                "w.trim(0.063, 5.063).speed(2)",
                "w.trim(0.063, 0.103).speed(2),\n  w.trim(0.103, 5.063).speed(2)",
            ),
        ] {
            let lead = if z == 0 { "" } else { "  color(\"#fff\").for(0.15),\n" };
            let code = |item: &str| format!("settings({{ fps: 60 }})\nconst w = video(\"w.mp4\")\ncat(\n{lead}  {item}\n)");
            view.update(cx, |o, _| o.lines = code(whole).lines().map(String::from).collect());
            sync(&view, cx);
            view.update(cx, |o, _| {
                (o.t, o.sel) = (frame / 60., Some(z));
                o.split();
                assert_eq!((o.lines.join("\n"), o.note.as_str()), (code(cut), ""));
            });
            assert_eq!(sync(&view, cx).len(), z as usize + 2);
        }
        let code = |item: &str| format!("settings({{ fps: 25 }})\nconst w = video(\"w.mp4\")\ncat(\n  {item}\n)");
        for (frame, cut) in [
            (1., "w.trim(3.160, 3.200).reverse(),\n  w.trim(0.200, 3.160).reverse()"),
            (74., "w.trim(0.240, 3.200).reverse(),\n  w.trim(0.200, 0.240).reverse()"),
        ] {
            let whole = code("w.trim(0.2, 3.2).reverse()");
            view.update(cx, |o, _| o.lines = whole.lines().map(String::from).collect());
            sync(&view, cx);
            view.update(cx, |o, _| {
                (o.t, o.sel) = (frame / 25., Some(0));
                o.split();
                assert_eq!((o.lines.join("\n"), o.note.as_str()), (code(cut), ""));
            });
            assert_eq!(sync(&view, cx).len(), 2);
        }
    }

    // splitting a clip that starts half a frame in puts the cut on the frame under the playhead
    #[gpui::test]
    fn splits_half_frame_starts_at_the_playhead(cx: &mut TestAppContext) {
        let (view, cx) = crate::tests::window(cx, "half-split", "stack(rect(9, 9).at(1.45).for(1))");
        view.update(cx, |o, _| {
            let c = o.tl.clips[0].clone();
            for f in [46., 60., 72.] {
                o.t = f / 30.;
                let next = origami_lang::Clip {
                    start: c.start + o.part(&c).unwrap(),
                    ..c.clone()
                };
                assert_eq!(opens(&next, 30.), f);
            }
        });
    }
}
