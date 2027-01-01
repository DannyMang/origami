use crate::{
    Origami,
    edit::pasted,
    merge::merge,
    pulse,
    shelf::diff,
    tune::blank,
    view::{BLUE, INK, TEXT},
};
use gpui::{Bounds, Context, Keystroke, PathBuilder, Pixels, Point, Window, point, px, rgb, rgba};
use origami_engine::{footprint, glyphs, place};
use origami_lang::{Kind, Timeline};
use std::{ops::Range, sync::Arc};

pub struct Words {
    z: u32,
    row: usize,
    span: Range<usize>,
    quote: char,
    base: Vec<String>,
    pub now: Vec<char>,
    pub at: usize,
    pub all: bool,
    pub typed: bool,
    pub stays: bool,
    new: Option<[Vec<String>; 2]>,
    busy: bool,
    was: Arc<Timeline>,
}

impl Words {
    fn line(&self) -> String {
        let (line, said) = (&self.base[self.row], escaped(&self.now.iter().collect::<String>(), self.quote));
        format!("{}{said}{}", &line[..self.span.start], &line[self.span.end..])
    }

    fn row(&self, lines: &[String]) -> Option<usize> {
        diff(&self.base, lines).into_iter().find(|p| p.0 == Some(self.row))?.1
    }

    pub fn grow(&mut self, f: impl FnOnce(&mut Vec<String>)) {
        let (mut base, head) = (self.base.clone(), &self.base[self.row][..self.span.end]);
        f(&mut base);
        let nth = self.base[..self.row].iter().filter(|l| l.starts_with(head)).count();
        let row = (0..base.len()).filter(|i| base[*i].starts_with(head)).nth(nth);
        if let Some(row) = row {
            (self.row, self.base) = (row, base);
        }
    }
}

fn quoted(line: &str, from: usize, said: &str) -> Option<(Range<usize>, char)> {
    let code = blank(&line[from..]);
    let skip =
        |i: usize| code.as_bytes().get(i - from) == Some(&b' ') || line[..i].ends_with(|c: char| c.is_alphanumeric() || "_$.".contains(c));
    let calls = line.match_indices("text(").chain(line.match_indices("caption("));
    calls.filter(|(i, _)| *i >= from && !skip(*i)).find_map(|(i, call)| {
        let rest = &line[i + call.len()..];
        let open = line.len() - rest.trim_start().len();
        let quote = line[open..].chars().next().filter(|c| "\"'`".contains(*c))?;
        let (mut out, mut chars) = (String::new(), line[open + 1..].char_indices());
        let end = loop {
            match chars.next()? {
                (i, c) if c == quote => break open + 1 + i,
                (_, '$') if quote == '`' => return None,
                (_, '\\') => out.push(match chars.next()?.1 {
                    'n' => '\n',
                    c if c.is_alphanumeric() => return None,
                    c => c,
                }),
                (_, c) => out.push(c),
            }
        };
        (out == said && line[end + 1..].trim_start().starts_with([',', ')'])).then_some((open + 1..end, quote))
    })
}

pub fn escaped(said: &str, quote: char) -> String {
    let safe = |c: char| match c {
        '\n' => "\\n".into(),
        '\\' => "\\\\".into(),
        '$' if quote == '`' => "\\$".into(),
        c if c == quote => format!("\\{c}"),
        c => c.to_string(),
    };
    said.chars().map(safe).collect()
}

pub fn mark(bar: [(f64, f64); 4], all: bool, sheet: Bounds<Pixels>, window: &mut Window) {
    let at = bar.map(|(x, y)| sheet.origin + point(sheet.size.width * x as f32, sheet.size.height * y as f32));
    let (mut fill, mut rim) = (PathBuilder::fill(), PathBuilder::stroke(px(1.)));
    fill.add_polygon(&at, true);
    rim.add_polygon(&at, true);
    if let (Ok(fill), Ok(rim)) = (fill.build(), rim.build()) {
        window.paint_path(fill, if all { rgba(BLUE << 8 | 0x66) } else { rgb(TEXT) });
        window.paint_path(rim, rgb(if all { BLUE } else { INK }));
    }
}

impl Origami {
    pub fn retype(&mut self, at: Point<Pixels>) -> bool {
        let Some(c) = self.hit(at).filter(|c| c.kind == Kind::Text) else {
            return false;
        };
        let twins = self.tl.clips.iter().filter(|o| o.home == c.home && o.kind == Kind::Text).count();
        if twins > 1 {
            self.note = format!("line {} makes {twins} texts, edit the script to change their words", c.home);
        } else {
            self.spell(c.z, ((c.home as usize).saturating_sub(1), 0), &c.src, false);
        }
        true
    }

    pub fn spell(&mut self, z: u32, (row, from): (usize, usize), said: &str, new: bool) {
        let Some((span, quote)) = self.lines.get(row).and_then(|l| quoted(l, from, said)) else {
            return self.note = match self.dirty {
                true => "the code has unsaved changes: save them first, then change the words here".into(),
                false => format!(
                    "the words on line {} are not written out in quotes there, edit the script to change them",
                    row + 1
                ),
            };
        };
        self.player = None;
        if !new {
            self.single(z);
        }
        self.words = Some(Words {
            z,
            row,
            quote,
            base: self.lines.clone(),
            span,
            now: said.chars().collect(),
            at: said.chars().count(),
            all: true,
            typed: false,
            stays: false,
            new: new.then(|| [self.past.last().cloned().unwrap_or_default(), self.lines.clone()]),
            busy: false,
            was: self.tl.clone(),
        });
        self.note = "type the words \u{b7} enter or esc saves \u{b7} shift+enter starts a line".into();
    }

