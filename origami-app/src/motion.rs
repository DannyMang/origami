use crate::{
    Origami,
    adjust::{CODE, Hold, changed, marks, units},
    clip::cut,
    edit::pasted,
    grip::Berth,
    knob::close,
    pulse,
    scene::{stem, title},
    stage::{drag, rest},
    tune::blank,
};
use gpui::{App, Keystroke, Pixels, Point};
use origami_engine::{held, passed, place, tone};
use origami_lang::{Clip, Kind, Val};
use std::mem;

pub const EASES: [&str; 10] = [
    "linear",
    "step",
    "slowIn",
    "slowOut",
    "slowInSlowOut",
    "smooth",
    "springOut",
    "overshootOut",
    "bounceOut",
    "bezier",
];
pub const ATTRS: [(&str, &str, f64, f64, f64, usize); 13] = [
    ("x", "pos x", 0.001, f64::MIN, f64::MAX, 3),
    ("y", "pos y", 0.001, f64::MIN, f64::MAX, 3),
    ("depth", "depth", 0.001, f64::MIN, f64::MAX, 3),
    ("scale", "scale", 0.01, 0.01, f64::MAX, 2),
    ("rotate", "rotate", 1., f64::MIN, f64::MAX, 0),
    ("rotateX", "rotate x", 1., f64::MIN, f64::MAX, 0),
    ("rotateY", "rotate y", 1., f64::MIN, f64::MAX, 0),
    ("opacity", "opacity", 1. / 56., 0., 1., 2),
    ("shown", "shown", 1. / 56., 0., 1., 2),
    ("size", "size", 1., 8., 300., 0),
    ("width", "width", 1., 1., f64::MAX, 0),
    ("height", "height", 1., 1., f64::MAX, 0),
    ("radius", "radius", 1., 0., f64::MAX, 0),
];
pub const STILL: [&str; 4] = ["size", "width", "height", "radius"];
pub const FOLLOWS: [&str; 9] = ["x", "y", "scale", "rotate", "opacity", "depth", "rotateX", "rotateY", "shown"];
const MAKERS: [(&str, Kind); 12] = [
    ("light", Kind::Light),
    ("star", Kind::Star),
    ("model", Kind::Model),
    ("camera", Kind::Camera),
    ("video", Kind::Video),
    ("image", Kind::Image),
    ("text", Kind::Text),
    ("caption", Kind::Text),
    ("color", Kind::Color),
    ("rect", Kind::Rect),
    ("line", Kind::Line),
    ("path", Kind::Path),
];
const SOFT: [f64; 4] = [0.33, 0., 0.67, 1.];

#[derive(Clone, Debug, PartialEq)]
pub struct Key {
    pub time: String,
    pub value: f64,
    pub ease: String,
}

