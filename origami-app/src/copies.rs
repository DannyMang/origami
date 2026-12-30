use crate::{
    Origami,
    grip::{has, joint, named},
    motion::{FOLLOWS, amend, link, parse, print, set, written},
    scene::title,
    tune::blank,
    uses::{Step, end},
};
use origami_lang::{Clip, Val};

pub struct Seat {
    path: Vec<Step>,
    around: Vec<Step>,
    joint: bool,
    who: String,
}

fn near(v: f64) -> f64 {
    (v * 1e6).round() / 1e6
}

fn scaled(old: &str, by: f64) -> Option<String> {
    if by == 1. {
        return Some(old.into());
    }
    if let Ok(v) = if old.is_empty() { Ok(1.) } else { old.parse::<f64>() } {
        return Some(near(v * by).to_string());
    }
    let mut keys = parse(old)?;
    keys.iter_mut().for_each(|k| k.value = near(k.value * by));
    Some(print(&keys))
}

fn call(name: &str) -> &str {
    if matches!(name, "x" | "y") { "pos" } else { name }
}

impl Seat {
    fn here(&self) -> &Step {
        &self.path[self.path.len() - 1]
    }

    fn by(&self, text: &str, name: &str) -> Option<f64> {
        let made = self.path[..self.path.len() - 1].iter().flat_map(|s| &s.calls[1..]);
        let args = made.filter(|c| &text[c.0..c.1] == name).map(|c| text[c.1 + 1..c.2].trim());
        let by = args.map(|a| a.parse::<f64>().ok()).product::<Option<f64>>()?;
        (by != 0.).then_some(by)
    }

    pub fn read(&self, text: &str, name: &str) -> Option<(String, bool)> {
        let op = call(name);
        let apart = matches!(op, "scale" | "opacity");
        if self.joint || !apart && self.around.iter().any(|s| has(text, s, op)) {
            return None;
        }
        let own = |s: &Step| written(text, &s.calls, name).map(String::from);
        match name {
            "scale" | "opacity" => return Some((scaled(&own(self.here())?, self.by(text, name)?)?, false)),
            _ if !FOLLOWS.contains(&name) => return None,
            _ => {}
        }
        let Some(from) = self.path.iter().rfind(|s| has(text, s, op)) else {
            let maker = &self.path[0].calls[0];
            return Some((String::new(), &text[maker.0..maker.1] == "caption"));
        };
        let old = own(from)?;
        let plain = matches!(old.as_str(), "" | "null") || old.parse::<f64>().is_ok() || parse(&old).is_some() || link(&old).is_some();
        let plain = plain || named(text, self.path[0].calls[0].0, &old);
        (plain || from.calls[0].0 == self.here().calls[0].0).then_some((old, false))
    }

    fn odd(&self, text: &str, name: &str) -> String {
        let why = match self.path[1..].iter().chain(&self.around).any(|s| has(text, s, call(name))) {
            true => "is set around it",
            false => "is not written as a plain number",
        };
        format!("the {} of {} {why}, change it in the script", title(name), self.who)
    }

    pub fn write(&self, text: &str, name: &str, f: impl FnOnce(&str) -> String) -> Result<String, String> {
        let odd = || self.odd(text, name);
        let (old, caption) = self.read(text, name).ok_or_else(odd)?;
        let new = f(&old);
        if new == old {
            return Ok(text.into());
        }
        let (op, here) = (call(name), self.here());
        let new = match op {
            "scale" | "opacity" => {
                let by = self.by(text, name).ok_or_else(odd)?;
                let new = scaled(&new, 1. / by).ok_or_else(odd)?;
                let most = parse(&new).map_or(new.parse().unwrap_or(0.), |k| k.iter().fold(0., |m: f64, k| m.max(k.value)));
                if op == "opacity" && most > 1. {
                    return Err(format!(
                        "{} is made with an opacity of {by}, so a copy cannot show more than that: change it where it is made",
                        self.who
                    ));
                }
                new
            }
            _ => new,
        };
        if has(text, here, op) {
            return set(text, &here.calls, name, |_| new).ok_or_else(odd);
        }
        let arg = match name {
            "x" | "y" => {
                let other = self.read(text, if name == "x" { "y" } else { "x" }).ok_or_else(odd)?.0;
                let other = match other.as_str() {
                    "" if caption && name == "x" => "0.84",
                    "" => "null",
                    other => other,
                };
                match name {
                    "x" if other == "null" => new,
                    "x" => format!("{new}, {other}"),
                    _ => format!("{other}, {new}"),
                }
            }
            _ => new,
        };
        let at = end(&here.calls);
        Ok(format!("{}.{op}({arg}){}", &text[..at], &text[at..]))
    }
}

