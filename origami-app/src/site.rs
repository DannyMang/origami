use crate::{
    Origami,
    clip::{nest, put, split, whole},
    keys::secs,
    knob::close,
    tune,
    voice::defined,
};
use origami_lang::{Clip, Kind};
use std::{collections::HashMap, ops::Range};

fn turn(op: &str, old: &str, new: &str) -> String {
    let (was, by) = (old.trim(), new.parse::<f64>().unwrap_or(0.));
    let plain = was.chars().all(|c| c.is_alphanumeric() || "_$.".contains(c));
    match secs(was.trim_matches(['"', '\''])).or(Some(0.).filter(|_| was.is_empty())) {
        _ if op == "fade" => faded(old, new),
        _ if op != "shift" => new.into(),
        Some(t) => Some(format!("{:.4}", t + by)).filter(|s| s.parse() != Ok(0.)).unwrap_or_default(),
        None if plain => format!("{was} {} {:.4}", if by < 0. { '-' } else { '+' }, by.abs()),
        None => format!("({was}) {} {:.4}", if by < 0. { '-' } else { '+' }, by.abs()),
    }
}

fn faded(old: &str, new: &str) -> String {
    let (code, mut depth, mut args) = (blank(old), 0, vec![String::new()]);
    for (i, c) in old.char_indices() {
        match code[i] {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth -= 1,
            b',' if depth == 0 => {
                args.push(String::new());
                continue;
            }
            _ => {}
        }
        args.last_mut().unwrap().push(c);
    }
    let mut args: Vec<String> = args.iter().map(|a| a.trim().into()).filter(|a: &String| !a.is_empty()).collect();
    args.resize(args.len().max(1), "0".into());
    args.resize(args.len().max(2), args[0].clone());
    args.resize(4, "0.5".into());
    for (i, v) in new.split(' ').enumerate().filter(|(_, v)| *v != "_") {
        args[i] = v.into();
    }
    let all = |r: Range<usize>, n: f64| args[r].iter().all(|a| a.parse() == Ok(n));
    match (all(0..2, 0.), all(2..4, 0.5)) {
        (true, _) => String::new(),
        (_, true) => args[..2].join(", "),
        _ => args.join(", "),
    }
}

pub type Repeat = (Range<usize>, Range<usize>, usize, usize, Vec<(String, String)>);
pub type Place = Result<(Range<usize>, Option<Range<usize>>), String>;

pub struct Page<'a> {
    pub text: &'a str,
    pub code: String,
    rows: Vec<String>,
    starts: Vec<usize>,
    made: HashMap<&'a str, usize>,
}

impl<'a> Page<'a> {
    pub fn new(text: &'a str) -> Self {
        let (code, mut made) = (tune::blank(text), HashMap::new());
        for head in ["const ", "let ", "var "] {
            for (at, _) in text.match_indices(head) {
                let rest = &text[at + head.len()..];
                let name = &rest[..named(rest.as_bytes())];
                if rest[name.len()..].starts_with(" =") {
                    made.entry(name).or_insert(at + head.len() + name.len() + 2);
                }
            }
        }
        let rows = split(&code);
        let ends = code.match_indices('\n').map(|(at, _)| at + 1);
        let starts = [0].into_iter().chain(ends).chain([code.len() + 1]).collect();
        Page {
            text,
            code,
            rows,
            starts,
            made,
        }
    }

    fn row(&self, line: u32) -> Range<usize> {
        let row = (line as usize).wrapping_sub(1);
        self.rows
            .get(row)
            .map_or(0..0, |code| self.starts[row]..self.starts[row] + code.len())
    }
}

fn named(code: &[u8]) -> usize {
    code.iter().take_while(|c| c.is_ascii_alphanumeric() || b"_$".contains(c)).count()
}

pub fn blank(src: &str) -> Vec<u8> {
    tune::blank(src).into_bytes()
}

fn span(code: &[u8], line: u32) -> Range<usize> {
    let mut at = 0;
    let mut rows = code.split(|c| *c == b'\n').map(|l| {
        at += l.len() + 1;
        at - l.len() - 1..at - 1
    });
    rows.nth((line as usize).wrapping_sub(1)).unwrap_or(0..0)
}

pub fn word(code: &[u8], end: usize) -> &[u8] {
    let named = |c: &u8| c.is_ascii_alphanumeric() || b"_$.".contains(c);
    &code[code[..end].iter().rposition(|c| !named(c)).map_or(0, |i| i + 1)..end]
}

fn root(code: &[u8], start: usize) -> usize {
    let named = |c: &&u8| c.is_ascii_alphanumeric() || b"_$".contains(c);
    let end = start + code[start..].iter().take_while(named).count();
    close(code, end).filter(|_| code.get(end) == Some(&b'(')).map_or(end, |i| i + 1)
}

fn links(code: &[u8], mut end: usize) -> (Vec<(usize, usize)>, usize) {
    let mut out = vec![];
    loop {
        let dot = end + code[end..].iter().take_while(|c| c.is_ascii_whitespace()).count();
        let name = code.get(dot + 1..).unwrap_or_default();
        let open = dot + 1 + name.iter().take_while(|c| c.is_ascii_alphanumeric()).count();
        let shut = close(code, open).filter(|_| code.get(dot) == Some(&b'.') && code.get(open) == Some(&b'('));
        let Some(shut) = shut else { return (out, end) };
        out.push((dot, open));
        end = shut + 1;
    }
}

