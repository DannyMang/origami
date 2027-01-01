use crate::{
    Origami,
    clip::{between, short, split, takes},
    grip::joint,
    ripple::kin,
    site::{amend, blank, outer},
    tune,
    uses::end,
};
use gpui::Context;
use origami_lang::{Clip, Kind};
use std::{collections::HashSet, mem};

const LEAST: f64 = 0.04 - 1e-9;
const EACH: [&str; 15] = [
    "scale",
    "opacity",
    "pos",
    "temperature",
    "tint",
    "saturation",
    "exposure",
    "contrast",
    "highlights",
    "shadows",
    "whites",
    "blacks",
    "fadedFilm",
    "vibrance",
    "tintBalance",
];

impl Origami {
    pub fn holder(&self) -> Option<&Clip> {
        let mut c = self.struck()?;
        while let Some(holder) = self.tl.clips.iter().find(|o| o.matte.as_ref().is_some_and(|m| m.0 == c.into)) {
            c = holder;
        }
        Some(c)
    }

    pub fn trim(&mut self, head: bool, cx: &mut Context<Self>) {
        self.crop(head, self.holder().cloned(), cx);
    }

    pub fn crop(&mut self, head: bool, c: Option<Clip>, cx: &mut Context<Self>) {
        self.note.clear();
        self.unpicked = false;
        if self.locked() {
            return;
        }
        if self.behind() {
            return self.note = self.unread("trim");
        }
        let Some(c) = &c else {
            return self.note = "click a clip to trim it".into();
        };
        let ((lead, tail), c) = (takes(c), between(c));
        let (fps, long) = (self.fps(), c.end - c.start);
        let [open, shut] = [c.start, c.end].map(|t| ((t - 1e-6) * fps).ceil());
        let k = (self.t * fps).round();
        if k < open || k > shut {
            return self.note = "put the playhead inside the clip to trim it".into();
        }
        if k == open.max(0.) || k == shut || self.tail() > self.t {
            return;
        }
        let left = match head {
            true if c.start < 0. => c.end - self.t,
            true => long - (k - open) / fps,
            false => self.t - c.start,
        };
        if left < LEAST {
            return self.note = format!("{} would be shorter than 0.04 seconds, so nothing changed", c.name());
        }
        if lead + tail > 0. && left < lead + tail + 0.002 {
            return self.note = format!("a dissolve uses that part of {}: trim it outside the dissolve", c.label);
        }
        let was = self.lines.clone();
        match self.leaves(&c, head, left) {
            Err(why) => self.note = why,
            Ok(edits) if self.copies(&c).len() > 1 => self.unloop(&c, left, &edits),
            Ok(edits) => self.reuse(&c, &edits),
        }
        let lines = mem::replace(&mut self.lines, was);
        if lines == self.lines {
            if self.note.is_empty() {
                self.note = format!("{} cannot be trimmed here, edit the script to trim it", c.name());
            }
            return;
        }
        let off = long - left;
        let span = match head {
            true => (c.start.max(0.), c.start + off),
            false => (c.end - off, c.end),
        };
        let gone = Clip {
            start: span.0,
            end: span.1,
            ..c.clone()
        };
        let own = kin(&self.tl.clips, c.z);
        let Some(mut holes) = self.holes(&[gone], &own) else { return };
        if head && c.start < 0. {
            holes.push((vec![c.z], 0., c.start));
        }
        let home = if head { c.start.max(0.) } else { c.start + left };
        self.draw_in(lines, HashSet::new(), &holes, Some((c.z, left, home)), cx);
    }

    fn leaves(&self, c: &Clip, head: bool, left: f64) -> Result<Vec<(&'static str, String)>, String> {
        let (a, b) = (c.src_in, c.src_in + (c.end - c.start) * c.speed);
        let held = c.total > 0. && b > c.total + 1e-3;
        match c.kind {
            Kind::Group => Err(format!("{} is a merged group: trim the clips inside it", c.name())),
            Kind::Video | Kind::Sound if held && head => Err(format!(
                "{} holds its last frame with .for( ), edit the script to trim its start",
                c.name()
            )),
            Kind::Video | Kind::Sound if !held => {
                let (a, b) = match head != c.reverse {
                    true => (b - left * c.speed, b),
                    false => (a, a + left * c.speed),
                };
                Ok(vec![("trim", format!("{}, {}", short(a), short(b))), ("for", String::new())])
            }
            _ => Ok(vec![("for", short(left))]),
        }
    }

    fn reuse(&mut self, c: &Clip, edits: &[(&str, String)]) {
        let text = self.lines.join("\n");
        let code = tune::blank(&text);
        if let Some((maker, calls)) = self.made(c, &text, &code).filter(|_| c.into == 0) {
            let ways = self.ways(&code, maker);
            match self.route(c, &text, calls, &ways, "trim") {
                Err(why) => return self.note = why,
                Ok(path) if ways.len() > 1 && !joint(&ways, &path) => {
                    let used = path.iter().rfind(|s| s.own).unwrap_or(&path[0]);
                    let (from, to) = (used.calls[0].0, end(&used.calls));
                    let mut item = text[from..to].to_string();
                    edits.iter().for_each(|(op, new)| amend(&mut item, op, |_| new.clone()));
                    return self.lines = split(&[&text[..from], &item, &text[to..]].concat());
                }
                Ok(_) => {}
            }
        }
        self.retime(c, "trim", edits);
    }

