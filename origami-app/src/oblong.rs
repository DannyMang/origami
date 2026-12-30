use crate::{
    Origami,
    pen::onset,
    scene::stroke,
    stage::{rest, share},
    view::BLUE,
    voice::placed,
};
use gpui::{Bounds, Pixels, Point, Window, point, rgb};
use std::mem;

const HOW: &str = "drag in the picture to draw a rectangle \u{b7} esc cancels";

pub fn rim(points: &[(f64, f64)], sheet: Bounds<Pixels>, window: &mut Window) {
    let [(x1, y1), .., (x2, y2)] = points else { return };
    let to = |(x, y): (f64, f64)| sheet.origin + point(sheet.size.width * x as f32, sheet.size.height * y as f32);
    let spots = [(*x1, *y1), (*x2, *y1), (*x2, *y2), (*x1, *y2)].map(to);
    stroke(window, 1.5, rgb(BLUE), |line| line.add_polygon(&spots, true));
}

fn side(from: f64, to: f64, long: u32, seen: Pixels) -> Option<(f64, f64)> {
    let (at, long) = (rest(from.min(to), 0., 0.), long as f64);
    let wide = (from.max(to) * long).round() - (at * long).round();
    (wide >= 1. && (to - from).abs() * f32::from(seen) as f64 >= 3.).then_some((at, wide))
}

impl Origami {
    pub fn oblong(&mut self) {
        (self.pen, self.commenting, self.trace) = (false, false, None);
        self.oblong = self.oblong.take().xor(Some(vec![]));
        if self.oblong.is_some() {
            self.note = HOW.into();
        }
    }

    pub fn spanning(&self) -> bool {
        self.oblong.as_ref().is_some_and(|b| !b.is_empty())
    }

    pub fn spread(&mut self, at: Point<Pixels>) {
        let (x, y) = share(self.sheet(), at);
        if let Some(points) = &mut self.oblong {
            points.truncate(1);
            points.push((x.clamp(0., 1.), y.clamp(0., 1.)));
        }
    }

    pub fn lay_oblong(&mut self) {
        let points = self.oblong.as_mut().map(mem::take).unwrap_or_default();
        let (Some(a), Some(b)) = (points.first(), points.last()) else {
            return;
        };
        let (size, seen) = (self.tl.size, self.sheet().size);
        if size.0 == 0 {
            return self.note = self.unread("draw");
        }
        let (Some((x, wide)), Some((y, high))) = (side(a.0, b.0, size.0, seen.width), side(a.1, b.1, size.1, seen.height)) else {
            return self.note = HOW.into();
        };
        let look = match self.pale(((a.0 + b.0) / 2. - 0.125, (a.1 + b.1) / 2. - 0.035)) {
            true => ", { color: \"#000000\" }",
            false => "",
        };
        let (at, secs, mut row) = (onset(self.opening()), self.prefs.text, 0);
        let item = format!("rect({wide}, {high}{look}).at({at}).for({secs}).pos({x}, {y})");
        if !self.graft(|this| row = placed(&mut this.lines, &item, &["stack("])) {
            return;
        }
        self.oblong = None;
        self.await_clip(row, self.lines[row].rfind(&item).unwrap_or(0));
        self.reveal(row);
        self.flash(row, 1);
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        Origami,
        tests::{settle, window},
    };
    use gpui::{Entity, Modifiers, MouseButton, TestAppContext, VisualTestContext, point};
    use std::fs;

    const SRC: &str = "stack(\n  color(\"#203040\").for(4),\n)";