pub fn every(item: &str, op: &str) -> Vec<Range<usize>> {
    let key = format!(".{op}(");
    if !item.contains(&key) {
        return vec![];
    }
    let (code, mut depth, mut from) = (blank(item), 0, vec![]);
    for (i, c) in code.iter().enumerate() {
        match c {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth -= 1,
            b'.' if depth == 0 && code[i..].starts_with(key.as_bytes()) => from.push(i + key.len()),
            _ => {}
        }
    }
    from.into_iter().filter_map(|a| Some(a..close(&code, a - 1)?)).collect()
}

pub fn outer(item: &str, op: &str) -> Option<Range<usize>> {
    every(item, op).pop()
}

pub fn without(text: &str, a: usize, b: usize) -> String {
    let code = blank(text);
    let end = text[b..].find('\n').map_or(text.len(), |i| b + i);
    let row = text[..a].rfind('\n').filter(|i| text[*i..a].trim().is_empty());
    let tail = code[..a].trim_ascii_end().len();
    let left = str::from_utf8(code[b..end].trim_ascii()).unwrap_or_default();
    match row {
        Some(row) if left == "," || left.is_empty() && (end < text.len() || text[tail..row].trim().is_empty()) => {
            let mid = b + code[b..end].iter().position(|c| *c == b',').unwrap_or(0);
            [
                &text[..tail],
                left,
                &text[tail..row],
                &text[b..mid],
                text[mid + left.len()..end].trim_end(),
                &text[end..],
            ]
            .concat()
        }
        _ => [&text[..a], &text[b..]].concat(),
    }
}

pub fn amend(item: &mut String, op: &str, arg: impl Fn(&str) -> String) {
    let old = outer(item, op);
    match (old.clone(), arg(old.map_or("", |r| &item[r]))) {
        (Some(r), new) if new.is_empty() => *item = without(item, r.start - op.len() - 2, r.end + 1),
        (Some(r), new) => item.replace_range(r, &new),
        (None, new) if !new.is_empty() => {
            let last = |c: &u8| !c.is_ascii_whitespace() && *c != b',';
            let end = blank(item).iter().rposition(last).map_or(0, |i| i + 1);
            item.insert_str(end, &format!(".{op}({new})"));
        }
        _ => {}
    }
}

pub fn lists(code: &[u8]) -> Vec<(usize, usize)> {
    let lists = (0..code.len()).filter(|i| code[*i] == b'(' && [&b"cat"[..], b"stack"].contains(&word(code, *i)));
    lists.filter_map(|i| Some((i, close(code, i)?))).collect()
}

pub fn args(code: &[u8], (open, shut): (usize, usize)) -> Vec<(usize, usize)> {
    let (mut depth, mut from, mut out) = (0, open + 1, vec![]);
    for i in open + 1..=shut {
        match code[i] {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' if i < shut => depth -= 1,
            b',' | b')' if depth == 0 => {
                let a = from + code[from..i].iter().take_while(|c| c.is_ascii_whitespace()).count();
                let b = i - code[a..i].iter().rev().take_while(|c| c.is_ascii_whitespace()).count();
                out.extend((a < b).then_some((a, b)));
                from = i + 1;
            }
            _ => {}
        }
    }
    out
}

pub fn bred(page: &Page, item: &Range<usize>, op: &str) -> bool {
    let (text, held) = (page.text, |s: &str| s.len() - s.trim_start().len());
    let mut at = item.start + held(&text[item.clone()]);
    if let Some((head, _)) = text[at..item.end].split_once('=').filter(|_| defined(&text[at..]).is_some()) {
        at += head.len() + 1;
        at += held(&text[at..]);
    }
    for _ in 0..16 {
        let name = &text[at..at + named(&page.code.as_bytes()[at..])];
        let Some(from) = page.made.get(name).filter(|_| !name.is_empty()) else {
            return false;
        };
        at = from + held(&text[*from..]);
        if outer(&text[at..chain(page.code.as_bytes(), at)], op).is_some() {
            return true;
        }
    }
    false
}

pub fn chain(code: &[u8], start: usize) -> usize {
    links(code, root(code, start)).1
}

fn items(text: &str, code: &[u8], row: &Range<usize>) -> Vec<(usize, usize)> {
    let (mut out, lists) = (vec![], lists(code));
    for (a, b) in lists.iter().flat_map(|l| args(code, *l)) {
        let (links, end) = links(code, root(code, a));
        let call = links
            .last()
            .map(|l| l.1)
            .or(code[a..b].iter().position(|c| *c == b'(').map(|n| a + n));
        if end == b && call.is_some_and(|n| row.contains(&n)) && whole(&text[a..b]) && !text[a..b].starts_with("dissolve(") {
            out.push((a, root(code, a)));
        }
    }
    out.sort();
    let held = lists
        .iter()
        .any(|(open, shut)| out.iter().all(|arg| (*open..*shut).contains(&arg.0)));
    out.into_iter().filter(|_| held).collect()
}

