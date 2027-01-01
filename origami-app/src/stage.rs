use crate::{
    Origami,
    clip::cut,
    grip,
    motion::{Form, Pull, amend, assign, secs},
    scene::stroke,
    view::{INK, TEXT},
};
use gpui::{Bounds, Pixels, Point, Window, point, px, quad, rgb, size};
use origami_engine::{
    Look, corners,
    notes::{inside, within},
    place, seat,
};
use origami_lang::{Clip, Kind, Val};

pub type Quad = ((f64, f64), (f64, f64), f64);

pub struct Marks {
    pub grips: Option<bool>,
    pub corners: [(f64, f64); 4],
    path: Vec<(f64, f64)>,
    keys: Vec<(f64, f64)>,
}

pub fn letterbox(room: Bounds<Pixels>, pad: f32, (iw, ih): (usize, usize)) -> Bounds<Pixels> {
    let (w, h, iw, ih) = (
        f32::from(room.size.width),
        f32::from(room.size.height),
        iw.max(1) as f32,
        ih.max(1) as f32,
    );
    let k = ((w - 2. * pad) / iw).min((h - 2. * pad) / ih).max(0.);
    let at = room.origin + point(px((w - iw * k) / 2.), px((h - ih * k) / 2.));
    Bounds::new(at, size(px(iw * k), px(ih * k)))
}

pub fn share(sheet: Bounds<Pixels>, at: Point<Pixels>) -> (f64, f64) {
    let part = |a: Pixels, from: Pixels, wide: Pixels| (f32::from(a - from) / f32::from(wide).max(1e-6)) as f64;
    (
        part(at.x, sheet.origin.x, sheet.size.width),
        part(at.y, sheet.origin.y, sheet.size.height),
    )
}

pub fn rest(from: f64, by: f64, wide: f64) -> f64 {
    ((from + by).clamp(-wide / 2., 1. - wide / 2.) * 1e3).round() / 1e3
}

pub fn drag(text: &str, from: usize, kind: Kind, to: [Option<f64>; 2], (t, len, fps): (f64, f64, f64)) -> String {
    let mut out = text.to_string();
    for (name, v) in ["x", "y"].into_iter().zip(to) {
        if let Some(new) = v.and_then(|v| amend(&out, from, kind, name, |old| assign(old, t, v, len, fps))) {
            out = new;
        }
    }
    out
}

fn loose(c: &Clip) -> bool {
    c.video
        && match c.kind {
            Kind::Text | Kind::Rect | Kind::Line | Kind::Path | Kind::Star => true,
            Kind::Color | Kind::Sound => false,
            _ => c.scale != Val::Fixed(1.) || c.pos != (None, None) || c.depth.is_some(),
        }
}

pub fn draw(marks: &Marks, sheet: Bounds<Pixels>, window: &mut Window) {
    let to = |&(x, y): &(f64, f64)| sheet.origin + point(sheet.size.width * x as f32, sheet.size.height * y as f32);
    let (mut gap, mut dots, path) = (0., vec![], marks.path.iter().map(to).collect::<Vec<_>>());
    for w in path.windows(2) {
        let (dx, dy) = (f32::from(w[1].x - w[0].x), f32::from(w[1].y - w[0].y));
        let far = dx.hypot(dy);
        while gap < far {
            dots.push(w[0] + point(px(dx * gap / far), px(dy * gap / far)));
            gap += 6.;
        }
        gap -= far;
    }
    for (spots, r, rim) in [(dots, 1., 0.), (marks.keys.iter().map(to).collect(), 4., 1.)] {
        let rect = |at: Point<Pixels>| Bounds::new(at - point(px(r), px(r)), size(px(2. * r), px(2. * r)));
        let boxes: Vec<Bounds<Pixels>> = spots.into_iter().map(rect).collect();
        if let Some(all) = boxes.iter().copied().reduce(|a, b| a.union(&b)) {
            window.paint_layer(all.dilate(px(1.)), |window| {
                for b in boxes {
                    window.paint_quad(quad(b, px(r), rgb(TEXT), px(rim), rgb(INK), Default::default()));
                }
            });
        }
    }
    stroke(window, 1., rgb(TEXT), |line| {
        line.add_polygon(&marks.corners.each_ref().map(to), true)
    });
    if let Some(free) = marks.grips {
        grip::draw(marks.corners.each_ref().map(to), free, window);
    }
}

impl Origami {
    pub fn sheet(&self) -> Bounds<Pixels> {
        let size = (self.tl.size.0 as usize, self.tl.size.1 as usize);
        letterbox(self.stage, if self.full { 0. } else { 12. }, size)
    }

    pub fn quad(&self, c: &Clip) -> Quad {
        let (size, i) = ((self.tl.size.0 as f64, self.tl.size.1 as f64), self.frame(c) as usize);
        let ((tw, th, ..), q) = (place(c, size, 1.), c.scale.at(i) / c.scale.max());
        (seat(c, size, (tw, th), i as f64), (tw * q, th * q), c.rotate.at(i))
    }

    fn deep(&self, c: &Clip) -> Option<[(f64, f64); 4]> {
        let size = (self.tl.size.0 as f64, self.tl.size.1 as f64);
        c.depth.as_ref().and_then(|_| corners(&self.tl, c, self.t, size, 1., None))
    }

