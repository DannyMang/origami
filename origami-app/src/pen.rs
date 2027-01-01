use crate::{
    Origami,
    feel::lit,
    pulse,
    stage::{rest, share},
    view::TEXT,
    voice::placed,
    words::escaped,
};
use gpui::{Context, Div, FontWeight, Keystroke, Pixels, Point, Stateful, prelude::*, px, rgb};

const WORD: &str = "text";

pub fn onset(t: f64) -> f64 {
    (t * 100. + 1e-6).floor() / 100.
}

fn typed(lines: &mut Vec<String>, t: f64, secs: f64, (x, y): (f64, f64), text: &str, mid: bool) -> (usize, usize) {
    let at = onset(t);
    let item = format!(
        "text({text}).at({at}).for({secs}).pos({}, {}){}",
        rest(x, 0., 0.),
        rest(y, 0., 0.),
        if mid { ".centered()" } else { "" }
    );
    let row = placed(lines, &item, &["stack("]);
    (row, lines[row].rfind(&item).unwrap_or(0))
}

impl Origami {
    pub fn pen(&mut self) {
        (self.pen, self.commenting, self.oblong) = (!self.pen, false, None);
        if self.pen {
            self.note = "type, or click the preview where the text goes \u{b7} esc cancels".into();
        }
    }

    pub fn opening(&self) -> f64 {
        let (long, secs) = (self.tl.duration, self.prefs.text);
        match (long - self.t) * self.fps() > 1.5 + 1e-6 {
            true => self.t,
            false => (long - secs).clamp(0., self.t),
        }
    }

    pub fn pale(&self, (x, y): (f64, f64)) -> bool {
        let Some(image) = &self.image else { return false };
        let (size, px) = (image.size(0), image.as_bytes(0).unwrap_or_default());
        let [w, h] = [size.width, size.height].map(|n| i32::from(n) as usize);
        let part = |at: f64, by: f64, n: usize| (at * n as f64) as usize..(((at + by) * n as f64).ceil() as usize).min(n);
        let cols = part(x, 0.25, w);
        let seen = part(y, 0.07, h).flat_map(|r| px[(r * w + cols.start) * 4..(r * w + cols.end) * 4].chunks_exact(4));
        let light = |p: &[u8]| 0.07 * p[0] as f64 + 0.72 * p[1] as f64 + 0.21 * p[2] as f64;
        let (sum, n) = seen.fold((0., 0.), |(sum, n), p| (sum + light(p), n + 1.));
        sum > 204. * n
    }

    pub fn print(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        let sheet = self.sheet();
        if !sheet.contains(&at) {
            return self.note = "click inside the picture to place the text".into();
        }
        self.lay_text(share(sheet, at), None, cx);
    }

    pub fn letter(&mut self, key: &Keystroke, cx: &mut Context<Self>) {
        let letter = key
            .key_char
            .as_deref()
            .filter(|c| c.chars().count() == 1 && !c.contains(char::is_control));
        if letter.is_some() {
            self.lay_text((0.5, 0.5), letter, cx);
        }
    }

    fn lay_text(&mut self, at: (f64, f64), letter: Option<&str>, cx: &mut Context<Self>) {
        let (mut spot, secs, t) = ((0, 0), self.prefs.text, self.opening());
        let size = (72. * self.tl.size.0.min(self.tl.size.1) as f64 / 1080.).round();
        let seen = letter.map_or(at, |_| (at.0 - 0.125, at.1 - 0.035));
        let look = [
            (size != 72.).then(|| format!("size: {size}")),
            self.pale(seen).then(|| "color: \"#000000\"".into()),
        ];
        let look = match look.into_iter().flatten().collect::<Vec<_>>().join(", ") {
            none if none.is_empty() => none,
            some => format!(", {{ {some} }}"),
        };
        let word = letter.unwrap_or(WORD);
        let text = format!("\"{}\"{look}", escaped(word, '"'));
        if !self.graft(|this| spot = typed(&mut this.lines, t, secs, at, &text, letter.is_some())) {
            return;
        }
        self.pen = false;
        pulse::beat("type tool used");
        self.compose(spot, word, cx);
        if let Some(w) = self.words.as_mut().filter(|_| letter.is_some()) {
            (w.all, w.typed) = (false, true);
            self.note.clear();
        }
    }