fn once(code: &[u8]) -> bool {
    let code = String::from_utf8_lossy(code).replace(".for(", "");
    let loops = ["if", "else", "for", "while", "do", "function", "switch", "case"];
    !["=>", "?", "&&", "||"].iter().any(|k| code.contains(k)) && !code.split(|c: char| !c.is_alphanumeric()).any(|w| loops.contains(&w))
}

fn capped(chain: &str) -> bool {
    let code = blank(chain);
    let last = |key: &[u8]| code.windows(key.len()).rposition(|w| w == key);
    last(b".loop(").zip(last(b".for(")).is_some_and(|(looped, held)| looped < held)
}

pub fn kind(c: &Clip) -> String {
    format!("{:?}", c.kind).to_lowercase()
}

impl Origami {
    fn item(&self, c: &Clip, text: &str, code: &[u8]) -> Option<(usize, usize)> {
        let twins: Vec<&Clip> = self.tl.clips.iter().filter(|o| o.line == c.line).collect();
        let args = items(text, code, &span(code, c.line));
        let fits = |(o, (a, end)): (&&Clip, &(usize, usize))| {
            let head = text[*a..*end].split('(').next().unwrap_or_default();
            head == o.label || head == kind(o) || head == "caption" && o.kind == Kind::Text
        };
        let n = twins.iter().position(|o| o.z == c.z)?;
        (args.len() == twins.len() && twins.iter().zip(&args).all(fits)).then(|| args[n])
    }

    pub fn repeat(&self, c: &Clip, text: &str, code: &[u8]) -> Option<Repeat> {
        let mut all = items(text, code, &span(code, c.line));
        if all.is_empty() {
            let rows = text.match_indices('\n').map(|(i, _)| i + 1);
            let rows = [0].into_iter().chain(rows).take(c.line as usize);
            let from = rows.filter(|i| !text[*i..].trim_start().starts_with('.')).last()?;
            let line = text[from..].split('\n').next()?;
            let named = defined(line.trim_start()).and(line.find('=')).map_or(from, |i| from + i + 1);
            let start = named + code[named..].iter().take_while(|c| c.is_ascii_whitespace()).count();
            all.push((start, root(code, start)));
        }
        let read = |(start, root): (usize, usize)| {
            let (links, end) = links(code, root);
            let mut loops = links.iter().filter(|l| &code[l.0 + 1..l.1] == b"loop");
            let Some(at) = loops.next() else {
                return Some((start..end, 0..0, 1, vec![]));
            };
            let shut = close(code, at.1).filter(|_| loops.next().is_none())?;
            let after = links.iter().filter(|l| l.0 > shut);
            let after = after.map(|l| Some((text[l.0 + 1..l.1].into(), text[l.1 + 1..close(code, l.1)?].into())));
            let after = after.collect::<Option<_>>()?;
            Some((start..end, at.0..shut + 1, text[at.1 + 1..shut].trim().parse().ok()?, after))
        };
        let all: Vec<_> = all.into_iter().map(read).collect::<Option<_>>()?;
        let twins: Vec<u32> = self.tl.clips.iter().filter(|o| o.line == c.line).map(|o| o.z).collect();
        let mut nth = twins.iter().position(|z| *z == c.z)?;
        if all.iter().try_fold(0usize, |n, a| n.checked_add(a.2)) != Some(twins.len()) {
            return None;
        }
        for (item, call, count, after) in all {
            if nth < count {
                return (count > 1).then_some((item, call, count, nth, after));
            }
            nth -= count;
        }
        None
    }

    pub fn among(&self, c: &Clip) -> Option<(usize, Range<usize>)> {
        let text = self.lines.join("\n");
        let code = blank(&text);
        let (a, root) = self.item(c, &text, &code).filter(|_| self.sure() == usize::MAX)?;
        let (from, b) = (text[..a].rfind('\n').map_or(0, |i| i + 1), links(&code, root).1);
        (!text[a..b].contains('\n')).then(|| (text[..a].matches('\n').count(), a - from..b - from))
    }

    fn own(&self, c: &Clip, text: &str, verb: &str) -> Result<usize, String> {
        let page = Page::new(text);
        match self.item(c, text, page.code.as_bytes()) {
            Some((_, root)) => Ok(root),
            None => self.maker(c, &page, verb),
        }
    }

    fn maker(&self, c: &Clip, page: &Page, verb: &str) -> Result<usize, String> {
        let (text, code) = (page.text, page.code.as_bytes());
        let (here, home) = (page.row(c.line), page.row(c.home));
        let name = kind(c);
        let kin: Vec<&Clip> = self.tl.clips.iter().filter(|o| o.home == c.home && o.kind == c.kind).collect();
        let mut ids: Vec<u32> = kin.iter().map(|o| o.id).collect();
        ids.sort();
        ids.dedup();
        let made = |i: &usize| code[*i] == b'(' && word(code, *i) == name.as_bytes();
        let mut made: Vec<usize> = home.clone().filter(made).filter_map(|i| close(code, i)).collect();
        made.sort();
        let uses = self.tl.clips.iter().filter(|o| o.id == c.id).count();
        let sure = made.len() == ids.len() && (made.len() == 1 || made.last().is_some_and(|m| once(&code[home.start..*m])));
        let spot = ids.iter().position(|i| *i == c.id).filter(|_| sure);
        let spot = spot.map(|n| (made[n] + 1, links(code, made[n] + 1).0));
        let looped = |l: &(usize, usize)| {
            &code[l.0 + 1..l.1] == b"loop" && close(code, l.1).is_some_and(|shut| text[l.1 + 1..shut].trim().parse() == Ok(uses))
        };
        let many = || {
            format!(
                "{name} is one of {} clips that line {} makes, and a change there would {verb} them all: write it out on its own to {verb} it",
                kin.len(),
                c.home
            )
        };
        match spot {
            Some((_, chain)) if uses > 1 && !chain.iter().any(looped) => Err(many()),
            Some((_, chain)) if verb == "trim" && !chain.last().map_or(here == home, |l| here.contains(&l.1)) => Err(format!(
                "{name} is made on line {} and changed again on line {}, edit the script to trim it",
                c.home, c.line
            )),
            Some((end, _)) => Ok(end),
            None if kin.len() > 1 => Err(many()),
            None => Err(format!(
                "line {} holds more than {}, give it a line of its own to {verb} it",
                c.line,
                c.name()
            )),
        }
    }

