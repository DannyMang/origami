use crate::{
    Origami,
    feel::lit,
    pen::onset,
    scene::stroke,
    stage::{rest, share},
    tune::blank,
    view::{BLUE, INK, TEXT},
    voice::{defined, last, placed, seam, top},
};
use gpui::{Bounds, Context, Div, Pixels, Point, Stateful, Window, point, prelude::*, px, quad, rgb, size};

fn drawn(lines: &mut Vec<String>, points: &[(f64, f64)], (open, black): (bool, bool), when: &str) -> (usize, String) {
    let code = blank(&lines.join("\n"));
    let taken = |n: &String| code.split(|c: char| !c.is_alphanumeric() && c != '_' && c != '$').any(|w| w == n);
    let name = (1..)
        .map(|n| if n == 1 { "shape".into() } else { format!("shape{n}") })
        .find(|n| !taken(n))
        .unwrap_or_default();
    let (at, pair) = (seam(lines, last(lines).unwrap_or(lines.len())), |p: &(f64, f64)| {
        format!("[{}, {}]", rest(p.0, 0., 0.), rest(p.1, 0., 0.))
    });
    let rows = points
        .chunks(3)
        .map(|c| format!("  {},", c.iter().map(pair).collect::<Vec<_>>().join(", ")));
    let head = format!("const {name} = path([");
    let look = [open.then_some("curve: true, width: 4"), black.then_some("color: \"#000000\"")];
    let tail = match look.into_iter().flatten().collect::<Vec<_>>().join(", ") {
        none if none.is_empty() => "])".into(),
        some => format!("], {{ {some} }})"),
    };
    let made = [head].into_iter().chain(rows).chain([tail, String::new()]);
    lines.splice(at..at, made);
    placed(lines, &format!("{name}{when}"), &["stack("]);
    (at, name)
}

fn named(lines: &[String], name: &str) -> Option<usize> {
    let made = |l: &String| {
        defined(l)
            .and_then(|r| r.strip_prefix(name))
            .is_some_and(|r| r.trim_start().starts_with('='))
    };
    lines.iter().position(|l| !name.is_empty() && made(l))
}

fn owner(lines: &[String], row: usize) -> Option<String> {
    let head = lines.get(..=row)?.iter().rev().find(|l| top(l) && !l.trim().is_empty())?;
    let rest = defined(head)?;
    Some(rest.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect())
}

fn pairs(lines: &[String]) -> Vec<(f64, f64)> {
    let end = lines.iter().position(|l| l.starts_with(']')).unwrap_or(0);
    let text = lines[..=end.min(lines.len() - 1)].join(" ");
    let pair = |s: &str| {
        let (x, y) = s.split(']').next()?.split_once(',')?;
        Some((x.trim().parse().ok()?, y.trim().parse().ok()?))
    };
    text.split('[').filter_map(pair).collect()
}

pub fn trail(points: &[(f64, f64)], sheet: Bounds<Pixels>, window: &mut Window, closed: bool) {
    let to = |&(x, y): &(f64, f64)| sheet.origin + point(sheet.size.width * x as f32, sheet.size.height * y as f32);
    let spots: Vec<Point<Pixels>> = points.iter().map(to).collect();
    if spots.len() > 1 {
        stroke(window, 1.5, rgb(BLUE), |line| line.add_polygon(&spots, closed));
    }
    for (i, at) in spots.iter().enumerate() {
        let r = if i == 0 { 5. } else { 3. };
        let b = Bounds::new(*at - point(px(r), px(r)), size(px(2. * r), px(2. * r)));
        window.paint_quad(quad(
            b,
            px(if i == 0 { r } else { 0. }),
            rgb(TEXT),
            px(1.),
            rgb(INK),
            Default::default(),
        ));
    }
}

impl Origami {
    pub fn quill(&mut self) {
        (self.pen, self.oblong, self.trace) = (false, None, self.trace.take().xor(Some(vec![])));
        if self.trace.is_some() {
            self.note = "click around the shape \u{b7} click the first point to close, or press enter for a line \u{b7} esc cancels".into();
        }
    }