    pub fn compose(&mut self, (row, from): (usize, usize), word: &str, cx: &mut Context<Self>) {
        self.reveal(row);
        self.flash(row, 1);
        self.await_clip(row, from);
        self.spell(u32::MAX, (row, from), word, true);
        self.sketch(cx);
    }

    pub fn typer(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let tool = self
            .tool("T", cx, |t, _, _| t.pen())
            .text_size(px(15.))
            .font_weight(FontWeight::BOLD);
        lit(tool.when(self.pen, |d| d.text_color(rgb(TEXT))), self.pen)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::later::Act;
    use gpui::{Entity, EntityInputHandler, KeyDownEvent, Modifiers, TestAppContext, VisualTestContext, point};
    use std::{env, fs, mem, sync::Arc};

    // text added with the type tool is written into the script at the playhead time and the clicked spot
    #[test]
    fn lands() {
        let on = |src: &str, t: f64, at: (f64, f64)| {
            let mut lines: Vec<String> = src.lines().map(String::from).collect();
            let (row, from) = typed(&mut lines, t, 3., at, "\"text\"", false);
            assert!(lines[row][from..].starts_with("text(\"text\")"));
            lines.join("\n")
        };
        assert_eq!(
            on("stack(\n  shot,\n  title\n)", 1.504, (0.12345, 0.9996)),
            "stack(\n  shot,\n  title,\n  text(\"text\").at(1.5).for(3).pos(0.123, 1),\n)"
        );
        assert_eq!(
            on("cat(\n  a,\n  b,\n)", 0., (0.5, 0.25)),
            "stack(cat(\n  a,\n  b,\n), text(\"text\").at(0).for(3).pos(0.5, 0.25))"
        );
        assert_eq!(
            on("video(\"\u{e9}t\u{e9}.mp4\").trim(0, 5)", 2., (0., 0.5)),
            "stack(video(\"\u{e9}t\u{e9}.mp4\").trim(0, 5), text(\"text\").at(2).for(3).pos(0, 0.5))"
        );
        assert_eq!(
            on("stack(a).mute()", 2., (0.5, 0.5)),
            "stack(stack(a).mute(), text(\"text\").at(2).for(3).pos(0.5, 0.5))"
        );
        assert_eq!(on("", 2., (0.5, 0.5)), "text(\"text\").at(2).for(3).pos(0.5, 0.5)");
    }

    // the t button or t key turns the type tool on; a click in the picture adds a text you type right there,
    // enter keeps it as one undo step and escape before typing removes it
    #[gpui::test]
    fn types(cx: &mut TestAppContext) {
        let path = env::temp_dir().join("origami-pen-test.js");
        let src = "stack(\n  color(\"#203040\").for(4),\n)";
        fs::write(&path, src).unwrap();
        let tl = origami_lang::eval(&path, false, origami_engine::footprint).unwrap();
        let lines: Vec<String> = src.lines().map(String::from).collect();
        let (view, cx) = crate::tests::shown(cx, true, |app, _| {
            (app.script, app.lines, app.tl, app.t) = (path.clone(), lines.clone(), Arc::new(tl), 1.5)
        });
        cx.run_until_parked();
        let click = |cx: &mut VisualTestContext, x: f32, y: f32| cx.simulate_click(point(px(x), px(y)), Modifiers::default());
        let (mid, bar) = view.update_in(cx, |o, window, _| {
            let (w, h) = (f32::from(window.viewport_size().width), f32::from(window.viewport_size().height));
            ((w - o.side) / 2., h - 28. - o.dock - 17.)
        });
        let (mut x, mut pace, mut rate) = (mid + 100., 0., 1.);
        while !view.update(cx, |o, _| o.pen) {
            x += 4.;
            assert!(x < 2. * mid, "no T button");
            click(cx, x, bar);
            if view.update(cx, |o, _| mem::replace(&mut rate, o.rate) != o.rate) {
                pace = x;
            }
        }
        assert!(pace > 0. && x - pace < 20., "{pace} {x}");
        click(cx, x, bar);
        assert!(!view.update(cx, |o, _| o.pen));
        click(cx, x, bar);
        cx.simulate_keystrokes("escape");
        assert_eq!(view.update(cx, |o, _| (o.pen, o.mouse)), (false, true));

        let spot = |cx: &mut VisualTestContext, x: f32, y: f32| {
            let sheet = view.update(cx, |o, _| o.sheet());
            let at = sheet.origin + point(sheet.size.width * x, sheet.size.height * y);
            click(cx, f32::from(at.x), f32::from(at.y));
            view.update(cx, |o, _| (o.lines.join("\n"), o.pen, o.past.len()))
        };
        let want = src.replace(",\n)", ",\n  text(\"text\").at(1.5).for(3).pos(0.25, 0.75),\n)");
        for mouse in [true, false] {
            view.update(cx, |o, _| o.mouse = mouse);
            cx.simulate_keystrokes("t");
            assert!(view.update(cx, |o, _| o.pen));
            assert_eq!(spot(cx, 0.5, -0.01), (src.to_string(), true, 0));
            assert_eq!(spot(cx, 0.25, 0.75), (want.clone(), false, 1));
            assert_eq!(fs::read_to_string(&path).unwrap(), format!("{want}\n"));
            cx.run_until_parked();
            assert_eq!(view.update(cx, |o, _| (o.sel, o.cursor, o.tl.clips.len())), (Some(1), None, 2));
            cx.simulate_keystrokes("h i");
            cx.run_until_parked();
            assert_eq!(
                view.update(cx, |o, _| (o.lines.join("\n"), o.tl.clips[1].src.clone())),
                (want.clone(), "hi".into())
            );
            cx.simulate_keystrokes("enter");
            assert_eq!(
                view.update(cx, |o, _| (o.lines[2].clone(), o.past.len())),
                ("  text(\"hi\").at(1.5).for(3).pos(0.25, 0.75),".into(), 1)
            );
            cx.simulate_keystrokes("cmd-z");
            assert_eq!(view.update(cx, |o, _| (o.lines.clone(), o.past.len())), (lines.clone(), 0));
            view.update(cx, |o, _| {
                o.tl = Arc::new(origami_lang::eval(&o.script, false, origami_engine::footprint).unwrap())
            });
            cx.simulate_keystrokes("t");
            assert_eq!(spot(cx, 0.25, 0.75), (want.clone(), false, 1));
            cx.simulate_keystrokes("escape");
            assert_eq!(
                view.update(cx, |o, _| (o.lines.clone(), o.past.len(), o.sel, o.tl.clips.len())),
                (lines.clone(), 0, None, 1)
            );
            assert_eq!(fs::read_to_string(&path).unwrap(), format!("{src}\n"));
        }

        let (view, cx) = crate::tests::shown(cx, true, |_, _| {});
        cx.simulate_keystrokes("t");
        assert!(!view.update(cx, |o, _| o.pen));
    }

    fn waiting<'a>(cx: &'a mut TestAppContext, name: &str, src: &str, t: f64, mouse: bool) -> (Entity<Origami>, &'a mut VisualTestContext) {
        let path = crate::tests::scratch(name).join("edit.js");
        fs::write(&path, src).unwrap();
        let (view, cx) = crate::tests::shown(cx, true, |app, cx| app.open(path, cx));
        (0..2).for_each(|_| crate::tests::settle(&view, cx));
        view.update(cx, |o, cx| {
            (o.t, o.mouse) = (t, mouse);
            cx.notify();
        });
        cx.simulate_keystrokes("t");
        assert!(view.update(cx, |o, _| o.pen));
        (view, cx)
    }