    pub fn seats(&self, c: &Clip, page: &Page) -> Place {
        let (text, code) = (page.text, page.code.as_bytes());
        if c.line.max(c.home) as usize > self.sure() {
            return Err(format!(
                "the code has unsaved lines added or removed, cmd+s saves it so you can change {}",
                c.name()
            ));
        }
        let chain = |root: usize| root..links(code, root).1;
        let seat = self.seated(c.clone(), "change", &page.rows).map(|(_, (rows, span), _)| match span {
            Some(s) => page.starts[rows.start] + s.start..page.starts[rows.start] + s.end,
            None => page.starts[rows.start]..page.starts[rows.end] - 1,
        });
        let item = seat.or_else(|| self.item(c, text, code).map(|(_, root)| chain(root)));
        let made = self.maker(c, page, "change").map(chain);
        match item {
            Some(item) => Ok((item, made.ok())),
            None => made.map(|made| (made, None)),
        }
    }

    pub fn rides(&self, c: &Clip) -> bool {
        let (last, timed) = match self.seat(c.clone(), "trim") {
            Some((_, spot, _)) => (self.before(&spot), self.lift(&spot).join("\n")),
            None => {
                let text = self.lines.join("\n");
                let Ok(root) = self.own(c, &text, "move") else { return true };
                let chain = &text[root..links(&blank(&text), root).1];
                (text[..root].into(), chain.into())
            }
        };
        c.video && outer(&timed, "at").is_none() && nest(&last) != Some(false)
    }

    pub fn refade(&mut self, c: &Clip, line: u32, new: String) {
        let text = self.lines.join("\n");
        let code = blank(&text);
        let row = if line as usize > self.sure() { 0..0 } else { span(&code, line) };
        let mut calls = row.filter(|i| code[*i..].starts_with(b".fade("));
        match (calls.next(), calls.next()) {
            (Some(dot), None) if let Some(shut) = close(&code, dot + 5) => {
                let mut text = text.clone();
                match faded(&text[dot + 6..shut], &new) {
                    args if args.is_empty() => text = without(&text, dot, shut + 1),
                    args => text.replace_range(dot + 6..shut, &args),
                }
                self.lines = text.split('\n').map(String::from).collect();
                self.note.clear();
            }
            _ => self.retime(c, "fade", &[("fade", new)]),
        }
    }

    pub fn retime(&mut self, c: &Clip, verb: &str, edits: &[(&str, String)]) {
        if edits.is_empty() {
            return;
        }
        let cut = format!("{} is looped and then cut short with .for( ), edit the script to trim it", c.name());
        self.rewrite(c, verb, |item| {
            if verb == "trim" && capped(item) {
                return Err(cut.clone());
            }
            edits.iter().for_each(|(op, new)| amend(item, op, |old| turn(op, old, new)));
            Ok(())
        });
    }

    pub fn rewrite(&mut self, c: &Clip, verb: &str, shape: impl Fn(&mut String) -> Result<(), String>) {
        if let Some((_, spot @ (_, None), _)) = self.used(c.clone(), verb) {
            let mut item = self.lift(&spot).join("\n");
            return match shape(&mut item) {
                Ok(()) => put(&mut self.lines, &spot, vec![item.split('\n').map(String::from).collect()]),
                Err(why) => self.note = why,
            };
        }
        if c.line.max(c.home) as usize > self.sure() {
            return;
        }
        let mut text = self.lines.join("\n");
        let root = match self.own(c, &text, verb) {
            Ok(root) => root,
            Err(why) => return self.note = why,
        };
        let end = links(&blank(&text), root).1;
        let mut chain = text[root..end].to_string();
        if let Err(why) = shape(&mut chain) {
            return self.note = why;
        }
        text.replace_range(root..end, &chain);
        self.lines = text.split('\n').map(String::from).collect();
        self.note.clear();
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        mouse::Grab,
        tests::{film, window},
    };
    use gpui::TestAppContext;
    use std::{env, fs};