    pub fn ink(&mut self, open: bool) {
        if self.locked() {
            return;
        }
        let (points, mut made) = (self.trace.take().unwrap_or_default(), Default::default());
        let when = format!(".at({}).for({})", onset(self.opening()), self.prefs.text);
        let middle = |axis: fn(&(f64, f64)) -> f64| {
            let (low, high) = points.iter().map(axis).fold((1., 0.), |(l, h): (f64, f64), v| (l.min(v), h.max(v)));
            (low + high) / 2.
        };
        let black = self.pale((middle(|p| p.0) - 0.125, middle(|p| p.1) - 0.035));
        if !self.graft(|this| made = drawn(&mut this.lines, &points, (open, black), &when)) {
            return;
        }
        let (row, name) = made;
        self.sel = Some(self.tl.clips.len() as u32);
        self.reveal(row);
        self.flash(row, points.len().div_ceil(3) + 2);
        self.note = match open {
            true => format!("{name} is a line on the timeline \u{b7} .shown(keys([0, 0], [1, 1])) draws it on"),
            false => format!("{name} is on the timeline \u{b7} to use it as a matte, delete it there and write clip.matte({name})"),
        };
    }

    pub fn dot(&mut self, at: Point<Pixels>, clicks: usize) {
        let sheet = self.sheet();
        let Some(points) = self.trace.as_mut().filter(|_| sheet.contains(&at)) else {
            return self.note = "click inside the picture to draw the shape".into();
        };
        let first = points
            .first()
            .map(|&(x, y)| sheet.origin + point(sheet.size.width * x as f32, sheet.size.height * y as f32));
        let near = |p: Point<Pixels>| f32::from(p.x - at.x).hypot(f32::from(p.y - at.y)) < 10.;
        if clicks == 2 && points.len() > 1 {
            return self.ink(true);
        }
        if points.len() < 3 || !first.is_some_and(near) {
            return points.push(share(sheet, at));
        }
        self.ink(false);
    }

    pub fn refer(&mut self) {
        let (word, at) = (self.picked(), self.cursor.map_or(0, |c| c.0));
        let name = match named(&self.lines, &word) {
            Some(_) => word,
            None => owner(&self.lines, at).unwrap_or_default(),
        };
        let Some(row) = named(&self.lines, &name) else {
            return;
        };
        let placed = self.tl.clips.iter().filter(|c| c.label == name);
        let first = placed.min_by(|a, b| a.start.total_cmp(&b.start)).map(|c| (c.z, c.start));
        let shape = Some(pairs(&self.lines[row..])).filter(|p| p.len() > 2 && self.lines[row].contains("path("));
        if first.is_none() && shape.is_none() {
            return;
        }
        if let Some((z, start)) = first {
            if self.sel != Some(z) {
                self.pick(z);
            }
            self.seek(start);
        }
        let clip = first.and_then(|(z, _)| self.tl.clips.iter().find(|c| c.z == z && c.depth.is_none()));
        self.ghost = match clip {
            Some(c) => shape.map(|points| points.into_iter().map(self.carried(c)).collect()),
            None => shape,
        };
        if self.cursor.is_some_and(|c| c.0 != row) {
            self.reveal(row);
            self.flash(row, 1);
        }
    }

