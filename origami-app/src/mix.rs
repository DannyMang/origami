use crate::{
    Origami,
    clip::{Spot, between, block, clean, named, short, split, takes},
    mouse::down,
    site::{amend, args, blank, every, lists, word},
};
use gpui::Context;
use origami_engine::footprint;
use origami_lang::{Clip, Timeline, peek};
use std::path::Path;

type Span = (usize, usize);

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

fn joined(text: &str, (spot, other): (Span, Span), a: &str, b: &str, mix: &str, tail: &str) -> String {
    let pad = pad(text, spot.0);
    let tall = lone(text, spot.0) && lone(text, other.0) || a.contains('\n') || b.contains('\n');
    let flat = |s: &str| s.trim().trim_end_matches(',').to_string();
    let new = match tall {
        true => format!("cat(\n{}{pad}  {mix},\n{}{pad}){tail}", rows(a, pad), rows(b, pad)),
        false => format!("cat({}, {mix}, {}){tail}", flat(a), flat(b)),
    };
    let (code, (mut from, mut to)) = (blank(text), other);
    let after = to + code[to..].iter().take_while(|c| c.is_ascii_whitespace()).count();
    let comma = code.get(after) == Some(&b',');
    if comma {
        to = after + 1 + text[after + 1..].len() - text[after + 1..].trim_start_matches(' ').len();
    } else if let Some(head) = text[..from].trim_end().strip_suffix(',').filter(|_| !lone(text, from)) {
        from = head.len();
    }
    if lone(text, other.0) && text[to..].starts_with('\n') {
        (from, to) = (text[..from].rfind('\n').map_or(0, |i| i + 1), to + 1);
    }
    let mut out = text.to_string();
    let mut edits = [(spot, new), ((from, to), String::new())];
    edits.sort_by_key(|e| e.0.0);
    edits.into_iter().rev().for_each(|((a, b), new)| out.replace_range(a..b, &new));
    out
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

fn kept(old: &Timeline, new: &Timeline, a: &Clip, b: &Clip) -> Option<Clip> {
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
    let (p, q) = (at(a)?, at(b)?);
    let mixed = p.dissolves.iter().any(|v| q.dissolves.iter().any(|w| w.5 == v.5));
    mixed.then(|| p.clone())
}

fn blended(
    script: &Path,
    text: &str,
    old: &Timeline,
    at: [&[usize]; 2],
    (a, b): (&Clip, &Clip),
    mix: &str,
) -> Result<(String, Clip), String> {
    let code = blank(text);
    let stays = || {
        format!(
            "{} and {} cannot be mixed from the timeline without changing other clips, so nothing changed",
            a.name(),
            b.name()
        )
    };
    let (open, x, y) = shared(&code, at[0], at[1]).ok_or_else(stays)?;
    let read = |src: &str| peek(script, src, footprint);
    if word(&code, open) == b"cat" {
        let gap = if lone(text, y.0) {
            format!(",\n{}", pad(text, y.0))
        } else {
            ", ".into()
        };
        let new = format!("{}{mix}{gap}{}", &text[..y.0], &text[y.0..]);
        let tl = read(&new).map_err(|e| format!("nothing changed, the script would stop: {e}"))?;
        return kept(old, &tl, a, b).map(|c| (new, c)).ok_or_else(stays);
    }
    let ((one, tail), (two, _)) = (untimed(&text[x.0..x.1]), untimed(&text[y.0..y.1]));
    let flat = (inside(&one).unwrap_or(&one), inside(&two).unwrap_or(&two));
    for (one, two) in [flat, (&one[..], &two[..])] {
        for spots in [(x, y), (y, x)] {
            let new = joined(text, spots, one, two, mix, &tail);
            if let Some(c) = read(&new).ok().and_then(|tl| kept(old, &tl, a, b)) {
                return Ok((new, c));
            }
        }
    }
    let placed = |item: &str, t: f64| {
        let mut item = item.to_string();
        amend(&mut item, "at", |_| short(t));
        item
    };
    for spots in [(x, y), (y, x)] {
        let made = |cat: f64, next: f64| {
            let (one, two) = (placed(&one, 0.), placed(&two, next));
            joined(text, spots, &one, &two, mix, &format!(".at({})", short(cat)))
        };
        let (cat, next) = (a.start, a.end - a.start);
        let Some((p, q)) = read(&made(cat, next)).ok().and_then(|tl| met(&tl, a, b)) else {
            continue;
        };
        let by = a.start - p.start;
        let new = made(cat + by, next + b.start - q.start - by);
        if let Some(c) = read(&new).ok().and_then(|tl| kept(old, &tl, a, b)) {
            return Ok((new, c));
        }
    }
    Err(stays())
}

impl Origami {
    pub fn pair(&self, c: &Clip) -> Result<(Clip, f64), String> {
        if !c.video {
            return Err(format!(
                "{} has no picture to dissolve: drag the dots at its ends to fade it",
                c.name()
            ));
        }
        let (a, near) = (between(c), 0.5 / self.fps());
        let row = self.joined_up(false).into_iter().find(|r| r.iter().any(|o| o.0 == c.z));
        let on = |z: u32| self.tl.clips.iter().find(|o| o.z == z && o.z != c.z && o.video);
        let mut after = row.into_iter().flatten().filter_map(|o| on(o.0));
        let next = after.find(|o| (between(o).start - a.end).abs() < near && between(o).end > a.end + near);
        let Some(b) = next else {
            return Err(format!(
                "no clip follows {} directly on its track, so there is nothing to dissolve into",
                c.name()
            ));
        };
        if c.dissolves.iter().any(|v| b.dissolves.iter().any(|w| w.5 == v.5)) {
            return Err(format!("{} already dissolves into {}", c.name(), b.name()));
        }
        let cut = between(b);
        let room = (a.end - a.start - takes(c).0).min(cut.end - cut.start - takes(b).1);
        let len = down((2. * room).min(1.), 100.);
        match len < 2. / self.fps() {
            true => Err(format!("{} and {} are too short to dissolve", c.name(), b.name())),
            false => Ok((b.clone(), len)),
        }
    }

    pub fn mix(&mut self, cx: &mut Context<Self>) {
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
        let from = |(rows, span): &Spot| {
            let row = &self.lines[rows.start];
            let col = span.as_ref().map_or(row.len() - row.trim_start().len(), |s| s.start);
            self.lines[..rows.start].iter().map(|l| l.len() + 1).sum::<usize>() + col
        };
        let (was, text, old, script) = (self.lines.clone(), self.lines.join("\n"), self.tl.clone(), self.script.clone());
        let at = [&spot, &next].map(|s| homes(&was, &text, from(s)));
        let (one, mix) = (a.clone(), format!("dissolve({})", short(len)));
        let work = async move { blended(&script, &text, &old, [&at[0], &at[1]], (&a, &b), &mix) };
        self.checks += 1;
        Self::job(cx, work, move |this, made, cx| {
            this.checks -= 1;
            match made {
                _ if this.lines != was => this.note = "the script changed meanwhile, so nothing was dissolved".into(),
                Err(why) => this.note = why,
                Ok((text, new)) => {
                    this.change(|this| this.lines = split(&text));
                    if this.lines != was {
                        this.many.clear();
                        this.follow = Some((this.sel, new.clone()));
                        this.cuts.push([(was, one), (this.lines.clone(), new)]);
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
                format!("stack(\n  cat(\n    {a},\n    dissolve(1),\n    {b},\n  ).at(1), // one\n  text(\"c\").for(9),\n)"),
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
                format!("{DEF}stack(\n  v.trim(0, 4).volume(0.5),\n  v.trim(5, 9).at(4), // two\n)"),
                0,
                format!("{DEF}stack(\n  cat(\n    v.trim(0, 4).volume(0.5),\n    dissolve(1),\n    v.trim(5, 9),\n  ),\n  // two\n)"),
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
}