    fn unloop(&mut self, c: &Clip, left: f64, edits: &[(&str, String)]) {
        let text = self.lines.join("\n");
        let code = blank(&text);
        let Some((item, call, count, nth, after)) = self.repeat(c, &text, &code) else {
            return self.reuse(c, edits);
        };
        let number = |a: &str| a.trim().parse::<f64>().is_ok_and(f64::is_finite);
        let same = |(op, args): &(String, String)| match op.as_str() {
            "at" | "shift" | "volume" | "mute" => true,
            op => EACH.contains(&op) && args.split(',').all(number),
        };
        if !after.iter().all(same) {
            return self.note = format!(
                "{} is looped and then changed as a whole, edit the script to trim one repeat",
                c.name()
            );
        }
        let (mut one, mut rest) = (text[item.start..call.start].to_string(), text[call.end..item.end].to_string());
        let calls = |l: &str| l.trim_start().starts_with('.') || l.trim().is_empty();
        let bare = tune::blank(&one.replace('\n', "\r")).matches('\r').count() == one.matches('\n').count();
        if bare && one.split('\n').skip(1).all(calls) {
            one = one.split('\n').map(str::trim).collect();
        }
        for op in ["shift", "at"] {
            while let Some(arg) = outer(&one, op).map(|r| one[r].to_string()) {
                rest.insert_str(0, &format!(".{op}({arg})"));
                amend(&mut one, op, |_| String::new());
            }
        }
        let mut cut = one.clone();
        edits.iter().for_each(|(op, new)| amend(&mut cut, op, |_| new.clone()));
        let (long, last) = (c.end - c.start, count - nth - 1);
        let turns = |n: usize| if n == 1 { one.clone() } else { format!("{one}.loop({n})") };
        let parts = [
            (nth > 0).then(|| (turns(nth), 0.)),
            Some((cut, nth as f64 * long)),
            (last > 0).then(|| (turns(last), nth as f64 * long + left)),
        ];
        let laid = |(part, at): (String, f64)| {
            if c.video || at == 0. {
                part
            } else {
                format!("{part}.at({})", short(at))
            }
        };
        let parts: Vec<String> = parts.into_iter().flatten().map(laid).collect();
        let holder = if c.video { "cat" } else { "stack" };
        let made = format!("{}{holder}({}){rest}{}", &text[..item.start], parts.join(", "), &text[item.end..]);
        self.lines = split(&made);
    }
}

#[cfg(test)]
mod tests {
    use crate::later::Act;
    use crate::{
        Origami,
        tests::{film, scratch, settle, shown},
    };
    use gpui::{Entity, TestAppContext, VisualTestContext};

