use crate::{
    Origami,
    clip::cut,
    motion::{Form, Pull, amend, assign, secs},
    view::{INK, TEXT},
};
use gpui::{Bounds, PathBuilder, Pixels, Point, Window, point, px, quad, rgb, size};
use origami_engine::{Look, corners, place, seat};
use origami_lang::{Clip, Kind, Val};

type Quad = ((f64, f64), (f64, f64), f64);

pub struct Marks {
    corners: [(f64, f64); 4],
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

fn inside(((cx, cy), (w, h), deg): Quad, (x, y): (f64, f64)) -> bool {
    let ((sin, cos), (dx, dy)) = (deg.to_radians().sin_cos(), (x - cx, y - cy));
    (dx * cos + dy * sin).abs() <= w / 2. && (dy * cos - dx * sin).abs() <= h / 2.
}

fn within(q: [(f64, f64); 4], (x, y): (f64, f64)) -> bool {
    let side = |i: usize| {
        let (a, b) = (q[i], q[(i + 1) % 4]);
        (b.0 - a.0) * (y - a.1) - (b.1 - a.1) * (x - a.0) >= 0.
    };
    (1..4).all(|i| side(i) == side(0))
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
    let mut line = PathBuilder::stroke(px(1.));
    line.add_polygon(&marks.corners.each_ref().map(to), true);
    if let Ok(line) = line.build() {
        window.paint_path(line, rgb(TEXT));
    }
}

impl Origami {
    pub fn sheet(&self) -> Bounds<Pixels> {
        let size = (self.tl.size.0 as usize, self.tl.size.1 as usize);
        letterbox(self.stage, if self.full { 0. } else { 12. }, size)
    }

    fn quad(&self, c: &Clip) -> Quad {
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
        let (sheet, (w, h)) = (self.sheet(), (self.tl.size.0 as f64, self.tl.size.1 as f64));
        let Some(c) = self.hit(at) else {
            return false;
        };
        if self.sel != Some(c.z) {
            self.pick(c.z);
        }
        if c.depth.is_some() {
            return true;
        }
        let (rows, (_, wide, _)) = (self.rows(&c), self.quad(&c));
        let from = ["x", "y"].map(|n| rows.iter().find(|r| r.name == n && r.form.free()).map(|r| r.now));
        let gain = [sheet.size.width, sheet.size.height].map(|s| 1. / f32::from(s).max(1.) as f64);
        self.seize(at, [gain[0], gain[1], 0.], Pull::Place(from, [wide.0 / w, wide.1 / h]));
        true
    }

    pub fn marks(&self) -> Option<Marks> {
        let c = self.opened().filter(|c| loose(c) && c.start <= self.t && self.t < c.end)?;
        let ((w, h), (len, fps)) = ((self.tl.size.0 as f64, self.tl.size.1 as f64), (cut(c).1, self.fps()));
        if c.depth.is_some() {
            return Some(Marks {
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
                        for pull in [Pull::Place([Some(now), None], [0.1; 2]), Pull::Field("x", now)] {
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