    fn inked(&self) -> Option<(usize, String)> {
        let w = self.words.as_ref()?;
        Some((w.row(&self.lines)?, w.line()))
    }

    pub fn follow(&mut self, old: &[String]) {
        let rows = diff(old, &self.lines);
        let to = |row: usize| rows.iter().find(|r| r.0 == Some(row)).and_then(|r| r.1);
        let carets = [&mut self.cursor, &mut self.anchor].into_iter().flatten().map(|at| &mut at.0);
        for row in carets {
            *row = to(*row).unwrap_or(*row);
        }
    }

    pub fn sketch(&mut self, cx: &mut Context<Self>) {
        let Some((row, line)) = self.inked().filter(|_| self.words.as_ref().is_some_and(|w| !w.busy)) else {
            return;
        };
        let (script, mut lines) = (self.script.clone(), self.lines.clone());
        lines[row] = line;
        let now = self.words.as_mut().map(|w| {
            w.busy = true;
            w.now.clone()
        });
        let text = lines.join("\n");
        let draft = async move { origami_lang::peek(&script, &text, footprint) };
        Self::job(cx, draft, move |this, tl, cx| {
            let Some(w) = this.words.as_mut() else { return };
            let late = Some(&w.now) != now.as_ref();
            w.busy = false;
            if let Ok(tl) = tl {
                let landed = this.landed(&lines, &tl);
                (this.tl, this.rev) = (Arc::new(tl), this.rev + 1);
                if let (Some(z), Some(w)) = (landed, &mut this.words) {
                    w.z = z;
                    (this.sel, this.unpicked, this.whole) = (landed, false, false);
                }
                this.refresh(cx);
            }
            if late {
                this.sketch(cx);
            }
            cx.notify();
        });
    }

    pub fn redraft(&mut self, landed: Option<u32>, cx: &mut Context<Self>) {
        if let Some(w) = self.words.as_mut() {
            if let Some(row) = w.row(&self.lines) {
                let on = |tl: &Timeline, row: usize| -> Vec<u32> {
                    let made = tl.clips.iter().filter(|c| c.home as usize == row + 1 && c.kind == Kind::Text);
                    made.map(|c| c.z).collect()
                };
                let (then, now) = (on(&w.was, w.row), on(&self.tl, row));
                let nth = then.iter().position(|z| *z == w.z);
                let guess = nth.and_then(|i| now.get(i)).or(now.last()).filter(|_| self.laid.is_none());
                if let Some(z) = landed.or(guess.copied()) {
                    self.sel = self.sel.map(|s| if s == w.z { z } else { s });
                    w.z = z;
                }
                (w.row, w.base) = (row, self.lines.clone());
            }
            w.was = self.tl.clone();
            self.sketch(cx);
        }
    }

    pub fn strike(&mut self, key: &Keystroke, cx: &mut Context<Self>) {
        let (cmd, name) = (key.modifiers.platform || key.modifiers.control, key.key.as_str());
        let typed = key.key_char.clone().unwrap_or(key.key.clone());
        let put: String = match name {
            "escape" if self.words.as_ref().is_some_and(|w| w.new.is_some() && !w.typed) => return self.scrap(),
            "escape" => return self.seal(false),
            "enter" if !key.modifiers.shift => return self.seal(true),
            "s" if cmd => return self.seal(true),
            "v" if cmd => {
                let text = pasted(cx);
                text.chars().filter(|c| *c == '\n' || !c.is_control()).collect()
            }
            "enter" => "\n".into(),
            "space" => " ".into(),
            _ if !cmd && typed.chars().count() == 1 && !typed.contains(char::is_control) => typed,
            _ => String::new(),
        };
        let Some(w) = self.words.as_mut() else { return };
        let (n, wipe) = (w.now.len(), !put.is_empty() || matches!(name, "backspace" | "delete"));
        w.typed |= wipe;
        match name {
            _ if w.all && wipe => (w.at, w.now) = (0, vec![]),
            "backspace" if w.at > 0 => {
                w.at -= 1;
                w.now.remove(w.at);
            }
            "delete" if w.at < n => drop(w.now.remove(w.at)),
            "left" if !cmd && !w.all => w.at = w.at.saturating_sub(1),
            "left" | "up" | "home" => w.at = 0,
            "right" if !cmd && !w.all => w.at = (w.at + 1).min(n),
            "right" | "down" | "end" => w.at = n,
            _ => {}
        }
        w.all = cmd && name == "a" && n > 0;
        w.now.splice(w.at..w.at, put.chars());
        w.at += put.chars().count();
        let (z, said): (u32, String) = (w.z, w.now.iter().collect());
        if let Some(c) = Arc::make_mut(&mut self.tl)
            .clips
            .iter_mut()
            .find(|c| c.z == z && c.kind == Kind::Text)
        {
            c.src = said;
        }
        self.rev += 1;
        self.note.clear();
        self.refresh(cx);
        self.sketch(cx);
    }

    pub fn seal(&mut self, stay: bool) {
        self.enact();
        let Some(w) = self.words.take() else { return };
        if w.now.is_empty() {
            self.words = Some(w);
            return match stay {
                true => self.note = "a text needs words: type some, or press esc to leave it".into(),
                false => self.scrap(),
            };
        }
        let (line, open) = (w.line(), !self.rifts.is_empty());
        let mut ours = if open { self.origin.clone() } else { self.lines.clone() };
        match w.row(&ours) {
            Some(row) if !open => {
                let steps = self.past.len();
                self.change(|this| this.lines[row] = line);
                if w.new.as_ref().is_some_and(|n| n[1] == ours) && self.past.len() > steps {
                    self.past.pop();
                }
            }
            Some(row) => {
                ours[row] = line;
                self.reconcile(self.agreed.clone(), ours, self.disk());
            }
            None => {
                (self.tl, self.rev) = (w.was, self.rev + 1);
                let mut mine = w.base.clone();
                mine[w.row] = line;
                self.reconcile(w.base, mine, ours);
                return self.note = format!("line {} changed while you typed: choose what to keep, above the code", w.row + 1);
            }
        }
        if w.new.is_none() {
            pulse::beat("text edited on picture");
        }
        self.note.clear();
    }