    // a drag keeps the arguments it does not change, sums and names included, writes the curves only when one is bent, and
    // takes the call away when both fades are gone
    #[test]
    fn fades_keep_the_other_arguments() {
        for (old, new, want) in [
            ("", "1.5 _ 0.7", "1.5, 0, 0.7, 0.5"),
            ("1", "_ 2 _ 0.5", "1, 2"),
            ("Math.max(a, 1), b", "_ 2 _ 0.3", "Math.max(a, 1), 2, 0.5, 0.3"),
            ("1, 2, 0.7, 0.3", "0 _ 0.5", "0, 2, 0.5, 0.3"),
            ("1, 0, 0.7", "0 _ 0.5", ""),
        ] {
            assert_eq!(super::faded(old, new), want, "{old}");
        }
    }

    // taking a call away leaves no blank row and no comma on a row of its own, and a comma never ends up in a comment
    #[test]
    fn calls_come_out_whole() {
        for (text, want) in [
            ("a\n  .for(3)\n  .shift(1),\nb", "a\n  .for(3),\nb"),
            ("a\n  .shift(1)\n  .for(3),", "a\n  .for(3),"),
            ("a // one\n  .shift(1), // two\nb", "a, // one // two\nb"),
            ("a\n  .shift(1) /* x, y */,\nb", "a, /* x, y */\nb"),
            ("a // one\n  .shift(1)", "a // one\n  "),
            ("a.shift(1).for(3),", "a.for(3),"),
        ] {
            let at = text.find(".shift(1)").unwrap();
            assert_eq!(super::without(text, at, at + 9), want);
        }
    }

    type Moved = Vec<(usize, f64, f64)>;

    fn drag(cx: &mut TestAppContext, name: &str, src: &str, grab: Grab, z: usize, dt: f64) -> (String, Moved, String) {
        let (view, cx) = window(cx, name, src);
        view.update(cx, |o, _| {
            let c = o.tl.clips[z].clone();
            o.base = o.lines.clone();
            o.reshape(&grab, &c, dt);
            o.drag = Some((grab, c, 0., dt));
            let edited = o.lines != o.base;
            o.release();
            assert_eq!(o.past.len(), edited as usize);
            fs::write(&o.script, o.lines.join("\n")).unwrap();
            let new = origami_lang::eval(&o.script, false, origami_engine::footprint).unwrap();
            assert_eq!(new.clips.len(), o.tl.clips.len());
            let near = |x: f64| (x * 1e3).round() / 1e3;
            let all = o.tl.clips.iter().zip(&new.clips).enumerate();
            let moved = all.map(|(i, (a, b))| (i, near(b.start - a.start), near(b.end - a.end)));
            (
                o.lines.join("\n"),
                moved.filter(|m| m.1 != 0. || m.2 != 0.).collect(),
                o.note.clone(),
            )
        })
    }

    // a clip dragged to a frame is there on that frame, also when the script's four decimals fall between two frames, so
    // no black frame is left before it
    #[gpui::test]
    fn moved_clips_start_on_their_frame(cx: &mut TestAppContext) {
        let src = "stack(\n  text(\"a\").for(5.066),\n  text(\"b\").at(9.91).for(2),\n)";
        for frame in [151., 152., 153., 154.] {
            let (text, ..) = drag(cx, "site-frame", src, Grab::Move, 1, frame / 30. - 9.91);
            let by: f64 = text.split_once(".shift(").unwrap().1.split_once(')').unwrap().0.parse().unwrap();
            let late = 9.91 + by - frame / 30.;
            assert!(late < 1e-6 && late > -1e-3, "{frame}: {late}");
        }
        let (there, ..) = drag(cx, "site-frame", "stack(\n  text(\"b\").at(1).for(2),\n)", Grab::Move, 0, 1. / 30.);
        let (back, ..) = drag(cx, "site-frame", &there, Grab::Move, 0, -1. / 30.);
        assert!(there.contains(".shift(0.0333)") && !back.contains("shift"), "{there} {back}");
    }

    // dragging either end of a sound as far as it goes, either way, always leaves a trim the script
    // accepts, even when the file is only a tenth of a second long
    #[gpui::test]
    fn ends_dragged_too_far_still_trim(cx: &mut TestAppContext) {
        for (secs, shown) in [("0.11", "0.07"), ("2", "0.5, 1.5")] {
            let file = format!("origami-far-{secs}-test.wav");
            film(&env::temp_dir().join(&file), &format!("sine=d={secs}"), &[]);
            let src = format!("stack(sound(\"{file}\").trim({shown}))");
            for (grab, dt) in [(Grab::Left, -50.), (Grab::Left, 50.), (Grab::Right, -50.), (Grab::Right, 50.)] {
                let (out, _, note) = drag(cx, "far", &src, grab, 0, dt);
                assert!(note.is_empty(), "{out}: {note}");
            }
        }
    }