impl Origami {
    fn reused(&self, c: &Clip, text: &str, verb: &str) -> Result<Option<Seat>, String> {
        if c.into != 0 || self.kin(c) < 2 {
            return Ok(None);
        }
        let code = blank(text);
        let Some((maker, calls)) = self.made(c, text, &code) else {
            return Ok(None);
        };
        let ways = self.ways(&code, maker);
        if ways.len() == 1 {
            return Ok(None);
        }
        let mut path = self.route(c, text, calls, &ways, verb)?;
        let joint = ways.is_empty() || joint(&ways, &path);
        let last = path.iter().rposition(|s| s.own).unwrap_or(0);
        Ok(Some(Seat {
            around: path.split_off(last + 1),
            path,
            joint,
            who: c.name(),
        }))
    }

    fn covered(&self, c: &Clip, seat: &Seat, text: &str, name: &str) -> bool {
        let past = seat.path[1..].iter().chain(&seat.around).any(|s| has(text, s, call(name)));
        let made = written(text, &seat.path[0].calls, name).and_then(|v| v.parse::<f64>().ok());
        let live = c.vals().find(|v| v.0 == name).map(|v| v.1);
        let other = matches!((made, live), (Some(a), Some(Val::Fixed(b))) if (a - b).abs() > 1e-3);
        !matches!(name, "scale" | "opacity") && (past || other && seat.joint && !self.dirty && !self.behind())
    }

    pub fn place_of(&self, c: &Clip, text: &str, name: &str) -> Result<Option<Seat>, String> {
        if !FOLLOWS.contains(&name) {
            return Ok(None);
        }
        match self.reused(c, text, "change")? {
            Some(seat) if seat.read(text, name).is_some() => Ok(Some(seat)),
            Some(seat) if self.covered(c, &seat, text, name) => Err(seat.odd(text, name)),
            _ => Ok(None),
        }
    }

    pub fn change_at(&self, c: &Clip, text: &str, name: &str, f: impl FnOnce(&str) -> String) -> Result<Option<String>, String> {
        let from = self.offset(c);
        let Some(seat) = self.place_of(c, text, name)? else {
            return Ok(from.and_then(|from| amend(text, from, c.kind, name, f)));
        };
        let new = f(&seat.read(text, name).unwrap_or_default().0);
        match seat.write(text, name, |_| new.clone()) {
            Err(_) if !seat.path[1..].iter().any(|s| has(text, s, call(name))) => {
                Ok(from.and_then(|from| amend(text, from, c.kind, name, |_| new)))
            }
            new => new.map(Some),
        }
    }

    pub fn jointly(&self, c: &Clip, text: &str) -> Result<bool, String> {
        let Some(seat) = self.reused(c, text, "move")? else {
            return Ok(false);
        };
        if seat.joint && ["x", "y"].iter().any(|n| self.covered(c, &seat, text, n)) {
            return Err(format!("the position of {} is set around it, change it in the script", seat.who));
        }
        Ok(seat.joint)
    }