    fn scrap(&mut self) {
        let Some(w) = self.words.take() else { return };
        (self.tl, self.rev) = (w.was, self.rev + 1);
        self.note.clear();
        if let Some([before, after]) = w.new.filter(|_| !w.stays) {
            self.sel = None;
            match merge(&after, &before, &self.lines) {
                _ if self.lines == after => self.unwind(),
                (lines, rifts) if rifts.is_empty() => self.change(|this| this.lines = lines),
                _ => self.note = format!("line {} changed while you typed, the new text was kept", w.row + 1),
            }
        }
    }

    pub fn caret(&self) -> Option<([(f64, f64); 4], bool)> {
        let w = self.words.as_ref()?;
        let c = self.tl.clips.iter().find(|c| c.z == w.z && c.kind == Kind::Text)?;
        let (size, mut m) = ((self.tl.size.0 as f64, self.tl.size.1 as f64), c.clone());
        m.src = w.now.iter().collect();
        let inked = glyphs(&m, 1., false).0;
        let mut fit = |s: &str, wrap: f64| {
            (m.src, m.wrap) = (s.into(), wrap);
            let (w, h, ..) = place(&m, size, 1.);
            (w, h)
        };
        let said: String = w.now.iter().collect();
        let ((bar, one), (_, two), (pad, _)) = (fit("|", 0.), fit("|\n|", 0.), fit("", 0.));
        let tall = (fit(&format!("|{}", "\n|".repeat(64)), 0.).1 - one) / 64.;
        let edge = if c.background.is_empty() {
            0.
        } else {
            (c.size * c.scale.max() * 0.12).floor()
        };
        let mut heads = vec![(0, 0)];
        for g in inked.iter().filter(|g| g.w > 0) {
            let r = ((g.y as f64 - edge + g.h as f64 / 2.) / tall) as usize;
            if heads.last().is_some_and(|h| r > h.0) {
                heads.push((r, g.i));
            }
        }
        let (above, from) = heads.iter().rev().find(|h| h.1 <= w.at).copied().unwrap_or_default();
        let head: String = w.now[from..w.at].iter().collect();
        let (row, pre) = (above + head.matches('\n').count(), head.rsplit('\n').next().unwrap_or_default());
        let stop = heads.iter().map(|h| h.1).find(|i| *i > w.at).unwrap_or(w.now.len());
        let rest: String = w.now[w.at..stop].iter().take_while(|c| **c != '\n').collect();
        let line = format!("{pre}{rest}");
        let (wide, pen) = (
            fit(if c.wrap > 0. { line.trim_end() } else { &line }, 0.).0,
            fit(&format!("{pre}|"), 0.).0 - bar,
        );
        let ((tw, th), lean) = (
            fit(&said, c.wrap),
            ["left", "", "right"].iter().position(|a| *a == c.align).unwrap_or(1) as f64,
        );
        let (turn, q) = (self.turned(&m), c.scale.at(self.frame(c) as usize) / c.scale.max());
        let thin = 2. * size.0 / f32::from(self.sheet().size.width).max(1.) as f64;
        let (x, y) = (
            pad / 2. + (tw - wide) * lean / 2. + pen,
            (one - (two - one)) / 2. + row as f64 * (two - one),
        );
        let (a, b) = match w.all {
            true => ((0., 0.), (tw, th)),
            false => ((x, y), (x + thin / q.max(1e-6), y + two - one)),
        };
        let spot = |(x, y): (f64, f64)| turn(((x - tw / 2.) * q, (y - th / 2.) * q));
        Some(([a, (b.0, a.1), b, (a.0, b.1)].map(spot), w.all))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::later::Act;
    use gpui::{ClipboardItem, Entity, Modifiers, MouseButton, MouseDownEvent, TestAppContext, VisualTestContext};
    use std::{env, fs};

    // a text's words can be edited on the picture only when the script has them as one plain quoted piece of text,
    // and new words are escaped so they read back the same
    #[test]
    fn finds_plain_words() {
        let at = |line: &'static str, said: &str| quoted(line, 0, said).map(|(r, q)| (&line[r], q));
        assert_eq!(at("let a = text(\"hi\", { size: 24 }).for(2)", "hi"), Some(("hi", '"')));
        assert_eq!(at("  caption( 'it\\'s' ),", "it's"), Some(("it\\'s", '\'')));
        assert_eq!(at("text(`a\\nb`)", "a\nb"), Some(("a\\nb", '`')));
        assert_eq!(at("stack(text(\"a\"), text(\"b\").at(1))", "b"), Some(("b", '"')));
        assert_eq!(at("text(\"see text('x')\")", "see text('x')"), Some(("see text('x')", '"')));
        for (line, said) in [
            ("text(name)", "name"),
            ("text(`a${n}`)", "a1"),
            ("text(`a$`)", "a$"),
            ("text(\"a\" + \"\")", "a"),
            ("text(\"\\u0041\")", "A"),
            ("context(\"a\")", "a"),
            ("title.text(\"a\")", "a"),
            ("captions(\"a.srt\")", "a.srt"),
            ("text(\"a\",", "b"),
            ("text(\"a", "a"),
            ("text(a) // text(\"a\")", "a"),
            ("text(a) /* text('a') */", "a"),
            ("f(\"text('a')\")", "a"),
            ("f(`${b}text('a')`)", "a"),
        ] {
            assert_eq!(at(line, said), None, "{line}");
        }
        assert_eq!(
            quoted("stack(text(\"text\"), text(\"text\").at(1))", 7, "text").map(|p| p.0),
            Some(26..30)
        );
        let said = "say \"hi\" it's `$5`\\ now\nthen";
        assert_eq!(escaped(said, '"'), "say \\\"hi\\\" it's `$5`\\\\ now\\nthen");
        for quote in ['"', '\'', '`'] {
            let line = format!("text({quote}{}{quote})", escaped(said, quote));
            assert_eq!(quoted(&line, 0, said), Some((6..line.len() - 2, quote)), "{line}");
        }
    }

    fn window<'a>(cx: &'a mut TestAppContext, name: &str, src: &str) -> (Entity<Origami>, &'a mut VisualTestContext) {
        let dir = env::temp_dir().join("origami-words-test");
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("two.srt"),
            "1\n00:00:00,000 --> 00:00:02,000\none\n\n2\n00:00:02,000 --> 00:00:04,000\ntwo\n",
        )
        .unwrap();
        let path = dir.join(format!("{name}.js"));
        fs::write(&path, src).unwrap();
        let tl = origami_lang::eval(&path, false, footprint).unwrap();
        let (view, cx) = crate::tests::shown(cx, true, |app, _| {
            (app.script, app.lines, app.tl, app.t) = (path, src.lines().map(String::from).collect(), Arc::new(tl), 1.)
        });
        cx.run_until_parked();
        (view, cx)
    }

    fn click(view: &Entity<Origami>, cx: &mut VisualTestContext, (x, y): (f32, f32), count: usize) {
        let sheet = view.update(cx, |o, _| o.sheet());
        let position = match count {
            0 => point(px(200.), px(10.)),
            _ => sheet.origin + point(sheet.size.width * x, sheet.size.height * y),
        };
        for click_count in 1..=count.max(1) {
            cx.simulate_event(MouseDownEvent {
                button: MouseButton::Left,
                position,
                modifiers: Modifiers::default(),
                click_count,
                first_mouse: false,
            });
            cx.simulate_mouse_up(position, MouseButton::Left, Modifiers::default());
        }
        cx.run_until_parked();
    }

    // one subtitle of a file cannot be deleted, cut or duplicated on its own, and the status line says where to change it; a
    // text beside them on the same line is not taken for a subtitle
    #[gpui::test]
    fn subtitles_say_where_they_are(cx: &mut TestAppContext) {
        let src = "const subs = captions(\"two.srt\")\nstack(\n  color(\"#203040\").for(4),\n  subs.at(0),\n)";
        let (view, cx) = window(cx, "subtitles", src);
        view.update(cx, |o, cx| {
            for (verb, act) in [("remove", Act::Delete), ("cut", Act::Copy(true)), ("duplicate", Act::Twin)] {
                o.sel = Some(1);
                o.act(act, cx);
                let want = format!("reads its subtitles from a file: edit that file to {verb} one, or the script to {verb} them all");
                assert_eq!((o.lines.join("\n").as_str(), o.note.ends_with(&want)), (src, true), "{}", o.note);
            }
        });
        let src = "stack(color(\"#203040\").for(4), captions(\"two.srt\"), text(\"a\").for(1), text(\"b\").for(1))";
        let (view, cx) = window(cx, "subtitles-beside", src);
        view.update(cx, |o, cx| {
            o.sel = Some(3);
            o.act(Act::Delete, cx);
            assert!(!o.note.contains("subtitles"), "{}", o.note);
        });
    }

    // while retyping a text that wraps onto several rows, the caret sits on the row its letter is on: each row
    // starts at the same place further down, and the end of the text is on the last row
    #[gpui::test]
    fn caret_follows_wrapped_rows(cx: &mut TestAppContext) {
        let src = "text('aaaaaaaa bbbbbbbb cccccccc', { size: 60, width: 0.2, align: 'left' }).for(2)";
        let (view, cx) = window(cx, "wrapped", src);
        click(&view, cx, (0.5, 0.5), 2);
        let mut at = |n: usize| {
            view.update(cx, |o, _| {
                let w = o.words.as_mut().unwrap();
                (w.at, w.all) = (n, false);
                o.caret().unwrap().0[0]
            })
        };
        let (a, b, c, end, mid) = (at(0), at(9), at(18), at(26), at(8));
        assert!(a.1 < b.1 && b.1 < c.1 && c.1 == end.1, "{a:?} {b:?} {c:?} {end:?}");
        assert!(
            (a.0 - b.0).abs() < 2. && (b.0 - c.0).abs() < 2. && end.0 > c.0,
            "{a:?} {b:?} {c:?} {end:?}"
        );
        assert!(mid.1 == a.1 && mid.0 > a.0, "{a:?} {mid:?}");
    }

    // double-clicking a text in the preview lets you retype it on the picture: enter, cmd+s, escape or a click away saves,
    // and the change is one undo step
    #[gpui::test]
    fn retypes(cx: &mut TestAppContext) {
        let src = "let name = text('it', { size: 60 }).for(4)\nstack(\n  color(\"#203040\").for(4),\n  name,\n)";
        let (view, cx) = window(cx, "retypes", src);
        let line = |cx: &mut VisualTestContext| view.update(cx, |o, _| (o.lines[0].clone(), o.past.len(), o.words.is_some()));
        let shown = |cx: &mut VisualTestContext| view.update(cx, |o, _| o.tl.clips[1].src.clone());
        let said = |cx: &mut VisualTestContext| view.update(cx, |o, _| o.words.as_ref().map(|w| (w.now.iter().collect::<String>(), w.at)));
        let caret = |cx: &mut VisualTestContext| view.update(cx, |o, _| o.caret().unwrap().0);
        let first = src.lines().next().unwrap().to_string();
        let wrote = |words: &str| first.replace("'it'", &format!("'{words}'"));
        for mouse in [true, false] {
            view.update(cx, |o, _| (o.mouse, o.sel) = (mouse, None));
            click(&view, cx, (0.5, 0.5), 2);
            assert_eq!(said(cx), Some(("it".into(), 2)));
            assert_eq!(
                view.update(cx, |o, _| (o.sel, o.player.is_some(), o.note.starts_with("type the words"))),
                (Some(1), false, true)
            );
            cx.simulate_keystrokes("right");
            let end = caret(cx);
            cx.simulate_keystrokes("space s t x : f");
            cx.run_until_parked();
            assert_eq!((said(cx), shown(cx)), (Some(("it stx:f".into(), 8)), "it stx:f".into()));
            assert_eq!(
                view.update(cx, |o, _| (o.pen, o.player.is_some(), o.full, o.mode == crate::Mode::Normal, o.t)),
                (false, false, false, true, 1.)
            );
            assert_eq!(line(cx), (first.clone(), 0, true));
            assert!(caret(cx)[0].0 > end[0].0 && caret(cx)[0].1 == end[0].1);
            cx.simulate_keystrokes("backspace backspace backspace left left backspace ' cmd-z");
            assert_eq!(said(cx), Some(("it'st".into(), 3)));
            cx.simulate_keystrokes("right right right delete home delete end left");
            assert_eq!(said(cx), Some(("t'st".into(), 3)));
            cx.simulate_keystrokes("enter");
            assert_eq!(line(cx), (wrote("t\\'st"), 1, false));
            assert_eq!(
                view.update(cx, |o, _| fs::read_to_string(&o.script).unwrap()),
                format!("{}\n", src.replace("'it'", "'t\\'st'"))
            );
            cx.run_until_parked();
            assert_eq!(shown(cx), "t'st");
            cx.simulate_keystrokes("cmd-z");
            assert_eq!(line(cx), (first.clone(), 0, false));
            view.update(cx, |o, _| o.tl = Arc::new(origami_lang::eval(&o.script, false, footprint).unwrap()));
        }
        view.update(cx, |o, _| o.mouse = true);

        click(&view, cx, (0.5, 0.5), 2);
        cx.simulate_keystrokes("right !");
        cx.run_until_parked();
        assert_eq!(shown(cx), "it!");
        cx.simulate_keystrokes("escape");
        assert_eq!((line(cx), shown(cx)), ((wrote("it!"), 1, false), "it!".into()));
        assert_eq!(view.update(cx, |o, _| (o.mouse, o.caret().is_none())), (true, true));
        cx.simulate_keystrokes("cmd-z");
        view.update(cx, |o, _| o.tl = Arc::new(origami_lang::eval(&o.script, false, footprint).unwrap()));

        click(&view, cx, (0.5, 0.5), 2);
        cx.simulate_keystrokes("right !");
        click(&view, cx, (0., 0.), 0);
        assert_eq!(line(cx), (wrote("it!"), 1, false));
        cx.simulate_keystrokes("cmd-z");
        view.update(cx, |o, _| o.tl = Arc::new(origami_lang::eval(&o.script, false, footprint).unwrap()));

        click(&view, cx, (0.5, 0.5), 2);
        cx.simulate_keystrokes("right");
        let one = caret(cx);
        cx.simulate_keystrokes("shift-enter");
        cx.run_until_parked();
        let two = caret(cx);
        assert!(two[0].1 > one[0].1 && two[0].0 < one[0].0, "{one:?} {two:?}");
        cx.simulate_keystrokes("b enter");
        assert_eq!(line(cx), (wrote("it\\nb"), 1, false));
        let saved = view.update(cx, |o, _| origami_lang::eval(&o.script, false, footprint).unwrap());
        assert_eq!(saved.clips[1].src, "it\nb");
        cx.simulate_keystrokes("cmd-z");
        view.update(cx, |o, _| o.tl = Arc::new(origami_lang::eval(&o.script, false, footprint).unwrap()));

        click(&view, cx, (0.5, 0.5), 2);
        cx.simulate_keystrokes("right cmd-a");
        let all = view.update(cx, |o, _| o.caret().unwrap());
        assert!(all.1 && all.0[2].0 - all.0[0].0 > 0.01);
        cx.simulate_keystrokes("o");
        assert_eq!(said(cx), Some(("o".into(), 1)));
        cx.simulate_keystrokes("cmd-a backspace");
        cx.run_until_parked();
        assert_eq!((said(cx), shown(cx)), (Some((String::new(), 0)), String::new()));
        assert!(view.update(cx, |o, _| o.image.is_some() && o.caret().is_some()));
        cx.simulate_keystrokes("enter");
        assert_eq!(line(cx), (first.clone(), 0, true));
        assert!(view.update(cx, |o, _| o.note.starts_with("a text needs words")));
        cx.write_to_clipboard(ClipboardItem::new_string("a'b\r\n\u{7}c".into()));
        cx.simulate_keystrokes("cmd-v left cmd-s");
        assert_eq!(line(cx), (wrote("a\\'b\\nc"), 1, false));
        cx.simulate_keystrokes("cmd-z");
        view.update(cx, |o, _| o.tl = Arc::new(origami_lang::eval(&o.script, false, footprint).unwrap()));

        click(&view, cx, (0.5, 0.5), 2);
        cx.simulate_keystrokes("cmd-a delete");
        click(&view, cx, (0., 0.), 0);
        assert_eq!((line(cx), shown(cx)), ((first.clone(), 0, false), "it".into()));
        view.update(cx, |o, _| o.lines[0] = first.replace("'it'", "'other'"));
        click(&view, cx, (0.5, 0.5), 2);
        assert!(!line(cx).2);
        view.update(cx, |o, _| o.lines[0] = first.clone());
        click(&view, cx, (0.5, 0.5), 2);
        cx.simulate_keystrokes("right !");
        view.update(cx, |o, _| o.lines[0] = first.replace("'it'", "'other'"));
        cx.simulate_keystrokes("enter");
        view.update(cx, |o, _| {
            assert_eq!(o.lines[..2], [wrote("it!"), first.replace("'it'", "'other'")]);
            assert_eq!((o.rifts.clone(), o.words.is_some()), (vec![(0, 1, 1)], false));
            assert!(o.note.starts_with("line 1 changed while you typed"), "{}", o.note);
        });
    }

    // a text that cannot be edited safely from the picture is left alone with a note saying why
    #[gpui::test]
    fn refuses(cx: &mut TestAppContext) {
        let quotes = "are not written out in quotes there, edit the script to change them";
        for (name, src, says) in [
            (
                "named",
                "const n = \"v\"\nstack(color(\"#203040\").for(4),\n  text(n).for(4))".to_string(),
                format!("the words on line 3 {quotes}"),
            ),
            (
                "joined",
                "stack(color(\"#203040\").for(4), text(`a${1}`).for(4))".into(),
                format!("the words on line 1 {quotes}"),
            ),
            (
                "mapped",
                "stack(color(\"#203040\").for(4),\n  [0, 1].map(i => text(\"a\").for(4)))".into(),
                "line 2 makes 2 texts, edit the script to change their words".into(),
            ),
            (
                "twice",
                "let a = text(\"a\").for(2)\nstack(color(\"#203040\").for(4), a, a.at(1))".into(),
                "line 1 makes 2 texts, edit the script to change their words".into(),
            ),
            (
                "subs",
                "stack(color(\"#203040\").for(4),\n  captions(\"two.srt\").pos(0.4, 0.4))".into(),
                "line 2 makes 2 texts, edit the script to change their words".into(),
            ),
        ] {
            let (view, cx) = window(cx, name, &src);
            view.update(cx, |o, _| o.mouse = false);
            click(&view, cx, (0.02, 0.02), 2);
            assert_eq!(view.update(cx, |o, _| (o.words.is_some(), o.note.clone())), (false, String::new()));
            let at = if name == "subs" { 0.41 } else { 0.5 };
            click(&view, cx, (at, at), 2);
            assert_eq!(
                view.update(cx, |o, _| (o.words.is_some(), o.note.clone(), o.lines.join("\n"), o.past.len())),
                (false, says, src, 0),
                "{name}"
            );
        }
    }

    // escape after adding a text removes it but keeps a change another program saved meanwhile
    #[gpui::test]
    fn escape_keeps_a_change_from_disk(cx: &mut TestAppContext) {
        let path = crate::tests::scratch("words-disk").join("edit.js");
        fs::write(&path, "stack(\n  color(\"#203040\").for(4),\n  rect(40, 20),\n  rect(20, 20),\n)\n").unwrap();
        let (view, cx) = crate::tests::shown(cx, true, |app, cx| app.open(path.clone(), cx));
        cx.run_until_parked();
        view.update(cx, |o, cx| o.print(o.sheet().center(), cx));
        cx.run_until_parked();
        let theirs = fs::read_to_string(&path).unwrap().replace("#203040", "#405060");
        assert!(theirs.contains("text(\"text\")"));
        fs::write(&path, &theirs).unwrap();
        view.update(cx, |o, cx| o.watch(cx));
        cx.run_until_parked();
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        let want = "stack(\n  color(\"#405060\").for(4),\n  rect(40, 20),\n  rect(20, 20),\n)\n";
        assert_eq!(
            (view.update(cx, |o, _| o.text()), fs::read_to_string(&path).unwrap()),
            (want.into(), want.into())
        );
    }

    // escape or quitting while a new text is being typed keeps the words, and one left with no words goes away
    #[gpui::test]
    fn leaving_keeps_the_words(cx: &mut TestAppContext) {
        let src = "stack(\n  color(\"#203040\").for(4),\n)\n";
        let leaves: [fn(&mut VisualTestContext, &Entity<Origami>); 3] = [
            |cx, _| cx.simulate_keystrokes("escape"),
            |cx, view| view.update_in(cx, |o, window, cx| o.leave(window, cx)),
            |cx, view| drop(view.update(cx, |o, cx| o.keep(cx))),
        ];
        for (i, leave) in leaves.into_iter().enumerate() {
            for (typed, words) in [
                ("b e", Some("be")),
                ("cmd-a t e x t", Some("text")),
                ("b e cmd-a", Some("be")),
                ("b backspace", None),
            ] {
                let path = crate::tests::scratch("words-leave").join("edit.js");
                fs::write(&path, src).unwrap();
                let (view, cx) = crate::tests::shown(cx, true, |app, cx| app.open(path.clone(), cx));
                cx.run_until_parked();
                view.update(cx, |o, cx| o.print(o.sheet().center(), cx));
                cx.simulate_keystrokes(typed);
                leave(cx, &view);
                let saved = fs::read_to_string(&path).unwrap();
                match words {
                    Some(words) => assert!(saved.contains(&format!("text(\"{words}\"")), "{i} {typed}: {saved}"),
                    None => assert_eq!(saved, src, "{i} {typed}"),
                }
            }
        }
    }

    // double-clicking a text selects all its words, so typing replaces them, and an arrow key goes to an end to add to them
    #[gpui::test]
    fn retyping_replaces_the_words(cx: &mut TestAppContext) {
        let src = "text(\"text\", { size: 60 }).for(4)";
        for (keys, want) in [("b e", "be"), ("right b", "textb"), ("left b", "btext")] {
            let (view, cx) = window(cx, "replaces", src);
            click(&view, cx, (0.5, 0.5), 2);
            assert!(view.update(cx, |o, _| o.caret().unwrap().1));
            cx.simulate_keystrokes(keys);
            cx.simulate_keystrokes("enter");
            assert_eq!(
                view.update(cx, |o, _| o.lines[0].clone()),
                src.replace("\"text\"", &format!("\"{want}\""))
            );
        }
    }

    // + > text selects its placeholder in the code, so typing replaces it; until that is saved, a double click on it in the
    // picture says to save first, and once saved it opens the words
    #[gpui::test]
    fn an_added_text_is_typed_over(cx: &mut TestAppContext) {
        let (view, cx) = window(cx, "added", "stack(\n  color(\"#203040\").for(4),\n)");
        view.update(cx, |o, _| o.write("text"));
        crate::tests::settle(&view, cx);
        cx.simulate_keystrokes("H i");
        let line = view.update(cx, |o, _| o.lines[o.cursor.unwrap().0].clone());
        assert!(line.starts_with("  text(\"Hi\").at("), "{line}");
        let spot = |o: &mut Origami| {
            let c = o.tl.clips.iter().rfind(|c| c.kind == Kind::Text).unwrap().clone();
            let row = c.home as usize - 1;
            o.spell(c.z, (row, 0), &c.src, false);
            (o.words.is_some(), o.note.clone())
        };
        let (open, said) = view.update(cx, |o, _| spot(o));
        assert!(!open && said.contains("save them first"), "{said}");
        cx.simulate_keystrokes("cmd-s");
        crate::tests::settle(&view, cx);
        assert!(view.update(cx, |o, _| spot(o)).0);
    }

    // + > caption opens its words on the picture, all selected: letters show as typed, enter keeps them with the caption
    // selected, escape or a click elsewhere leaves it as it is, and adding and typing are one undo step, whatever the script
    // and wherever the playhead
    #[gpui::test]
    fn an_added_caption_is_typed_on_the_picture(cx: &mut TestAppContext) {
        let stack = "stack(\n  color(\"#203040\").for(4),\n)";
        let taken = "stack(\n  color(\"#203040\").for(4),\n  caption(\"one\").for(3),\n)";
        let cat = "cat(\n  color(\"#203040\").for(2),\n  color(\"#403020\").for(2),\n)";
        for (src, t, set) in [
            (stack, 1., 0),
            (cat, 1., 0),
            (cat, 119. / 30., 0),
            (stack, 119. / 30., 0),
            (taken, 1., 0),
            (stack, 1., 1),
            (stack, 1., 2),
            (stack, 1., 3),
            (stack, 1., 4),
            ("", 0., 0),
        ] {
            let path = crate::tests::scratch("words-caption").join("edit.js");
            fs::write(&path, src).unwrap();
            let (view, cx) = crate::tests::shown(cx, true, |app, cx| app.open(path.clone(), cx));
            (0..2).for_each(|_| crate::tests::settle(&view, cx));
            for (keys, want) in [
                ("H i space s enter", "Hi s"),
                ("a shift-enter b enter", "a\\nb"),
                ("right ! escape", "caption!"),
                ("escape", "caption"),
                ("click", "caption"),
                ("backspace escape", "caption"),
                ("n o click", "no"),
            ] {
                view.update(cx, |o, cx| {
                    (o.t, o.sel, o.lent, o.mouse) = (t, None, false, true);
                    match set {
                        1 => o.mouse = false,
                        2 => o.play(),
                        3 => o.cursor = Some((0, 2)),
                        4 => o.menu = "+",
                        _ => {}
                    }
                    if set != 4 {
                        o.lull();
                        o.caption(cx);
                    }
                    cx.notify();
                });
                if set == 4 {
                    cx.run_until_parked();
                    let item = cx.debug_bounds("add-rectangle").unwrap();
                    cx.simulate_click(item.center() - point(px(0.), item.size.height), Modifiers::default());
                }
                (0..2).for_each(|_| crate::tests::settle(&view, cx));
                view.update(cx, |o, _| {
                    assert!(o.caret().unwrap().1 && o.player.is_none() && o.cursor.is_none(), "{src} {keys}");
                    assert!(o.under().iter().any(|c| c.src == "caption"), "{src} {keys}: {} {:?}", o.t, o.lines);
                });
                for key in keys.split(' ') {
                    match key {
                        "click" => click(&view, cx, (0., 0.), 0),
                        "enter" => {
                            cx.run_until_parked();
                            let shown = want.replace("\\n", "\n");
                            assert!(view.update(cx, |o, _| o.opened().unwrap().src == shown), "{src} {keys}");
                            cx.simulate_keystrokes(key);
                        }
                        key => cx.simulate_keystrokes(key),
                    }
                }
                (0..2).for_each(|_| crate::tests::settle(&view, cx));
                view.update(cx, |o, _| {
                    assert!(o.words.is_none() && o.past.len() == 1, "{src} {keys} {}", o.past.len());
                    assert!(o.text().contains(&format!("caption(\"{want}\").at(")), "{keys}: {}", o.text());
                    let said = want.replace("\\n", "\n");
                    assert!(
                        keys.contains("click") || o.opened().is_some_and(|c| c.src == said),
                        "{src} {keys} {:?}",
                        o.sel
                    );
                });
                cx.simulate_keystrokes("cmd-z");
                (0..2).for_each(|_| crate::tests::settle(&view, cx));
                assert_eq!(
                    view.update(cx, |o, _| (o.lines.join("\n"), o.past.len())),
                    (src.into(), 0),
                    "{keys}"
                );
            }
        }
    }

    // a text or caption added on a line that begins inside a text written over several lines opens its words too, so the
    // letters typed next go into it and none of them cuts or plays
    #[gpui::test]
    fn adding_after_a_long_text_opens_the_words(cx: &mut TestAppContext) {
        let src = "stack(color(\"#203040\").for(4), text(`one\ntwo`).for(4))";
        for (way, word) in [("letter", "text"), ("click", "text"), ("caption", "caption")] {
            let (view, cx) = window(cx, "after-long", src);
            view.update(cx, |o, cx| match way {
                "letter" => o.pen = true,
                "click" => o.print(o.sheet().center(), cx),
                _ => o.caption(cx),
            });
            cx.simulate_keystrokes("s space f enter");
            crate::tests::settle(&view, cx);
            view.update(cx, |o, _| {
                assert!(o.text().contains(&format!("{word}(\"s f\"")), "{way}: {}", o.text());
                assert_eq!(
                    (o.lines.len(), o.full, o.player.is_some(), o.words.is_some()),
                    (2, false, false, false),
                    "{way}"
                );
            });
        }
    }

    // when another program adds a line above the text being typed, the words follow the text to its new line, on the picture
    // and in the script, however the typing ends
    #[gpui::test]
    fn words_follow_their_line(cx: &mut TestAppContext) {
        let src = "stack(\n  color(\"#203040\").for(4),\n  text(\"old\").for(4),\n)\n";
        let leaves: [fn(&mut VisualTestContext, &Entity<Origami>); 3] = [
            |cx, _| cx.simulate_keystrokes("enter"),
            |cx, _| cx.simulate_keystrokes("escape"),
            |cx, view| view.update_in(cx, |o, window, cx| o.leave(window, cx)),
        ];
        for leave in leaves {
            for new in [true, false] {
                let path = crate::tests::scratch("words-follow").join("edit.js");
                fs::write(&path, src).unwrap();
                let (view, cx) = crate::tests::shown(cx, true, |app, cx| app.open(path.clone(), cx));
                cx.run_until_parked();
                view.update(cx, |o, cx| match new {
                    true => o.print(o.sheet().center(), cx),
                    false => o.spell(1, (2, 0), "old", false),
                });
                cx.run_until_parked();
                cx.simulate_keystrokes("b");
                let ours = if new { "  text(\"text\"" } else { "  text(\"old\"" };
                let theirs = fs::read_to_string(&path)
                    .unwrap()
                    .replace(ours, &format!("  text(\"theirs\").for(4),\n{ours}"));
                fs::write(&path, &theirs).unwrap();
                view.update(cx, |o, cx| o.watch(cx));
                cx.run_until_parked();
                cx.simulate_keystrokes("e");
                cx.run_until_parked();
                view.update(cx, |o, _| {
                    let said: Vec<&str> = o.tl.clips[1..].iter().map(|c| c.src.as_str()).collect();
                    assert_eq!(said, if new { vec!["old", "theirs", "be"] } else { vec!["theirs", "be"] });
                    assert_eq!(o.opened().unwrap().src, "be");
                });
                leave(cx, &view);
                assert!(!cx.has_pending_prompt());
                assert_eq!(fs::read_to_string(&path).unwrap(), theirs.replace(ours, "  text(\"be\""));
            }
        }
    }

    // when another program changes the very line being typed on, or the script already has a conflict open, both versions are
    // kept for the user to choose from, and closing the window asks instead of dropping the words
    #[gpui::test]
    fn words_are_never_dropped(cx: &mut TestAppContext) {
        let src = "stack(\n  color(\"#203040\").for(4),\n  rect(9, 9),\n  text(\"old\").for(4),\n)\n";
        for (draft, from, to) in [
            (false, "text(\"old\").for(4)", "text(\"old\").for(2)"),
            (false, "  text(\"old\").for(4),\n", ""),
            (true, "#203040", "#405060"),
        ] {
            for leave in ["enter", "escape", "close"] {
                let path = crate::tests::scratch("words-kept").join("edit.js");
                fs::write(&path, src).unwrap();
                let (view, cx) = crate::tests::shown(cx, true, |app, cx| app.open(path.clone(), cx));
                cx.run_until_parked();
                view.update(cx, |o, _| {
                    if draft {
                        o.draft(|o| o.lines[1] = "  color(\"#000000\").for(4),".into());
                    }
                    o.spell(2, (3, 0), "old", false);
                });
                cx.simulate_keystrokes("b e");
                fs::write(&path, src.replace(from, to)).unwrap();
                view.update(cx, |o, cx| o.watch(cx));
                cx.run_until_parked();
                match leave {
                    "close" => view.update_in(cx, |o, window, cx| o.leave(window, cx)),
                    key => cx.simulate_keystrokes(key),
                }
                assert_eq!(cx.has_pending_prompt(), leave == "close", "{to} {leave}");
                if leave == "close" {
                    cx.simulate_prompt_answer("Cancel");
                    cx.run_until_parked();
                }
                view.update(cx, |o, _| {
                    assert!(o.words.is_none() && o.dirty && o.clash && o.rifts.len() == 1, "{to} {leave}");
                    assert!(o.lines.join("\n").contains(to), "{:?}", o.lines);
                    o.accept(true, false);
                    assert!(o.text().contains("text(\"be\").for(4)"), "{:?}", o.lines);
                    o.store();
                });
                assert!(fs::read_to_string(&path).unwrap().contains("text(\"be\").for(4)"));
            }
        }
    }
}