    pub fn tracer(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let (tool, on) = (self.tool("\u{270e}", cx, |t, _, _| t.quill()), self.trace.is_some());
        lit(tool.text_size(px(15.)).when(on, |d| d.text_color(rgb(TEXT))), on)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{Modifiers, TestAppContext, VisualTestContext};
    use std::{env, fs, sync::Arc};

    // the pencil tool drops a point per click in the picture; enter makes a line, clicking the first point closes it,
    // escape cancels, and the shape is written into the script and placed at the playhead, selected, as one undo step; taken
    // off the timeline it still works as a matte
    #[gpui::test]
    fn draws(cx: &mut TestAppContext) {
        let path = env::temp_dir().join("origami-quill-test.js");
        let src = "stack(\n  color(\"#203040\").for(4),\n)";
        fs::write(&path, src).unwrap();
        let tl = origami_lang::eval(&path, false, origami_engine::footprint).unwrap();
        let lines: Vec<String> = src.lines().map(String::from).collect();
        let (view, cx) = crate::tests::shown(cx, true, |app, _| {
            (app.script, app.lines, app.tl) = (path.clone(), lines.clone(), Arc::new(tl))
        });
        cx.run_until_parked();
        let click = |cx: &mut VisualTestContext, x: f32, y: f32| cx.simulate_click(point(px(x), px(y)), Modifiers::default());
        let (mid, bar) = view.update_in(cx, |o, window, _| {
            let (w, h) = (f32::from(window.viewport_size().width), f32::from(window.viewport_size().height));
            ((w - o.side) / 2., h - 28. - o.dock - 17.)
        });
        let mut x = mid + 100.;
        while view.update(cx, |o, _| o.trace.is_none()) {
            x += 4.;
            assert!(x < 2. * mid, "no pencil button");
            click(cx, x, bar);
            view.update(cx, |o, _| o.pen = false);
        }
        let spot = |cx: &mut VisualTestContext, x: f32, y: f32| {
            let sheet = view.update(cx, |o, _| o.sheet());
            let at = sheet.origin + point(sheet.size.width * x, sheet.size.height * y);
            click(cx, f32::from(at.x), f32::from(at.y));
            view.update(cx, |o, _| o.trace.as_ref().map(Vec::len))
        };
        assert_eq!(
            (spot(cx, 0.5, -0.05), spot(cx, 0.2, 0.2), spot(cx, 0.8, 0.2)),
            (Some(0), Some(1), Some(2))
        );
        assert_eq!(spot(cx, 0.2, 0.2), Some(3));
        cx.simulate_keystrokes("escape");
        assert_eq!(view.update(cx, |o, _| (o.trace.clone(), o.lines.clone())), (None, lines.clone()));
        view.update(cx, |o, _| o.quill());
        assert_eq!((spot(cx, 0.2, 0.2), spot(cx, 0.8, 0.6)), (Some(1), Some(2)));
        cx.simulate_keystrokes("enter");
        let line = view.update(cx, |o, _| (o.trace.clone(), o.lines[1..3].join("")));
        assert_eq!(line, (None, "  [0.2, 0.2], [0.8, 0.6],], { curve: true, width: 4 })".into()));
        cx.simulate_keystrokes("cmd-z");
        assert_eq!(view.update(cx, |o, _| o.lines.clone()), lines);
        view.update(cx, |o, _| {
            o.t = 1.239;
            o.quill()
        });
        assert_eq!(
            (spot(cx, 0.25, 0.25), spot(cx, 0.75, 0.25), spot(cx, 0.5, 0.75)),
            (Some(1), Some(2), Some(3))
        );
        assert_eq!(spot(cx, 0.25, 0.25), None);
        let want = "const shape = path([\n  [0.25, 0.25], [0.75, 0.25], [0.5, 0.75],\n])\n\nstack(\n  color(\"#203040\").for(4),\n  shape.at(1.23).for(3),\n)";
        assert_eq!(view.update(cx, |o, _| (o.lines.join("\n"), o.past.len())), (want.to_string(), 1));
        let clip = view.update(cx, |o, cx| {
            let tl = origami_lang::eval(&path, false, origami_engine::footprint).unwrap();
            assert_eq!(tl.clips.len(), 2);
            let clip = tl
                .clips
                .iter()
                .find(|c| Some(c.z) == o.sel)
                .map(|c| (c.label.clone(), c.start, c.end));
            o.tl = Arc::new(tl);
            o.delete(cx);
            clip
        });
        assert_eq!(clip, Some(("shape".into(), 1.23, 4.23)));
        cx.run_until_parked();
        let matte = view
            .update(cx, |o, _| o.lines.join("\n"))
            .replace(".for(4)", ".for(4).matte(shape)");
        assert_eq!(
            matte,
            want.replace(".for(4)", ".for(4).matte(shape)")
                .replace("  shape.at(1.23).for(3),\n", "")
        );
        assert!(origami_lang::peek(&path, &matte, origami_engine::footprint).is_ok());
        cx.simulate_keystrokes("cmd-z");
        assert_eq!(fs::read_to_string(&path).unwrap(), format!("{want}\n"));
        assert_eq!(view.update(cx, |o, _| o.lit().map(|l| (l.1, l.2))), Some((0, 3)));
        view.update(cx, |o, _| o.glow.as_mut().unwrap().0 -= std::time::Duration::from_secs(3));
        assert_eq!(view.update(cx, |o, _| o.lit()), None);
        let refer = |cx: &mut VisualTestContext| {
            view.update(cx, |o, _| {
                (o.anchor, o.cursor, o.t) = (Some((0, 6)), Some((0, 11)), 0.);
                o.refer();
                (o.ghost.clone(), o.t)
            })
        };
        assert_eq!(refer(cx), (Some(vec![(0.25, 0.25), (0.75, 0.25), (0.5, 0.75)]), 37. / 30.));
        view.update(cx, |o, _| {
            o.lines.push("const wide = 1920".into());
            (o.anchor, o.cursor, o.ghost) = (Some((7, 6)), Some((7, 10)), None);
            o.refer();
            assert_eq!((o.ghost.clone(), o.lit()), (None, None));
            o.lines.pop();
        });
        view.update(cx, |o, _| {
            o.lines.insert(6, "  shape.at(1).for(2),".into());
            fs::write(&o.script, o.lines.join("\n")).unwrap();
            o.tl = Arc::new(origami_lang::eval(&o.script, false, origami_engine::footprint).unwrap());
        });
        assert_eq!(refer(cx), (Some(vec![(0.25, 0.25), (0.75, 0.25), (0.5, 0.75)]), 1.));
        for (row, from, to) in [(0, 0, 5), (0, 14, 18), (1, 0, 40), (3, 0, 19)] {
            let seen = view.update(cx, |o, _| {
                (o.anchor, o.cursor, o.ghost, o.t) = (Some((row, from)), Some((row, to)), None, 0.);
                o.refer();
                (o.ghost.as_ref().map(Vec::len), o.t)
            });
            assert_eq!(seen, (Some(3), 1.), "{row} {from}");
        }
        view.update(cx, |o, _| {
            o.lines.remove(6);
        });
        cx.simulate_keystrokes("escape");
        assert_eq!(view.update(cx, |o, _| o.ghost.clone()), None);
        cx.simulate_keystrokes("cmd-z");
        assert_eq!(view.update(cx, |o, _| o.lines.clone()), lines);
        view.update_in(cx, |o, window, cx| {
            o.flash(0, 1);
            o.glow.as_mut().unwrap().0 -= std::time::Duration::from_secs(3);
            o.tick(window, cx);
            assert!(o.glow.is_none());
        });
    }

    // the outline that a double-click in the code puts on a shape sits where the shape is drawn, moved and scaled too, and
    // goes when the shape is grabbed in the picture or another clip is selected
    #[gpui::test]
    fn outlines_stay_with_their_shape(cx: &mut TestAppContext) {
        let shape = "const shape = path([\n  [0.1, 0.2], [0.3, 0.2], [0.3, 0.6],\n  [0.1, 0.6],\n], { curve: false })";
        let stack = "stack(\n  color(\"#123456\").for(5),\n  shape,\n)";
        for (chain, want) in [
            ("", [(0.1, 0.2), (0.3, 0.6)]),
            (".pos(0.5, 0.4)", [(0.5, 0.4), (0.7, 0.8)]),
            (".pos(0.5, 0.4).scale(0.5)", [(0.5, 0.4), (0.6, 0.6)]),
        ] {
            let (view, cx) = crate::tests::window(cx, "outline", &format!("{shape}{chain}\n{stack}"));
            cx.run_until_parked();
            view.update(cx, |o, _| {
                let refer = |o: &mut Origami| {
                    (o.anchor, o.cursor) = (Some((0, 6)), Some((0, 11)));
                    o.refer();
                    o.ghost.clone().unwrap()
                };
                let ghost = refer(o);
                for (got, want) in [ghost[0], ghost[2]].iter().zip(want) {
                    assert!((got.0 - want.0).hypot(got.1 - want.1) < 2e-3, "{chain}: {ghost:?}");
                }
                let (sheet, (x, y)) = (o.sheet(), want[0]);
                let at = sheet.origin + point(sheet.size.width * (x as f32 + 0.02), sheet.size.height * (y as f32 + 0.02));
                assert!(o.clasp(at));
                assert_eq!((o.sel, &o.ghost), (Some(1), &None));
                refer(o);
                o.pick(0);
                assert_eq!((o.sel, &o.ghost), (Some(0), &None));
            });
        }
    }

    // finishing a shape while a conflict is open leaves the code alone and keeps the points, so it can be finished afterwards
    #[gpui::test]
    fn shapes_wait_for_a_conflict(cx: &mut TestAppContext) {
        let (view, cx) = crate::tests::window(cx, "quill-rift", "\nstack(\n  color(\"#000\").for(4),\n)");
        view.update(cx, |o, _| {
            let lines = o.lines.clone();
            (o.rifts, o.clash) = (vec![(2, 1, 0)], true);
            o.trace = Some(vec![(0.2, 0.2), (0.8, 0.6)]);
            o.ink(true);
            assert_eq!((&o.lines, o.trace.as_ref().map(Vec::len)), (&lines, Some(2)));
            assert!(o.note.starts_with("the file changed on disk"), "{}", o.note);
            (o.rifts, o.clash) = (vec![], false);
            o.ink(true);
            assert_eq!((o.lines[1].as_str(), o.trace.is_none()), ("const shape = path([", true));
        });
    }

    // a shape or line drawn on a white picture is black, so it can be seen, and one drawn on the last frame ends with the
    // video instead of making it longer
    #[gpui::test]
    fn drawings_show_where_they_are_drawn(cx: &mut TestAppContext) {
        for (fill, open, look) in [
            ("ffffff", false, "], { color: \"#000000\" })"),
            ("ffffff", true, "], { curve: true, width: 4, color: \"#000000\" })"),
            ("203040", false, "])"),
        ] {
            let path = crate::tests::scratch("quill-shows").join("edit.js");
            std::fs::write(&path, crate::tests::WHITE.replace("ffffff", fill)).unwrap();
            let (view, cx) = crate::tests::shown(cx, true, |app, cx| app.open(path, cx));
            cx.run_until_parked();
            view.update(cx, |o, _| {
                assert!(o.image.is_some());
                o.t = o.end();
                o.trace = Some(vec![(0.3, 0.3), (0.9, 0.3), (0.9, 0.7)]);
                o.ink(open);
                assert!(o.lines.iter().any(|l| l == look), "{:?}", o.lines);
                assert!(o.lines.iter().any(|l| l.contains("shape.at(2).for(3)")), "{:?}", o.lines);
            });
        }
    }

    // the corners clicked for a closed shape stay straight, so the picture outside its edges is untouched, while a shape
    // drawn before this and a line drawn with the pencil still curve through their points
    #[gpui::test]
    fn corners_stay_straight(cx: &mut TestAppContext) {
        let square = [(0.3, 0.3), (0.7, 0.3), (0.7, 0.7), (0.3, 0.7)];
        let (view, cx) = crate::tests::window(cx, "quill-corners", "stack(\n  color(\"#203040\").for(4),\n)");
        cx.run_until_parked();
        view.update(cx, |o, _| {
            o.trace = Some(square.to_vec());
            o.ink(false);
            let drawn = o.lines.join("\n");
            let rounded = drawn.replace("\n])\n", "\n], { curve: true })\n");
            assert_ne!(drawn, rounded);
            for (src, (long, high)) in [(&drawn, (0.4, 0.4)), (&rounded, (0.5, 0.5))] {
                let tl = origami_lang::peek(&o.script, src, origami_engine::footprint).unwrap();
                let shape = tl.clips.iter().find(|c| c.kind == origami_lang::Kind::Path).unwrap();
                let (_, (w, h), _) = o.quad(shape);
                let seen = (w / tl.size.0 as f64, h / tl.size.1 as f64);
                assert!((seen.0 - long).abs() < 5e-3 && (seen.1 - high).abs() < 5e-3, "{seen:?} {src}");
            }
        });
    }

    // a drawn shape is written into the script under its own name above the last line and placed in it, and a second shape
    // gets another name; an empty script and one without a stack get it too
    #[test]
    fn lands_above_the_last_statement() {
        let mut lines: Vec<String> = "const a = color(\"#000\")\n\nstack(\n  a,\n)".lines().map(String::from).collect();
        let points = [(0.1, 0.2), (0.5, 0.12345), (0.9, 0.2), (0.5, 1.2)];
        let made = |lines: &mut Vec<String>, n: usize, open: bool| drawn(lines, &points[..n], (open, false), ".at(1).for(3)");
        assert_eq!(made(&mut lines, 4, false), (2, "shape".into()));
        assert_eq!(
            lines.join("\n"),
            "const a = color(\"#000\")\n\nconst shape = path([\n  [0.1, 0.2], [0.5, 0.123], [0.9, 0.2],\n  [0.5, 1],\n])\n\nstack(\n  a,\n  shape.at(1).for(3),\n)"
        );
        assert_eq!(made(&mut lines, 3, false), (7, "shape2".into()));
        assert_eq!(lines[7], "const shape2 = path([");
        assert_eq!(lines[12..], ["  a,", "  shape.at(1).for(3),", "  shape2.at(1).for(3),", ")"]);
        for (src, want) in [
            (
                "stack(\n  text(`Hello\nWorld`).for(4),\n)",
                "DEF\nstack(\n  text(`Hello\nWorld`).for(4),\n  shape.at(1).for(3),\n)",
            ),
            (
                "stack(a)\n/* old\nstack(b)\n*/",
                "DEF\nstack(a, shape.at(1).for(3))\n/* old\nstack(b)\n*/",
            ),
            ("let shape = 3\nstack(a)", "let shape = 3\nDEF2\nstack(a, shape2.at(1).for(3))"),
            (
                "function shape() {}\nstack(a)",
                "function shape() {}\nDEF2\nstack(a, shape2.at(1).for(3))",
            ),
            (
                "const b = 1, shape = 2 // shape2\nstack(a)",
                "const b = 1, shape = 2 // shape2\nDEF2\nstack(a, shape2.at(1).for(3))",
            ),
        ] {
            let mut lines: Vec<String> = src.lines().map(String::from).collect();
            made(&mut lines, 2, true);
            let def = |n: &str| format!("const {n} = path([\n  [0.1, 0.2], [0.5, 0.123],\n], {{ curve: true, width: 4 }})\n");
            assert_eq!(lines.join("\n"), want.replace("DEF2", &def("shape2")).replace("DEF", &def("shape")));
        }
        for (src, want) in [("", "shape.at(1).for(3)"), ("cat(a, b)", "stack(cat(a, b), shape.at(1).for(3))")] {
            let mut lines: Vec<String> = src.lines().map(String::from).collect();
            assert_eq!(made(&mut lines, 2, true), (0, "shape".into()));
            let all = format!("const shape = path([\n  [0.1, 0.2], [0.5, 0.123],\n], {{ curve: true, width: 4 }})\n\n{want}");
            assert_eq!(lines.join("\n"), all);
        }
    }
}