    // clips beside a dissolve trim, lengthen and move from the cuts the script names, not from the frames the dissolve
    // borrows, written one to a line or all on one, also when their file does not state its length
    #[gpui::test]
    fn dissolved_clips_edit_from_their_cuts(cx: &mut TestAppContext) {
        film(
            &env::temp_dir().join("origami-dissolve-test.mp4"),
            "color=black:s=64x36:r=30:d=4",
            &[],
        );
        let piped = [
            "-v",
            "error",
            "-f",
            "lavfi",
            "-i",
            "color=black:s=64x36:r=30:d=4",
            "-fflags",
            "+bitexact",
            "-f",
            "matroska",
            "-",
        ];
        let piped = origami_lang::output(origami_lang::ffmpeg().args(piped)).unwrap().stdout;
        fs::write(env::temp_dir().join("origami-dissolve-test.mkv"), piped).unwrap();
        let def = "const v = video(\"origami-dissolve-test.mp4\")\n";
        let rows = format!("{def}cat(\n  v.trim(1, 2),\n  dissolve(),\n  text(\"b\").for(2),\n  dissolve(0.5),\n  v.trim(2, 3),\n)");
        let flat = format!("{def}cat(v.trim(1, 2), dissolve(), v.trim(2, 3))");
        let back = format!("{def}cat(v.trim(1, 2).reverse(), dissolve(0.5), v.trim(2, 3).reverse())");
        for (src, grab, z, dt, old, new, moved) in [
            (
                &rows,
                Grab::Right,
                0,
                0.5,
                "v.trim(1, 2)",
                "v.trim(1.000, 2.500)",
                vec![(0, 0., 0.5), (1, 0.5, 0.5), (2, 0.5, 0.5)],
            ),
            (
                &rows,
                Grab::Right,
                1,
                -0.5,
                "for(2)",
                "for(1.50)",
                vec![(1, 0., -0.5), (2, -0.5, -0.5)],
            ),
            (
                &rows,
                Grab::Left,
                2,
                0.25,
                "v.trim(2, 3)",
                "v.trim(2.250, 3.000)",
                vec![(2, 0., -0.25)],
            ),
            (
                &flat,
                Grab::Right,
                0,
                0.5,
                "v.trim(1, 2)",
                "v.trim(1.000, 2.500)",
                vec![(0, 0., 0.5), (1, 0.5, 0.5)],
            ),
            (
                &rows,
                Grab::Right,
                1,
                -1.8,
                "for(2)",
                "for(0.76)",
                vec![(1, 0., -1.24), (2, -1.24, -1.24)],
            ),
            (
                &rows,
                Grab::Left,
                2,
                0.9,
                "v.trim(2, 3)",
                "v.trim(2.740, 3.000)",
                vec![(2, 0., -0.74)],
            ),
            (
                &flat,
                Grab::Move,
                1,
                0.5,
                "v.trim(2, 3)",
                "v.trim(2, 3).shift(0.5000)",
                vec![(1, 0.5, 0.5)],
            ),
            (
                &back,
                Grab::Left,
                0,
                0.25,
                "v.trim(1, 2)",
                "v.trim(1.000, 1.750)",
                vec![(0, 0., -0.25), (1, -0.25, -0.25)],
            ),
            (
                &back,
                Grab::Right,
                0,
                0.5,
                "v.trim(1, 2)",
                "v.trim(0.500, 2.000)",
                vec![(0, 0., 0.5), (1, 0.5, 0.5)],
            ),
            (
                &back,
                Grab::Left,
                1,
                0.25,
                "v.trim(2, 3)",
                "v.trim(2.000, 2.750)",
                vec![(1, 0., -0.25)],
            ),
        ] {
            for src in [src, &src.replace(".mp4", ".mkv")] {
                let out = drag(cx, "dissolve", src, grab.clone(), z, dt);
                assert_eq!((out.0, out.2.as_str()), (src.replacen(old, new, 1), ""));
                assert_eq!(out.1, moved, "{new}");
            }
        }
    }

    // clips that share a line of code, or are written across several lines,
    // each move and trim from the timeline without changing the others
    #[gpui::test]
    fn shared_lines_move_and_trim(cx: &mut TestAppContext) {
        film(&env::temp_dir().join("origami-site-test.wav"), "sine=d=2", &[]);
        let def = "const s = sound(\"origami-site-test.wav\")\n";
        let flat = format!("{def}stack(text(\"a\").for(2), text(\"b\").for(2).at(1), cat(s.trim(0, 1), s.trim(1, 2)))");
        let got = |cx: &mut TestAppContext, src: &str, grab, z, dt, old: &str, new: &str, moved: (f64, f64)| {
            let out = drag(cx, "shared", src, grab, z, dt);
            assert_eq!((out.0, out.2.as_str()), (src.replacen(old, new, 1), ""));
            assert_eq!(out.1, [(z, moved.0, moved.1)]);
        };
        let b = "text(\"b\").for(2).at(1)";
        got(
            cx,
            &flat,
            Grab::Move,
            1,
            0.5,
            b,
            "text(\"b\").for(2).at(1).shift(0.5000)",
            (0.5, 0.5),
        );
        got(
            cx,
            &flat,
            Grab::Left,
            1,
            0.5,
            b,
            "text(\"b\").for(1.50).at(1).shift(0.5000)",
            (0.5, 0.),
        );
        got(cx, &flat, Grab::Right, 1, 0.5, b, "text(\"b\").for(2.50).at(1)", (0., 0.5));
        got(
            cx,
            &flat,
            Grab::Right,
            0,
            0.5,
            "text(\"a\").for(2)",
            "text(\"a\").for(2.50)",
            (0., 0.5),
        );
        got(cx, &flat, Grab::Right, 3, -0.5, "s.trim(1, 2)", "s.trim(1.000, 1.500)", (0., -0.5));
        got(
            cx,
            &flat,
            Grab::Move,
            2,
            0.5,
            "s.trim(0, 1)",
            "s.trim(0, 1).shift(0.5000)",
            (0.5, 0.5),
        );
        let one = "stack(text(\"a\").for(2))";
        got(cx, one, Grab::Move, 0, 0.5, "for(2)", "for(2).shift(0.5000)", (0.5, 0.5));
        let rows = "stack(\n  text(\"a\").for(2), // intro (take 2)\n  text(\"b\").for(\n    2\n  ),\n)";
        got(cx, rows, Grab::Move, 0, 0.5, "for(2),", "for(2).shift(0.5000),", (0.5, 0.5));
        got(cx, rows, Grab::Right, 1, 0.5, "for(\n    2\n  )", "for(2.50)", (0., 0.5));
        let apart = format!("{def}const a = cat(s.trim(0, 1)), b = cat(s.trim(1, 2))\nstack(b, a.at(3))");
        let out = drag(cx, "shared", &apart, Grab::Move, 0, 0.5);
        assert_eq!((out.0, out.1), (apart.clone(), vec![]));
        assert!(out.2.starts_with("sound is one of 2 clips that line 1 makes"), "{}", out.2);
        let out = drag(cx, "shared", &flat, Grab::Move, 1, 0.5);
        let back = drag(cx, "shared", &out.0, Grab::Move, 1, -0.5);
        assert_eq!(back.0, flat);
        let (view, cx) = window(cx, "shared", &flat);
        view.update(cx, |o, _| {
            o.sel = Some(1);
            o.shift(0.5);
            assert_eq!(o.lines.join("\n"), out.0);
        });
    }