    // after t the first letter starts a text in the middle of the picture at the playhead and the rest goes on in it, letters
    // that are shortcuts and a second t included; enter leaves it selected, and one undo takes it all back
    #[gpui::test]
    fn typing_starts_a_text(cx: &mut TestAppContext) {
        let stack = "stack(\n  color(\"#203040\").for(4),\n)";
        for (src, t, mouse, at) in [
            (stack, 2., true, "2"),
            (stack, 2., false, "2"),
            (stack, 119. / 30., true, "1"),
            ("", 0., true, "0"),
            ("cat(\n  color(\"#203040\").for(4),\n)", 2., true, "2"),
        ] {
            for (keys, want) in [
                ("s t o p space q w enter", "stop qw"),
                ("t h e enter", "the"),
                ("7 enter", "7"),
                ("\" enter", "\\\""),
                ("a b shift-enter c escape", "ab\\nc"),
            ] {
                let (view, cx) = waiting(cx, "pen-starts", src, t, mouse);
                cx.simulate_keystrokes(keys);
                (0..2).for_each(|_| crate::tests::settle(&view, cx));
                view.update(cx, |o, _| {
                    let code = o.text();
                    assert!(code.contains(&format!("text(\"{want}\"")), "{keys}: {code}");
                    assert!(
                        code.contains(&format!(").at({at}).for(3).pos(0.5, 0.5).centered()")),
                        "{keys}: {code}"
                    );
                    assert_eq!((o.past.len(), o.pen, o.words.is_some()), (1, false, false), "{keys}");
                    let c = o.opened().unwrap();
                    assert!(c.kind == origami_lang::Kind::Text && o.under().iter().any(|u| u.z == c.z), "{keys}");
                });
                cx.simulate_keystrokes("cmd-z");
                assert_eq!(view.update(cx, |o, _| o.lines.join("\n")), src, "{keys}");
            }
            let (view, cx) = waiting(cx, "pen-starts", src, t, mouse);
            assert!(view.update(cx, |o, _| o.note.starts_with("type, or click the preview")));
            cx.simulate_keystrokes("a backspace escape");
            assert_eq!(view.update(cx, |o, _| (o.lines.join("\n"), o.past.len())), (src.into(), 0));
        }
    }