    pub fn views(&self) -> bool {
        self.tl.clips.iter().any(|c| c.depth.is_some())
    }

    pub fn view(&mut self) {
        self.look = match self.look {
            None => Some(Look::Free(-35., -20.)),
            Some(Look::Free(..)) => Some(Look::Top),
            Some(Look::Top) => Some(Look::Front),
            Some(Look::Front) => Some(Look::Side),
            Some(Look::Side) => None,
        };
        self.shown = None;
    }

    pub fn orbit(&mut self, at: Point<Pixels>) {
        if let (Some((from, yaw, pitch)), Some(Look::Free(..))) = (self.orbit, self.look) {
            let by = |a: Pixels, b: Pixels| f32::from(a - b) as f64 * 0.4;
            self.look = Some(Look::Free(yaw - by(at.x, from.x), (pitch - by(at.y, from.y)).clamp(-89., 89.)));
            self.shown = None;
        }
    }

    pub fn turned(&self, c: &Clip) -> impl Fn((f64, f64)) -> (f64, f64) + use<> {
        let ((w, h), ((cx, cy), _, deg)) = ((self.tl.size.0 as f64, self.tl.size.1 as f64), self.quad(c));
        let (sin, cos) = deg.to_radians().sin_cos();
        move |(x, y)| ((cx + x * cos - y * sin) / w, (cy + x * sin + y * cos) / h)
    }

    pub fn carried(&self, c: &Clip) -> impl Fn((f64, f64)) -> (f64, f64) + use<> {
        let still = Clip {
            pos: (None, None),
            ..c.clone()
        };
        let ((w, h), (cx, cy)) = ((self.tl.size.0 as f64, self.tl.size.1 as f64), self.quad(&still).0);
        let (turn, by) = (self.turned(c), c.scale.at(self.frame(c) as usize));
        move |(x, y)| turn(((x * w - cx) * by, (y * h - cy) * by))
    }

    pub fn hit(&self, at: Point<Pixels>) -> Option<Clip> {
        let (x, y) = share(self.sheet(), at);
        let at = (x * self.tl.size.0 as f64, y * self.tl.size.1 as f64);
        let hit = |c: &&&Clip| {
            loose(c)
                && match c.depth {
                    Some(_) => self.deep(c).is_some_and(|q| within(q, at)),
                    None => inside(self.quad(c), at),
                }
        };
        self.under().iter().rev().find(hit).map(|c| (*c).clone())
    }

    pub fn clasp(&mut self, at: Point<Pixels>) -> bool {
        if self.clutch(at) {
            return true;
        }
        let (sheet, (w, h)) = (self.sheet(), (self.tl.size.0 as f64, self.tl.size.1 as f64));
        let Some(c) = self.hit(at) else {
            return false;
        };
        if self.sel != Some(c.z) {
            self.pick(c.z);
        }
        self.single(c.z);
        if c.depth.is_some() {
            return true;
        }
        let berth = match self.berth(&c) {
            Ok(berth) => berth,
            Err(why) => {
                self.note = why;
                return true;
            }
        };
        let (rows, (mid, wide, _)) = (self.rows(&c), self.quad(&c));
        let gain = [sheet.size.width, sheet.size.height].map(|s| 1. / f32::from(s).max(1.) as f64);
        if self.offset(&c).is_some_and(|at| self.adrift(&c, &self.lines.join("\n"), at)) {
            let from = [mid.0 / w, mid.1 / h].map(Some);
            self.seize(at, [gain[0], gain[1], 0.], Pull::Place(from, [0.; 2], true, berth));
            return true;
        }
        let from = ["x", "y"].map(|n| rows.iter().find(|r| r.name == n && r.form.free()).map(|r| r.now));
        let from = berth.map_or(from, |p| p.from);
        self.seize(
            at,
            [gain[0], gain[1], 0.],
            Pull::Place(from, [wide.0 / w, wide.1 / h], false, berth),
        );
        true
    }