    // a clip made inside a helper moves from the timeline, and one a loop makes several times stays put and says why
    #[gpui::test]
    fn helper_clips_move_at_their_call(cx: &mut TestAppContext) {
        let src = "const on = (c, k) => c\n  .scale(k)\n  .rotate(0)\n\
                   const box = [text(\"a\").for(4), text(\"b\").for(4)]\n  .map(c => c.matte(on(rect(100, 100), 1)).at(1))\n\
                   const solo = on(rect(50, 50).for(2), 1)\n\
                   stack(box, solo, text(\"m\").for(3).matte(rect(10, 10).scale(2).for(1)), text(\"l\").for(1).loop(2))";
        let moves = [
            (4, "rect(50, 50).for(2)", "rect(50, 50).for(2).shift(0.5000)", vec![4]),
            (3, "text(\"b\").for(4)", "text(\"b\").for(4).shift(0.5000)", vec![2, 3]),
            (5, "scale(2).for(1)", "scale(2).for(1).shift(0.5000)", vec![5]),
            (6, "for(1)),", "for(1)).shift(0.5000),", vec![5, 6]),
            (8, "loop(2)", "loop(2).shift(0.5000)", vec![7, 8]),
        ];
        for (z, old, new, with) in moves {
            let out = drag(cx, "helper", src, Grab::Move, z, 0.5);
            assert_eq!((out.0, out.2.as_str()), (src.replacen(old, new, 1), ""), "{z}");
            assert_eq!(out.1, with.iter().map(|z| (*z, 0.5, 0.5)).collect::<Vec<_>>());
        }
        let out = drag(cx, "helper", src, Grab::Right, 5, 0.5);
        assert_eq!((out.0, out.1), (src.replacen("for(1))", "for(1.50))", 1), vec![(5, 0., 0.5)]));
        let chain = "stack(\n  text(\"t\").for(3)\n    .matte(rect(10, 10).for(1))\n    .at(1),\n  text(\"u\").for(1),\n)";
        let out = drag(cx, "helper", chain, Grab::Move, 0, 0.5);
        assert_eq!(
            (out.0, out.1),
            (chain.replacen("for(1))", "for(1).shift(0.5000))", 1), vec![(0, 0.5, 0.5)])
        );
        let (view, cx) = window(cx, "helper", chain);
        view.update(cx, |o, cx| {
            o.sel = Some(0);
            o.delete(cx);
            assert_eq!(
                (o.lines.join("\n").as_str(), o.note.as_str()),
                (chain, "line 3 holds more than rect, edit the script to remove it")
            );
        });
        let many = "rect is one of 2 clips that line 5 makes, and a change there would move them all: write it out on its own to move it";
        let again = "rect is made on line 6 and changed again on line 3, edit the script to trim it";
        for (grab, z, says) in [(Grab::Move, 0, many), (Grab::Move, 2, many), (Grab::Right, 4, again)] {
            assert_eq!(drag(cx, "helper", src, grab, z, 0.5), (src.into(), vec![], says.into()));
        }
    }
    // a clip that is looped and then cut short with .for() moves from the timeline, but dragging one of its ends
    // changes nothing and says why, while a looped clip that is not cut short still trims
    #[gpui::test]
    fn looped_then_cut_clips_say_why(cx: &mut TestAppContext) {
        let cut = "text(\"l\").for(1).loop(3).for(2.5)";
        let says = "l is looped and then cut short with .for( ), edit the script to trim it";
        for src in [format!("stack(\n  {cut},\n)"), format!("stack(text(\"k\").for(9), {cut})")] {
            let z = src.contains("text(\"k\")") as usize;
            for (grab, at) in [(Grab::Right, z), (Grab::Left, z), (Grab::Right, z + 2)] {
                assert_eq!(drag(cx, "looped", &src, grab, at, 0.25), (src.clone(), vec![], says.into()));
            }
            let out = drag(cx, "looped", &src, Grab::Move, z + 2, 0.25);
            assert_eq!(out.0, src.replacen("for(2.5)", "for(2.5).shift(0.2500)", 1));
            assert_eq!(out.1, (z..z + 3).map(|z| (z, 0.25, 0.25)).collect::<Vec<_>>());
        }
        let whole = "stack(text(\"k\").for(9), text(\"l\").for(1).loop(3))";
        let out = drag(cx, "looped", whole, Grab::Right, 3, 0.25);
        assert_eq!(out.0, whole.replacen("for(1)", "for(1.25)", 1));
    }