    // while the type tool waits, escape puts it away, space plays, enter does nothing and cmd keys act as always, each leaving
    // it waiting, and a t held down starts no text
    #[gpui::test]
    fn other_keys_keep_the_tool_waiting(cx: &mut TestAppContext) {
        let src = "stack(\n  color(\"#203040\").for(4),\n)";
        for (keys, pen, plays) in [
            ("escape", false, false),
            ("space", true, true),
            ("enter", true, false),
            ("right", true, false),
            ("cmd-a", true, false),
            ("cmd-f", true, false),
        ] {
            let (view, cx) = waiting(cx, "pen-keys", src, 1., true);
            cx.simulate_keystrokes(keys);
            view.update(cx, |o, _| {
                assert_eq!((o.pen, o.player.is_some(), o.words.is_some()), (pen, plays, false), "{keys}");
                assert_eq!((o.lines.join("\n"), o.sel.is_some()), (src.into(), keys == "cmd-a"), "{keys}");
            });
        }
        let (view, cx) = waiting(cx, "pen-keys", src, 1., true);
        cx.simulate_event(KeyDownEvent {
            keystroke: Keystroke {
                key_char: Some("t".into()),
                ..Keystroke::parse("t").unwrap()
            },
            is_held: true,
        });
        assert!(view.update(cx, |o, _| o.pen && o.words.is_none() && o.struck.is_none()));
        view.update(cx, |o, _| o.play());
        cx.simulate_keystrokes("s");
        assert!(view.update(cx, |o, _| o.player.is_none() && o.words.is_some()));
    }