#[derive(Clone, Copy)]
pub enum Pull {
    Key,
    Field(&'static str, f64),
    Bend(bool, f64, f64),
    Zoom(f64),
    Wire(&'static str, f64),
    Place([Option<f64>; 2], [f64; 2], bool, Option<Berth>),
    Corner,
    Dial(usize),
}

#[derive(Clone, Copy)]
pub struct Slip {
    from: Point<Pixels>,
    gain: [f64; 3],
    lo: f64,
    hi: f64,
    pull: Pull,
    pub still: bool,
}

pub struct Entry {
    pub name: &'static str,
    pub text: String,
    pub all: bool,
    pub was: String,
    pub held: Hold,
    pub dial: Option<usize>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Link {
    pub clip: String,
    pub attr: &'static str,
    pub wire: Option<(bool, f64)>,
}

#[derive(Clone, Copy)]
pub struct Cord {
    pub to: (u32, &'static str),
    pub from: Point<Pixels>,
    pub at: Point<Pixels>,
    pub over: Option<(u32, &'static str)>,
}

#[derive(PartialEq)]
pub enum Form {
    Plain,
    Keyed(Vec<Key>),
    Linked(Link),
    Code,
}

impl Slip {
    pub fn tapped(self) -> Option<Entry> {
        let Pull::Field(name, now) = self.pull else { return None };
        let digits = ATTRS.iter().find(|a| a.0 == name)?.5;
        let was = format!("{now:.digits$}");
        self.still.then(|| Entry {
            name,
            text: was.clone(),
            all: true,
            was,
            held: None,
            dial: None,
        })
    }
}

impl Cord {
    pub fn still(&self) -> bool {
        let d = self.at - self.from;
        f32::from(d.x).hypot(f32::from(d.y)) < 4.
    }
}

impl Form {
    pub fn free(&self) -> bool {
        matches!(self, Self::Plain | Self::Keyed(_))
    }
}

pub struct Row {
    pub name: &'static str,
    pub form: Form,
    pub now: f64,
}

pub type Call = (usize, usize, usize);

struct Slot {
    key: usize,
    a: usize,
    b: usize,
    pre: String,
    post: &'static str,
}

pub fn split(s: &str) -> Vec<&str> {
    let (mut out, mut depth, mut quote, mut from) = (vec![], 0, None, 0);
    for (i, c) in s.char_indices() {
        match (quote, c) {
            (Some(q), _) if c == q => quote = None,
            (Some(_), _) => {}
            (_, '"' | '\'') => quote = Some(c),
            (_, '(' | '[' | '{') => depth += 1,
            (_, ')' | ']' | '}') => depth -= 1,
            (_, ',') if depth == 0 => {
                out.push(&s[from..i]);
                from = i + 1;
            }
            _ => {}
        }
    }
    out.push(&s[from..]);
    out
}

fn share(time: &str) -> Option<f64> {
    time.trim_matches(['"', '\'']).strip_suffix('%')?.parse().ok()
}

pub fn parse(arg: &str) -> Option<Vec<Key>> {
    let inner = arg.trim().strip_prefix("keys(")?.strip_suffix(')')?;
    let key = |k: &str| {
        let f = split(k.trim().strip_prefix('[')?.strip_suffix(']')?);
        let time = f[0].trim();
        Some(Key {
            time: time.parse::<f64>().ok().or(share(time)).map(|_| time.to_string())?,
            value: f.get(1)?.trim().parse().ok()?,
            ease: f.get(2).map_or("", |e| e.trim()).into(),
        })
    };
    split(inner).into_iter().map(key).collect()
}

pub fn print(keys: &[Key]) -> String {
    let key = |k: &Key| format!("[{}, {}{}{}]", k.time, k.value, if k.ease.is_empty() { "" } else { ", " }, k.ease);
    format!("keys({})", keys.iter().map(key).collect::<Vec<_>>().join(", "))
}

pub fn secs(time: &str, len: f64) -> f64 {
    match (share(time), time.parse::<f64>().unwrap_or(0.)) {
        (Some(p), _) => p / 100. * len,
        (_, t) if t < 0. => len + t,
        (_, t) => t,
    }
}

fn round(v: f64, places: i32) -> f64 {
    (v * 10f64.powi(places)).round() / 10f64.powi(places)
}

fn stamp(old: &str, t: f64, len: f64) -> String {
    match share(old) {
        Some(_) => format!("\"{}%\"", round(t / len * 100., 1)),
        None if old.starts_with('-') => round((t - len).min(-0.001), 3).to_string(),
        None => round(t, 3).to_string(),
    }
}

pub fn nudge(keys: &mut [Key], i: usize, frames: f64, value: f64, len: f64, fps: f64) {
    let at = |k: Option<&Key>| k.map(|k| secs(&k.time, len));
    let (lo, hi) = (
        at(i.checked_sub(1).and_then(|p| keys.get(p))).map_or(0., |t| t + 1. / fps),
        at(keys.get(i + 1)).map_or(len, |t| t - 1. / fps),
    );
    let Some(k) = keys.get_mut(i) else { return };
    if frames != 0. {
        k.time = stamp(&k.time, (secs(&k.time, len) + frames / fps).min(hi).max(lo), len);
    }
    k.value = value;
}

pub fn plant(keys: &mut Vec<Key>, t: f64, value: f64, len: f64) {
    let i = keys.iter().position(|k| secs(&k.time, len) > t).unwrap_or(keys.len());
    let (time, ease) = (round(t, 3).to_string(), String::new());
    keys.insert(i, Key { time, value, ease });
}

fn here(keys: &[Key], t: f64, len: f64, fps: f64) -> Option<usize> {
    keys.iter().position(|k| (secs(&k.time, len) - t).abs() < 0.5 / fps)
}

fn without(mut keys: Vec<Key>, i: usize) -> String {
    let k = keys.remove(i);
    if keys.is_empty() { k.value.to_string() } else { print(&keys) }
}

pub fn toggle(old: &str, t: f64, now: f64, len: f64, fps: f64) -> String {
    let Some(mut keys) = parse(old) else {
        return format!("keys([{}, {now}])", round(t, 3));
    };
    match here(&keys, t, len, fps) {
        Some(i) => return without(keys, i),
        None => plant(&mut keys, t, now, len),
    };
    print(&keys)
}

pub fn assign(old: &str, t: f64, v: f64, len: f64, fps: f64) -> String {
    let Some(mut keys) = parse(old) else { return v.to_string() };
    match here(&keys, t, len, fps) {
        Some(i) => keys[i].value = v,
        None => plant(&mut keys, t, v, len),
    }
    print(&keys)
}

pub fn link(arg: &str) -> Option<Link> {
    let arg = arg.trim();
    let wrap = ["add(", "mul("].iter().position(|w| arg.starts_with(w) && arg.ends_with(')'));
    let (path, wire) = match wrap.map(|i| (i, split(&arg[4..arg.len() - 1]))) {
        Some((i, args)) if args.len() == 2 => (args[0].trim(), Some((i == 1, args[1].trim().parse().ok()?))),
        Some(_) => return None,
        None => (arg, None),
    };
    let (clip, attr) = path.split_once('.')?;
    let attr = match attr {
        "pos.x" => "x",
        "pos.y" => "y",
        a => FOLLOWS[2..8].iter().copied().find(|r| *r == a)?,
    };
    let word = !clip.is_empty() && clip.chars().all(|c| c.is_alphanumeric() || c == '_');
    word.then(|| Link {
        clip: clip.into(),
        attr,
        wire,
    })
}

pub fn tie(l: &Link) -> String {
    let path = format!("{}.{}{}", l.clip, if l.attr.len() == 1 { "pos." } else { "" }, l.attr);
    match l.wire {
        Some((mul, n)) => format!("{}({path}, {n})", if mul { "mul" } else { "add" }),
        None => path,
    }
}

pub fn retie(old: &str, n: f64) -> String {
    let wired = link(old).filter(|l| l.wire.is_some());
    wired.map_or(old.into(), |l| {
        tie(&Link {
            wire: l.wire.map(|w| (w.0, round(n, 3))),
            ..l
        })
    })
}

pub fn tidy(name: &str, v: f64) -> f64 {
    let fit = |a: &(&str, &str, f64, f64, f64, usize)| round(v.clamp(a.3, a.4), a.5 as i32);
    ATTRS.iter().find(|a| a.0 == name).map_or(v, fit)
}

pub fn bend(ease: &str) -> Option<[f64; 4]> {
    if ease.is_empty() || ease.trim_matches(['"', '\'']) == "linear" {
        return Some([0.33, 0.33, 0.67, 0.67]);
    }
    let args = split(ease.strip_prefix("bezier(")?.strip_suffix(')')?);
    let v: Option<Vec<f64>> = args.into_iter().map(|x| x.trim().parse().ok()).collect();
    v?.try_into().ok()
}

pub fn handle(a: (f64, f64), b: (f64, f64), v: [f64; 4], lead: bool) -> (f64, f64) {
    let i = if lead { 0 } else { 2 };
    (a.0 + v[i] * (b.0 - a.0), a.1 + v[i + 1] * (b.1 - a.1))
}

pub fn bent(ease: &str, lead: bool, a: (f64, f64), b: (f64, f64), at: (f64, f64)) -> String {
    let (mut v, i) = (bend(ease).unwrap_or(SOFT), if lead { 0 } else { 2 });
    v[i] = round(((at.0 - a.0) / (b.0 - a.0).max(1e-9)).clamp(0., 1.), 2);
    if b.1 != a.1 {
        v[i + 1] = round((at.1 - a.1) / (b.1 - a.1), 2);
    }
    format!("bezier({}, {}, {}, {})", v[0], v[1], v[2], v[3])
}

fn bounds(values: impl Iterator<Item = f64>) -> (f64, f64) {
    let (lo, hi) = values.fold((f64::MAX, f64::MIN), |(lo, hi), v| (lo.min(v), hi.max(v)));
    if hi - lo < 1e-9 { (lo - 0.5, hi + 0.5) } else { (lo, hi) }
}

pub fn curve(c: &Clip, name: &str) -> Vec<f32> {
    match c.vals().find(|v| v.0 == name).map(|v| v.1) {
        Some(Val::Frames(_, s, _)) => s.clone(),
        Some(Val::Fixed(v)) => vec![*v as f32],
        None => vec![],
    }
}

fn op(name: &str) -> (&str, usize) {
    match name {
        "x" | "y" => ("pos", (name == "y") as usize),
        _ => (name, 0),
    }
}

pub fn makes(word: &str, kind: Kind) -> bool {
    MAKERS.contains(&(word, kind))
}

fn chain(s: &str, from: usize, kind: Kind) -> Option<Vec<Call>> {
    let row = blank(s.get(from..)?.split('\n').next()?);
    let word = |c: &u8| c.is_ascii_alphanumeric() || *c == b'_';
    let name = |open: usize| open - row.as_bytes()[..open].iter().rev().take_while(|c| word(c)).count();
    let made = |open: &usize| makes(&row[name(*open)..*open], kind);
    let mut opens = row.match_indices('(').map(|o| o.0).filter(made);
    let (open, None) = (opens.next()?, opens.next()) else {
        return None;
    };
    links(s, (from + name(open), from + open, close(s.as_bytes(), from + open)?))
}

pub fn trail(code: &str, at: usize) -> Option<Vec<Call>> {
    let word = |c: &u8| c.is_ascii_alphanumeric() || b"_$".contains(c);
    let open = at + code[at..].bytes().take_while(word).count();
    let shut = match code[open..].starts_with('(') {
        true => close(code.as_bytes(), open)?,
        false => open.checked_sub(1).filter(|end| *end >= at)?,
    };
    links(code, (at, open, shut))
}

fn past(s: &str) -> &str {
    let s = s.trim_start();
    match (s.strip_prefix("//"), s.strip_prefix("/*")) {
        (Some(rest), _) => past(rest.find('\n').map_or("", |i| &rest[i..])),
        (_, Some(rest)) => past(rest.split_once("*/").map_or("", |r| r.1)),
        _ => s,
    }
}

fn links(s: &str, first: Call) -> Option<Vec<Call>> {
    let (b, word) = (s.as_bytes(), |c: &u8| c.is_ascii_alphanumeric() || *c == b'_');
    let mut out = vec![first];
    loop {
        let tail = past(&s[out[out.len() - 1].2 + 1..]);
        let (at, n) = (
            s.len() - tail.len() + 1,
            tail.strip_prefix('.').map_or(0, |t| t.bytes().take_while(word).count()),
        );
        if n == 0 || b.get(at + n) != Some(&b'(') {
            return Some(out);
        }
        out.push((at, at + n, close(b, at + n)?));
    }
}

pub fn bare(s: &str, a: usize, b: usize) -> (usize, usize) {
    let code = blank(&s[a..b]);
    let a = a + code.len() - code.trim_start().len();
    (a, a + code.trim().len())
}

pub fn arg(s: &str, open: usize, end: usize, n: usize) -> Option<(usize, usize)> {
    let code = blank(&s[open + 1..end]);
    let args = split(&code);
    let (arg, a) = (args.get(n)?, open + 1 + args[..n].iter().map(|s| s.len() + 1).sum::<usize>());
    let a = a + arg.len() - arg.trim_start().len();
    (!arg.trim().is_empty()).then_some((a, a + arg.trim().len()))
}

fn tail(s: &str, a: usize, b: usize) -> (usize, &'static str) {
    let code = blank(&s[a..b]);
    let kept = code.trim_end();
    let gap = match kept {
        "" => "",
        k if k.ends_with(',') => " ",
        _ => ", ",
    };
    (a + kept.len(), gap)
}

fn slot(s: &str, calls: &[Call], name: &str) -> Option<Slot> {
    let word = |c: &Call| &s[c.0..c.1];
    let new = |a, b, pre: String, post| Some(Slot { key: a, a, b, pre, post });
    let (maker, last) = (calls[0], calls[calls.len() - 1]);
    if let ("width" | "height", "rect") = (name, word(&maker)) {
        let (a, b) = arg(s, maker.1, maker.2, (name == "height") as usize)?;
        return new(a, b, String::new(), "");
    }
    if let "size" | "color" | "font" | "background" | "outline" | "outlineWidth" | "radius" | "width" = name {
        if maker.2 < maker.1 {
            return None;
        }
        let at = match word(&maker) {
            "rect" => 2,
            "line" => 4,
            _ => 1,
        };
        let Some((a, b)) = arg(s, maker.1, maker.2, at) else {
            let (p, gap) = tail(s, maker.1 + 1, maker.2);
            return new(p, p, format!("{gap}{{ {name}: "), " }");
        };
        if !s[a..b].starts_with('{') || !s[a..b].ends_with('}') {
            return None;
        }
        let (code, mut at) = (blank(&s[a + 1..b - 1]), a + 1);
        for e in split(&code) {
            if e.trim() == name {
                return None;
            }
            if let Some(colon) = e.find(':') {
                let (key, end) = bare(s, at, at + colon);
                if s[key..end].trim_matches(['"', '\'']) == name {
                    let (a, b) = bare(s, at + colon + 1, at + e.len());
                    return new(a, b, String::new(), "").map(|slot| Slot { key, ..slot });
                }
            }
            at += e.len() + 1;
        }
        let (p, gap) = tail(s, a + 1, b - 1);
        let (gap, post) = (if gap.is_empty() { " " } else { gap }, if b - a == 2 { " " } else { "" });
        return new(p, p, format!("{gap}{name}: "), post);
    }
    let (op, n) = op(name);
    let mut found = calls[1..].iter().filter(|c| word(c) == op);
    match (found.next(), found.next()) {
        (Some(_), Some(_)) => None,
        (Some(&(_, open, end)), _) => match arg(s, open, end, n) {
            Some((a, b)) => new(a, b, String::new(), ""),
            None => {
                let (p, gap) = tail(s, open + 1, end);
                new(p, p, if n == 1 && gap.is_empty() { "null, " } else { gap }.into(), "")
            }
        },
        (None, _) => {
            let line = s[..last.0].rfind('\n').map_or(0, |i| i + 1);
            let pad = s
                .get(line..last.0.saturating_sub(1))
                .filter(|p| calls.len() > 1 && p.trim().is_empty());
            let (call, post) = match (name, word(&maker)) {
                ("y", _) => ("pos(null, ".into(), ")"),
                ("x", "caption") => ("pos(".into(), ", 0.84)"),
                _ => (format!("{op}("), ")"),
            };
            new(
                last.2 + 1,
                last.2 + 1,
                format!("{}.{call}", pad.map_or(String::new(), |p| format!("\n{p}"))),
                post,
            )
        }
    }
}

fn read(s: &str, from: usize, kind: Kind, name: &str) -> Option<(Slot, bool)> {
    sited(s, &chain(s, from, kind)?, name)
}

fn sited(s: &str, calls: &[Call], name: &str) -> Option<(Slot, bool)> {
    Some((slot(s, calls, name)?, &s[calls[0].0..calls[0].1] == "caption"))
}

fn spread(s: &str, from: usize, kind: Kind) -> Option<(String, usize)> {
    let calls = chain(s, from, kind)?;
    let mut found = calls[1..].iter().filter(|c| &s[c.0..c.1] == "pos");
    let (&(_, open, end), None) = (found.next()?, found.next()) else {
        return None;
    };
    let (a, b) = bare(s, open + 1, end);
    let clip = s[a..b].strip_suffix(".pos")?;
    link(&format!("{clip}.pos.x"))?;
    let last = calls[calls.len() - 1].2 + 1;
    Some((format!("{}{clip}.pos.x, {clip}.pos.y{}", &s[from..a], &s[b..last]), last))
}

pub fn name(s: &str, from: usize, kind: Kind) -> Option<&str> {
    let mut head = s[from..chain(s, from, kind)?[0].0].trim().strip_suffix('=')?.split_whitespace();
    let (word, name, None) = (head.next()?, head.next()?, head.next()) else {
        return None;
    };
    ["const", "let", "var"].contains(&word).then_some(name)
}

pub fn ties(s: &str, from: usize, kind: Kind) -> Vec<(&'static str, Link)> {
    let wide = spread(s, from, kind);
    let (s, from) = wide.as_ref().map_or((s, from), |w| (w.0.as_str(), 0));
    let Some(calls) = chain(s, from, kind) else {
        return vec![];
    };
    let tied = |n: &&'static str| {
        let (slot, _) = sited(s, &calls, n)?;
        Some((*n, link(&s[slot.a..slot.b])?))
    };
    FOLLOWS.iter().filter_map(tied).collect()
}

fn source(s: &str, to: usize, from: (usize, Kind, &'static str)) -> Result<Link, String> {
    let Some(clip) = name(s, from.0, from.1) else {
        return Err("give that clip a name (const name = ...) so it can be followed".into());
    };
    if from.0 >= to {
        return Err(format!(
            "{clip} must come first in the script: a clip can only follow one defined above it"
        ));
    }
    if !FOLLOWS[..8].contains(&from.2) {
        return Err("pos, depth, scale, the rotations and opacity can be followed".into());
    }
    Ok(Link {
        clip: clip.into(),
        attr: from.2,
        wire: None,
    })
}

pub fn follow(s: &str, to: (usize, Kind, &str), from: (usize, Kind, &'static str)) -> Result<String, String> {
    let new = source(s, to.0, from)?;
    if ties(s, to.0, to.1).iter().any(|t| t.0 == to.2 && t.1 == new) {
        return Ok(s.into());
    }
    amend(s, to.0, to.1, to.2, |_| tie(&new)).ok_or("that property is not written in a way the Motion tab can rewrite".into())
}

pub fn sever(s: &str, from: usize, kind: Kind, name: &str, now: impl Fn(&str) -> f64) -> String {
    let both = matches!(name, "x" | "y") && spread(s, from, kind).is_some();
    let cut = |s: String, n: &str| amend(&s, from, kind, n, |_| tidy(n, now(n)).to_string()).unwrap_or(s);
    ["x", "y"]
        .into_iter()
        .filter(|n| both && *n != name)
        .chain([name])
        .fold(s.into(), cut)
}

pub fn amend(s: &str, from: usize, kind: Kind, name: &str, f: impl FnOnce(&str) -> String) -> Option<String> {
    let wide = spread(s, from, kind).filter(|_| matches!(name, "x" | "y"));
    let wide = wide.map(|(w, last)| format!("{}{w}{}", &s[..from], &s[last..]));
    let s = wide.as_deref().unwrap_or(s);
    fill(s, read(s, from, kind, name)?.0, f)
}

pub fn spanned(s: &str, calls: &[Call], name: &str) -> Option<(usize, usize)> {
    slot(s, calls, name).map(|slot| (slot.a, slot.b))
}

pub fn written<'a>(s: &'a str, calls: &[Call], name: &str) -> Option<&'a str> {
    spanned(s, calls, name).map(|(a, b)| s[a..b].trim())
}

pub fn set(s: &str, calls: &[Call], name: &str, f: impl FnOnce(&str) -> String) -> Option<String> {
    fill(s, slot(s, calls, name)?, f)
}

fn fill(s: &str, slot: Slot, f: impl FnOnce(&str) -> String) -> Option<String> {
    let old = s[slot.a..slot.b].trim();
    let new = Some(f(old)).filter(|new| new != old)?;
    Some(format!("{}{}{new}{}{}", &s[..slot.a], slot.pre, slot.post, &s[slot.b..]))
}

pub fn splice(s: &str, calls: &[Call], name: &str, new: &str) -> Option<(usize, usize, String)> {
    let slot = slot(s, calls, name)?;
    Some((slot.a, slot.b, format!("{}{new}{}", slot.pre, slot.post)))
}

pub const UNQUOTABLE: &str = "the name of this font file has a quote mark in it, which a script cannot hold: rename the file";

pub fn unquotable(name: &str) -> bool {
    name.contains(['"', '\\', '\n', '\r'])
}

pub fn literal(old: &str) -> Option<&str> {
    let quoted = |q: char| old.len() > 1 && old.starts_with(q) && old.ends_with(q) && old.matches(q).count() == 2;
    (quoted('"') || quoted('\'')).then(|| &old[1..old.len() - 1])
}

pub fn centre(s: &str, from: usize, kind: Kind) -> Option<String> {
    let end = chain(s, from, kind)?.last()?.2 + 1;
    Some(format!("{}.centered(){}", &s[..end], &s[end..]))
}

pub fn surplus(s: &str, calls: &[Call], name: &str) -> Option<(usize, usize)> {
    let slot = slot(s, calls, name).filter(|slot| slot.key < slot.a)?;
    let (from, to) = (calls[0].1, calls[0].2 + 1);
    let code = blank(&s[from..to]);
    let (head, rest) = (code[..slot.key - from].trim_end(), code[slot.b - from..].trim_start());
    Some(match (rest.strip_prefix(','), head.strip_suffix('{')) {
        (Some(rest), _) => (slot.key, s.len() - s[to - rest.len()..].trim_start().len()),
        (None, Some(lead)) => (from + lead.trim_end().strip_suffix(',')?.len(), to - rest.strip_prefix('}')?.len()),
        _ => {
            let comma = from + head.strip_suffix(',')?.len();
            match s[comma + 1..slot.key].trim().is_empty() {
                true => (comma, slot.b),
                false => (slot.key, s.len() - s[slot.b..].trim_start().len()),
            }
        }
    })
}

fn omit(s: &str, from: usize, kind: Kind, name: &str) -> Option<String> {
    let (a, b) = surplus(s, &chain(s, from, kind)?, name)?;
    Some(format!("{}{}", &s[..a], &s[b..]))
}

pub fn named(c: &Clip) -> impl Iterator<Item = &'static str> {
    let fits = |name: &&str| match (c.kind, *name) {
        (Kind::Sound, _) | (Kind::Camera | Kind::Light, "scale" | "opacity") => false,
        (Kind::Video, _) if !c.video => false,
        (_, "rotateX" | "rotateY") => c.depth.is_some(),
        (Kind::Text, "shown" | "size") | (Kind::Rect, "width" | "height" | "radius") | (Kind::Line, "width") => true,
        (_, name) => !STILL.contains(&name) && name != "shown",
    };
    ATTRS.iter().map(|a| a.0).filter(fits)
}

impl Origami {
    pub fn offset(&self, c: &Clip) -> Option<usize> {
        let row = (c.home as usize).checked_sub(1).filter(|r| *r < self.lines.len())?;
        (row < self.sure()).then(|| self.lines[..row].iter().map(|l| l.len() + 1).sum())
    }

    pub fn sites(&self) -> (String, Vec<Option<usize>>) {
        let starts: Vec<usize> = self
            .lines
            .iter()
            .scan(0, |at, l| Some(mem::replace(at, *at + l.len() + 1)))
            .take(self.sure())
            .collect();
        let at = self.tl.clips.iter().map(|c| starts.get((c.home as usize).checked_sub(1)?).copied());
        (self.lines.join("\n"), at.collect())
    }

    pub fn frame(&self, c: &Clip) -> f64 {
        passed(c, held(c, self.t), self.fps()).clamp(0., (cut(c).1 * self.fps()).round())
    }

    pub fn centre(&self, c: &Clip, name: &str) -> f64 {
        let (w, h) = (self.tl.size.0 as f64, self.tl.size.1 as f64);
        if matches!(c.kind, Kind::Camera | Kind::Light) {
            return 0.5;
        }
        let (.., x, y) = place(c, (w, h), 1.);
        round(if name == "x" { x / w } else { y / h }, 3)
    }

    pub fn rows(&self, c: &Clip) -> Vec<Row> {
        let text = self.lines.join("\n");
        let rows = self.rows_at(c, &text, self.offset(c));
        if self.kin(c) < 2 {
            return rows;
        }
        let own = |name: &str| self.place_of(c, &text, name);
        let used = self.listed(c, |name| own(name).ok()??.read(&text, name));
        let pick = |(made, used): (Row, Row)| if matches!(own(made.name), Ok(None)) { made } else { used };
        rows.into_iter().zip(used).map(pick).collect()
    }

    pub fn rows_at(&self, c: &Clip, text: &str, from: Option<usize>) -> Vec<Row> {
        let wide = from.and_then(|from| spread(text, from, c.kind));
        let (text, from) = wide.as_ref().map_or((text, from), |w| (w.0.as_str(), Some(0)));
        let calls = from.and_then(|from| chain(text, from, c.kind));
        self.listed(c, |name| {
            let (s, caption) = sited(text, calls.as_ref()?, name)?;
            Some((text[s.a..s.b].trim().into(), caption))
        })
    }

    fn listed(&self, c: &Clip, read: impl Fn(&str) -> Option<(String, bool)>) -> Vec<Row> {
        let frame = self.frame(c) as usize;
        let row = |name| {
            let val = c.vals().find(|v| v.0 == name).map(|v| v.1);
            let live = match name {
                "width" if c.kind == Kind::Rect => c.w as f64,
                "size" | "width" => c.size,
                "height" => c.h as f64,
                "radius" => c.radius,
                _ => val.map_or(0., |v| v.at(frame)),
            };
            let site = read(name);
            let (form, now) = match site.as_ref().map(|(old, caption)| (old.as_str(), *caption)) {
                None => (Form::Code, live),
                Some(("" | "null", caption)) => match (name, val) {
                    (name, _) if STILL.contains(&name) => (Form::Plain, live),
                    ("x" | "y", None) => (Form::Plain, self.centre(c, name)),
                    ("y", Some(Val::Fixed(v))) if caption && *v == 0.84 => (Form::Plain, live),
                    ("depth", None) => (Form::Plain, live),
                    ("rotate" | "depth" | "rotateX" | "rotateY", Some(Val::Fixed(v))) if *v == 0. => (Form::Plain, live),
                    ("scale" | "opacity" | "shown", Some(Val::Fixed(v))) if *v == 1. => (Form::Plain, live),
                    _ => (Form::Code, live),
                },
                Some((old, _)) => match (old.parse(), parse(old)) {
                    (Ok(v), _) => (Form::Plain, v),
                    (_, Some(keys)) => (Form::Keyed(keys), live),
                    _ => (link(old).filter(|_| !STILL.contains(&name)).map_or(Form::Code, Form::Linked), live),
                },
            };
            Row { name, form, now }
        };
        named(c).map(row).collect()
    }

    pub fn option(&self, c: &Clip, name: &str) -> Option<String> {
        let text = self.lines.join("\n");
        let (s, _) = read(&text, self.offset(c)?, c.kind, name)?;
        let old = text[s.a..s.b].trim();
        if old.is_empty() {
            Some(String::new())
        } else {
            literal(old).map(String::from)
        }
    }

    pub fn swing(&self, c: &Clip, row: &Row) -> (f64, f64) {
        let keys = match &row.form {
            Form::Keyed(keys) => &keys[..],
            Form::Linked(_) => &[],
            _ => return (0., 1.),
        };
        match row.name {
            "opacity" | "shown" => (0., 1.),
            name => bounds(keys.iter().map(|k| k.value).chain(curve(c, name).into_iter().map(f64::from))),
        }
    }

    pub fn reach(&self, c: &Clip, rows: &[Row]) -> (f64, f64) {
        let keyed = rows.iter().filter(|r| matches!(r.form, Form::Keyed(_) | Form::Linked(_)));
        let ends: Vec<f64> = keyed.flat_map(|r| <[f64; 2]>::from(self.swing(c, r))).collect();
        match self.slip {
            Some(s) => (s.lo, s.hi),
            None if ends.is_empty() => (0., 1.),
            None => bounds(ends.into_iter()),
        }
    }

    fn amend(&mut self, c: &Clip, name: &str, f: impl FnOnce(&str) -> String) {
        let text = self.lines.join("\n");
        match self.change_at(c, &text, name, f) {
            Ok(Some(text)) => self.put(&text),
            Ok(None) => {}
            Err(why) => self.note = why,
        }
    }

    pub fn put(&mut self, text: &str) {
        self.lines = text.split('\n').map(String::from).collect();
    }

    pub fn bound(&self, to: (u32, &'static str), from: (u32, &'static str)) -> Result<String, String> {
        let at = |z: u32| {
            self.tl
                .clips
                .iter()
                .find(|c| c.z == z)
                .and_then(|c| Some((self.offset(c)?, c.kind, c)))
        };
        let (Some(a), Some(b)) = (at(to.0), at(from.0)) else {
            return Err(String::new());
        };
        let pairs = match (to.1, from.1) {
            (_, "pos") => vec![("x", "x"), ("y", "y")],
            (t, "") => vec![(t, t)],
            (t, f) => vec![(t, f)],
        };
        let tied = |s: String, (t, f)| match self.place_of(a.2, &s, t)? {
            None => follow(&s, (a.0, a.1, t), (b.0, b.1, f)),
            Some(_) => {
                let new = tie(&source(&s, a.0, (b.0, b.1, f))?);
                Ok(self.change_at(a.2, &s, t, |_| new)?.unwrap_or(s))
            }
        };
        pairs.into_iter().try_fold(self.lines.join("\n"), tied)
    }

    pub fn bind(&mut self, to: (u32, &'static str), from: (u32, &'static str)) {
        match self.bound(to, from) {
            Ok(text) => self.change(|this| this.put(&text)),
            Err(note) => self.note = note,
        }
    }

    pub fn tied(&self, (z, name): (u32, &'static str)) -> Option<(Clip, Vec<Row>)> {
        let c = self.tl.clips.iter().find(|c| c.z == z)?.clone();
        let rows = self.rows(&c);
        rows.iter()
            .any(|r| r.name == name && matches!(r.form, Form::Linked(_)))
            .then_some((c, rows))
    }

    pub fn sever(&mut self, at: (u32, &'static str)) {
        let Some((c, rows)) = self.tied(at) else { return };
        let now = |n: &str| rows.iter().find(|r| r.name == n).map_or(0., |r| r.now);
        if !matches!(self.place_of(&c, &self.lines.join("\n"), at.1), Ok(None)) {
            return self.change(|this| this.amend(&c, at.1, |_| tidy(at.1, now(at.1)).to_string()));
        }
        if let Some(text) = self.offset(&c).map(|from| sever(&self.lines.join("\n"), from, c.kind, at.1, now)) {
            self.change(|this| this.put(&text));
        }
    }

    pub fn wrap(&mut self, at: (u32, &'static str), wire: Option<(bool, f64)>) {
        let Some((c, _)) = self.tied(at) else { return };
        let wired = |old: &str| link(old).map_or(old.into(), |l| tie(&Link { wire, ..l }));
        self.change(|this| this.amend(&c, at.1, wired));
    }

    pub fn trace(&mut self, at: (u32, &'static str)) {
        let Some((_, rows)) = self.tied(at) else { return };
        let (text, sites) = self.sites();
        let from = rows.iter().find_map(|r| match &r.form {
            Form::Linked(l) if r.name == at.1 => {
                let source = |(c, f): &(&Clip, &Option<usize>)| f.and_then(|f| name(&text, f, c.kind)) == Some(l.clip.as_str());
                self.tl.clips.iter().zip(&sites).find(source).map(|x| x.0)
            }
            _ => None,
        });
        if let Some(z) = from.map(|c| c.z).filter(|z| self.sel != Some(*z)) {
            self.pick(z);
        }
    }

    pub fn unfurl(&mut self, z: u32) {
        match self.open.iter().position(|o| *o == z) {
            Some(i) => drop(self.open.remove(i)),
            None => self.open.push(z),
        }
    }

    fn shape(&mut self, c: &Clip, name: &str, f: impl FnOnce(&mut Vec<Key>)) {
        let rekey = |mut keys: Vec<Key>| {
            f(&mut keys);
            print(&keys)
        };
        self.amend(c, name, |old| parse(old).map_or(old.into(), rekey));
    }

    fn held(&self) -> Option<(Clip, &'static str, usize)> {
        let (_, name, i) = self.key.filter(|_| self.motion)?;
        Some((self.opened()?.clone(), name, i))
    }

    pub fn pick(&mut self, z: u32) {
        (self.whole, self.unpicked) = (false, false);
        self.ghost = None;
        self.repick();
        self.many.clear();
        (self.sel, self.key) = (Some(z), None);
        if !self.open.contains(&z) {
            self.open.push(z);
        }
        if let Some(row) = self.opened().map(|c| (c.home as usize).saturating_sub(1)) {
            self.reveal(row);
        }
    }

    pub fn seize(&mut self, from: Point<Pixels>, gain: [f64; 3], pull: Pull) {
        self.ghost = None;
        let (lo, hi) = self.opened().map_or((0., 1.), |c| self.reach(c, &self.rows(c)));
        (self.slip, self.base) = (
            Some(Slip {
                from,
                gain,
                lo,
                hi,
                pull,
                still: true,
            }),
            self.lines.clone(),
        );
    }

    fn live(&self, name: &str) -> Option<(Clip, Row)> {
        let c = self.opened()?.clone();
        let row = self.rows(&c).into_iter().find(|r| r.name == name && r.form.free())?;
        Some((c, row))
    }

    pub fn refuse(&mut self, name: &str) {
        if let Some(why) = self.opened().and_then(|c| self.refusal(c, name)) {
            self.note = why;
        }
    }

    pub fn tug(&mut self, name: &'static str, from: Point<Pixels>) {
        if let (Some((_, row)), Some(a)) = (self.live(name), ATTRS.iter().find(|a| a.0 == name)) {
            self.seize(from, [0., a.2, 0.], Pull::Field(name, row.now));
        } else {
            self.refuse(name);
        }
    }

    pub fn pin(&mut self, name: &'static str) {
        let Some((c, row)) = self.live(name).filter(|_| !STILL.contains(&name)) else {
            return self.refuse(name);
        };
        let (len, fps) = (cut(&c).1, self.fps());
        let (t, now) = (
            self.frame(&c) / fps,
            if row.form == Form::Plain { row.now } else { tidy(name, row.now) },
        );
        self.change(|this| this.amend(&c, name, |old| toggle(old, t, now, len, fps)));
        self.key = None;
    }

    pub fn dye(&mut self, name: &'static str) {
        let Some(c) = self.opened().cloned() else { return };
        let new = if name == "color" { "\"#ffffff\"" } else { "\"#00000088\"" };
        match self.option(&c, name).map(|c| (c.is_empty(), tone(&c))) {
            Some((true, _)) => self.change(|this| this.amend(&c, name, |_| new.into())),
            Some((_, Some(_))) => {}
            _ => return,
        }
        let text = self.lines.join("\n");
        let Some((s, _)) = self.offset(&c).and_then(|from| read(&text, from, c.kind, name)) else {
            return;
        };
        let (row, col) = (
            text[..s.a].matches('\n').count(),
            s.a - text[..s.a].rfind('\n').map_or(0, |i| i + 1),
        );
        let board = self.board(row, col).filter(|k| k.3.iter().any(|k| k.label == "#"));
        self.knobbed = board.map(|_| (row, col));
        if self.knobbed.is_some() {
            self.reveal(row);
        }
    }

    fn site(&self, row: usize) -> Option<(String, usize)> {
        let from = (row < self.lines.len().min(self.sure())).then(|| self.lines[..row].iter().map(|l| l.len() + 1).sum())?;
        Some((self.lines.join("\n"), from))
    }

    pub fn fonting(&mut self, row: usize) {
        let Some((text, from)) = self.site(row) else {
            return self.note = "the code has unsaved lines added or removed, cmd+s saves it so you can change this font".into();
        };
        if self.shut == "font" {
            return;
        }
        if read(&text, from, Kind::Text, "font").is_none() {
            return self.note = format!("line {} cannot be rewritten safely, edit the script to change its font", row + 1);
        }
        self.sift.0.clear();
        let at = self.shelf().iter().position(|n| stem(n) == self.faced(row)).unwrap_or(0);
        (self.menu, self.sift.1, self.sift.2) = ("font", at.saturating_sub(3) as f32, false);
    }

    pub fn face(&mut self, row: usize, name: &str) {
        let Some((text, from)) = self.site(row) else { return };
        let new = match name {
            "" => omit(&text, from, Kind::Text, "font"),
            _ if unquotable(name) => return self.note = UNQUOTABLE.into(),
            _ => amend(&text, from, Kind::Text, "font", |_| format!("\"{name}\"")),
        };
        if let Some(new) = new {
            self.change(|this| this.put(&new));
            pulse::beat("font picked");
        }
    }

    pub fn punch(&mut self, key: &Keystroke, cx: &App) {
        let Some(e) = &mut self.entry else { return };
        let (cmd, name) = (key.modifiers.platform || key.modifiers.control, key.key.as_str());
        let typed = match name {
            "escape" => return self.entry = None,
            "enter" => return self.enact(),
            "tab" => {
                self.enact();
                return self.spent = true;
            }
            "s" if cmd => {
                self.store();
                return self.enact();
            }
            "a" if cmd => return e.all = true,
            "v" if cmd => pasted(cx),
            _ if cmd => return,
            _ => key.key_char.clone().unwrap_or_default(),
        };
        let typed: String = typed.chars().filter(|c| !c.is_control()).collect();
        let wipe = matches!(name, "backspace" | "delete");
        if (wipe || !typed.is_empty()) && mem::take(&mut e.all) {
            e.text.clear();
        } else if wipe {
            e.text.pop();
        }
        e.text += &typed;
    }

    pub fn enact(&mut self) {
        let Some(e) = self.entry.take().filter(changed) else {
            return;
        };
        if e.name == CODE {
            return self.recolour(e);
        }
        let text = e.text.trim();
        let text = e
            .dial
            .map_or(units(e.name), marks)
            .iter()
            .find_map(|u| text.strip_suffix(u))
            .unwrap_or(text)
            .trim_end();
        let point = text.replace(',', ".");
        if text
            .split_once(',')
            .is_some_and(|(a, b)| b.len() == 3 && !matches!(a, "" | "-" | "0" | "-0"))
        {
            let whole = text.replace(',', "");
            return self.note = format!("{text} could be {whole} or {point}, so {} stays {}", title(e.name), e.was);
        }
        let Some(v) = point.parse::<f64>().ok().filter(|v| v.is_finite()) else {
            return self.note = format!("{} needs a number, so it stays {}", title(e.name), e.was);
        };
        if self.entered(&e, v) {
            return;
        }
        if self.lines != self.base {
            return self.note = format!("the script changed meanwhile, so {} was not set to {}", title(e.name), e.text);
        }
        let Some((c, _)) = self.live(e.name) else { return };
        let (len, fps) = (cut(&c).1, self.fps());
        let (t, v) = (self.frame(&c) / fps, tidy(e.name, v));
        self.change(|this| this.amend(&c, e.name, |old| assign(old, t, v, len, fps)));
    }

    pub fn slide(&mut self, at: Point<Pixels>) {
        let Some(s) = &mut self.slip else { return };
        let (dx, dy) = (f32::from(at.x - s.from.x) as f64, f32::from(at.y - s.from.y) as f64);
        s.still &= dx.hypot(dy) < 3.;
        let s = *s;
        if s.still && !matches!(s.pull, Pull::Zoom(_)) {
            return;
        }
        if let Pull::Zoom(from) = s.pull {
            self.zoom = (from.ln() + dx * s.gain[0]).exp();
            return self.magnify(1.);
        }
        if self.locked() {
            return;
        }
        if let Pull::Dial(row) = s.pull {
            return self.twist(row, dx * s.gain[0]);
        }
        let Some(c) = self.opened().cloned() else { return };
        let (len, fps) = (cut(&c).1, self.fps());
        let old = mem::replace(&mut self.lines, self.base.clone());
        let spot = |k: &Key| (secs(&k.time, len), k.value);
        match (s.pull, self.key) {
            (Pull::Field(name, from), _) => {
                let (t, v) = (self.frame(&c) / fps, tidy(name, from + dx * s.gain[1]));
                self.amend(&c, name, |old| assign(old, t, v, len, fps));
            }
            (Pull::Corner, _) if (dx, dy) != (0., 0.) => self.stretch((dx * s.gain[0], dy * s.gain[1])),
            (Pull::Place(from, size, middle, berth), _) if (dx, dy) != (0., 0.) => {
                let to = [0, 1].map(|n| from[n].map(|v| rest(v, [dx, dy][n] * s.gain[n], size[n])));
                let when = (self.frame(&c) / fps, len, fps);
                let text = self.lines.join("\n");
                if let Some(berth) = berth {
                    if let Some(text) = berth.put(&text, middle, to, when) {
                        self.put(&text);
                    }
                } else if let Some(at) = self.offset(&c) {
                    let text = centre(&text, at, c.kind).filter(|_| middle).unwrap_or(text);
                    let text = drag(&text, at, c.kind, to, when);
                    self.put(&text);
                }
            }
            (Pull::Wire(name, from), _) => self.amend(&c, name, |old| retie(old, from + dx * s.gain[1])),
            (Pull::Key, Some((_, name, i))) => self.shape(&c, name, |keys| {
                let (was, by) = (keys.get(i).map_or(0., |k| k.value), dx * s.gain[1] + dy * s.gain[2]);
                let v = if by == 0. { was } else { tidy(name, was + by) };
                nudge(keys, i, (dx * s.gain[0] * fps).round(), v, len, fps);
            }),
            (Pull::Bend(lead, t, v), Some((_, name, i))) => self.shape(&c, name, |keys| {
                let j = i + lead as usize;
                if (1..keys.len()).contains(&j) {
                    let to = (t + dx * s.gain[0], v + dy * s.gain[2]);
                    keys[j].ease = bent(&keys[j].ease, lead, spot(&keys[j - 1]), spot(&keys[j]), to);
                }
            }),
            _ => {}
        }
        if self.lines != old {
            self.store();
        }
    }

    pub fn cull(&mut self) -> bool {
        let Some((c, name, i)) = self.held() else {
            return self.motion || self.web;
        };
        let cut = |old: &str| parse(old).filter(|k| i < k.len()).map_or(old.into(), |k| without(k, i));
        self.change(|this| this.amend(&c, name, cut));
        self.key = None;
        true
    }

    pub fn ease(&mut self, ease: &str) {
        let Some((c, name, i)) = self.held() else { return };
        let ease = match ease {
            "linear" => String::new(),
            "bezier" => format!("bezier({}, {}, {}, {})", SOFT[0], SOFT[1], SOFT[2], SOFT[3]),
            e => format!("\"{e}\""),
        };
        self.change(|this| {
            this.shape(&c, name, |keys| {
                if let Some(k) = keys.get_mut(i) {
                    k.ease = ease;
                }
            })
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    const SRC: &str = "const shot = color(\"#203040\").for(6)
const title = text(\"ORIGAMI\", { size: 180 }).at(0.4).for(4.6)
  .pos(null, keys([0, 0.36], [0.9, 0.3, \"slowOut\"]))
  .opacity(keys([0, 0], [0.9, 1], [-0.6, 1], [\"100%\", 0]))
const tag = text(\"holger\", {
  font: \"Menlo\",
}).for(6).scale(1.5)
const note = caption(\"typed\").for(4)
stack(shot, title.shift(1), tag, note, text(\"inline\").for(2))";

    fn keys(s: &str) -> Vec<Key> {
        parse(s).unwrap()
    }

    fn edit(src: &str, row: usize, kind: Kind, name: &str, f: impl FnOnce(&str) -> String) -> String {
        let from = src.lines().take(row).map(|l| l.len() + 1).sum();
        amend(src, from, kind, name, f).unwrap_or(src.into())
    }

    fn set(src: &str, row: usize, name: &str, new: &str) -> String {
        edit(src, row, Kind::Text, name, |_| new.into())
    }

    // dragging a clip on the timeline or in the preview changes nothing while a conflict is open, and works again once it is settled
    #[gpui::test]
    fn drags_wait_for_a_conflict(cx: &mut gpui::TestAppContext) {
        use gpui::{point, px};
        let (view, cx) = crate::tests::window(cx, "motion-rift", "stack(\n  text(\"a\")\n    .at(1)\n    .for(4),\n)");
        cx.run_until_parked();
        let mut drag = |rifts: Vec<crate::merge::Rift>| {
            view.update_in(cx, |o, window, _| {
                let (was, c) = (o.lines.clone(), o.tl.clips[0].clone());
                (o.clash, o.rifts) = (!rifts.is_empty(), rifts);
                let x = px(o.lead() + (3. / o.per_px(window)) as f32);
                o.grab(&c, x, window);
                o.drag_to(x + px(60.), window);
                let timeline = o.lines != was;
                o.release();
                o.lines.clone_from(&was);
                o.sel = Some(c.z);
                o.seize(
                    point(px(0.), px(0.)),
                    [0.001, 0.001, 0.],
                    Pull::Place([Some(0.5), Some(0.5)], [0.1, 0.1], false, None),
                );
                o.slide(point(px(50.), px(20.)));
                let preview = o.lines != was;
                o.release();
                o.lines = was;
                (timeline, preview)
            })
        };
        assert_eq!(drag(vec![(4, 1, 0)]), (false, false));
        assert_eq!(drag(vec![]), (true, true));
    }

    // a press that moves less than 3 pixels leaves the script, its file and undo alone for every kind of pull, however it
    // ends, and a longer one still edits in one undo step
    #[gpui::test]
    fn small_slips_change_nothing(cx: &mut gpui::TestAppContext) {
        use gpui::{point, px};
        let src = "const a = rect(90, 90).for(3)\nconst b = rect(50, 50).for(3).pos(0.3, 0.3).scale(keys([0, 1], [2, 2])).rotate(add(a.rotate, 5))\nstack(a, b)";
        let (view, cx) = crate::tests::window(cx, "motion-slips", src);
        view.update_in(cx, |o, window, _| window.focus(&o.focus));
        cx.run_until_parked();
        for pull in [
            Pull::Corner,
            Pull::Place([Some(0.3); 2], [0.1; 2], false, None),
            Pull::Key,
            Pull::Bend(true, 0., 1.),
            Pull::Wire("rotate", 5.),
            Pull::Field("x", 0.3),
        ] {
            let press = |o: &mut Origami, by: f32| {
                (o.mouse, o.motion, o.t, o.sel, o.key) = (true, true, 1., Some(1), Some((1, "scale", 0)));
                let from = match pull {
                    Pull::Corner => {
                        let (sheet, (x, y)) = (o.sheet(), o.marks().unwrap().corners[2]);
                        let at = sheet.origin + point(sheet.size.width * x as f32, sheet.size.height * y as f32);
                        assert!(o.clutch(at), "{}", o.note);
                        at
                    }
                    _ => {
                        o.seize(point(px(0.), px(0.)), [0.05; 3], pull);
                        point(px(0.), px(0.))
                    }
                };
                o.slide(from + point(px(by), px(by)));
            };
            for end in ["escape", "f9", "release", "blur"] {
                view.update(cx, |o, _| press(o, 2.));
                match end {
                    "release" => view.update(cx, |o, _| o.release()),
                    "blur" => cx.deactivate_window(),
                    key => cx.simulate_keystrokes(key),
                }
                view.update(cx, |o, _| {
                    let file = std::fs::read_to_string(&o.script).unwrap();
                    assert_eq!((o.lines.join("\n").as_str(), file.trim_end(), o.past.len()), (src, src, 0), "{end}");
                    o.drop_drag();
                    o.entry = None;
                });
            }
            view.update(cx, |o, _| {
                press(o, 4.);
                assert!(o.lines.join("\n") != src);
                o.release();
                assert_eq!(o.past.len(), 1);
                o.undo();
                assert_eq!(o.lines.join("\n"), src);
                o.future.clear();
            });
            crate::tests::settle(&view, cx);
        }
    }

    // a click on a value in Motion opens it for typing: return or a click elsewhere sets it on the clip it belongs to, escape
    // or no number leaves it, a value left alone writes nothing, and a drag still changes it
    #[gpui::test]
    fn values_can_be_typed(cx: &mut gpui::TestAppContext) {
        use gpui::{Modifiers, MouseButton, point, px};
        let src = "stack(\n  text(\"a\").for(4),\n)";
        let (view, cx) = crate::tests::window(cx, "motion-typed", src);
        cx.run_until_parked();
        view.update_in(cx, |o, window, cx| {
            window.focus(&o.focus);
            (o.motion, o.mouse) = (true, true);
            o.pick(o.tl.clips[0].z);
            cx.notify();
        });
        let mut act = |name: &'static str, by: f32, keys: &str| {
            cx.run_until_parked();
            let at = cx.debug_bounds(name).unwrap_or_else(|| panic!("{name} is not on screen")).center();
            cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
            cx.simulate_mouse_move(at + point(px(by), px(0.)), MouseButton::Left, Modifiers::default());
            cx.simulate_mouse_up(at + point(px(by), px(0.)), MouseButton::Left, Modifiers::default());
            cx.simulate_keystrokes(keys);
            view.update(cx, |o, _| (o.lines.join("\n"), o.entry.is_some(), o.note.clone()))
        };
        let set = |to: &str| src.replace(".for(4)", &format!(".for(4){to}"));
        assert!(act("value-scale", 0., "").1);
        assert_eq!(act("value-scale", 1., "enter").0, src);
        assert_eq!(act("value-scale", 0., "5 escape").0, src);
        let (text, open, note) = act("value-scale", 0., "- enter");
        assert_eq!(
            (text.as_str(), open, note.as_str()),
            (src, false, "scale needs a number, so it stays 1.00")
        );
        assert_eq!(act("value-scale", 0., "x cmd-a 0 . 4 5 backspace enter").0, set(".scale(0.4)"));
        for (name, keys, note) in [
            ("scale", "- 1 2 space d B enter", "scale needs a number, so it stays 0.40"),
            ("scale", "1 / 2 enter", "scale needs a number, so it stays 0.40"),
            ("scale", "i n f enter", "scale needs a number, so it stays 0.40"),
            ("opacity", "5 0 % enter", "opacity needs a number, so it stays 1.00"),
        ] {
            let name = if name == "scale" { "value-scale" } else { "value-opacity" };
            let (text, open, said) = act(name, 0., keys);
            assert_eq!((text, open, said.as_str()), (set(".scale(0.4)"), false, note), "{keys}");
        }
        assert_eq!(act("value-scale", 0., "1 , 5 enter").0, set(".scale(1.5)"));
        assert_eq!(act("value-scale", 0., "0 . 4 enter").0, set(".scale(0.4)"));
        let (text, _, note) = act("value-scale", 0., "1 , 0 8 0 enter");
        assert_eq!(
            (text, note.as_str()),
            (set(".scale(0.4)"), "1,080 could be 1080 or 1.080, so scale stays 0.40")
        );
        assert_eq!(act("value-scale", 0., "0 , 4 0 0 enter").0, set(".scale(0.4)"));
        assert_eq!(act("value-opacity", 0., "7 enter").0, set(".scale(0.4).opacity(1)"));
        assert_eq!(act("value-rotate", 0., "- 9 0").0, set(".scale(0.4).opacity(1)"));
        assert_eq!(act("value-scale", 0., "escape").0, set(".scale(0.4).opacity(1).rotate(-90)"));
        assert_eq!(act("value-scale", 10., "").0, set(".scale(0.5).opacity(1).rotate(-90)"));
        for (field, keys, call) in [
            ("value-rotate", "4 5 \u{b0} enter", ".rotate(45)"),
            ("value-rotate", "3 0 space d e g enter", ".rotate(30)"),
            ("value-scale", "2 x enter", ".scale(2)"),
        ] {
            assert!(act(field, 0., keys).0.contains(call), "{keys}");
        }
        assert!(act("value-size", 0., "4 0 p x enter").0.contains("{ size: 40 }"));
        for (field, keys, note) in [
            ("value-rotate", "4 5 p x enter", "rotate needs a number, so it stays 30"),
            ("value-scale", "4 p x enter", "scale needs a number, so it stays 2.00"),
            ("value-scale", "4 % enter", "scale needs a number, so it stays 2.00"),
            ("value-size", "4 x enter", "size needs a number, so it stays 40"),
            ("value-x", "4 p x enter", "pos x needs a number, so it stays"),
        ] {
            let (_, _, said) = act(field, 0., keys);
            assert!(said.starts_with(note), "{keys}: {said}");
        }
    }

    // a list of keyframes in the script is read into separate keyframes and written back unchanged,
    // and anything more complicated is left alone
    #[test]
    fn reads_and_writes_keys() {
        let src = "keys([0, 0], [0.9, 1, \"slowOut\"], [-0.6, 1], [\"100%\", 0, bezier(0.3, 0, 0.6, 1)])";
        let k = keys(src);
        assert_eq!(
            (k.len(), k[1].time.as_str(), k[1].value, k[1].ease.as_str()),
            (4, "0.9", 1., "\"slowOut\"")
        );
        assert_eq!((k[3].time.as_str(), k[3].ease.as_str()), ("\"100%\"", "bezier(0.3, 0, 0.6, 1)"));
        assert_eq!(print(&k), src);
        let at: Vec<f64> = k.iter().map(|k| secs(&k.time, 4.)).collect();
        assert_eq!(at, [0., 0.9, 3.4, 4.]);
        for none in [
            "t => t",
            "fade",
            "keys([0, half])",
            "delay(keys([0, 0]), 1)",
            "keys([a, 1])",
            "keys()",
        ] {
            assert_eq!(parse(none), None, "{none}");
        }
    }

    // dragging a keyframe changes its time and value, snaps to whole frames,
    // and never passes its neighbours or the start
    #[test]
    fn moves_a_key() {
        let mut k = keys("keys([0, 0], [0.9, 1, \"slowOut\"], [-0.6, 1], [\"100%\", 0])");
        nudge(&mut k, 1, 3., 0.5, 4., 30.);
        assert_eq!(print(&k), "keys([0, 0], [1, 0.5, \"slowOut\"], [-0.6, 1], [\"100%\", 0])");
        nudge(&mut k, 1, 900., 0.5, 4., 30.);
        assert_eq!(k[1].time, "3.367");
        nudge(&mut k, 2, 0., 0.25, 4., 30.);
        assert_eq!((k[2].time.as_str(), k[2].value), ("-0.6", 0.25));
        nudge(&mut k, 2, 6., 1., 4., 30.);
        assert_eq!(k[2].time, "-0.4");
        nudge(&mut k, 3, -6., 0., 4., 30.);
        assert_eq!(k[3].time, "\"95%\"");
        nudge(&mut k, 0, -5., 0., 4., 30.);
        assert_eq!(k[0].time, "0");
        nudge(&mut k, 2, 90., 1., 4., 30.);
        assert_eq!(k[2].time, "-0.233");
        assert_eq!(
            (
                tidy("opacity", 1.234),
                tidy("rotate", 91.6),
                tidy("scale", -3.),
                tidy("size", 900.),
                tidy("x", -0.12345)
            ),
            (1., 92., 0.01, 300., -0.123)
        );
    }

    // clicking the keyframe diamond adds a keyframe at the playhead or removes the one there,
    // and changing an animated value updates or adds a keyframe
    #[test]
    fn toggles_a_key_at_the_playhead() {
        assert_eq!(toggle("", 1.5, 0.5, 4., 30.), "keys([1.5, 0.5])");
        assert_eq!(toggle("0.8", 0., 0.8, 4., 30.), "keys([0, 0.8])");
        let two = "keys([0, 0], [\"50%\", 1])";
        assert_eq!(toggle(two, 1., 0.5, 4., 30.), "keys([0, 0], [1, 0.5], [\"50%\", 1])");
        assert_eq!(toggle(two, 2.01, 0.5, 4., 30.), "keys([0, 0])");
        assert_eq!(toggle("keys([0, 0.25])", 0., 9., 4., 30.), "0.25");
        assert_eq!(assign(two, 2., 0.7, 4., 30.), "keys([0, 0], [\"50%\", 0.7])");
        assert_eq!(assign(two, 3.9, 0.2, 4., 30.), "keys([0, 0], [\"50%\", 1], [3.9, 0.2])");
        assert_eq!(assign("null", 3.9, 0.2, 4., 30.), "0.2");
    }

    // changing a property in the motion tab edits that setting in the clip's code or adds it,
    // and code too unusual to edit safely is left unchanged
    #[test]
    fn patches_the_chain() {
        let row = |s: &str, n: usize| s.lines().nth(n).unwrap().to_string();
        let on = |row: usize, kind, name: &str, new: &str| edit(SRC, row, kind, name, |_| new.into());
        assert_eq!(
            row(&on(0, Kind::Color, "opacity", "0.5"), 0),
            "const shot = color(\"#203040\").for(6).opacity(0.5)"
        );
        assert_eq!(row(&on(1, Kind::Text, "scale", "2"), 4), "  .scale(2)");
        assert_eq!(
            row(&on(1, Kind::Text, "x", "0.1"), 2),
            "  .pos(0.1, keys([0, 0.36], [0.9, 0.3, \"slowOut\"]))"
        );
        let moved = edit(SRC, 1, Kind::Text, "y", |old| assign(old, 0.9, 0.5, 4.6, 30.));
        assert_eq!(row(&moved, 2), "  .pos(null, keys([0, 0.36], [0.9, 0.5, \"slowOut\"]))");
        assert_eq!(row(&on(4, Kind::Text, "scale", "2"), 6), "}).for(6).scale(2)");
        assert_eq!(row(&on(4, Kind::Text, "y", "0.2"), 6), "}).for(6).scale(1.5).pos(null, 0.2)");
        assert_eq!(
            row(&on(7, Kind::Text, "x", "0.3"), 7),
            "const note = caption(\"typed\").for(4).pos(0.3, 0.84)"
        );
        assert_eq!(
            row(&on(8, Kind::Text, "rotate", "9"), 8),
            "stack(shot, title.shift(1), tag, note, text(\"inline\").for(2).rotate(9))"
        );
        assert_eq!(on(8, Kind::Video, "rotate", "9"), SRC);
        assert_eq!(on(1, Kind::Text, "scale", ""), SRC);
        let twice = "text(\"a\").scale(2).scale(3)";
        assert_eq!(edit(twice, 0, Kind::Text, "scale", |_| "4".into()), twice);
        assert_eq!(set("text(\"a\").pos(0.3)", 0, "y", "0.6"), "text(\"a\").pos(0.3, 0.6)");
        assert_eq!(set("text(\"a\").pos()", 0, "y", "0.6"), "text(\"a\").pos(null, 0.6)");
    }

    // changing a text's size, colour, font or background updates its options in the script,
    // whether they are written on one line or several
    #[test]
    fn rewrites_text_options() {
        let row = |s: &str, n: usize| s.lines().nth(n).unwrap().to_string();
        assert_eq!(
            row(&set(SRC, 1, "size", "96"), 1),
            "const title = text(\"ORIGAMI\", { size: 96 }).at(0.4).for(4.6)"
        );
        assert_eq!(
            row(&set(SRC, 1, "color", "\"#ffcc00\""), 1),
            "const title = text(\"ORIGAMI\", { size: 180, color: \"#ffcc00\" }).at(0.4).for(4.6)"
        );
        assert_eq!(row(&set(SRC, 4, "font", "\"Minecraft\""), 5), "  font: \"Minecraft\",");
        assert_eq!(row(&set(SRC, 4, "size", "28"), 5), "  font: \"Menlo\", size: 28");
        assert_eq!(
            row(&set(SRC, 7, "font", "\"Minecraft\""), 7),
            "const note = caption(\"typed\", { font: \"Minecraft\" }).for(4)"
        );
        assert_eq!(set("text(\"a\", {})", 0, "size", "9"), "text(\"a\", { size: 9 })");
        assert_eq!(set("text(\"a\", look)", 0, "size", "9"), "text(\"a\", look)");
        assert_eq!(
            row(&set(SRC, 4, "background", "\"#0008\""), 5),
            "  font: \"Menlo\", background: \"#0008\""
        );
        let wide = "const tag = text(\"a\", {\n  size: 28,\n  color: \"#fff\",\n  background: \"#0008\"\n})\n  .pos(0.1, 0.2)";
        assert_eq!(row(&set(wide, 0, "color", "\"#ffcc0080\""), 2), "  color: \"#ffcc0080\",");
        assert_eq!(row(&set(wide, 0, "background", "\"#102030\""), 3), "  background: \"#102030\"");
        assert_eq!(
            row(&set(wide, 0, "font", "\"Menlo\""), 3),
            "  background: \"#0008\", font: \"Menlo\""
        );
        assert_eq!(row(&set(wide, 0, "y", "0.5"), 5), "  .pos(0.1, 0.5)");
        assert_eq!(set("\u{feff}text(\"a\")", 0, "x", "0.5"), "\u{feff}text(\"a\").pos(0.5)");
    }

    // a comment between, after or around the options of a clip is neither read nor written into, and a string that looks
    // like one is still a string
    #[test]
    fn comments_are_not_code() {
        let red = "\"#ff0000\"";
        for (src, name, new, want) in [
            (
                "text(\"a\", {\n  size: 40, // big\n}).for(2)",
                "color",
                red,
                "text(\"a\", {\n  size: 40, color: \"#ff0000\" // big\n}).for(2)",
            ),
            (
                "text(\"a\", {\n  size: 40 // big\n})",
                "color",
                red,
                "text(\"a\", {\n  size: 40, color: \"#ff0000\" // big\n})",
            ),
            (
                "text(\"a\" // word\n)",
                "color",
                red,
                "text(\"a\", { color: \"#ff0000\" } // word\n)",
            ),
            (
                "text(\"a\", { size: 40, // big\n color: BRAND, })",
                "color",
                red,
                "text(\"a\", { size: 40, // big\n color: \"#ff0000\", })",
            ),
            (
                "text(\"a\", { /* color: 1, */ size: S /* s, */ })",
                "size",
                "9",
                "text(\"a\", { /* color: 1, */ size: 9 /* s, */ })",
            ),
            (
                "text(\"http://a.b/*c\", { size: 40 })",
                "size",
                "9",
                "text(\"http://a.b/*c\", { size: 9 })",
            ),
            ("text(`a, (b`, { size: 40 })", "size", "9", "text(`a, (b`, { size: 9 })"),
            ("text(\"a\\\", b\", { size: 40 })", "size", "9", "text(\"a\\\", b\", { size: 9 })"),
            (
                "text(\"a\") /* text( */ // title\n  .pos(0.1 // left, up\n)",
                "x",
                "0.5",
                "text(\"a\") /* text( */ // title\n  .pos(0.5 // left, up\n)",
            ),
            (
                "text(\"a\").pos(0.1 // left, up\n)",
                "y",
                "0.5",
                "text(\"a\").pos(0.1, 0.5 // left, up\n)",
            ),
        ] {
            assert_eq!(set(src, 0, name, new), want, "{src}");
        }
        let tall = edit("rect(20, 30 // tall\n)", 0, Kind::Rect, "color", |_| red.into());
        assert_eq!(tall, "rect(20, 30, { color: \"#ff0000\" } // tall\n)");
    }

    // picking the default font removes the font from a text's options and keeps the rest
    #[test]
    fn removes_a_font() {
        let odd = |src: &str, kind, name| omit(src, 0, kind, name);
        let kept = "rect(20, 30, { color: \"#fff\", // white, plain,\n radius: 4 })";
        assert_eq!(
            odd(kept, Kind::Rect, "radius").as_deref(),
            Some("rect(20, 30, { color: \"#fff\", // white, plain,\n })")
        );
        let first = "text(\"a\", {\n  size: 40, // size, font\n  color: X\n})";
        assert_eq!(
            odd(first, Kind::Text, "size").as_deref(),
            Some("text(\"a\", {\n  // size, font\n  color: X\n})")
        );
        let only = "text(\"a\" // size\n, { size: 40 /* } */ })";
        assert_eq!(odd(only, Kind::Text, "size").as_deref(), Some("text(\"a\" // size\n)"));

        let cut = |src: &str| omit(src, 0, Kind::Text, "font");
        let one = "let a = text(\"a\", { font: face }).for(2)";
        assert_eq!(cut(one).as_deref(), Some("let a = text(\"a\").for(2)"));
        assert_eq!(
            cut("text(\"a\", { font: \"Menlo\", size: 9 })").as_deref(),
            Some("text(\"a\", { size: 9 })")
        );
        assert_eq!(
            cut("text(\"a\", { size: 9, 'font': \"Menlo\" })").as_deref(),
            Some("text(\"a\", { size: 9 })")
        );
        let wide = "caption(\"a\", {\n  font: \"Menlo\",\n  size: 9\n})";
        assert_eq!(cut(wide).as_deref(), Some("caption(\"a\", {\n  size: 9\n})"));
        let last = "caption(\"a\", {\n  size: 9,\n  font: \"Menlo\"\n})";
        assert_eq!(cut(last).as_deref(), Some("caption(\"a\", {\n  size: 9\n})"));
        assert!(cut("text(\"a\")").is_none() && cut("text(\"a\", { size: 9 })").is_none() && cut("text(\"a\", look)").is_none());
    }

    // changing a rectangle's or line's width, height, corner radius or colour updates it in the script
    #[test]
    fn rewrites_shapes() {
        let src =
            "stack(\n  rect(400, 120, { color: \"#0008\" }).for(2),\n  line(0.1, 0.5, 0.9, 0.5),\n  rect(9, 9, {\n    radius: 2,\n  }))";
        let on = |row: usize, kind, name: &str, new: &str| edit(src, row, kind, name, |_| new.into());
        let row = |s: &str, n: usize| s.lines().nth(n).unwrap().to_string();
        assert_eq!(
            row(&on(1, Kind::Rect, "width", "500"), 1),
            "  rect(500, 120, { color: \"#0008\" }).for(2),"
        );
        assert_eq!(
            row(&on(1, Kind::Rect, "height", "90"), 1),
            "  rect(400, 90, { color: \"#0008\" }).for(2),"
        );
        assert_eq!(
            row(&on(1, Kind::Rect, "radius", "16"), 1),
            "  rect(400, 120, { color: \"#0008\", radius: 16 }).for(2),"
        );
        assert_eq!(
            row(&on(1, Kind::Rect, "x", "0.2"), 1),
            "  rect(400, 120, { color: \"#0008\" }).for(2).pos(0.2),"
        );
        assert_eq!(
            row(&on(2, Kind::Line, "width", "8"), 2),
            "  line(0.1, 0.5, 0.9, 0.5, { width: 8 }),"
        );
        assert_eq!(
            row(&on(2, Kind::Line, "color", "\"#ff000080\""), 2),
            "  line(0.1, 0.5, 0.9, 0.5, { color: \"#ff000080\" }),"
        );
        assert_eq!(row(&on(3, Kind::Rect, "radius", "7"), 4), "    radius: 7,");
        assert_eq!(row(&on(3, Kind::Rect, "color", "\"#fff\""), 4), "    radius: 2, color: \"#fff\"");
        assert_eq!(on(2, Kind::Rect, "width", "8"), src);
        assert_eq!((tidy("width", -4.), tidy("radius", -4.), tidy("height", 80.4)), (1., 0., 80.));
    }

    const TIED: &str = "const shot = color(\"#203040\").for(6)
const title = text(\"yosemite\").for(4)
  .pos(0.5, keys([0, 0.5], [0.8, 0.42, \"slowOut\"]))
const tag = text(\"holger\")
  .opacity(keys([0, 0], [0.6, 1]))
  .pos(title.pos.x, add(title.pos.y, -0.06))
const twin = text(\"twin\").pos(title.pos).scale(mul(title.scale, 2))
stack(shot, title.at(1), tag, twin, text(\"inline\"))";

    fn at(row: usize) -> usize {
        TIED.lines().take(row).map(|l| l.len() + 1).sum()
    }

    // a property that follows another clip's property is recognised, with an optional offset or multiplier,
    // and anything more complicated is not treated as a link
    #[test]
    fn reads_links() {
        let l = |clip: &str, attr, wire| Link {
            clip: clip.into(),
            attr,
            wire,
        };
        assert_eq!(link("title.pos.y"), Some(l("title", "y", None)));
        assert_eq!(link(" add(title.pos.y, -0.06) "), Some(l("title", "y", Some((false, -0.06)))));
        assert_eq!(link("mul(a_1.scale, 2)"), Some(l("a_1", "scale", Some((true, 2.)))));
        for none in [
            "title.pos",
            "title.shown",
            "title.pos.z",
            "add(title.pos.y, n)",
            "add(title.pos.y)",
            "t => t",
            "0.5",
            "a.b.scale",
            "add(mul(a.scale, 2), 1)",
        ] {
            assert_eq!(link(none), None, "{none}");
        }
        for text in ["title.pos.x", "title.opacity", "add(title.pos.y, -0.06)", "mul(title.scale, 2)"] {
            assert_eq!(tie(&link(text).unwrap()), text);
        }
        let tied = |row, kind| ties(TIED, at(row), kind).into_iter().map(|t| (t.0, tie(&t.1))).collect::<Vec<_>>();
        assert_eq!(
            tied(3, Kind::Text),
            [("x", "title.pos.x".to_string()), ("y", "add(title.pos.y, -0.06)".into())]
        );
        assert_eq!(
            tied(6, Kind::Text),
            [
                ("x", "title.pos.x".to_string()),
                ("y", "title.pos.y".into()),
                ("scale", "mul(title.scale, 2)".into())
            ]
        );
        assert_eq!(
            (tied(1, Kind::Text), name(TIED, at(1), Kind::Text), name(TIED, at(7), Kind::Text)),
            (vec![], Some("title"), None)
        );
        assert_eq!(name("const k = () => text(\"a\")", 0, Kind::Text), None);
    }

    // linking a property to another clip writes the link into the script or refuses with a reason,
    // and breaking a link writes the current value back as a plain number
    #[test]
    fn connects_and_breaks() {
        let row = |s: &str, n: usize| s.lines().nth(n).unwrap().to_string();
        let tag = (at(3), Kind::Text);
        let on = |name, from: (usize, Kind, &'static str)| follow(TIED, (tag.0, tag.1, name), from);
        let keyed = on("opacity", (at(1), Kind::Text, "opacity")).unwrap();
        assert_eq!(row(&keyed, 4), "  .opacity(title.opacity)");
        assert_eq!(row(&on("scale", (at(1), Kind::Text, "y")).unwrap(), 6), "  .scale(title.pos.y)");
        assert_eq!(
            row(&on("x", (at(0), Kind::Color, "scale")).unwrap(), 5),
            "  .pos(shot.scale, add(title.pos.y, -0.06))"
        );
        let late = on("x", (at(6), Kind::Text, "x")).unwrap_err();
        assert!(late.starts_with("twin must come first in the script"), "{late}");
        assert!(on("x", (at(3), Kind::Text, "y")).unwrap_err().starts_with("tag must come first"));
        assert!(on("x", (at(7), Kind::Text, "x")).unwrap_err().starts_with("give that clip a name"));
        assert!(on("x", (at(1), Kind::Text, "size")).unwrap_err().starts_with("pos, depth, scale"));
        let twin = follow(TIED, (at(6), Kind::Text, "y"), (at(3), Kind::Text, "y")).unwrap();
        assert_eq!(
            row(&twin, 6),
            "const twin = text(\"twin\").pos(title.pos.x, tag.pos.y).scale(mul(title.scale, 2))"
        );
        let far = amend(TIED, tag.0, tag.1, "y", |old| retie(old, 0.1234)).unwrap();
        assert_eq!(row(&far, 5), "  .pos(title.pos.x, add(title.pos.y, 0.123))");
        let big = amend(TIED, at(6), Kind::Text, "scale", |old| retie(old, 1.5)).unwrap();
        assert!(row(&big, 6).ends_with(".scale(mul(title.scale, 1.5))"));
        assert_eq!(
            (retie("title.pos.y", 3.), retie("0.5", 3.)),
            ("title.pos.y".to_string(), "0.5".to_string())
        );
        let now = |n: &str| if n == "x" { 0.5 } else { 0.36049 };
        assert_eq!(row(&sever(TIED, tag.0, tag.1, "y", now), 5), "  .pos(title.pos.x, 0.36)");
        assert_eq!(
            row(&sever(TIED, at(6), Kind::Text, "x", now), 6),
            "const twin = text(\"twin\").pos(0.5, 0.36).scale(mul(title.scale, 2))"
        );
        assert_eq!(
            row(&sever(TIED, at(6), Kind::Text, "scale", |_| 2.), 6),
            "const twin = text(\"twin\").pos(title.pos).scale(2)"
        );
    }

    // dragging a curve handle in the graph is saved as a custom easing curve,
    // and reading it back puts the handle where it was
    #[test]
    fn handles_round_trip() {
        let (a, b) = ((1., 0.2), (3., 0.6));
        assert_eq!(bend(""), bend("\"linear\""));
        assert_eq!(
            (bend("\"slowOut\""), bend("bezier(0.3, 0, 0.6, 1)")),
            (None, Some([0.3, 0., 0.6, 1.]))
        );
        let lead = handle(a, b, [0.25, 0.5, 0.75, 1.5], true);
        let last = handle(a, b, [0.25, 0.5, 0.75, 1.5], false);
        assert_eq!((lead, last), ((1.5, 0.4), (2.5, 0.8)));
        let ease = bent(&bent("\"slowOut\"", true, a, b, lead), false, a, b, last);
        assert_eq!(ease, "bezier(0.25, 0.5, 0.75, 1.5)");
        assert_eq!(handle(a, b, bend(&ease).unwrap(), false), last);
        assert_eq!(bent("", true, a, b, (9., 0.3)), "bezier(1, 0.25, 0.67, 0.67)");
        assert_eq!(bent("", false, a, (3., 0.2), (0., 5.)), "bezier(0.33, 0.33, 0, 0.67)");
    }

    // after many motion tab edits in a row the script still runs and has the values that were set
    #[test]
    fn rewrites_still_evaluate() {
        let mut src = SRC.to_string();
        let bend = |old: &str| {
            let ease = bent("", false, (0., 0.36), (0.9, 0.3), (0.6, 0.3));
            print(&[Key {
                ease,
                ..keys(old)[1].clone()
            }])
        };
        let edits: [(usize, &str, &dyn Fn(&str) -> String); 12] = [
            (7, "y", &|_| "0.7".into()),
            (7, "size", &|_| "60".into()),
            (4, "size", &|_| "28".into()),
            (4, "shown", &|old| toggle(old, 0.5, 1., 6., 30.)),
            (1, "opacity", &|old| toggle(old, 2., 0.8, 4.6, 30.)),
            (1, "opacity", &|old| assign(old, 0.9, 0.5, 4.6, 30.)),
            (1, "y", &bend),
            (1, "rotate", &|old| toggle(old, 0., 0., 4.6, 30.)),
            (1, "rotate", &|old| toggle(old, 0., 0., 4.6, 30.)),
            (1, "scale", &|old| toggle(old, 1., 1., 4.6, 30.)),
            (1, "x", &|_| "0.25".into()),
            (1, "color", &|_| "\"#ffcc00\"".into()),
        ];
        for (row, name, f) in edits {
            src = edit(&src, row, Kind::Text, name, f);
        }
        let dir = std::env::temp_dir().join("origami-motion-rewrites");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("edit.js"), &src).unwrap();
        let tl = origami_lang::eval(&dir.join("edit.js"), true, origami_engine::footprint).unwrap();
        let (title, tag, note) = (&tl.clips[1], &tl.clips[2], &tl.clips[3]);
        assert!(src.contains("  .pos(0.25, keys([0.9, 0.3, bezier(0.33, 0.33, 0.67, 1)]))"), "{src}");
        assert!(
            src.contains("  .opacity(keys([0, 0], [0.9, 0.5], [2, 0.8], [-0.6, 1], [\"100%\", 0]))\n  .rotate(0)\n  .scale(keys([1, 1]))")
        );
        assert_eq!(
            (title.home, title.line, title.color.as_str(), title.rotate.clone()),
            (2, 11, "#ffcc00", Val::Fixed(0.))
        );
        assert_eq!(
            (title.pos.clone(), title.opacity.at(27)),
            ((Some(Val::Fixed(0.25)), Some(Val::Fixed(0.3))), 0.5)
        );
        assert_eq!(
            (tag.size, tag.shown.clone(), tag.scale.clone()),
            (28., Val::Fixed(1.), Val::Fixed(1.5))
        );
        assert_eq!((note.size, note.pos.1.clone(), note.home), (60., Some(Val::Fixed(0.7)), 10));
    }

    // a clip that starts half a frame in counts its frames from the whole frame it is first drawn on
    #[gpui::test]
    fn counts_frames_as_they_are_drawn(cx: &mut gpui::TestAppContext) {
        let (view, cx) = crate::tests::window(cx, "half-frame", "stack(rect(9, 9).at(1.45).for(1))");
        view.update(cx, |o, _| {
            let c = o.tl.clips[0].clone();
            for (t, f) in [(1., 0.), (44. / 30., 0.), (45. / 30., 1.), (60. / 30., 16.), (3., 30.)] {
                o.t = t;
                assert_eq!(o.frame(&c), f, "at {t}");
            }
        });
    }

    // moving the playhead to a clip that starts half a frame in shows its first frame
    #[gpui::test]
    fn seeks_to_the_frame_a_clip_opens_on(cx: &mut gpui::TestAppContext) {
        let (view, cx) = crate::tests::window(cx, "half-seek", "stack(rect(9, 9).at(1.45).for(1))");
        view.update(cx, |o, _| {
            for (to, f) in [(1.45, 44.), (1.95, 59.), (2.05, 62.), (1.44, 43.), (-1., 0.), (9., 73.)] {
                o.seek(to);
                assert_eq!(o.t, f / 30., "to {to}");
            }
        });
    }

    // regexes, comments, templates and other alphabets around the clips, named clips changed where they are used, and code
    // half typed never stop the app while it draws Motion and Adjust, or while a corner is dragged and undone
    #[gpui::test]
    fn odd_scripts_draw(cx: &mut gpui::TestAppContext) {
        const LINES: [&str; 13] = [
            "const s1 = /const sound = [\"/]/",
            "const s2 = /['\"`(]/g",
            "const s3 = /\\/\\(\\\"/",
            "// it's text(\"",
            "/* `text(' ) */",
            "const s4 = `a ${[1, 2].map(n => `\"${n})`)} \"(`",
            "const s5 = 'it\\'s (', s6 = \"\\\"\"",
            "const caf\u{e9} = \"\u{65e5}\u{672c}(\u{1f600}\"",
            "const s7 = 4 / 2 / 1 // \"",
            "let s8 = \"\u{e9}\".replace(/\u{e9}\"/, '(')",
            "",
            "const big = 40, size = 30",
            "const u = text(\"a\")",
        ];
        const MADE: [&str; 9] = [
            "text(\"const a = 1\")",
            "text('\u{65e5}\u{672c}\"', { size: 40 })",
            "text(`it's ${1 + 1} (`, { color: \"#fff\" })",
            "caption(\"a, (b\")",
            "rect(30, 20)",
            "line(0.1, 0.1, 0.5, 0.5, { width: 3 })",
            "star(5, 20, 9)",
            "color(\"#203040\")",
            "text(/[\"/]/.source)",
        ];
        const CALLS: [&str; 12] = [
            ".scale(1)",
            ".mute()",
            ".loop(2)",
            ".pos(0.5, 0.4)",
            ".rotate(20)",
            ".scale(keys([0, 1], [1, 2, \"easeOut\"]))",
            ".opacity(0.5)",
            "\n  .fade(0.1)",
            ".pos(null, 0.3)",
            " /* ) */ .shift(0.1)",
            ".exposure(0.2)",
            ".volume(0.5)",
        ];
        let mut seed = 7u64;
        let mut roll = |n: usize| {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as usize % n
        };
        let path = crate::tests::scratch("motion-odd").join("edit.js");
        let (view, cx) = crate::tests::shown(cx, true, |o, _| (o.script, o.mouse, o.prefs.panel) = (path.clone(), true, true));
        let known = format!(
            "{}\nvar v = text(\"const a = 1\").for(1).mute().loop(2).scale(1)\nstack(v.scale(1).mute().at(0))",
            LINES[0]
        );
        let mut read = 0;
        for n in 0..400 {
            let mut some = |from: &[&'static str], n: usize| (0..n).map(|_| from[roll(from.len())]).collect::<Vec<_>>();
            let (lines, made) = (some(&LINES, n % 4), some(&MADE, 1)[0]);
            let (first, then) = (some(&CALLS, n % 3).concat(), some(&CALLS, n % 5).concat());
            let clip = format!("{made}.for(1){first}");
            let last = match roll(6) {
                0 => format!("stack({clip}{then})"),
                1 => format!("var v = {clip}\nstack(v{then}.at(0))"),
                2 => format!("const v = {clip}\ncat(v{then}, v)"),
                3 => format!("const v = n => {clip}.at(n)\nstack(v(0){then})"),
                4 => format!("let g = stack({clip})\nstack(g{then})"),
                _ => format!("const v = {clip}\nstack(...[v{then}, v.at(1)])"),
            };
            let src = if n == 0 {
                known.clone()
            } else {
                format!("{}\n{last}", lines.join("\n"))
            };
            fs::write(&path, &src).unwrap();
            let Ok(tl) = origami_lang::eval(&path, false, origami_engine::footprint) else {
                continue;
            };
            read += 1;
            let (half, junk) = (roll(src.chars().count()), ["\"", "/", "`", "(", ")", "\u{e9}", ""][roll(7)]);
            let typed: String = src
                .chars()
                .enumerate()
                .map(|(i, c)| if i == half { junk.into() } else { c.to_string() })
                .collect();
            let drawn = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let tl = std::sync::Arc::new(tl);
                for (text, dirty) in [(&src, false), (&typed, true)] {
                    for motion in [false, true] {
                        view.update(cx, |o, cx| {
                            o.put(text);
                            (o.tl, o.rev, o.dirty) = (tl.clone(), o.rev + 1, dirty);
                            o.agreed = src.split('\n').map(String::from).collect();
                            (o.t, o.sel, o.motion, o.adjust) = (0.5, tl.clips.last().map(|c| c.z), motion, !motion);
                            o.open = tl.clips.iter().map(|c| c.z).collect();
                            cx.notify();
                        });
                        cx.run_until_parked();
                    }
                    view.update(cx, |o, cx| {
                        let edits: [fn(&mut Origami, &mut gpui::Context<Origami>); 5] = [
                            |o, _| o.split(),
                            |o, _| o.twin(),
                            |o, cx| o.delete(cx),
                            |o, cx| o.excise(cx),
                            |o, cx| o.mix(cx),
                        ];
                        for (z, edit) in tl.clips.iter().flat_map(|c| edits.map(|e| (c.z, e))) {
                            o.sel = Some(z);
                            edit(o, cx);
                            o.put(text);
                            (o.tl, o.dirty) = (tl.clone(), dirty);
                            o.later.clear();
                        }
                        for (row, line) in o.lines.iter().enumerate() {
                            for (col, (at, _)) in line.char_indices().enumerate() {
                                crate::knob::knobs(line, at);
                                crate::complete::offers(&o.lines, (row, col), std::path::Path::new(""));
                            }
                        }
                        o.sel = tl.clips.last().map(|c| c.z);
                        let Some(m) = o.marks().filter(|m| m.grips.is_some()) else { return };
                        let sheet = o.sheet();
                        let at =
                            sheet.origin + gpui::point(sheet.size.width * m.corners[2].0 as f32, sheet.size.height * m.corners[2].1 as f32);
                        if o.clasp(at) {
                            o.slide(at + gpui::point(gpui::px(30.), gpui::px(30.)));
                            o.drop_drag();
                        }
                    });
                }
            }));
            assert!(drawn.is_ok(), "{src}\nor\n{typed}");
        }
        assert!(read > 200, "{read}");
    }
}