    // dragging the left edge of a film or a sound placed in a stack moves that edge and keeps the right one, at any speed,
    // backwards, written over several lines and as far as its file goes, while in a cat the clips after it close up
    #[gpui::test]
    fn left_edges_go_where_they_are_dragged(cx: &mut TestAppContext) {
        film(
            &env::temp_dir().join("origami-left-test.mp4"),
            "color=black:s=64x36:r=30:d=9",
            &["-f", "lavfi", "-i", "sine=d=9", "-shortest"],
        );
        let def = "const v = video(\"origami-left-test.mp4\")\n";
        for (item, dt, new, start) in [
            ("v.at(4).trim(2, 5)", -1., "v.at(4).trim(1.000, 5.000).shift(-1.0000)", -1.),
            (
                "v.at(4).shift(-1).trim(2, 5)",
                0.5,
                "v.at(4).shift(-0.5000).trim(2.500, 5.000)",
                0.5,
            ),
            (
                "v.at(4).trim(2, 6).speed(2)",
                -0.5,
                "v.at(4).trim(1.000, 6.000).speed(2).shift(-0.5000)",
                -0.5,
            ),
            (
                "v.at(4).trim(2, 5).reverse()",
                -1.,
                "v.at(4).trim(2.000, 6.000).reverse().shift(-1.0000)",
                -1.,
            ),
            ("v.at(4).trim(2, 5)", -3., "v.at(4).trim(0.000, 5.000).shift(-2.0000)", -2.),
            ("v.trim(\n    2, 5).at(4)", -1., "v.trim(1.000, 5.000).at(4).shift(-1.0000)", -1.),
        ] {
            let src = format!("{def}stack(\n  text(\"k\").for(9),\n  {item},\n)");
            let out = drag(cx, "left", &src, Grab::Left, 1, dt);
            assert_eq!((out.0, out.2.as_str()), (src.replacen(item, new, 1), ""));
            assert_eq!(out.1, [(1, start, 0.)], "{item}");
        }
        let src = format!("{def}cat(\n  v.trim(2, 5),\n  v.trim(2, 5),\n)");
        let out = drag(cx, "left", &src, Grab::Left, 0, -1.);
        assert_eq!(out.0, src.replacen("2, 5", "1.000, 5.000", 1));
        assert_eq!(out.1, [(0, 0., 1.), (1, 1., 1.)]);
    }

    // dragging a clip or its end changes the clip's own calls, not words that look like one
    #[gpui::test]
    fn drags_leave_words_alone(cx: &mut TestAppContext) {
        let src = "stack(\n  text('use .shift(1) or .for(2)').for(3),\n)";
        for (grab, dt, new, moved) in [
            (Grab::Move, 2., ".for(3).shift(2.0000)", (0, 2., 2.)),
            (Grab::Right, -1., ".for(2.00)", (0, 0., -1.)),
        ] {
            let out = drag(cx, "words", src, grab, 0, dt);
            assert_eq!(out, (src.replace(".for(3)", new), vec![moved], String::new()));
        }
    }

    // dragging an end of a video or sound that also has a .for() leaves the clip exactly as long as it was dragged
    #[gpui::test]
    fn held_sounds_trim_to_the_drag(cx: &mut TestAppContext) {
        film(&env::temp_dir().join("origami-held-test.wav"), "sine=d=4", &[]);
        let def = "const s = sound(\"origami-held-test.wav\")\n";
        for (item, grab, dt, new, moved) in [
            ("s.trim(0, 2).for(1)", Grab::Right, 0.5, "s.trim(0.000, 1.500)", (0., 0.5)),
            (
                "s.trim(0, 2).for(1)",
                Grab::Left,
                0.5,
                "s.trim(0.500, 1.000).shift(0.5000)",
                (0.5, 0.),
            ),
            ("s.trim(1, 2).for(4)", Grab::Right, 0.5, "s.trim(1.000, 2.500)", (0., 0.5)),
            ("s.for(1)", Grab::Right, 0.5, "s.trim(0.000, 1.500)", (0., 0.5)),
        ] {
            for src in [
                format!("{def}stack(\n  {item},\n)"),
                format!("{def}stack(text(\"k\").for(9), {item})"),
            ] {
                let z = src.contains("text(\"k\")") as usize;
                let out = drag(cx, "held", &src, grab.clone(), z, dt);
                assert_eq!((out.0, out.2.as_str()), (src.replacen(item, new, 1), ""));
                assert_eq!(out.1.first(), Some(&(z, moved.0, moved.1)));
            }
        }
    }
}