    // a letter that is composed, an accent or a japanese word, starts the text too and is replaced by what it becomes
    #[gpui::test]
    fn composed_letters_start_a_text(cx: &mut TestAppContext) {
        for (marks, done) in [
            (vec!["\u{b4}"], "\u{e9}"),
            (vec!["\u{306b}", "\u{306b}\u{307b}"], "\u{65e5}\u{672c}"),
        ] {
            let (view, cx) = waiting(cx, "pen-composed", "stack(\n  color(\"#203040\").for(4),\n)", 1., true);
            view.update_in(cx, |o, window, cx| {
                assert!(o.heard);
                for mark in marks {
                    o.replace_and_mark_text_in_range(None, mark, None, window, cx);
                }
                o.replace_text_in_range(None, done, window, cx);
            });
            cx.simulate_keystrokes("s enter");
            let code = view.update(cx, |o, _| o.text());
            assert!(code.contains(&format!("text(\"{done}s\").at(1)")), "{code}");
        }
    }

    // a t and the letters after it that had to wait for the script to be read all go into the text at once, in order, so a
    // letter typed next comes after them, also a whole sentence typed behind as many commands as can wait
    #[gpui::test]
    fn letters_pressed_early_are_kept(cx: &mut TestAppContext) {
        let path = crate::tests::scratch("pen-early").join("edit.js");
        fs::write(&path, "stack(\n  color(\"#203040\").for(4),\n)").unwrap();
        let (view, cx) = crate::tests::shown(cx, true, |app, cx| app.open(path, cx));
        (0..2).for_each(|_| crate::tests::settle(&view, cx));
        view.update_in(cx, |o, window, cx| {
            for k in ["t", "s", "o"] {
                let keystroke = Keystroke {
                    key_char: Some(k.into()),
                    ..Keystroke::parse(k).unwrap()
                };
                o.park(Act::Key(KeyDownEvent { keystroke, is_held: false }));
            }
            o.resume(window, cx);
            let said: String = o.words.as_ref().unwrap().now.iter().collect();
            assert_eq!((said.as_str(), o.later.len()), ("so", 0));
        });
        let (view, cx) = crate::tests::window(cx, "pen-many", "stack(\n  color(\"#203040\").for(4),\n)");
        view.update_in(cx, |o, window, cx| {
            (0..20).for_each(|_| o.park(Act::Twin));
            assert_eq!(o.later.len(), 16);
            for k in ["t"].into_iter().chain(["a", "s"].into_iter().cycle().take(60)) {
                let keystroke = Keystroke {
                    key_char: Some(k.into()),
                    ..Keystroke::parse(k).unwrap()
                };
                o.park(Act::Key(KeyDownEvent { keystroke, is_held: false }));
            }
            o.later.drain(..16);
            o.resume(window, cx);
            let said: String = o.words.as_ref().unwrap().now.iter().collect();
            assert_eq!(said, "as".repeat(30));
            (0..600).for_each(|_| {
                o.park(Act::Key(KeyDownEvent {
                    keystroke: Keystroke::parse("t").unwrap(),
                    is_held: false,
                }))
            });
            assert_eq!(o.later.len(), 512);
        });
    }

    // a text, caption or pasted clip added at the playhead is in the picture there, also when the playhead is between two
    // hundredths of a second, and on the last frame a title ends with the video instead of starting after it
    #[gpui::test]
    fn titles_show_at_the_playhead(cx: &mut TestAppContext) {
        let src = "stack(\n  color(\"#203040\").for(4),\n)";
        for (frame, want) in [(8., "0.26"), (45., "1.5"), (118., "3.93"), (119., "1")] {
            let (view, cx) = crate::tests::window(cx, "pen-playhead", src);
            cx.run_until_parked();
            view.update(cx, |o, cx| {
                o.t = frame / 30.;
                o.print(o.sheet().center(), cx);
            });
            cx.run_until_parked();
            view.update(cx, |o, _| {
                assert!(o.lines[2].contains(&format!(".at({want}).for(3)")), "{frame}: {}", o.lines[2]);
                assert!(o.under().iter().any(|c| c.src == "text"), "{frame}: {}", o.lines[2]);
                assert!(frame != 119. || o.tl.duration == 4., "{}", o.tl.duration);
            });
        }
        let adds: [fn(&mut Origami, &mut Context<Origami>); 2] = [
            |o, _| o.write("text"),
            |o, cx| {
                o.copied = vec![(0., "text(\"text\").for(1)".into())];
                o.lay(cx);
            },
        ];
        for add in adds {
            let (view, cx) = crate::tests::window(cx, "pen-added", src);
            view.update(cx, |o, cx| {
                o.t = 8. / 30.;
                add(o, cx);
                assert!(o.lines[2].contains(".at(0.26)"), "{}", o.lines[2]);
            });
        }
    }