    pub fn marks(&self) -> Option<Marks> {
        let c = self.opened().filter(|c| (loose(c) || self.sized(c)) && self.within(c))?;
        let ((w, h), (len, fps)) = ((self.tl.size.0 as f64, self.tl.size.1 as f64), (cut(c).1, self.fps()));
        if c.depth.is_some() {
            return Some(Marks {
                grips: None,
                corners: self.deep(c)?.map(|(x, y)| (x / w, y / h)),
                path: vec![],
                keys: vec![],
            });
        }
        let ((tw, th, ..), (_, (bw, bh), _), turn) = (place(c, (w, h), 1.), self.quad(c), self.turned(c));
        let corner = |(x, y): (f64, f64)| turn((x * bw / 2., y * bh / 2.));
        let at = |i: usize| {
            let (x, y) = seat(c, (w, h), (tw, th), i as f64);
            (x / w, y / h)
        };
        let rows = self.rows(c);
        let keyed = rows.iter().filter(|r| ["x", "y"].contains(&r.name)).filter_map(|r| match &r.form {
            Form::Keyed(keys) => Some(keys),
            _ => None,
        });
        let keys: Vec<(f64, f64)> = keyed.flatten().map(|k| at((secs(&k.time, len) * fps).round() as usize)).collect();
        let frames = if keys.is_empty() { 0 } else { (len * fps).ceil() as usize };
        Some(Marks {
            grips: self.grips(c),
            corners: [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)].map(corner),
            path: (0..frames).map(at).collect(),
            keys,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn room(x: f32, y: f32, w: f32, h: f32) -> Bounds<Pixels> {
        Bounds::new(point(px(x), px(y)), size(px(w), px(h)))
    }

    // the preview picture is fitted inside its panel, and a pointer position maps to the matching spot in the picture
    #[test]
    fn pointer_maps_through_the_letterbox() {
        let wide = letterbox(room(0., 68., 1000., 520.), 10., (800, 400));
        assert_eq!(wide, room(10., 83., 980., 490.));
        let tall = letterbox(room(10., 20., 400., 900.), 0., (960, 540));
        assert_eq!(tall, room(10., 357.5, 400., 225.));
        assert_eq!(letterbox(room(0., 0., 10., 10.), 12., (960, 540)).size, size(px(0.), px(0.)));
        let at = |b: Bounds<Pixels>, x: f32, y: f32| share(b, point(px(x), px(y)));
        assert_eq!(
            (at(tall, 10., 357.5), at(tall, 410., 582.5), at(tall, 210., 470.)),
            ((0., 0.), (1., 1.), (0.5, 0.5))
        );
        assert_eq!(at(tall, 110., 301.25), (0.25, -0.25));
        let portrait = letterbox(room(0., 0., 800., 600.), 0., (540, 960));
        assert_eq!((portrait, at(portrait, 400., 150.)), (room(231.25, 0., 337.5, 600.), (0.5, 0.25)));
    }

    // clicking in the preview hits a clip only inside its box, including when the box is rotated
    #[test]
    fn hits_turned_boxes() {
        let flat = ((100., 50.), (80., 20.), 0.);
        assert!(inside(flat, (139., 59.)) && !inside(flat, (141., 50.)) && !inside(flat, (100., 61.)));
        let turned = ((100., 50.), (80., 20.), 90.);
        assert!(inside(turned, (100., 89.)) && inside(turned, (109., 12.)) && !inside(turned, (139., 50.)));
        let tilted = ((0., 0.), (100., 10.), 45.);
        assert!(inside(tilted, (30., 30.)) && !inside(tilted, (30., -30.)));
        let leaning = [(10., 10.), (90., 30.), (80., 70.), (0., 50.)];
        assert!(within(leaning, (45., 40.)) && !within(leaning, (80., 15.)) && !within(leaning, (5., 60.)));
    }

    // the selected clip stays selected while the playhead moves, also away from it, so a split cuts that clip and not another
    // one there, and it is let go when j and k choose a track
    #[gpui::test]
    fn moving_the_playhead_keeps_the_clip(cx: &mut gpui::TestAppContext) {
        let src = "stack(\n  color(\"#ffffff\").for(9),\n  text(\"a\").at(1).for(3),\n)";
        let (view, cx) = crate::tests::window(cx, "stage-held", src);
        cx.run_until_parked();
        view.update_in(cx, |o, window, _| {
            window.focus(&o.focus);
            o.mouse = false;
            o.seek(1.);
            o.sel = Some(0);
            o.step(15.);
            assert_eq!((o.sel, o.focused().map(|c| c.z)), (Some(0), Some(0)));
            o.sel = Some(1);
            o.step(15.);
            assert_eq!((o.sel, o.focused().map(|c| c.z)), (Some(1), Some(1)));
        });
        cx.simulate_keystrokes("j");
        view.update(cx, |o, _| {
            assert_eq!((o.sel, o.focused().map(|c| c.z)), (None, Some(0)));
            o.sel = Some(1);
            o.split();
            assert!(
                o.lines
                    .join("\n")
                    .contains("text(\"a\").at(1).for(1),\n  text(\"a\").at(2).for(2),"),
                "{:?}",
                o.lines
            );
        });
        crate::tests::settle(&view, cx);
        view.update_in(cx, |o, _, cx| {
            assert_eq!(o.sel.map(|z| (z, o.tl.clips[z as usize].start)), Some((2, 2.)));
            o.delete(cx);
        });
        crate::tests::settle(&view, cx);
        view.update(cx, |o, _| {
            assert_eq!(o.lines.join("\n"), src.replace(".for(3)", ".for(1)"));
            o.sel = Some(1);
            o.seek(5.);
            assert_eq!(o.sel, Some(1));
        });
    }

    // a clicked clip is the one Delete, Duplicate and Adjust use after steps, jumps and playing, until Escape or a click on
    // an empty part lets it go, and then nothing is deleted before the playhead moves; without a click the clip under the
    // playhead counts; a click on another clip's line of code goes over to that clip
    #[gpui::test]
    fn the_clicked_clip_stays(cx: &mut gpui::TestAppContext) {
        use gpui::{Modifiers, MouseButton, point, px};
        let src = "cat(\n  text(\"a\").for(2),\n  text(\"b\").for(2),\n  text(\"c\").for(2),\n)";
        let (view, cx) = crate::tests::window(cx, "stage-clicked", src);
        cx.run_until_parked();
        view.update_in(cx, |o, window, cx| {
            window.focus(&o.focus);
            cx.notify();
        });
        cx.run_until_parked();
        let press = |cx: &mut gpui::VisualTestContext, at| {
            cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
            cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
        };
        let on = |cx: &mut gpui::VisualTestContext| view.update(cx, |o, _| (o.sel, o.focused().map(|c| c.z)));
        let first = cx.debug_bounds("clip-0").unwrap();
        press(cx, first.center());
        for keys in ["right right", "down", "end", "home left", "l k", "down down"] {
            cx.simulate_keystrokes(keys);
            assert_eq!(on(cx), (Some(0), Some(0)), "{keys}");
        }
        let line = cx.debug_bounds("line-3").unwrap();
        press(cx, line.center());
        assert_eq!(on(cx), (Some(1), Some(1)));
        press(cx, first.center());
        view.update(cx, |o, _| (o.adjust, o.prefs.panel) = (true, true));
        assert!(!view.update(cx, |o, _| o.whole));
        cx.simulate_keystrokes("escape");
        assert_eq!((on(cx), view.update(cx, |o, _| o.adjust)), ((Some(0), Some(0)), false));
        cx.simulate_keystrokes("escape");
        assert_eq!(on(cx), (None, None));
        cx.simulate_keystrokes("backspace");
        assert_eq!(view.update(cx, |o, _| o.lines.join("\n")), src);
        cx.simulate_keystrokes("left");
        assert_eq!(on(cx), (None, Some(0)));
        press(cx, first.center());
        press(cx, point(first.center().x, first.bottom() + px(40.)));
        assert_eq!(on(cx), (None, None));
        press(cx, first.center());
        cx.simulate_keystrokes("end backspace");
        crate::tests::settle(&view, cx);
        assert_eq!(
            view.update(cx, |o, _| o.lines.join("\n")),
            src.replace("  text(\"a\").for(2),\n", "")
        );
    }

    // adding a file from Assets lets go of a clip clicked elsewhere, so Delete right after it never takes that one
    #[gpui::test]
    fn an_added_file_lets_go(cx: &mut gpui::TestAppContext) {
        let dir = crate::tests::scratch("stage-added");
        crate::tests::film(&dir.join("v.mp4"), "color=red:s=64x36:r=30:d=2", &[]);
        let path = dir.join("edit.js");
        std::fs::write(&path, "stack(\n  text(\"a\").for(2),\n  text(\"b\").for(2).at(2),\n)").unwrap();
        let (view, cx) = crate::tests::shown(cx, true, |o, cx| o.open(path, cx));
        crate::tests::settle(&view, cx);
        view.update(cx, |o, cx| {
            o.single(0);
            o.seek(3.);
            assert_eq!(o.sel, Some(0));
            o.put_down(dir.join("v.mp4"), None, cx);
        });
        for _ in 0..200 {
            crate::tests::settle(&view, cx);
            if view.update(cx, |o, _| o.tl.clips.len() == 3) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        view.update(cx, |o, _| {
            assert_eq!((o.tl.clips.len(), o.sel), (3, None), "{}", o.note);
            assert_eq!(o.focused().map(|c| c.name()), Some("v".into()));
        });
    }

    // with nothing clicked no command leaves a clip selected for good: after a split, an undo, a dissolve and an undone copy,
    // stepping or playing on makes Delete act on the clip under the playhead again, while a clicked clip stays selected
    // through all of them, and so do a new copy and a half that is then clicked; a step taken before the script is read
    // counts too, and a drag taken back with Escape makes nothing permanent
    #[gpui::test]
    fn commands_select_nothing_for_good(cx: &mut gpui::TestAppContext) {
        let pair = "cat(\n  text(\"a\").for(4),\n  text(\"b\").for(5),\n)";
        let acts: [(&str, &str, f64, &str); 6] = [
            ("cat(\n  text(\"a\").for(9),\n)", "3 s 5 s", 4., "a 3"),
            (pair, "1 s cmd-z", 6., "b 4"),
            (pair, "1 cmd-t", 7., "b 4"),
            (pair, "1 cmd-t cmd-z", 7., "b 4"),
            (pair, "1 cmd-d cmd-z", 6., "b 4"),
            (pair, "1 s", 6., "b 4"),
        ];
        for (n, (src, keys, to, want)) in acts.iter().enumerate() {
            for (clicked, plays) in [(false, false), (false, true), (true, false)] {
                let (view, cx) = crate::tests::window(cx, "stage-loose", src);
                cx.run_until_parked();
                view.update_in(cx, |o, window, _| {
                    window.focus(&o.focus);
                    if clicked {
                        o.single(0);
                    }
                });
                for key in keys.split(' ') {
                    match key.parse() {
                        Ok(t) => view.update(cx, |o, _| o.seek(t)),
                        Err(_) => cx.simulate_keystrokes(key),
                    }
                    for _ in 0..3 {
                        crate::tests::settle(&view, cx);
                    }
                }
                view.update_in(cx, |o, window, cx| match plays {
                    true => {
                        (o.cued, o.player) = (false, Some((std::time::Instant::now(), *to, None)));
                        o.tick(window, cx);
                    }
                    false => o.seek(*to),
                });
                view.update(cx, |o, _| {
                    let on = o.focused().map(|c| format!("{} {}", c.name(), crate::clip::between(c).start));
                    assert_eq!(
                        (o.sel.is_some(), on.as_deref() == Some(want)),
                        (clicked, !clicked),
                        "{n} {plays} {on:?}"
                    );
                    o.player = None;
                });
            }
        }
        let (view, cx) = crate::tests::window(cx, "stage-copy", pair);
        cx.run_until_parked();
        view.update(cx, |o, _| {
            o.seek(1.);
            o.twin();
        });
        crate::tests::settle(&view, cx);
        view.update(cx, |o, _| {
            o.seek(10.);
            assert_eq!(o.opened().map(|c| c.start), Some(4.));
        });
        view.update(cx, |o, _| {
            o.unpick();
            o.seek(1.);
            o.split();
            o.seek(6.);
        });
        crate::tests::settle(&view, cx);
        view.update(cx, |o, _| {
            assert_eq!(o.sel, None);
            o.split();
        });
        crate::tests::settle(&view, cx);
        view.update(cx, |o, _| {
            let half = o.sel.unwrap();
            o.single(half);
            o.seek(1.);
            assert_eq!(o.sel, Some(half));
        });
        let (view, cx) = crate::tests::window(cx, "stage-quick", acts[0].0);
        cx.run_until_parked();
        for t in [3., 5.] {
            view.update(cx, |o, _| {
                o.seek(t);
                o.split();
                assert!(o.follow.is_some());
                if t == 5. {
                    o.step(-1.);
                }
            });
            crate::tests::settle(&view, cx);
        }
        view.update(cx, |o, cx| {
            assert_eq!(o.focused().map(|c| c.start), Some(3.));
            o.seek(3.5);
            o.split();
            cx.notify();
        });
        crate::tests::settle(&view, cx);
        let (at, held) = view.update(cx, |o, _| (o.focused().unwrap().start, o.sel));
        assert_eq!((at, held.is_some()), (3.5, true));
        let far = cx.debug_bounds("clip-0").unwrap().center();
        let (left, plain) = (gpui::MouseButton::Left, gpui::Modifiers::default());
        cx.simulate_mouse_down(far, left, plain);
        cx.simulate_mouse_move(far + gpui::point(gpui::px(90.), gpui::px(0.)), left, plain);
        view.update_in(cx, |o, window, _| window.focus(&o.focus));
        cx.simulate_keystrokes("escape");
        view.update(cx, |o, _| {
            assert_eq!(o.sel, held);
            o.seek(8.);
            assert_eq!(o.sel, None);
        });
    }

    // a click on a clip's line of code selects that clip, also when the one selected before is at the same time or several
    // are selected, and it then stays selected; a line that is no clip changes nothing; the
    // Motion tab opens the clip's properties
    #[gpui::test]
    fn a_line_selects_its_clip(cx: &mut gpui::TestAppContext) {
        let src = "stack(\n  text(\"a\").for(4),\n  text(\"b\").for(4),\n  text(\"c\").for(1).at(5),\n)";
        let (view, cx) = crate::tests::window(cx, "stage-line", src);
        cx.run_until_parked();
        let line = cx.debug_bounds("line-3").unwrap().center();
        view.update(cx, |o, _| (o.motion, o.sel) = (true, Some(0)));
        cx.simulate_click(line, gpui::Modifiers::default());
        view.update(cx, |o, _| {
            assert_eq!((o.sel, o.open.contains(&1)), (Some(1), true));
            o.motion = false;
        });
        for many in [vec![], vec![0, 2]] {
            for (line, want, t) in [("line-1", Some(2), 2.), ("line-3", Some(1), 0.), ("line-4", Some(2), 5.)] {
                view.update(cx, |o, _| {
                    (o.sel, o.many) = (Some(2), many.clone());
                    o.seek(2.);
                });
                let at = cx.debug_bounds(line).unwrap().center();
                cx.simulate_click(at, gpui::Modifiers::default());
                view.update(cx, |o, _| {
                    let kept = if line == "line-1" { many.clone() } else { vec![] };
                    assert_eq!((o.sel, o.many.clone(), o.t), (want, kept, t), "{line}");
                    o.seek(4.5);
                    assert_eq!(o.sel, want, "{line}");
                });
            }
        }
    }

    // S cuts at the playhead: the selected clip when the playhead is in it, one of several selected when it is in that one,
    // or else the clip under the playhead, and then the clicked clip stays selected, also when undo takes the cut back;
    // the menu of a clip never cuts another one
    #[gpui::test]
    fn a_split_goes_to_the_playhead(cx: &mut gpui::TestAppContext) {
        let row = |name: &str, len: &str| format!("  text(\"{name}\").for({len}),\n");
        let whole = [row("a", "2"), row("b", "2"), row("c", "2")];
        let half = |name: &str| [row(name, "1"), row(name, "1")].concat();
        let inline = "cat(text(\"a\").for(2), text(\"b\").for(2), text(\"c\").for(2))";
        let split = [&whole[0], &half("b"), &whole[2]].map(String::as_str).concat();
        let src = format!("cat(\n{})", whole.concat());
        let within = inline.replace("text(\"b\").for(2)", "text(\"b\").for(1), text(\"b\").for(1)");
        for (src, sel, want, name, start) in [
            (&src[..], Some(2), format!("cat(\n{split})"), "c", 4.),
            (&src, Some(0), format!("cat(\n{split})"), "a", 0.),
            (&src, Some(1), format!("cat(\n{split})"), "b", 3.),
            (&src, None, format!("cat(\n{split})"), "", 0.),
            (inline, Some(2), within, "c", 4.),
        ] {
            let (view, cx) = crate::tests::window(cx, "stage-cut", src);
            cx.run_until_parked();
            view.update(cx, |o, _| {
                o.sel = sel;
                o.seek(3.);
                o.split();
                assert_eq!((o.lines.join("\n"), o.note.as_str()), (want.clone(), ""), "{sel:?}");
            });
            let picked = |cx: &mut gpui::VisualTestContext| {
                crate::tests::settle(&view, cx);
                view.update(cx, |o, _| {
                    o.seek(5.5);
                    o.opened().map(|c| (c.name(), c.start))
                })
            };
            let want = Some((name.to_string(), start)).filter(|_| sel.is_some());
            assert_eq!(picked(cx), want, "{sel:?}");
            view.update(cx, |o, _| o.undo());
            if name != "b" {
                assert_eq!(picked(cx), want, "{sel:?}");
            }
        }
        let (view, cx) = crate::tests::window(
            cx,
            "stage-cut-many",
            "stack(\n  text(\"a\").for(4),\n  text(\"b\").for(4),\n  text(\"c\").for(1).at(5),\n)",
        );
        cx.run_until_parked();
        view.update(cx, |o, _| {
            (o.sel, o.many) = (Some(2), vec![1, 2]);
            o.seek(2.);
            o.split();
            assert!(o.lines[2..4].iter().all(|l| l.contains("text(\"b\").")), "{:?}", o.lines);
        });
        crate::tests::settle(&view, cx);
        view.update(cx, |o, cx| {
            o.single(3);
            (o.menu, o.pin) = ("clip", gpui::point(gpui::px(200.), gpui::px(700.)));
            cx.notify();
        });
        cx.run_until_parked();
        let was = view.update(cx, |o, _| o.lines.clone());
        let at = cx.debug_bounds("menu-split").unwrap().center();
        cx.simulate_click(at, gpui::Modifiers::default());
        view.update(cx, |o, _| {
            assert_eq!((&o.lines, o.note.as_str()), (&was, "put the playhead inside the clip to split it"))
        });
    }

    // a split selects the second half on any frame, also one that falls between two decimals, and undoing it selects the
    // clip that was split, or keeps another clip picked since
    #[gpui::test]
    fn split_halves_stay_picked(cx: &mut gpui::TestAppContext) {
        let src = "stack(\n  color(\"#fff\").for(9),\n  text(\"a\").for(9),\n  text(\"b\").for(9),\n)";
        for frame in [20., 21., 22., 60.] {
            let (view, cx) = crate::tests::window(cx, "stage-halves", src);
            cx.run_until_parked();
            view.update(cx, |o, _| {
                o.seek(frame / 30.);
                o.sel = Some(1);
                o.split();
            });
            let picked = |cx: &mut gpui::VisualTestContext| {
                crate::tests::settle(&view, cx);
                view.update(cx, |o, _| (o.sel, o.opened().map(|c| (c.start * 30.).round())))
            };
            assert_eq!(picked(cx), (Some(2), Some(frame)));
            view.update(cx, |o, _| o.undo());
            assert_eq!(picked(cx), (Some(1), Some(0.)));
            view.update(cx, |o, _| o.redo());
            assert_eq!(picked(cx), (Some(2), Some(frame)));
            view.update(cx, |o, _| (o.sel, o.t) = (Some(3), 0.));
            view.update(cx, |o, _| o.undo());
            assert_eq!(picked(cx), (Some(2), Some(0.)));
            view.update(cx, |o, cx| o.delete(cx));
            assert_eq!(
                view.update(cx, |o, _| o.lines.join("\n")),
                src.replace("  text(\"b\").for(9),\n", "")
            );
        }
    }

    // the second half is found by its name and time: behind a matte, and after another edit before the script is read again
    #[gpui::test]
    fn split_halves_are_found_by_name(cx: &mut gpui::TestAppContext) {
        let src = "const m = rect(90, 90)\nstack(\n  text(\"a\").for(9)MATTE,\n  text(\"b\").for(9),\n  text(\"c\").for(9),\n)";
        for (matte, gone) in [("", false), ("", true), (".matte(m)", false)] {
            let (view, cx) = crate::tests::window(cx, "stage-named", &src.replace("MATTE", matte));
            cx.run_until_parked();
            view.update(cx, |o, cx| {
                o.seek(2. / 3.);
                o.sel = o.tl.clips.iter().find(|c| c.name() == "a").map(|c| c.z);
                o.split();
                if gone {
                    o.delete(cx);
                }
            });
            crate::tests::settle(&view, cx);
            let picked = |o: &Origami| o.opened().map(|c| (c.name(), (c.start * 30.).round()));
            view.update(cx, |o, _| {
                assert_eq!(picked(o), Some(("a".into(), 20.)), "{matte} {gone}");
                assert!(o.marks().is_some());
                o.undo();
                if gone {
                    o.undo();
                }
            });
            crate::tests::settle(&view, cx);
            view.update(cx, |o, _| assert_eq!(picked(o), Some(("a".into(), 0.)), "{matte} {gone}"));
        }
    }

    // pieces with one name: undoing a split near the end of the first selects that piece, not the short one after it, and
    // undoing a long move keeps the piece that was moved
    #[gpui::test]
    fn pieces_of_one_name_stay_apart(cx: &mut gpui::TestAppContext) {
        let src = "const t = text(\"t\")\nstack(\n  t.for(10),\n  t.for(1).at(10),\n)";
        let (view, cx) = crate::tests::window(cx, "stage-pieces", src);
        cx.run_until_parked();
        let picked = |cx: &mut gpui::VisualTestContext| {
            crate::tests::settle(&view, cx);
            view.update(cx, |o, _| o.opened().map(|c| (c.start.round(), c.end.round())))
        };
        view.update(cx, |o, _| {
            o.seek(9.);
            o.sel = Some(0);
            o.split();
        });
        assert_eq!(picked(cx), Some((9., 10.)));
        view.update(cx, |o, _| o.undo());
        assert_eq!(picked(cx), Some((0., 10.)));
        view.update(cx, |o, _| {
            o.sel = Some(1);
            o.change(|o| o.lines[3] = "  t.for(1).at(1),".into());
        });
        assert_eq!(picked(cx), Some((1., 2.)));
        view.update(cx, |o, _| o.undo());
        assert_eq!(picked(cx), Some((10., 11.)));
    }

    // of two layers with one name and the same times, splitting the upper one selects its own second half, and a dissolve on
    // the clip does not hide the half
    #[gpui::test]
    fn halves_stay_on_their_layer(cx: &mut gpui::TestAppContext) {
        let layers = "stack(\n  rect(90, 90).for(9),\n  rect(40, 40).for(9),\n)";
        let joined = "cat(\n  color(\"#111\").for(9),\n  dissolve(1),\n  color(\"#222\").for(9),\n)";
        for (src, picks) in [(layers, vec![(0, 1), (2, 3)]), (joined, vec![(0, 1)])] {
            let (view, cx) = crate::tests::window(cx, "stage-layers", src);
            cx.run_until_parked();
            for (z, want) in picks {
                view.update(cx, |o, _| {
                    o.seek(4.);
                    o.sel = Some(z);
                    o.split();
                    assert_eq!(o.note, "");
                });
                crate::tests::settle(&view, cx);
                assert_eq!(view.update(cx, |o, _| o.sel), Some(want), "{src}");
            }
        }
    }

    // a click on an empty part of the picture plays and stops, and a drag that misses a clip's box does neither
    #[gpui::test]
    fn missed_drags_do_not_play(cx: &mut gpui::TestAppContext) {
        use gpui::{Modifiers, MouseButton};
        let (view, cx) = crate::tests::window(cx, "stage-press", "stack(\n  color(\"#ffffff\").for(5),\n)");
        cx.run_until_parked();
        let at = view.update(cx, |o, cx| {
            o.mouse = true;
            cx.notify();
            o.sheet().center()
        });
        cx.run_until_parked();
        for (by, plays) in [(40., false), (0., true), (40., true), (1., false)] {
            let to = at + point(px(by), px(0.));
            cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
            cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
            cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
            assert_eq!(view.update(cx, |o, _| o.player.is_some()), plays, "{by}");
        }
    }

    // a clip dragged in the preview cannot be dropped completely outside the frame
    #[test]
    fn drops_stay_in_the_frame() {
        assert_eq!(
            (rest(0.4, 0.12345, 0.2), rest(0.4, -9., 0.2), rest(0.4, 9., 0.2)),
            (0.523, -0.1, 0.9)
        );
        assert_eq!((rest(0.1, 0., 0.), rest(0.5, 2., 3.)), (0.1, -0.5));
    }

    // dragging a clip in the preview rewrites only its position in the script, as a keyframe when it is animated,
    // and a drag that changes nothing leaves the script alone
    #[test]
    fn drags_rewrite_pos() {
        let src = "const shot = color(\"#203040\").for(6)
const tag = text(\"holger\", {
  background: \"#0008\",
}).for(6)
const keyed = text(\"k\").for(6)
  .pos(keys([0, 0.11], [3, 0.27]), 0.4)
const both = rect(40, 20).pos(keys([0, 0.1], [\"50%\", 0.2]), keys([0, 0.5]))
const note = caption(\"typed\").pos(null, t => t)
stack(shot, tag, keyed, both, note)";
        let on = |row: usize, kind, to, t| {
            let from = src.lines().take(row).map(|l| l.len() + 1).sum();
            let out = drag(src, from, kind, to, (t, 6., 30.));
            let changed: Vec<String> = out
                .lines()
                .zip(src.lines())
                .filter(|(a, b)| a != b)
                .map(|(a, _)| a.into())
                .collect();
            assert_eq!(out.lines().count(), src.lines().count());
            changed.join("|")
        };
        let to = [Some(0.3), Some(0.62)];
        assert_eq!(on(1, Kind::Text, to, 2.), "}).for(6).pos(0.3, 0.62)");
        assert_eq!(on(4, Kind::Text, to, 3.), "  .pos(keys([0, 0.11], [3, 0.3]), 0.62)");
        assert_eq!(on(4, Kind::Text, to, 1.5), "  .pos(keys([0, 0.11], [1.5, 0.3], [3, 0.27]), 0.62)");
        assert_eq!(
            on(6, Kind::Rect, to, 3.),
            "const both = rect(40, 20).pos(keys([0, 0.1], [\"50%\", 0.3]), keys([0, 0.5], [3, 0.62]))"
        );
        assert_eq!(
            on(7, Kind::Text, [Some(0.3), None], 0.),
            "const note = caption(\"typed\").pos(0.3, t => t)"
        );
        assert_eq!(on(7, Kind::Text, [None, None], 0.), "");
        assert_eq!(on(4, Kind::Text, [Some(0.27), Some(0.4)], 3.), "");
        let shape = "const shape = path([\n  [0.25, 0.25], [0.75, 0.25], [0.5, 0.75],\n], { curve: true })";
        assert_eq!(drag(shape, 0, Kind::Path, to, (0., 6., 30.)), format!("{shape}.pos(0.3, 0.62)"));
    }
    // a selected clip keyed hundreds of times draws its dotted motion path over the preview quickly
    #[gpui::test]
    fn long_paths_draw_quickly(cx: &mut gpui::TestAppContext) {
        let keys: Vec<String> = (0..400).map(|i| format!("[{}, {}]", i as f64 * 0.15, i % 2)).collect();
        let src = format!("rect(80, 80).pos(keys({}), 0.5).for(60)", keys.join(", "));
        let (view, cx) = crate::tests::window(cx, "long-paths", &src);
        view.update(cx, |o, cx| {
            (o.sel, o.t) = (Some(o.tl.clips[0].z), 1.);
            cx.notify();
        });
        cx.run_until_parked();
        let at = crate::tests::spent();
        view.update(cx, |_, cx| cx.notify());
        cx.run_until_parked();
        let most = if cfg!(debug_assertions) { 2. } else { 0.2 };
        assert!(crate::tests::spent() - at < most);
    }

    // the box around a clip with its own frame rate stays where the clip is drawn until its next picture
    #[gpui::test]
    fn stepped_boxes_hold(cx: &mut gpui::TestAppContext) {
        for flat in ["", ".depth(0)"] {
            let src = format!("stack(rect(90, 90).centered().pos(keys([0, 0], [1, 1]), 0.5).fps(10).for(2){flat})");
            let (view, cx) = crate::tests::window(cx, "stepped-box", &src);
            view.update(cx, |o, _| {
                let mut left = |f: f64| {
                    o.t = f / 30.;
                    let c = &o.tl.clips[0];
                    o.deep(c).map_or_else(|| o.quad(c).0.0 - o.quad(c).1.0 / 2., |q| q[0].0)
                };
                let at = [3., 4., 5., 6.].map(&mut left);
                assert!((at[0] - (192. - 45.)).abs() < 0.01 && at[1] == at[0] && at[2] == at[0], "{at:?}");
                assert!((at[3] - at[0] - 192.).abs() < 0.01, "{at:?}");
            });
        }
    }

    // on a clip with its own frame rate the value shown is the one drawn, and a drag or a new key changes the picture
    // that is held, while a clip without one is keyed at the playhead
    #[gpui::test]
    fn stepped_clips_are_edited_where_they_hold(cx: &mut gpui::TestAppContext) {
        let edits: [(&str, [f64; 5]); 3] = [
            ("", [30., 31., 32., 34., 35.]),
            (".fps(10)", [30., 30., 30., 33., 33.]),
            (".fps(12)", [30., 30., 30., 33., 35.]),
        ];
        for (step, holds) in edits {
            for flat in ["", ".depth(0)"] {
                let (chain, line) = (format!("0.5){step}.for(3){flat})"), "stack(rect(90, 90).centered().pos(");
                let src = format!("{line}keys([0, 0.1], [1, 0.5], [2, 0.9]), {chain}");
                let (view, cx) = crate::tests::window(cx, "stepped-edit", &src);
                view.update(cx, |o, _| {
                    let read = |o: &mut Origami| {
                        std::fs::write(&o.script, o.lines.join("\n")).unwrap();
                        o.tl = std::sync::Arc::new(origami_lang::eval(&o.script, false, origami_engine::footprint).unwrap());
                    };
                    let x = |o: &Origami| {
                        let c = &o.tl.clips[0];
                        o.deep(c).map_or_else(|| o.quad(c).0.0, |q| (q[0].0 + q[1].0) / 2.) / 1920.
                    };
                    o.sel = Some(o.tl.clips[0].z);
                    for (f, hold) in [30., 31., 32., 34., 35.].into_iter().zip(holds) {
                        o.t = f / 30.;
                        let (was, c) = (x(o), o.tl.clips[0].clone());
                        let now = o.rows(&c).iter().find(|r| r.name == "x").unwrap().now;
                        assert!((now - was).abs() < 1e-3, "{src} at {f}: {now} {was}");
                        for pull in [Pull::Place([Some(now), None], [0.1; 2], false, None), Pull::Field("x", now)] {
                            o.seize(point(px(0.), px(0.)), [0.01; 3], pull);
                            o.slide(point(px(10.), px(0.)));
                            read(o);
                            assert!((x(o) - was - 0.1).abs() < 1e-3, "{} at {f}", o.lines[0]);
                            o.lines = vec![src.clone()];
                            read(o);
                        }
                        if f > 30. {
                            o.pin("x");
                            let at = (hold / 30. * 1e3_f64).round() / 1e3;
                            match hold == 30. {
                                true => assert_eq!(o.lines[0], format!("{line}keys([0, 0.1], [2, 0.9]), {chain}")),
                                false => assert!(o.lines[0].contains(&format!("[1, 0.5], [{at}, ")), "{}", o.lines[0]),
                            }
                            o.lines = vec![src.clone()];
                            read(o);
                        }
                    }
                });
            }
        }
    }
}