    fn open<'a>(cx: &'a mut TestAppContext, name: &str) -> (Entity<Origami>, &'a mut VisualTestContext) {
        let path = scratch(&format!("trim-{name}")).join("edit.js");
        film(
            &path.with_file_name("v.mp4"),
            "testsrc2=s=64x36:r=30:d=8",
            &["-f", "lavfi", "-i", "sine=d=8"],
        );
        film(&path.with_file_name("s.wav"), "sine=d=8", &[]);
        std::fs::write(&path, crate::menu::STARTER).unwrap();
        let (view, cx) = shown(cx, true, |app, cx| app.open(path, cx));
        settle(&view, cx);
        view.update(cx, |o, _| {
            o.prefs.assign("head", "q");
            o.prefs.assign("tail", "w");
        });
        (view, cx)
    }

    fn write(view: &Entity<Origami>, cx: &mut VisualTestContext, src: &str, sel: Option<u32>, t: f64) {
        view.update(cx, |o, _| {
            if o.dirty {
                o.store();
            }
            std::fs::write(&o.script, src).unwrap();
        });
        settle(view, cx);
        settle(view, cx);
        view.update(cx, |o, _| {
            assert_eq!((o.lines.join("\n").as_str(), o.err.as_str()), (src, ""));
            (o.sel, o.unpicked, o.past, o.t) = (sel, false, Default::default(), t);
            o.tracks = Default::default();
            o.many.clear();
            o.note.clear();
        });
    }

    type Seen = (String, String, Vec<(f64, f64)>, f64, usize);

    fn press(view: &Entity<Origami>, cx: &mut VisualTestContext, key: &str) -> Seen {
        cx.simulate_keystrokes(key);
        settle(view, cx);
        settle(view, cx);
        view.update(cx, |o, _| {
            let near = |t: f64| (t * 1e4).round() / 1e4;
            let spans = o.tl.clips.iter().map(|c| (near(c.start), near(c.end))).collect();
            assert_eq!(o.err, "");
            (o.lines.join("\n"), o.note.clone(), spans, near(o.t), o.past.len())
        })
    }

    // q takes a clip away from its start to the playhead and w from the playhead to its end, and what follows on its track
    // moves up, whatever way the script is laid out; it is one undo step, the playhead ends at the cut, and titles and music
    // on other tracks stay
    #[gpui::test]
    fn trims_and_closes(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "layouts");
        let v = "video('v.mp4')";
        let c = "color('#111').for(2)";
        let song = "sound('s.wav')";
        let wait = "text(`wait\n    .what`)";
        let both = |src: &str, q: &[(&str, &str)], w: &[(&str, &str)]| {
            let swap = |swaps: &[(&str, &str)]| swaps.iter().fold(src.to_string(), |s, (a, b)| s.replacen(a, b, 1));
            [(src.to_string(), "q", swap(q)), (src.to_string(), "w", swap(w))]
        };
        let (cut, first, last) = ("trim(0, 4)", "trim(0, 1)", "trim(1, 4)");
        for (all, sel, t, start) in [
            (
                both(
                    &format!("cat(\n  {v}.trim(0, 4),\n  {v}.trim(4, 6),\n)"),
                    &[(cut, last)],
                    &[(cut, first)],
                ),
                None,
                1.,
                0.,
            ),
            (
                both(
                    &format!("cat(\n  {v}.trim(0, 4),\n  {v}.trim(4, 6),\n)"),
                    &[(cut, "trim(0.033333333, 4)")],
                    &[],
                ),
                None,
                1. / 30.,
                0.,
            ),
            (
                both(
                    &format!("stack(\n  {v}.trim(0, 4).at(1),\n  {c}.at(6),\n  text('t').for(9),\n  {song}.at(5),\n)"),
                    &[(cut, last), (".at(6)", ".at(5)")],
                    &[(cut, first), (".at(6)", ".at(3)")],
                ),
                None,
                2.,
                1.,
            ),
            (
                both(
                    &format!("const a = {v}.trim(0, 4)\nstack(a, a.at(4))"),
                    &[("(a, a.at(4))", "(a.trim(1, 4), a.at(3))")],
                    &[("(a, a.at(4))", "(a.trim(0, 1), a.at(1))")],
                ),
                None,
                1.,
                0.,
            ),
            (
                both(
                    &format!("const a = {v}.trim(0, 4)\nstack(\n  a,\n  a.at(4),\n)"),
                    &[("a.at(4)", "a.at(4).trim(1, 4)")],
                    &[("a.at(4)", "a.at(4).trim(0, 1)")],
                ),
                Some(1),
                5.,
                4.,
            ),
            (
                both(&format!("cat({v}.trim(0, 4).speed(2), {c})"), &[(cut, last)], &[(cut, first)]),
                None,
                0.5,
                0.,
            ),
            (
                both(
                    &format!("cat({v}.trim(0, 4).reverse(), {c})"),
                    &[(cut, "trim(0, 3)")],
                    &[(cut, "trim(3, 4)")],
                ),
                None,
                1.,
                0.,
            ),
            (
                both(
                    &format!("cat({v}.for(3).fade(0.5), {c})"),
                    &[(".for(3).fade(0.5)", ".fade(0.5).trim(1, 3)")],
                    &[(".for(3).fade(0.5)", ".fade(0.5).trim(0, 1)")],
                ),
                None,
                1.,
                0.,
            ),
            (
                both(
                    &format!("cat(\n  {v}.trim(0, 4),\n  dissolve(1),\n  {v}.trim(2, 6),\n  {c},\n)"),
                    &[("trim(2, 6)", "trim(4, 6)")],
                    &[("trim(2, 6)", "trim(2, 4)")],
                ),
                Some(1),
                6.,
                4.,
            ),
            (
                both(
                    &format!("cat(\n  {v}.trim(0, 1).loop(4),\n  {c},\n)"),
                    &[(
                        &format!("{v}.trim(0, 1).loop(4)"),
                        &format!("cat({v}.trim(0, 1), {v}.trim(0.5, 1), {v}.trim(0, 1).loop(2))"),
                    )],
                    &[(
                        &format!("{v}.trim(0, 1).loop(4)"),
                        &format!("cat({v}.trim(0, 1), {v}.trim(0, 0.5), {v}.trim(0, 1).loop(2))"),
                    )],
                ),
                None,
                1.5,
                1.,
            ),
            (
                both(
                    &format!("stack(\n  {v}\n  .trim(0, 1)\n  .at(1)\n  .loop(2),\n)"),
                    &[(
                        &format!("{v}\n  .trim(0, 1)\n  .at(1)\n  .loop(2)"),
                        &format!("cat({v}.trim(0.5, 1), {v}.trim(0, 1)).at(1)"),
                    )],
                    &[(
                        &format!("{v}\n  .trim(0, 1)\n  .at(1)\n  .loop(2)"),
                        &format!("cat({v}.trim(0, 0.5), {v}.trim(0, 1)).at(1)"),
                    )],
                ),
                None,
                1.5,
                1.,
            ),
            (
                both(
                    &format!("stack(\n  {song}.trim(0, 1).loop(3),\n  {song}.at(3),\n)"),
                    &[
                        (
                            &format!("{song}.trim(0, 1).loop(3)"),
                            &format!("stack({song}.trim(0, 1), {song}.trim(0.5, 1).at(1), {song}.trim(0, 1).at(1.5))"),
                        ),
                        ("at(3)", "at(2.5)"),
                    ],
                    &[
                        (
                            &format!("{song}.trim(0, 1).loop(3)"),
                            &format!("stack({song}.trim(0, 1), {song}.trim(0, 0.5).at(1), {song}.trim(0, 1).at(1.5))"),
                        ),
                        ("at(3)", "at(2.5)"),
                    ],
                ),
                None,
                1.5,
                1.,
            ),
            (
                both(
                    &format!("stack(\n  stack({c}, text('n').for(1)).at(1),\n  text('b').for(2).at(3),\n)"),
                    &[(c, "color('#111').for(1.5)"), ("at(3)", "at(2.5)")],
                    &[(c, "color('#111').for(0.5)"), ("at(3)", "at(1.5)")],
                ),
                None,
                1.5,
                1.,
            ),
            (
                both(
                    &format!("cat(\n  {v}.trim(0, 4).matte(rect(9, 9)),\n  {c},\n)"),
                    &[(cut, last)],
                    &[(cut, first)],
                ),
                None,
                1.,
                0.,
            ),
            (
                both(
                    "stack(text('a').for(4), text('b'))",
                    &[("for(4)", "for(3)")],
                    &[("for(4)", "for(1)")],
                ),
                Some(0),
                1.,
                0.,
            ),
            (
                both(
                    "stack(rect(30, 30).for(4).matte(rect(9, 9)), color('#111').for(1).at(4))",
                    &[("for(4)", "for(3)")],
                    &[("for(4)", "for(1)")],
                ),
                None,
                1.,
                0.,
            ),
            (
                both(
                    "stack(text('TITLE').for(4).matte(text('M')))",
                    &[("for(4)", "for(3)")],
                    &[("for(4)", "for(1)")],
                ),
                None,
                1.,
                0.,
            ),
            (
                both(&format!("{v}.trim(0, 4).matte({v}.trim(2, 6))"), &[(cut, last)], &[(cut, first)]),
                None,
                1.,
                0.,
            ),
            (
                both(
                    &format!("stack(\n  {wait}.for(1).loop(2),\n  text('b').for(1).at(2),\n)"),
                    &[
                        (&format!("{wait}.for(1).loop(2)"), &format!("cat({wait}.for(1), {wait}.for(0.5))")),
                        ("at(2)", "at(1.5)"),
                    ],
                    &[
                        (&format!("{wait}.for(1).loop(2)"), &format!("cat({wait}.for(1), {wait}.for(0.5))")),
                        ("at(2)", "at(1.5)"),
                    ],
                ),
                None,
                1.5,
                1.,
            ),
            (
                both(
                    "stack(\n  text('a') // one\n    .for(1)\n    .loop(2),\n)",
                    &[(
                        "text('a') // one\n    .for(1)\n    .loop(2)",
                        "cat(text('a') // one\n    .for(1)\n    , text('a') // one\n    .for(0.5)\n    )",
                    )],
                    &[(
                        "text('a') // one\n    .for(1)\n    .loop(2)",
                        "cat(text('a') // one\n    .for(1)\n    , text('a') // one\n    .for(0.5)\n    )",
                    )],
                ),
                None,
                1.5,
                1.,
            ),
            (
                both(
                    &format!("stack(\n  {v}.at(-2),\n  {v}.at(6),\n  text('t').for(9),\n)"),
                    &[("at(-2)", "at(0).trim(4, 8)"), ("at(6)", "at(4)")],
                    &[("at(-2)", "at(-2).trim(0, 4)"), ("at(6)", "at(2)")],
                ),
                Some(0),
                2.,
                0.,
            ),
            (
                both(
                    &format!("stack(\n  {song}.at(-2),\n  {song}.at(6),\n  text('t').for(9),\n)"),
                    &[("at(-2)", "at(0).trim(4, 8)"), ("at(6)", "at(4)")],
                    &[("at(-2)", "at(-2).trim(0, 4)"), ("at(6)", "at(2)")],
                ),
                Some(0),
                2.,
                0.,
            ),
            (
                both(
                    &format!("stack(\n  cat({v}.trim(0, 4), {v}.trim(4, 6)).at(-2),\n  text('t').for(9),\n)"),
                    &[(cut, "trim(3, 4).shift(2)"), ("trim(4, 6)", "trim(4, 6).shift(2)")],
                    &[(cut, "trim(0, 3)")],
                ),
                Some(0),
                1.,
                0.,
            ),
            (
                both(
                    "stack(\n  text('a').for(1).loop(3).scale(0.5),\n  text('b').for(1).at(3),\n)",
                    &[
                        (
                            "text('a').for(1).loop(3)",
                            "cat(text('a').for(1), text('a').for(0.5), text('a').for(1))",
                        ),
                        ("at(3)", "at(2.5)"),
                    ],
                    &[
                        (
                            "text('a').for(1).loop(3)",
                            "cat(text('a').for(1), text('a').for(0.5), text('a').for(1))",
                        ),
                        ("at(3)", "at(2.5)"),
                    ],
                ),
                None,
                1.5,
                1.,
            ),
        ] {
            for (src, key, want) in all {
                write(&view, cx, &src, sel, t);
                let was = view.update(cx, |o, _| o.tl.clips.len());
                let (text, note, spans, at, steps) = press(&view, cx, key);
                let none = want == src;
                assert_eq!((text.as_str(), note.is_empty()), (want.as_str(), !none), "{key} {src} {note}");
                let last = spans.iter().fold(0f64, |e, s| e.max(s.1)) - 1. / 30.;
                let home = if key == "q" { start } else { t.min(last) };
                assert_eq!((steps, spans.len()), (!none as usize, was), "{key} {src}");
                assert!((at - home).abs() < 1e-3, "{key} {src} {at}");
                assert_eq!(view.update(cx, |o, _| o.sel), sel);
                if !none {
                    assert_eq!(press(&view, cx, "cmd-z").0, src);
                }
            }
        }
    }

    // the video plays as before with only the frames taken away missing, none shown twice, also from a clip that starts
    // between two frames, a faster one, a reversed one and a repeat of a loop, also one coloured and moved as
    // a whole, and from a clip that starts before the video does; w ends the clip on the playhead's frame, so a
    // clip after it that began between two frames then begins on one, with its own first frame
    #[gpui::test]
    fn keeps_every_other_frame(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "frames");
        let v = "video('v.mp4')";
        let after = "video('v.mp4').trim(5, 5.3)";
        let each = super::EACH.map(|op| match op {
            "scale" | "opacity" => format!(".{op}(0.5)"),
            "pos" => ".pos(0.3, 0.4)".into(),
            "exposure" => ".exposure(1)".into(),
            _ => format!(".{op}(30)"),
        });
        let each = each.concat();
        for (src, k, start, stop) in [
            (format!("cat({v}.trim(0, 2), {after})"), 32, 0, 60),
            (format!("cat({v}.trim(3, 4.067), {v}.trim(0, 2), {after})"), 50, 33, 93),
            (format!("cat({v}.trim(3, 4.066), {v}.trim(0.5, 2.5), {after})"), 55, 32, 92),
            (format!("cat({v}.trim(0, 4).speed(2), {after})"), 23, 0, 60),
            (format!("cat({v}.trim(0, 2).reverse(), {after})"), 41, 0, 60),
            (format!("cat({v}.trim(1, 2).loop(3), {after})"), 41, 30, 60),
            (format!("stack({v}.trim(0, 4).at(-2), {after}.at(2))"), 40, 0, 60),
            (format!("cat({v}.trim(1, 2).loop(3){each}, {after})"), 41, 30, 60),
        ] {
            let film = |cx: &mut VisualTestContext| {
                let (tl, script) = view.update(cx, |o, _| (o.tl.clone(), o.script.clone()));
                assert!(script.exists());
                let mut pv = origami_engine::Preview::default();
                (pv.wait, pv.once) = (true, true);
                let n = (tl.duration * 30. - 1e-3).ceil() as usize;
                (0..n).map(|i| pv.frame(&tl, i as f64 / 30., (64, 36)).to_vec()).collect::<Vec<_>>()
            };
            write(&view, cx, &src, None, 0.);
            let whole = film(cx);
            for (key, lost) in [("q", start..k), ("w", k..stop)] {
                write(&view, cx, &src, (start > 0).then_some(1), k as f64 / 30.);
                let mut want = whole.clone();
                press(&view, cx, key);
                want.drain(lost);
                let got = film(cx);
                if key == "w" && start == 33 {
                    let next = view.update(cx, |o, _| o.tl.clips[2].start * 30.);
                    assert!((next - k as f64).abs() < 1e-3 && want.len() == got.len(), "{next}");
                    want.truncate(k);
                    assert!(got[..k] == want[..]);
                    continue;
                }
                let odd: Vec<usize> = (0..want.len().min(got.len())).filter(|i| want[*i] != got[*i]).collect();
                let text = view.update(cx, |o, _| o.lines.join("\n") + &o.note);
                assert!(
                    odd.is_empty() && want.len() == got.len(),
                    "{key} {src}\n{text}\n{odd:?} {} {}",
                    want.len(),
                    got.len()
                );
            }
        }
    }

    // on the first frame of a clip, at its end and on the last frame of the project nothing is written or said, however often
    // the key comes; what cannot be trimmed stays as it was with the reason in the status bar
    #[gpui::test]
    fn edges_and_refusals_change_nothing(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "edges");
        let v = "video('v.mp4')";
        let pair = format!("cat(\n  {v}.trim(0, 2),\n  {v}.trim(4, 6),\n)");
        for (src, sel, t, keys, why) in [
            (pair.clone(), None, 0., "q w q", ""),
            (pair.clone(), None, 2., "q w w", ""),
            (pair.clone(), Some(0), 2., "q w", ""),
            (pair.clone(), None, 119. / 30., "w w q", ""),
            (pair.clone(), None, 59. / 30., "q", "shorter than 0.04 seconds"),
            (
                format!("cat(\n  {v}.trim(0, 4),\n  dissolve(1),\n  text('b').for(4),\n)"),
                Some(0),
                4.2,
                "w",
                "put the playhead inside the clip to trim it",
            ),
            (
                format!("cat(\n  {v}.trim(0, 4),\n  dissolve(1),\n  {v}.trim(2, 6),\n)"),
                Some(0),
                0.3,
                "w",
                "a dissolve uses that part of v",
            ),
            (format!("stack({v}.at(-2), text('t').for(9))"), Some(0), 0., "q w", ""),
            (format!("cat({v}.for(9), text('a').for(1))"), None, 1., "q", "holds its last frame"),
            (
                "stack(text('a').for(1).loop(3).scale(0.5).opacity(t => t))".into(),
                None,
                1.5,
                "q",
                "looped and then changed as a whole",
            ),
            (
                "stack(text('a').for(1).loop(3).fade(0.2))".into(),
                None,
                1.5,
                "q",
                "looped and then changed as a whole",
            ),
            (
                format!("cat({v}.trim(0, 1).loop(3).for(2.5), text('a').for(1))"),
                None,
                1.5,
                "w",
                "looped and then changed as a whole",
            ),
            (
                format!("stack(...[0, 1, 2].map((i) => {v}.trim(i, i + 1).at(i)))"),
                None,
                1.5,
                "q",
                "one of 3 clips",
            ),
        ] {
            write(&view, cx, &src, sel, t);
            let (text, note, _, at, steps) = press(&view, cx, keys);
            assert_eq!((text, steps), (src, 0), "{note}");
            assert!((at - t).abs() < 1e-3, "{at}");
            assert!(note.contains(why) && note.is_empty() == why.is_empty(), "{note}");
        }
    }

    // q and w do nothing until they are chosen in Settings, where the two can swap keys or take the one of split; a key pressed again before the first press is done takes nothing more; a script
    // changed meanwhile is left alone, and moving the playhead before the trim is read keeps it there; in the
    // vim mode w still goes to the next cut, and pressed while the video plays it plays on from the cut
    #[gpui::test]
    fn keys_move_and_vim_keeps_w(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "keys");
        let src = "cat(\n  color('#111').for(4),\n  color('#222').for(2),\n)";
        write(&view, cx, src, None, 1.);
        view.update(cx, |o, _| o.prefs = Default::default());
        for keys in ["q", "w", "q w shift-q shift-w"] {
            let (text, note, _, at, steps) = press(&view, cx, keys);
            assert_eq!((text.as_str(), note.as_str(), at, steps), (src, "", 1., 0), "{keys}");
        }
        for (head, tail) in [("s", "q"), ("w", "s"), ("q", "w")] {
            view.update(cx, |o, _| {
                o.prefs.assign("head", head);
                o.prefs.assign("tail", tail);
            });
            for (key, want) in [(head, "for(3)"), (tail, "for(1)")] {
                write(&view, cx, src, None, 1.);
                assert_eq!(press(&view, cx, key).0, src.replace("for(4)", want), "{key} {head} {tail}");
            }
        }
        write(&view, cx, src, None, 1.);
        view.update(cx, |o, _| o.prefs.assign("head", "x"));
        assert_eq!(press(&view, cx, "q").0, src);
        let (text, _, _, at, steps) = press(&view, cx, "x x x");
        assert_eq!((text, at, steps), (src.replace("for(4)", "for(3)"), 0., 1));
        write(&view, cx, src, None, 1.);
        view.update(cx, |o, cx| {
            o.trim(true, cx);
            o.lines.push("// mine".into());
        });
        settle(&view, cx);
        let (lines, note) = view.update(cx, |o, _| (o.lines.join("\n"), o.note.clone()));
        assert_eq!(lines, format!("{src}\n// mine"));
        assert_eq!(note, "the script changed meanwhile, so nothing was trimmed");
        write(&view, cx, src, None, 1.);
        view.update(cx, |o, _| {
            o.home = Some(0.);
            o.seek(3.);
            o.change(|o| o.lines.push("// mine".into()));
        });
        settle(&view, cx);
        assert_eq!(view.update(cx, |o, _| o.t), 3.);
        write(&view, cx, src, None, 1.);
        view.update(cx, |o, _| (o.mouse, o.prefs.vim) = (false, true));
        let (text, _, _, at, _) = press(&view, cx, "w");
        assert_eq!((text.as_str(), at), (src, 4.));
        view.update(cx, |o, _| {
            (o.mouse, o.t) = (true, 1.);
            o.play();
        });
        let (text, ..) = press(&view, cx, "w");
        assert_eq!(text, src.replace("for(4)", "for(1)"));
        assert!(view.update(cx, |o, _| o.player.take().is_some()));
    }

    // a clip whose code was typed over and not saved is left as typed by s, after i in Vim mode too, and both trims, also when the
    // change is in a name it uses; typing elsewhere does not stop them, and they cut where the playhead was when pressed
    #[gpui::test]
    fn unsaved_typing_is_never_written_over(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "unsaved");
        let src = "const n = 4\ncat(\n  video('v.mp4').trim(0, n),\n  text('b').for(2),\n  text('c').for(1),\n)";
        let mut typed = |key: &str, sel: u32, t: f64, old: &str, new: &str| {
            write(&view, cx, src, Some(sel), t);
            let text = src.replacen(old, new, 1);
            view.update(cx, |o, _| o.draft(|o| o.lines = text.split('\n').map(String::from).collect()));
            let (now, note, _, at, _) = press(&view, cx, key);
            (now == text, now, note, at)
        };
        for key in ["s", "q", "w"] {
            for (sel, t, old, new) in [
                (0, 1., "trim(0, n)", "trim(2, 6)"),
                (0, 1., "trim(0, n)", "trim(0, 3)"),
                (0, 1., "trim(0, n)", "trim(0, 8).speed(2)"),
                (0, 1., "trim(0, n)", "trim(0, n).reverse()"),
                (0, 1., "trim(0, n)", "trim(0, n).loop(2)"),
                (0, 1., "n = 4", "n = 3"),
                (1, 5., "'b'", "'typed'"),
                (1, 5., "for(2)", "for(3)"),
            ] {
                let (kept, _, note, at) = typed(key, sel, t, old, new);
                assert!(kept && at == t, "{key} {new}");
                assert_eq!(note, "save the script first: this clip has unsaved changes", "{key} {new}");
            }
            for (old, new) in [
                ("'b'", "'typed'"),
                ("'c').for(1)", "'typed').for(3)"),
                ("\n)", "\n) // typed"),
                ("  text('c').for(1),\n)", "  text('c').for(1),\n)\n// typed"),
            ] {
                let (kept, now, note, _) = typed(key, 0, 1., old, new);
                assert!(!kept && now.contains("typed") && note.is_empty(), "{key} {new} {note} {now}");
            }
            for new in ["cat(\n  text('new').for(1),", "cat(\n  // new"] {
                let (kept, _, note, _) = typed(key, 0, 1., "cat(", new);
                assert!(
                    kept && note.starts_with("the code has unsaved lines added or removed"),
                    "{key} {new} {note}"
                );
            }
            let (kept, _, note, _) = typed(key, 0, 1., "\n)", "\n");
            assert!(kept && note.starts_with("nothing changed, the script would stop"), "{key} {note}");
        }
        for (act, want) in [
            (Act::Split, ".trim(0.000, 1.000)"),
            (Act::Trim(true), "trim(1, "),
            (Act::Trim(false), "trim(0, 1)"),
        ] {
            write(&view, cx, src, Some(0), 1.);
            view.update(cx, |o, cx| {
                o.draft(|o| o.lines[4] = "  text('typed').for(1),".into());
                o.act(act, cx);
                o.seek(3.);
            });
            settle(&view, cx);
            settle(&view, cx);
            let now = view.update(cx, |o, _| o.lines.join(""));
            assert!(now.contains(want) && now.contains("typed"), "{now}");
        }
        write(&view, cx, src, Some(0), 1.);
        view.update(cx, |o, _| {
            (o.mouse, o.prefs.vim) = (false, true);
            o.draft(|o| o.lines[2] = "  video('v.mp4').trim(2, 6),".into());
        });
        let (now, note, ..) = press(&view, cx, "s i s");
        assert_eq!(
            (now, note.as_str()),
            (src.replace("0, n", "2, 6"), "save the script first: this clip has unsaved changes")
        );
    }

    fn behind(cx: &mut TestAppContext, act: &str, want: &str) {
        let (view, cx) = open(cx, &format!("asked-{act}"));
        let src = "stack(\n  color('#111').for(4),\n  text('b').for(1),\n  color('#222').for(9),\n)";
        for pick in ["Cancel", "Save", "Discard"] {
            view.update(cx, |o, _| o.dirty = false);
            write(&view, cx, src, Some(0), 1.);
            view.update_in(cx, |o, window, cx| {
                o.prefs.snap = false;
                o.draft(|o| o.lines[2] = "  text('typed').for(1),".into());
                match act {
                    "split" => o.act(Act::Split, cx),
                    "edge" => {
                        let c = o.tl.clips[0].clone();
                        let x = |o: &Origami, t: f64| gpui::px(o.lead() + (t / o.per_px(window)) as f32);
                        o.grab(&c, x(o, 4.), window);
                        o.vouch(cx);
                        o.drag_to(x(o, 5.), window);
                        o.release();
                    }
                    "rate" => o.park(Act::Frame("fps", 0)),
                    _ => o.act(Act::Trim(act == "start"), cx),
                }
                o.unsaved("Save them?", window, cx, |o, _, _| o.note = "went on".into());
                cx.notify();
            });
            cx.run_until_parked();
            assert!(cx.has_pending_prompt(), "{act}");
            let (lines, dirty) = view.read_with(cx, |o, _| (o.lines.join("\n"), o.dirty));
            assert!(dirty && lines == src.replace("'b'", "'typed'"), "{act}: {lines}");
            let left = std::fs::read_to_string(view.read_with(cx, |o, _| o.script.clone())).unwrap();
            assert_eq!(left.trim_end(), src, "{act}");
            cx.simulate_prompt_answer(pick);
            for _ in 0..10 {
                cx.executor().advance_clock(std::time::Duration::from_millis(20));
                cx.run_until_parked();
            }
            let left = std::fs::read_to_string(view.read_with(cx, |o, _| o.script.clone())).unwrap();
            match pick {
                "Discard" => assert_eq!(left.trim_end(), src, "{act}"),
                _ => assert!(left.contains(want) && left.contains("typed"), "{act} {pick}: {left}"),
            }
            let (note, waits) = view.update(cx, |o, _| {
                o.later.clear();
                (o.note.clone(), o.queued())
            });
            assert!(!waits && (pick == "Cancel") == (note != "went on"), "{act} {pick}: {note}");
        }
    }

    // while closing asks about unsaved typing a split saves nothing; cancel lets it go on, save writes it with the typing, and
    // discard leaves the file as it was
    #[gpui::test]
    fn splits_wait_for_the_question(cx: &mut TestAppContext) {
        behind(cx, "split", "for(3)");
    }

    // a trim from the start to the playhead waits for the question about unsaved typing like a split
    #[gpui::test]
    fn start_trims_wait_for_the_question(cx: &mut TestAppContext) {
        behind(cx, "start", "for(3)");
    }

    // a trim from the playhead to the end waits for the question about unsaved typing like a split
    #[gpui::test]
    fn end_trims_wait_for_the_question(cx: &mut TestAppContext) {
        behind(cx, "end", "'#111').for(1");
    }

    // a dragged edge waits for the question about unsaved typing like a split
    #[gpui::test]
    fn edges_wait_for_the_question(cx: &mut TestAppContext) {
        behind(cx, "edge", "for(5");
    }

    // a change that was already waiting when the question about unsaved typing opened stays waiting until it is answered
    #[gpui::test]
    fn waiting_changes_wait_for_the_question(cx: &mut TestAppContext) {
        behind(cx, "rate", "fps: 24");
    }

    // a cut waiting for unsaved code to be read stays on the clip it was aimed at: another clip picked, or none, or a save in that
    // moment does not move it, and when the code changed, the clips traded places or another project was opened nothing is cut
    #[gpui::test]
    fn a_waiting_cut_keeps_its_clip(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "aimed");
        let src = "stack(\n  color('#111').for(4),\n  color('#222').for(4),\n  text('c').for(1),\n)";
        let other = scratch("trim-aimed-other").join("edit.js");
        let theirs = src.replace("'c'", "'typed'");
        for (act, want) in [(None, "for(3)"), (Some(true), "for(3)"), (Some(false), "for(1)")] {
            let does = |what: &str, first: u32, cx: &mut VisualTestContext| {
                write(&view, cx, src, None, 1.);
                std::fs::write(&other, &theirs).unwrap();
                view.update(cx, |o, cx| {
                    o.pick(first);
                    o.lent = false;
                    o.draft(|o| o.lines[3] = "  text('typed').for(1),".into());
                    o.act(act.map_or(Act::Split, Act::Trim), cx);
                    o.t = 2.;
                    match what {
                        "pick" => o.pick(1 - first),
                        "escape" => o.unpick(),
                        "save" => o.store(),
                        "save and pick" => {
                            o.store();
                            o.pick(1 - first);
                        }
                        "type" => o.draft(|o| o.lines[3] = "  text('more').for(1),".into()),
                        _ => o.open(other.clone(), cx),
                    }
                });
                (0..4).for_each(|_| settle(&view, cx));
                view.update(cx, |o, _| (o.lines.clone(), o.note.clone(), o.sel, o.script.clone()))
            };
            for first in [0, 1] {
                for what in ["pick", "escape", "save", "save and pick"] {
                    let (lines, note, sel, _) = does(what, first, cx);
                    let (cut, kept) = if first == 0 { ("#111", "#222") } else { ("#222", "#111") };
                    let on = |ink: &str| lines.iter().filter(|l| l.contains(ink)).cloned().collect::<Vec<_>>().join("");
                    assert!(on(cut).contains(want), "{act:?} {first} {what}: {lines:?} {note}");
                    assert_eq!(on(kept), format!("  color('{kept}').for(4),"), "{act:?} {first} {what}");
                    assert!(lines.join("").contains("typed") && note.is_empty(), "{act:?} {first} {what} {note}");
                    assert_eq!(sel.is_none(), what == "escape", "{act:?} {first} {what}");
                }
            }
            let (lines, note, ..) = does("type", 0, cx);
            assert_eq!(lines.join("\n"), src.replace("'c'", "'more'"), "{act:?}");
            assert!(note.starts_with("the script changed meanwhile, so nothing was"), "{note}");
            let home = view.update(cx, |o, _| o.script.clone());
            let (lines, note, _, script) = does("open", 0, cx);
            assert_eq!((lines.join("\n"), &script), (theirs.clone(), &other), "{act:?}");
            assert!(note.starts_with("the script changed meanwhile, so nothing was"), "{note}");
            assert_eq!(std::fs::read_to_string(&other).unwrap(), theirs);
            view.update(cx, |o, cx| o.open(home, cx));
            settle(&view, cx);
            write(&view, cx, src, None, 1.);
            view.update(cx, |o, cx| {
                let c = o.tl.clips[0].clone();
                o.draft(|o| o.lines[1] = "  color('#111').for(9),".into());
                o.act(Act::Cut(act, c.into(), 1.), cx);
                assert_eq!(o.lines[1], "  color('#111').for(9),");
                assert!(o.note.starts_with("the script changed meanwhile"), "{}", o.note);
            });
            let swapped = src.replace("#111", "#333").replace("#222", "#111").replace("#333", "#222");
            let c = view.update(cx, |o, _| o.tl.clips[0].clone());
            write(&view, cx, &swapped, None, 1.);
            view.update(cx, |o, cx| {
                o.act(Act::Cut(act, c.into(), 1.), cx);
                assert_eq!(o.lines.join("\n"), swapped, "{act:?}");
                assert!(o.note.starts_with("the script changed meanwhile"), "{}", o.note);
            });
        }
    }
}