    // a new title takes the same share of the picture whatever size the project is, so one started in the middle of a small
    // picture is not cut off
    #[gpui::test]
    fn titles_are_sized_to_the_picture(cx: &mut TestAppContext) {
        for (w, h, look) in [
            (640, 360, ", { size: 24 }"),
            (1920, 1080, ""),
            (1080, 1920, ""),
            (3840, 2160, ", { size: 144 }"),
        ] {
            let src = format!("settings({{ size: [{w}, {h}] }})\nstack(\n  color(\"#203040\").for(4),\n)");
            let (view, cx) = crate::tests::shown(cx, true, |_, _| {});
            let path = crate::tests::scratch("pen-sized").join("edit.js");
            fs::write(&path, &src).unwrap();
            view.update(cx, |o, cx| o.open(path, cx));
            cx.run_until_parked();
            view.update(cx, |o, cx| o.print(o.sheet().center(), cx));
            cx.simulate_keystrokes("M y space S u m m e r");
            cx.run_until_parked();
            view.update(cx, |o, _| {
                assert!(o.lines[3].contains(&format!("text(\"text\"{look}).at(0)")), "{}", o.lines[3]);
                assert!(o.caret().unwrap().0[0].0 < 1., "{w}x{h}");
            });
        }
    }

    // a title on a white or nearly white part of the picture is black, so it can be read, and white everywhere else;
    // one started by typing looks at the middle, where it goes
    #[gpui::test]
    fn titles_stand_out(cx: &mut TestAppContext) {
        let half = "stack(\n  color(\"#000000\").for(4),\n  rect(960, 1080, { color: \"#ffffff\" }).pos(0, 0).for(4),\n)\n";
        let shade = |c: &str| crate::tests::WHITE.replace("ffffff", c);
        for (src, x, black) in [
            (crate::tests::WHITE.into(), 0.5, true),
            (shade("dddddd"), 0.5, true),
            (shade("bbbbbb"), 0.5, false),
            (shade("ffff00"), 0.99, true),
            (shade("0000ff"), 0.5, false),
            (half.into(), 0.2, true),
            (half.into(), 0.6, false),
        ] {
            let path = crate::tests::scratch("pen-stands-out").join("edit.js");
            fs::write(&path, &src).unwrap();
            let (view, cx) = crate::tests::shown(cx, true, |app, cx| app.open(path, cx));
            cx.run_until_parked();
            view.update(cx, |o, cx| {
                let sheet = o.sheet();
                assert!(o.image.is_some());
                o.print(sheet.origin + point(sheet.size.width * x, sheet.size.height * 0.5), cx);
                let made = o.lines.iter().find(|l| l.contains("text(")).unwrap();
                assert_eq!(made.contains("text(\"text\", { color: \"#000000\" })"), black, "{src} {x}: {made}");
            });
        }
        for (ink, black) in [("#ffffff", true), ("#203040", false)] {
            let src = format!("stack(\n  color(\"#203040\").for(4),\n  rect(480, 200, {{ color: \"{ink}\" }}).for(4),\n)");
            let (view, cx) = waiting(cx, "pen-stands-out", &src, 1., true);
            cx.simulate_keystrokes("h");
            let code = view.update(cx, |o, _| o.text());
            assert_eq!(code.contains("text(\"h\", { color: \"#000000\" })"), black, "{code}");
        }
    }
}