    fn open<'a>(cx: &'a mut TestAppContext, name: &str, src: &str) -> (Entity<Origami>, &'a mut VisualTestContext) {
        let (view, cx) = window(cx, name, src);
        view.update_in(cx, |o, window, _| window.focus(&o.focus));
        cx.run_until_parked();
        (view, cx)
    }

    fn hold(view: &Entity<Origami>, cx: &mut VisualTestContext, spots: &[(f32, f32)]) {
        let sheet = view.update(cx, |o, _| o.sheet());
        let at = |(x, y): (f32, f32)| sheet.origin + point(sheet.size.width * x, sheet.size.height * y);
        cx.simulate_mouse_down(at(spots[0]), MouseButton::Left, Modifiers::default());
        for spot in &spots[1..] {
            cx.simulate_mouse_move(at(*spot), MouseButton::Left, Modifiers::default());
        }
    }

    fn drop(view: &Entity<Origami>, cx: &mut VisualTestContext, (x, y): (f32, f32)) {
        let sheet = view.update(cx, |o, _| o.sheet());
        let at = sheet.origin + point(sheet.size.width * x, sheet.size.height * y);
        cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
    }

    fn drag(view: &Entity<Origami>, cx: &mut VisualTestContext, spots: &[(f32, f32)]) {
        hold(view, cx, spots);
        drop(view, cx, spots[spots.len() - 1]);
    }

    // with the rectangle tool on, by its key in either keyboard mode or from the + menu, a drag in the picture writes a rect
    // where it was dragged, at the playhead, selected and as one undo step, and the tool goes off
    #[gpui::test]
    fn draws_a_rectangle(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "oblong-draws", SRC);
        let want = SRC.replace(",\n)", ",\n  rect(960, 270).at(1.23).for(3).pos(0.25, 0.5),\n)");
        for way in ["mouse", "vim", "menu"] {
            view.update(cx, |o, cx| {
                (o.t, o.mouse) = (1.239, way != "vim");
                o.menu = if way == "menu" { "+" } else { "" };
                cx.notify();
            });
            cx.run_until_parked();
            match cx.debug_bounds("add-rectangle") {
                Some(item) => cx.simulate_click(item.center(), Modifiers::default()),
                None => cx.simulate_keystrokes("r"),
            }
            view.update(cx, |o, _| assert!(o.oblong.is_some() && o.menu.is_empty(), "{way}"));
            hold(&view, cx, &[(0.25, 0.5), (0.9, 0.9), (0.75, 0.75)]);
            view.update(cx, |o, _| assert_eq!((o.lines.join("\n").as_str(), o.spanning()), (SRC, true)));
            drop(&view, cx, (0.75, 0.75));
            view.update(cx, |o, _| {
                assert_eq!(
                    (o.lines.join("\n"), o.past.len(), o.oblong.is_none()),
                    (want.clone(), 1, true),
                    "{way}"
                );
                assert_eq!(fs::read_to_string(&o.script).unwrap(), format!("{want}\n"));
            });
            settle(&view, cx);
            view.update(cx, |o, _| {
                let c = o.focused().unwrap();
                assert_eq!((c.label.as_str(), c.w, c.h, Some(c.z)), ("rect", 960, 270, o.sel), "{way}");
            });
            cx.simulate_keystrokes("cmd-z");
            settle(&view, cx);
            view.update(cx, |o, _| {
                assert_eq!((o.lines.join("\n").as_str(), o.past.len()), (SRC, 0), "{way}")
            });
        }
    }

    // a rectangle dragged in any direction covers the same place, one dragged past the edge of the picture stops exactly at
    // the edge, and its size is in the pixels of the project
    #[gpui::test]
    fn rectangles_cover_what_was_dragged(cx: &mut TestAppContext) {
        let (a, b, c, d) = ((0.25, 0.25), (0.75, 0.25), (0.75, 0.75), (0.25, 0.75));
        for (n, (size, from, to, want)) in [
            ((1920, 1080), a, c, "rect(960, 540).at(0).for(3).pos(0.25, 0.25)"),
            ((1920, 1080), c, a, "rect(960, 540).at(0).for(3).pos(0.25, 0.25)"),
            ((1920, 1080), b, d, "rect(960, 540).at(0).for(3).pos(0.25, 0.25)"),
            ((1920, 1080), d, b, "rect(960, 540).at(0).for(3).pos(0.25, 0.25)"),
            ((640, 360), a, c, "rect(320, 180).at(0).for(3).pos(0.25, 0.25)"),
            ((1080, 1920), c, a, "rect(540, 960).at(0).for(3).pos(0.25, 0.25)"),
            ((3840, 2160), a, c, "rect(1920, 1080).at(0).for(3).pos(0.25, 0.25)"),
            ((1920, 1080), (0.5, 0.5), (1.2, 1.2), "rect(960, 540).at(0).for(3).pos(0.5, 0.5)"),
            ((1920, 1080), (0.5, 0.5), (-0.2, -0.2), "rect(960, 540).at(0).for(3).pos(0, 0)"),
            ((1920, 1080), (0.3337, 0.), (1.2, 1.), "rect(1279, 1080).at(0).for(3).pos(0.334, 0)"),
        ]
        .into_iter()
        .enumerate()
        {
            let src = format!("settings({{ size: [{}, {}] }})\n{SRC}", size.0, size.1);
            let (view, cx) = open(cx, &format!("oblong-covers-{n}"), &src);
            cx.simulate_keystrokes("r");
            drag(&view, cx, &[from, to]);
            view.update(cx, |o, _| assert_eq!(o.lines[3], format!("  {want},"), "{size:?} {from:?} {to:?}"));
        }
    }

    // a click without a drag, or a drag that never enters the picture, writes nothing and leaves the tool on; escape turns it
    // off, in the middle of a drag r does too, and the other drawing tools take its place
    #[gpui::test]
    fn nothing_is_drawn_without_a_drag(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "oblong-nothing", SRC);
        cx.simulate_keystrokes("r");
        for spots in [
            &[(0.5, 0.5)][..],
            &[(0.5, 0.5), (0.501, 0.501)],
            &[(0.5, 0.5), (0.8, 0.5)],
            &[(0.2, -0.005), (0.8, -0.01)],
        ] {
            drag(&view, cx, spots);
            view.update(cx, |o, _| {
                assert_eq!((o.lines.join("\n").as_str(), o.past.len()), (SRC, 0), "{spots:?}");
                assert!(
                    o.oblong.is_some() && !o.spanning() && o.note.starts_with("drag in the picture"),
                    "{spots:?}"
                );
            });
        }
        cx.simulate_keystrokes("escape");
        view.update(cx, |o, _| assert!(o.oblong.is_none()));
        cx.simulate_keystrokes("r");
        for key in ["escape", "r"] {
            view.update(cx, |o, _| o.oblong = Some(vec![]));
            hold(&view, cx, &[(0.2, 0.2), (0.8, 0.8)]);
            cx.simulate_keystrokes(key);
            view.update(cx, |o, _| assert!(o.oblong.is_none(), "{key}"));
            drop(&view, cx, (0.8, 0.8));
        }
        view.update(cx, |o, _| {
            assert_eq!((o.lines.join("\n").as_str(), o.past.len()), (SRC, 0));
            for other in [Origami::pen, Origami::comment, Origami::quill] {
                (o.pen, o.commenting, o.trace) = (false, false, None);
                o.oblong();
                other(o);
                assert!(o.oblong.is_none());
                o.oblong();
                assert!(o.oblong.is_some() && !o.pen && !o.commenting && o.trace.is_none());
                o.oblong();
            }
        });
    }

    // the rectangle is black on a white picture, so it can be seen, and drawing one while a conflict is open leaves the code
    // alone and says why
    #[gpui::test]
    fn rectangles_show_and_wait_for_a_conflict(cx: &mut TestAppContext) {
        let path = crate::tests::scratch("oblong-shows").join("edit.js");
        fs::write(&path, crate::tests::WHITE).unwrap();
        let (view, cx) = crate::tests::shown(cx, true, |app, cx| app.open(path, cx));
        cx.run_until_parked();
        view.update(cx, |o, _| {
            assert!(o.image.is_some());
            let old = o.lines.clone();
            (o.rifts, o.clash) = (vec![(2, 1, 0)], true);
            for clash in [true, false] {
                o.oblong = Some(vec![(0.25, 0.25), (0.75, 0.75)]);
                o.lay_oblong();
                if clash {
                    assert!(o.lines == old && o.note.starts_with("the file changed on disk"), "{}", o.note);
                    (o.rifts, o.clash, o.oblong) = (vec![], false, None);
                }
            }
            let made = "  rect(960, 540, { color: \"#000000\" }).at(0).for(3).pos(0.25, 0.25),";
            assert!(o.lines.iter().any(|l| l == made), "{:?}", o.lines);
        });
    }

    // the + menu shows the keys that text and rectangle have in settings, and none for a tool without a key
    #[gpui::test]
    fn the_menu_shows_the_tool_keys(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "oblong-keys", SRC);
        view.update(cx, |o, _| {
            assert_eq!([o.opener("type", "T"), o.opener("rectangle", "R")], ["T", "R"]);
            o.prefs.assign("split", "r");
            assert_eq!([o.opener("type", "T"), o.opener("rectangle", "R")], ["T", ""]);
            o.mouse = false;
            assert_eq!(o.opener("rectangle", "R"), "R");
        });
    }

    fn draw(view: &Entity<Origami>, cx: &mut VisualTestContext, tool: &str) {
        view.update(cx, |o, cx| match tool {
            "rect" => {
                o.oblong = Some(vec![(0.25, 0.25), (0.75, 0.75)]);
                o.lay_oblong();
            }
            "path" => {
                o.trace = Some(vec![(0.2, 0.2), (0.8, 0.2), (0.5, 0.8)]);
                o.ink(false);
            }
            _ => o.print(o.sheet().center(), cx),
        });
    }

    fn picked(o: &Origami) -> Option<String> {
        let line = o.lines[o.opened()?.home as usize - 1].trim();
        Some(line.into())
    }

    // what the rectangle tool, the pencil and the type tool add is selected once the script is read, also with unsaved
    // typing, after a change from outside and in any layout; until then nothing is, and delete leaves the other clips
    #[gpui::test]
    fn drawings_select_what_they_wrote(cx: &mut TestAppContext) {
        let typed = SRC.replace(",\n)", ",\n  text(\"typed\").for(4),\n)");
        let row = "stack(color(\"#203040\").for(4), text(\"\u{e9}t\u{e9}\").for(4))";
        for (n, (way, src)) in [
            ("typed", SRC),
            ("outside", SRC),
            ("", row),
            ("", "cat(\n  color(\"#203040\").for(4),\n  text(\"b\").for(4),\n)"),
        ]
        .into_iter()
        .enumerate()
        {
            for tool in ["rect", "path", "text"] {
                let (view, cx) = open(cx, &format!("oblong-picks-{n}-{tool}"), src);
                settle(&view, cx);
                view.update(cx, |o, cx| match way {
                    "typed" => (o.lines, o.dirty) = (typed.lines().map(String::from).collect(), true),
                    "outside" => {
                        fs::write(&o.script, &typed).unwrap();
                        o.load(cx);
                    }
                    _ => {}
                });
                draw(&view, cx, tool);
                view.update(cx, |o, cx| {
                    let lines = o.lines.clone();
                    o.seek(1.);
                    assert!(o.sel.is_none() && o.focused().is_none(), "{way} {tool} {src}");
                    o.delete(cx);
                    assert_eq!(o.lines, lines, "{way} {tool} {src}");
                });
                settle(&view, cx);
                view.update(cx, |o, _| {
                    let c = o.opened().unwrap_or_else(|| panic!("nothing selected: {way} {tool} {src}"));
                    let made = match tool {
                        "rect" => c.label == "rect",
                        "path" => c.label == "shape",
                        _ => c.src == "text",
                    };
                    assert!(made, "{way} {tool} {src}: {} {}", c.label, c.src);
                });
            }
        }
    }

    // of two rectangles drawn before the script is read the last one is selected, not the first when only that one is read
    #[gpui::test]
    fn the_last_rectangle_is_selected(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "oblong-two", SRC);
        settle(&view, cx);
        draw(&view, cx, "rect");
        view.update(cx, |o, cx| {
            o.load(cx);
            o.oblong = Some(vec![(0., 0.), (0.5, 0.5)]);
            o.lay_oblong();
        });
        cx.run_until_parked();
        view.update(cx, |o, _| assert!(o.tl.clips.len() == 3 || o.focused().is_none()));
        settle(&view, cx);
        view.update(cx, |o, _| {
            assert_eq!(o.tl.clips.len(), 3);
            assert_eq!(picked(o).unwrap(), "rect(960, 540).at(0).for(3).pos(0, 0),");
        });
    }

    // a drawing tool that is on, also in the middle of a drag, goes off when another project opens, which stays as it was
    #[gpui::test]
    fn opening_a_project_puts_the_tool_down(cx: &mut TestAppContext) {
        let path = crate::tests::scratch("oblong-second").join("edit.js");
        fs::write(&path, SRC).unwrap();
        for tool in [Origami::oblong, Origami::pen, Origami::quill] {
            let (view, cx) = open(cx, "oblong-first", SRC);
            view.update(cx, |o, _| tool(o));
            if view.update(cx, |o, _| o.oblong.is_some()) {
                hold(&view, cx, &[(0.2, 0.2), (0.8, 0.8)]);
            }
            view.update(cx, |o, cx| o.open(path.clone(), cx));
            view.update(cx, |o, _| assert!(o.oblong.is_none() && !o.pen && o.trace.is_none()));
            drop(&view, cx, (0.8, 0.8));
            settle(&view, cx);
            assert_eq!(fs::read_to_string(&path).unwrap(), SRC);
        }
    }

    // a rectangle can be drawn in a script without clips, at the size the project gets; in a broken script nothing is
    // written and the status bar shows its error
    #[gpui::test]
    fn draws_in_an_empty_script(cx: &mut TestAppContext) {
        for (n, (src, want)) in [
            ("", Some("rect(960, 540)")),
            ("// notes", Some("rect(960, 540)")),
            ("settings({ size: [1080, 1920] })", Some("rect(540, 960)")),
            ("stack(", None),
        ]
        .into_iter()
        .enumerate()
        {
            let path = crate::tests::scratch(&format!("oblong-empty-{n}")).join("edit.js");
            fs::write(&path, src).unwrap();
            let (view, cx) = crate::tests::shown(cx, true, |o, cx| o.open(path, cx));
            settle(&view, cx);
            cx.simulate_keystrokes("r");
            drag(&view, cx, &[(0.25, 0.25), (0.75, 0.75)]);
            view.update(cx, |o, _| match want {
                Some(want) => assert!(o.lines.join("\n").contains(want), "{src}: {:?} {}", o.lines, o.note),
                None => assert_eq!((o.lines.join("\n").as_str(), &o.note), (src, &o.err)),
            });
            settle(&view, cx);
            view.update(cx, |o, _| match want {
                Some(_) => assert!(o.err.is_empty() && o.opened().is_some_and(|c| c.label == "rect"), "{src} {}", o.err),
                None => assert!(!o.err.is_empty()),
            });
        }
    }

    // a key pressed in the middle of a drag finishes the rectangle first and then does what it does
    #[gpui::test]
    fn keys_finish_the_drag(cx: &mut TestAppContext) {
        let want = SRC.replace(",\n)", ",\n  rect(960, 540).at(0).for(3).pos(0.25, 0.25),\n)");
        for (key, want) in [("f", want.as_str()), ("left", &want), ("cmd-z", SRC), ("backspace", SRC)] {
            let (view, cx) = open(cx, &format!("oblong-keys-{key}"), SRC);
            settle(&view, cx);
            cx.simulate_keystrokes("r");
            hold(&view, cx, &[(0.25, 0.25), (0.75, 0.75)]);
            cx.simulate_keystrokes(key);
            for _ in 0..3 {
                view.update_in(cx, |o, window, cx| o.resume(window, cx));
                settle(&view, cx);
            }
            view.update(cx, |o, _| {
                assert_eq!((o.lines.join("\n").as_str(), o.oblong.is_none()), (want, true), "{key}")
            });
            drop(&view, cx, (0.75, 0.75));
            view.update(cx, |o, _| assert_eq!(o.lines.join("\n"), want, "{key}"));
        }
    }
}