    pub fn refusal(&self, c: &Clip, name: &str) -> Option<String> {
        let text = self.lines.join("\n");
        match self.reused(c, &text, "change") {
            Ok(seat) => seat.filter(|_| FOLLOWS.contains(&name)).map(|seat| seat.odd(&text, name)),
            Err(why) => Some(why),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        motion::Form,
        tests::{settle, window},
    };
    use gpui::{Entity, Modifiers, MouseButton, Pixels, Point, TestAppContext, VisualTestContext, point, px};

    fn reset(view: &Entity<Origami>, cx: &mut VisualTestContext, src: &str, z: u32) {
        settle(view, cx);
        view.update_in(cx, |o, window, _| {
            window.focus(&o.focus);
            o.put(src);
            (o.motion, o.mouse, o.t, o.sel, o.key, o.entry) = (true, true, 1., None, None, None);
            (o.open, o.past, o.future, o.dock) = (vec![], Default::default(), Default::default(), 400.);
            o.store();
        });
        settle(view, cx);
        view.update(cx, |o, cx| {
            o.pick(z);
            o.note.clear();
            cx.notify();
        });
        settle(view, cx);
    }

    fn press(cx: &mut VisualTestContext, at: Point<Pixels>, by: f32) {
        cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
        for by in [by / 2., by] {
            cx.simulate_mouse_move(at + point(px(by), px(0.)), MouseButton::Left, Modifiers::default());
            cx.run_until_parked();
        }
        cx.simulate_mouse_up(at + point(px(by), px(0.)), MouseButton::Left, Modifiers::default());
    }

    fn spot(cx: &mut VisualTestContext, name: &'static str) -> Point<Pixels> {
        cx.run_until_parked();
        cx.debug_bounds(name).unwrap_or_else(|| panic!("{name} is not on screen")).center()
    }

    // in the Motion tab each copy of a clip the script uses several times shows its own values, and a typed or dragged value
    // or a diamond is written where that copy is used, in one undo step, so that the other copies stay as they were; a clip
    // used once is written where it is made
    #[gpui::test]
    fn rows_change_one_copy(cx: &mut TestAppContext) {
        let (view, cx) = window(cx, "copies-rows", "stack(text(\"a\").for(1))");
        let def = |more: &str| format!("const s = rect(300, 200).for(3){more}");
        let two = "stack(\n  s,\n  s.at(1).scale(0.5),\n)";
        for (more, uses, z, name, act, want) in [
            (
                "",
                two,
                0,
                "value-rotate",
                "9 0 enter",
                "stack(\n  s.rotate(90),\n  s.at(1).scale(0.5),\n)",
            ),
            ("", two, 1, "value-scale", "2 enter", "stack(\n  s,\n  s.at(1).scale(2),\n)"),
            (
                ".scale(0.5)",
                two,
                1,
                "value-scale",
                "1 enter",
                "stack(\n  s,\n  s.at(1).scale(2),\n)",
            ),
            (
                ".pos(0.2, 0.3)",
                two,
                1,
                "value-x",
                "0 . 6 enter",
                "stack(\n  s,\n  s.at(1).scale(0.5).pos(0.6, 0.3),\n)",
            ),
            (
                ".pos(0.2, 0.3)",
                two,
                0,
                "value-y",
                "0 . 6 enter",
                "stack(\n  s.pos(0.2, 0.6),\n  s.at(1).scale(0.5),\n)",
            ),
            (
                ".pos(0.2, 0.3)",
                two,
                0,
                "value-x",
                "drag",
                "stack(\n  s.pos(0.21, 0.3),\n  s.at(1).scale(0.5),\n)",
            ),
            (
                ".rotate(20)",
                two,
                1,
                "gem-rotate",
                "",
                "stack(\n  s,\n  s.at(1).scale(0.5).rotate(keys([0, 20])),\n)",
            ),
            (
                ".opacity(0.5)",
                two,
                0,
                "gem-opacity",
                "",
                "stack(\n  s.opacity(keys([1, 1])),\n  s.at(1).scale(0.5),\n)",
            ),
            (
                "",
                "stack(\n  s\n    .at(0),\n  s,\n)",
                0,
                "value-rotate",
                "drag",
                "stack(\n  s\n    .at(0).rotate(10),\n  s,\n)",
            ),
            ("", "stack(s, s, s)", 1, "value-rotate", "9 enter", "stack(s, s.rotate(9), s)"),
            (
                "",
                "const t = s.rotate(5)\nstack(\n  t,\n  t,\n)",
                1,
                "value-rotate",
                "9 enter",
                "const t = s.rotate(5)\nstack(\n  t,\n  t.rotate(9),\n)",
            ),
        ] {
            let src = format!("{}\n{uses}", def(more));
            reset(&view, cx, &src, z);
            let others = |o: &Origami| -> Vec<Clip> {
                let bare = |c: &Clip| Clip { line: 0, ..c.clone() };
                o.tl.clips.iter().filter(|c| c.z != z).map(bare).collect()
            };
            let was = view.update(cx, |o, _| others(o));
            let at = spot(cx, name);
            press(cx, at, if act == "drag" { 10. } else { 0. });
            if !matches!(act, "drag" | "") {
                cx.simulate_keystrokes(act);
            }
            settle(&view, cx);
            view.update(cx, |o, _| {
                assert_eq!(o.lines.join("\n"), format!("{}\n{want}", def(more)), "{name} {act} {}", o.note);
                assert_eq!(o.past.len(), 1);
                assert!(others(o) == was && o.sel == Some(z), "{want}");
            });
        }
        reset(&view, cx, &format!("{}\nstack(\n  s,\n)", def("")), 0);
        let at = spot(cx, "value-rotate");
        press(cx, at, 10.);
        view.update(cx, |o, _| assert_eq!(o.lines[0], def(".rotate(10)")));
    }

    // two copies on their own lines that a second change reaches before the script was read again are still told apart
    #[gpui::test]
    fn quick_changes_stay_on_their_copy(cx: &mut TestAppContext) {
        let (view, cx) = window(cx, "copies-quick", "stack(text(\"a\").for(1))");
        reset(&view, cx, "const s = rect(300, 200).for(3)\nstack(\n  s,\n  s,\n)", 1);
        view.update(cx, |o, _| {
            o.pin("rotate");
            o.pin("scale");
            assert_eq!(o.lines[2..4], ["  s,", "  s.rotate(keys([1, 0])).scale(keys([1, 1])),"]);
        });
    }

    // keys and connections of one copy: a moved key, another ease, a removed key, a connection, an offset on it and breaking
    // it all stay on the picked copy, and keys written where the clip is made are copied to it
    #[gpui::test]
    fn keys_change_one_copy(cx: &mut TestAppContext) {
        let (view, cx) = window(cx, "copies-keys", "stack(text(\"a\").for(1))");
        let src = "const a = rect(9, 9).for(3).rotate(7)\nconst s = rect(300, 200).for(3).scale(0.5).rotate(keys([0, 0], [2, 90]))\nstack(\n  a,\n  s,\n  s.scale(keys([0, 1], [2, 2])),\n)";
        let mut act = |z: u32, act: &dyn Fn(&mut Origami)| {
            reset(&view, cx, src, z);
            view.update(cx, |o, _| act(o));
            settle(&view, cx);
            view.update(cx, |o, _| {
                assert_eq!(o.lines[..2], src.lines().take(2).collect::<Vec<_>>()[..], "{}", o.note);
                o.lines[3..6].to_vec()
            })
        };
        let keyed = |z: u32, name: &'static str, i: usize| move |o: &mut Origami| o.key = Some((z, name, i));
        let lines = act(1, &|o| {
            keyed(1, "rotate", 1)(o);
            o.ease("smooth");
        });
        assert_eq!(lines[1], "  s.rotate(keys([0, 0], [2, 90, \"smooth\"])),");
        let lines = act(2, &|o| {
            let c = o.tl.clips[2].clone();
            let rows = o.rows(&c);
            let Form::Keyed(keys) = &rows.iter().find(|r| r.name == "scale").unwrap().form else {
                panic!()
            };
            assert_eq!(keys.iter().map(|k| k.value).collect::<Vec<_>>(), [0.5, 1.]);
            keyed(2, "scale", 1)(o);
            assert!(o.cull());
        });
        assert_eq!(lines, ["  a,", "  s,", "  s.scale(keys([0, 1])),"]);
        let lines = act(1, &|o| o.bind((1, "rotate"), (0, "rotate")));
        assert_eq!(lines[1..], ["  s.rotate(a.rotate),", "  s.scale(keys([0, 1], [2, 2])),"]);
        view.update(cx, |o, _| o.wrap((1, "rotate"), Some((false, 5.))));
        settle(&view, cx);
        view.update(cx, |o, _| {
            assert_eq!(o.lines[4], "  s.rotate(add(a.rotate, 5)),");
            o.sever((1, "rotate"));
            assert_eq!(o.lines[4], "  s.rotate(12),");
        });
    }

    // what the script holds in one place for all copies is changed there and moves them all, as before: a size, a colour, a font
    // or a width of a clip used several times, every row of clips a loop, a map or a shared group makes, a value beside a
    // variable, and an opacity above the one the clip is made with
    #[gpui::test]
    fn shared_values_change_where_they_are_made(cx: &mut TestAppContext) {
        let (view, cx) = window(cx, "copies-shared", "stack(text(\"a\").for(1))");
        let map = "stack([0, 1].map(i => text(\"hi\").for(3).at(i)))";
        let each = "const out = []\nfor (let i = 0; i < 2; i++) out.push(text(\"hi\").for(3).at(i))\nstack(...out)";
        let made = "const k = 0.5\nconst s = text(\"hi\").for(3)";
        for (src, name, keys, old, new) in [
            (
                format!("{made}\nstack(s, s.at(1))"),
                "value-size",
                "4 0 enter",
                "text(\"hi\")",
                "text(\"hi\", { size: 40 })",
            ),
            (map.into(), "value-size", "4 0 enter", "text(\"hi\")", "text(\"hi\", { size: 40 })"),
            (map.into(), "value-rotate", "9 enter", ".at(i)", ".at(i).rotate(9)"),
            (map.into(), "gem-scale", "", ".at(i)", ".at(i).scale(keys([0, 1]))"),
            (each.into(), "value-x", "0 . 4 enter", ".at(i)", ".at(i).pos(0.4)"),
            (
                format!("{made}\nstack(k > 0 ? s : s, s)"),
                "value-rotate",
                "9 enter",
                ".for(3)",
                ".for(3).rotate(9)",
            ),
            (
                format!("{made}\nconst g = stack(s)\nstack(g, g.at(1))"),
                "value-rotate",
                "9 enter",
                ".for(3)",
                ".for(3).rotate(9)",
            ),
            (
                format!("{made}.pos(k + 0, 0.5)\nstack(s, s)"),
                "value-y",
                "0 . 9 enter",
                "0.5)\nstack",
                "0.9)\nstack",
            ),
            (
                format!("{made}.opacity(0.5)\nstack(s, s)"),
                "value-opacity",
                "1 enter",
                "opacity(0.5)",
                "opacity(1)",
            ),
        ] {
            reset(&view, cx, &src, 1);
            let at = spot(cx, name);
            press(cx, at, 0.);
            if !keys.is_empty() {
                cx.simulate_keystrokes(keys);
            }
            settle(&view, cx);
            view.update(cx, |o, _| {
                assert_eq!(o.lines.join("\n"), src.replacen(old, new, 1), "{name} {}", o.note);
                assert_eq!((o.past.len(), o.note.as_str()), (1, ""));
            });
        }
        for src in [format!("{made}\nstack(s, s)"), map.into()] {
            reset(&view, cx, &src, 1);
            view.update(cx, |o, _| {
                o.dye("color");
                let row = src.lines().position(|l| l.contains("text(")).unwrap();
                o.face(row, "Menlo");
                assert!(o.lines[row].contains("{ color: \"#ffffff\", font: \"Menlo\" }"), "{:?}", o.lines);
                o.menu = "";
                o.fonting(row);
                assert_eq!(o.menu, "font");
                o.menu = "";
            });
        }
    }

    // a value that is a variable, that a group or the place it is used sets again, or whose copy is not known while the code
    // has unsaved lines, changes nothing and says why
    #[gpui::test]
    fn a_copy_that_cannot_change_says_why(cx: &mut TestAppContext) {
        let (view, cx) = window(cx, "copies-refused", "stack(text(\"a\").for(1))");
        let text = "const k = 0.5\nconst s = text(\"hi\").for(3)";
        for (src, name, says) in [
            (
                format!("{text}.scale(k)\nstack(s, s)"),
                "value-scale",
                "not written as a plain number",
            ),
            (format!("{text}\nstack(s, s).rotate(5)"), "value-rotate", "is set around it"),
            (
                format!("{text}\nconst g = stack(s)\nstack(g.rotate(5), g.rotate(5))"),
                "value-rotate",
                "is set around it",
            ),
            (
                format!("{text}.rotate(2)\nstack([0, 1].map(() => s.rotate(5)))"),
                "value-rotate",
                "change it in the script",
            ),
        ] {
            reset(&view, cx, &src, 1);
            let at = spot(cx, name);
            press(cx, at, 0.);
            view.update(cx, |o, _| {
                assert!(
                    o.lines.join("\n") == src && o.note.contains(says) && o.entry.is_none(),
                    "{name} {:?}",
                    o.note
                );
            });
        }
        reset(&view, cx, &format!("{text}\nstack(s, s)"), 1);
        view.update(cx, |o, _| {
            o.draft(|o| o.lines.push("const more = 1".into()));
            let was = o.lines.clone();
            o.pin("rotate");
            assert!(o.lines == was && o.note.contains("unsaved lines"), "{}", o.note);
        });
    }

    // a camera without a place shows the middle of the frame, and a click on the diamond writes that place, so the picture
    // stays as it was
    #[gpui::test]
    fn a_diamond_leaves_the_camera(cx: &mut TestAppContext) {
        let (view, cx) = window(cx, "copies-camera", "stack(text(\"a\").for(1))");
        let src = "stack(\n  rect(300, 200).for(3).pos(0.4, 0.4).depth(0.1),\n  camera().for(3),\n)";
        reset(&view, cx, src, 1);
        let frame = |o: &mut Origami| origami_engine::Preview::default().frame(&o.tl, 1., (320, 180));
        let was = view.update(cx, |o, _| {
            let c = o.tl.clips[1].clone();
            let rows = o.rows(&c);
            assert_eq!([0, 1].map(|i| (rows[i].name, rows[i].now)), [("x", 0.5), ("y", 0.5)]);
            frame(o)
        });
        for name in ["gem-x", "gem-y", "gem-rotate"] {
            let at = spot(cx, name);
            press(cx, at, 0.);
            settle(&view, cx);
            view.update(cx, |o, _| assert!(frame(o) == was, "{name} {:?}", o.lines));
        }
        view.update(cx, |o, _| {
            assert!(o.lines[2].contains(".pos(keys([1, 0.5]), keys([1, 0.5]))"), "{:?}", o.lines)
        });
    }

    // Tab in a number field sets the value; the digits typed next are not shortcuts, a second Tab does not go to Assets and
    // Enter adds no file, until a click or another key
    #[gpui::test]
    fn tab_keeps_out_of_the_shortcuts(cx: &mut TestAppContext) {
        let (view, cx) = window(cx, "copies-tab", "stack(text(\"a\").for(1))");
        reset(&view, cx, "stack(\n  text(\"a\").for(4),\n)", 0);
        let at = spot(cx, "value-rotate");
        press(cx, at, 0.);
        cx.simulate_keystrokes("1 0 tab");
        settle(&view, cx);
        cx.simulate_keystrokes("7 5 backspace tab - 1 5 enter");
        settle(&view, cx);
        view.update(cx, |o, _| {
            assert_eq!(o.lines[1], "  text(\"a\").for(4).rotate(10),");
            assert!(!o.media.held && !o.media.open && o.entry.is_none() && o.past.len() == 1);
        });
        let at = spot(cx, "value-scale");
        press(cx, at, 0.);
        cx.simulate_keystrokes("2 tab 5 cmd-z");
        view.update(cx, |o, _| assert_eq!(o.lines[1], "  text(\"a\").for(4).rotate(10),"));
        cx.simulate_keystrokes("tab");
        view.update(cx, |o, _| assert!(o.media.held));
    }

    // a click or a drag on the bar or the name of the clip already selected in the Motion tab leaves it selected and open
    #[gpui::test]
    fn a_second_click_keeps_the_clip(cx: &mut TestAppContext) {
        let (view, cx) = window(cx, "copies-bar", "stack(text(\"a\").for(1))");
        reset(&view, cx, "stack(\n  text(\"a\").for(4),\n  text(\"b\").for(4),\n)", 1);
        for (name, by) in [("bar-1", 0.), ("bar-1", 20.), ("name-1", 0.)] {
            let at = spot(cx, name);
            press(cx, at, by);
            view.update(cx, |o, _| {
                assert!(o.sel == Some(1) && o.open == [1] && o.past.len() == 0, "{name} {by}")
            });
        }
    }
}
