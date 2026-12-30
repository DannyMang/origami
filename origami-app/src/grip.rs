use crate::{
    Origami,
    clip::cut,
    motion::{Pull, assign, makes, name, parse, set, trail, written},
    stage::Quad,
    tune::blank,
    uses::{Step, end, paths},
    view::{BLUE, DIM, INK, TEXT},
};
use gpui::{Bounds, Div, Pixels, Point, Window, div, point, prelude::*, px, quad, rgb, size};
use origami_engine::place;
use origami_lang::{Clip, Kind, Val};

const WAYS: [(f64, f64); 4] = [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)];

pub struct Grip {
    clip: Clip,
    way: (f64, f64),
    quad: Quad,
    hold: Hold,
}

struct Hold {
    maker: usize,
    dial: usize,
    spot: usize,
    fresh: bool,
    from: f64,
    pos: [Option<f64>; 2],
}

fn has(text: &str, step: &Step, op: &str) -> bool {
    step.calls[1..].iter().any(|c| &text[c.0..c.1] == op)
}

fn dial(c: &Clip) -> &'static str {
    if c.kind == Kind::Text { "size" } else { "scale" }
}

fn turn(deg: f64, (x, y): (f64, f64)) -> (f64, f64) {
    let (sin, cos) = deg.to_radians().sin_cos();
    (x * cos - y * sin, x * sin + y * cos)
}

fn held(c: &Clip) -> bool {
    let kind = matches!(
        c.kind,
        Kind::Text | Kind::Rect | Kind::Line | Kind::Path | Kind::Star | Kind::Image | Kind::Video
    );
    kind && c.video && c.depth.is_none() && c.into == 0
}

pub fn draw(at: [Point<Pixels>; 4], free: bool, window: &mut Window) {
    for p in at {
        let b = Bounds::new(p - point(px(3.5), px(3.5)), size(px(7.), px(7.)));
        let (ink, rim) = if free { (TEXT, BLUE) } else { (DIM, INK) };
        window.paint_quad(quad(b, px(0.), rgb(ink), px(1.), rgb(rim), Default::default()));
    }
}

impl Origami {
    pub fn sized(&self, c: &Clip) -> bool {
        held(c) && !self.full && self.player.is_none()
    }

    pub fn grips(&self, c: &Clip) -> Option<bool> {
        let (_, (w, h), _) = self.quad(c);
        let seen = self.sized(c) && w > 0. && h > 0.;
        seen.then(|| self.footing(c).is_ok())
    }

    fn spots(&self) -> Option<[Point<Pixels>; 4]> {
        let (marks, sheet) = (self.marks()?, self.sheet());
        marks.grips?;
        Some(
            marks
                .corners
                .map(|(x, y)| sheet.origin + point(sheet.size.width * x as f32, sheet.size.height * y as f32)),
        )
    }

    pub fn cuffs(&self) -> Vec<Div> {
        let armed = self.pen || self.commenting || self.trace.is_some() || self.look.is_some() || !self.mouse;
        let Some(at) = self.spots().filter(|_| !armed) else {
            return vec![];
        };
        let cuff = |i: usize| {
            let (spot, across) = (at[i] - self.stage.origin, at[i] - at[(i + 2) % 4]);
            let cuff = div().absolute().left(spot.x - px(7.)).top(spot.y - px(7.)).size(px(14.));
            match (across.x > px(0.)) == (across.y > px(0.)) {
                true => cuff.cursor_nwse_resize(),
                false => cuff.cursor_nesw_resize(),
            }
        };
        (0..4).map(cuff).collect()
    }

    pub fn clutch(&mut self, at: Point<Pixels>) -> bool {
        let Some(spots) = self.spots() else { return false };
        let long = (spots[1] - spots[0]).magnitude().max((spots[3] - spots[0]).magnitude());
        let far = |i: &usize| (spots[*i] - at).magnitude();
        let near = (0..4)
            .min_by(|a, b| far(a).total_cmp(&far(b)))
            .filter(|i| far(i) <= (long / 4.).min(8.));
        let (Some(i), Some(c)) = (near, self.opened().cloned()) else {
            return false;
        };
        if self.behind() {
            self.note = self.unread("resize");
            return true;
        }
        let hold = match self.footing(&c) {
            Ok(hold) => hold,
            Err(why) => {
                self.note = why;
                return true;
            }
        };
        let (sheet, (w, h)) = (self.sheet(), (self.tl.size.0 as f64, self.tl.size.1 as f64));
        self.grip = Some(Grip {
            way: WAYS[i],
            quad: self.quad(&c),
            hold,
            clip: c,
        });
        let gain = [w / f32::from(sheet.size.width) as f64, h / f32::from(sheet.size.height) as f64];
        self.seize(at, [gain[0], gain[1], 0.], Pull::Corner);
        true
    }

    fn footing(&self, c: &Clip) -> Result<Hold, String> {
        let (text, name) = (self.lines.join("\n"), c.name());
        let odd = || format!("the {} of {name} is not a plain number, change it in the script", dial(c));
        let (code, home) = (blank(&text), self.offset(c).ok_or_else(odd)?);
        let col = text[home..]
            .char_indices()
            .nth((c.col as usize).saturating_sub(1))
            .map_or(0, |i| i.0);
        let maker = home + col;
        let calls = trail(&code, maker)
            .filter(|m| makes(&text[m[0].0..m[0].1], c.kind))
            .ok_or_else(odd)?;
        let kin = |o: &&Clip| (o.home, o.col, o.kind) == (c.home, c.col, c.kind);
        let kin: Vec<&Clip> = self.tl.clips.iter().filter(kin).collect();
        let many = || {
            format!(
                "{name} is one of {} clips that line {} makes, and a change there would resize them all: write it out on its own to resize it",
                kin.len(),
                c.home
            )
        };
        let mut ways = paths(&code, maker).unwrap_or_default();
        let (known, shared) = (!ways.is_empty(), ways.len() > 1);
        let path = match ways.len() {
            0 if kin.len() > 1 => return Err(many()),
            0 => vec![Step { calls, own: true }],
            1 => ways.remove(0),
            _ if self.sure() != usize::MAX => {
                return Err(format!(
                    "the code has unsaved lines added or removed, cmd+s saves it so you can resize {name}"
                ));
            }
            _ => {
                let line = |p: &Vec<Step>| {
                    let last = p.iter().rev().find(|s| s.own && s.calls.len() > 1).unwrap_or(&p[0]);
                    text[..last.calls[last.calls.len() - 1].1].matches('\n').count() as u32 + 1
                };
                let twins: Vec<usize> = (0..ways.len()).filter(|i| line(&ways[*i]) == c.line).collect();
                let peers: Vec<u32> = kin.iter().filter(|o| o.line == c.line).map(|o| o.z).collect();
                let nth = if twins.len() == 1 {
                    Some(0)
                } else {
                    peers.iter().position(|z| *z == c.z)
                };
                let way = nth.filter(|_| twins.len() == 1 || twins.len() == peers.len()).map(|n| twins[n]);
                let path = ways[way.ok_or_else(many)?].clone();
                let at = path.iter().rfind(|s| s.own).map(|s| s.calls[0].0);
                let holds = |p: &&Vec<Step>| p.iter().any(|s| Some(s.calls[0].0) == at);
                if ways.iter().filter(holds).count() > 1 {
                    return Err(many());
                }
                path
            }
        };
        if shared && c.kind == Kind::Text {
            return Err(format!(
                "the size of {name} is written once for the {} places that use it, write a text( ) of its own to resize it",
                ways.len()
            ));
        }
        let last = path.iter().rposition(|s| s.own).unwrap_or(0);
        let own = |op: &str| path[..=last].iter().rfind(|s| has(&text, s, op));
        let base = if shared { &path[last] } else { &path[0] };
        let i = self.frame(c) as usize;
        let sized = match c.kind {
            Kind::Text => &path[0],
            _ if shared => base,
            _ => own("scale").unwrap_or(base),
        };
        let old = written(&text, &sized.calls, dial(c)).ok_or_else(odd)?;
        let from = match (old.parse(), parse(old)) {
            (Ok(v), _) => v,
            _ if old.is_empty() && c.kind == Kind::Text => c.size,
            _ if old.is_empty() && (known || c.scale == Val::Fixed(1.)) => 1.,
            (_, Some(_)) => {
                let others = path.iter().filter(|s| s.calls[0].0 != sized.calls[0].0).flat_map(|s| &s.calls[1..]);
                let scales = others.filter(|k| &text[k.0..k.1] == "scale");
                let by: Result<f64, _> = scales.map(|k| text[k.1 + 1..k.2].trim().parse::<f64>()).product();
                c.scale.at(i) / by.ok().filter(|by| *by != 0.).ok_or_else(odd)?
            }
            _ => return Err(odd()),
        };
        let placed = path.iter().rfind(|s| has(&text, s, "pos"));
        let spot = placed
            .filter(|s| s.own && (!shared || s.calls[0].0 == base.calls[0].0))
            .unwrap_or(sized);
        let fresh = !has(&text, spot, "pos");
        let outside = placed.is_some_and(|s| !s.own);
        let axis = |name: &str, live: &Option<Val>| {
            let now = live.as_ref().map_or(0., |v| v.at(i));
            let free = match written(&text, &spot.calls, name)? {
                "" if fresh && known => live.as_ref().is_none_or(Val::fixed),
                "" | "null" => live.is_none(),
                old => parse(old).is_some() || old.parse::<f64>().is_ok_and(|v| (v - now).abs() < 1e-6),
            };
            (free && !outside).then_some(now)
        };
        Ok(Hold {
            maker,
            dial: sized.calls[0].0,
            spot: spot.calls[0].0,
            fresh,
            from,
            pos: [axis("x", &c.pos.0), axis("y", &c.pos.1)],
        })
    }

    pub fn stretch(&mut self, (dx, dy): (f64, f64)) {
        let Some(g) = &self.grip else { return };
        let (c, (mid, old, deg)) = (&g.clip, g.quad);
        let Some(at) = self.offset(c) else { return };
        let (frame, fps, i) = ((self.tl.size.0 as f64, self.tl.size.1 as f64), self.fps(), self.frame(c));
        let across = |(w, h): (f64, f64)| turn(deg, (g.way.0 * w, g.way.1 * h));
        let far = across(old);
        let k = 1. + (dx * far.0 + dy * far.1) / (far.0 * far.0 + far.1 * far.1);
        let (least, places) = if c.kind == Kind::Text { (8., 1.) } else { (0.01, 1e3) };
        let to = ((g.hold.from * k).max(g.hold.from.min(least)) * places).round() / places;
        if to == g.hold.from || to <= 0. {
            return;
        }
        let (by, mut new, mut wide) = (to / g.hold.from, c.clone(), None);
        match c.kind {
            Kind::Text => new.size *= by,
            _ => new.scale = Val::Fixed(c.scale.at(i as usize) * by),
        }
        let boxed = |c: &Clip| {
            let ((w, h, ..), q) = (place(c, frame, 1.), c.scale.at(i as usize) / c.scale.max());
            (w * q, h * q)
        };
        if c.kind == Kind::Text && c.wrap > 0. {
            let share = ((c.wrap / frame.0 * by * 1e4).ceil() / 1e4).min(4.);
            let fit = Clip {
                wrap: share * frame.0,
                ..new.clone()
            };
            if boxed(&fit) != boxed(&new) {
                (new, wide) = (fit, Some(share));
            }
        }
        let text = self.lines.join("\n");
        let now = boxed(&new);
        let next = across(now);
        let to_mid = (mid.0 + (next.0 - far.0) / 2., mid.1 + (next.1 - far.1) / 2.);
        let middle = self.adrift(c, &text, at);
        let half = if c.mid || middle { 0. } else { 0.5 };
        let axis = |n: usize| {
            let pick = |p: (f64, f64)| if n == 0 { p.0 } else { p.1 };
            let edge = |mid, size| (pick(mid) - pick(size) * half) / pick(frame);
            let (was, now) = (edge(mid, old), edge(to_mid, now));
            let own = if n == 0 { &c.pos.0 } else { &c.pos.1 };
            if own.is_some() && ((now - was) * pick(frame)).abs() < 0.05 {
                return Ok(None);
            }
            let from = if own.is_some() { g.hold.pos[n] } else { g.hold.pos[n].map(|_| was) };
            from.map(|v| Some(((v + now - was) * 1e4).round() / 1e4)).ok_or(())
        };
        let both = |x: Option<f64>, y: Option<f64>| {
            let whole = g.hold.fresh && (x.is_some() || y.is_some());
            let kept = |new: Option<f64>, own: &Option<Val>, n: usize| match (new, own) {
                (None, Some(_)) if whole => g.hold.pos[n].map(|v| Some((v * 1e4).round() / 1e4)).ok_or(()),
                _ => Ok(new),
            };
            Ok((kept(x, &c.pos.0, 0)?, kept(y, &c.pos.1, 1)?))
        };
        let Ok((x, y)) = axis(0).and_then(|x| both(x, axis(1)?)) else {
            return self.note = format!(
                "the position of {} is set around it or is not a plain number, change its size in the script",
                c.name()
            );
        };
        let len = cut(c).1;
        if wide.is_some() {
            let old = trail(&blank(&text), g.hold.maker).and_then(|calls| written(&text, &calls, "width"));
            if !old.is_some_and(|old| old.is_empty() || old.parse::<f64>().is_ok()) {
                return self.note = format!("the width of {} is not a plain number, change its size in the script", c.name());
            }
        }
        let mut edits = vec![
            (g.hold.spot, "centered", middle.then_some(0.)),
            (g.hold.spot, "x", x),
            (g.hold.spot, "y", y),
            (g.hold.maker, "width", wide),
            (g.hold.dial, dial(c), Some(to)),
        ];
        edits.sort_by_key(|e| std::cmp::Reverse(e.0));
        let mut out = text;
        for (at, name, v) in edits.into_iter().filter_map(|(at, name, v)| Some((at, name, v?))) {
            let Some(calls) = trail(&blank(&out), at) else { return };
            if name == "centered" {
                out.insert_str(end(&calls), ".centered()");
            } else if let Some(new) = set(&out, &calls, name, |old| assign(old, i / fps, v, len, fps)) {
                out = new;
            }
        }
        self.put(&out);
    }

    pub fn adrift(&self, c: &Clip, text: &str, at: usize) -> bool {
        let followed = name(text, at, c.kind).is_some_and(|n| text.contains(&format!("{n}.pos")));
        c.pos == (None, None) && !c.mid && !c.scale.fixed() && !followed
    }
}

#[cfg(test)]
mod tests {
    use crate::Origami;
    use gpui::{Modifiers, MouseButton, Pixels, Point, TestAppContext, point, px};
    use origami_engine::Preview;
    use origami_lang::Kind;
    use std::sync::Arc;

    fn read(o: &mut Origami) {
        std::fs::write(&o.script, o.lines.join("\n")).unwrap();
        o.tl = Arc::new(origami_lang::eval(&o.script, false, origami_engine::footprint).unwrap());
    }

    fn pull(o: &mut Origami, i: usize, by: f32) -> [Point<Pixels>; 4] {
        let at = o.spots().unwrap();
        let out = (at[i] - at[(i + 2) % 4]) * by;
        assert!(o.clasp(at[i]), "{}", o.note);
        o.slide(at[i] + out * 0.5);
        o.slide(at[i] + out);
        o.release();
        read(o);
        at
    }

    // dragging any corner of a title, caption, picture or shape, turned, wrapped, on several rows, keyed or nested, resizes it
    // in proportion, keeps the opposite corner in place, and is one undo step
    #[gpui::test]
    fn corners_resize(cx: &mut TestAppContext) {
        let film = crate::tests::scratch("grip-film").join("v.mp4");
        crate::tests::film(&film, "color=red:s=64x36:r=30:d=4", &[]);
        let video = format!("video({:?})", film.to_string_lossy());
        let placed = format!("{video}.scale(0.4).pos(0.5, 0.1)");
        let clips = [
            "text(\"Day one\", { size: 90 }).for(3)",
            "text(\"Day one\").for(3).pos(0.3, 0.4).rotate(30)",
            "text(\"Day one\\nand two\", { size: 80, background: \"#000\" }).for(3).pos(0.6, 0.6).centered()",
            "text(\"some words that wrap onto rows\", {\n    size: 60,\n    width: 0.3,\n  })\n    .for(3)\n    .pos(0.3, 0.3)",
            "caption(\"we made it\").for(3)",
            "caption(\"a caption long enough to need a second row, as it has far more words than one row can hold\").for(3)",
            "rect(300, 200).for(3)",
            "rect(300, 200).for(3).pos(keys([0, 0.1], [2, 0.5]), 0.3).scale(1.5).rotate(-70)",
            "rect(300, 200).for(3).scale(keys([0, 0.5], [2, 1.5]))",
            "rect(300, 200).for(3).pos(0.2, 0.2).scale(keys([0, 0.5], [2, 1.5]))",
            "line(0.3, 0.3, 0.7, 0.6, { width: 9 }).for(3)",
            "path([[0.3, 0.3], [0.6, 0.35], [0.5, 0.7]]).for(3)",
            "star(5, 200, 90).for(3).pos(0.4, 0.2)",
            &video,
            &placed,
        ];
        for (n, clip) in clips.iter().enumerate() {
            let src = format!("const a = {clip}\nstack(cat(a), color(\"#000\").for(3).opacity(0))");
            let (view, cx) = crate::tests::window(cx, &format!("grip-{n}"), &src);
            cx.run_until_parked();
            view.update(cx, |o, _| {
                o.mouse = true;
                o.t = 1.;
                let z = o.tl.clips.iter().find(|c| c.kind != Kind::Color).unwrap().z;
                o.sel = Some(z);
                for i in 0..4 {
                    for by in [0.3, -0.25] {
                        let was = pull(o, i, by);
                        let (now, far) = (o.spots().unwrap(), (i + 2) % 4);
                        let grew = (now[i] - now[far]).magnitude() / (was[i] - was[far]).magnitude();
                        let off = (now[far] - was[far]).magnitude();
                        assert!(off < 0.8, "{clip} {i} {by}: {off} {:?}", o.lines);
                        assert!((grew - 1. - by as f64).abs() < 0.03, "{clip} {i} {by}: {grew} {:?}", o.lines);
                        assert_eq!(o.past.len(), 1);
                        o.undo();
                        read(o);
                        assert_eq!(o.lines.join("\n"), src);
                    }
                }
            });
        }
    }

    // text changes its size and everything else its scale, a corner that needs no move leaves the position out of it, a key is
    // set at the playhead when the scale has keys, and a size that is a variable changes nothing and says why
    #[gpui::test]
    fn corners_write_plain_calls(cx: &mut TestAppContext) {
        let edits = [
            (
                "text(\"a b c\", { size: 40 }).for(3).pos(0.3, 0.4)",
                2,
                "text(\"a b c\", { size: 60 }).for(3).pos(0.3, 0.4)",
            ),
            (
                "rect(300, 200).for(3).pos(0.3, 0.4)",
                2,
                "rect(300, 200).for(3).pos(0.3, 0.4).scale(1.5)",
            ),
            (
                "rect(192, 108).for(3).pos(0.3, 0.4).scale(keys([0, 1], [2, 1]))",
                0,
                "rect(192, 108).for(3).pos(0.25, 0.35).scale(keys([0, 1], [1, 1.5], [2, 1]))",
            ),
            (
                "rect(192, 108).for(3).scale(keys([0, 1], [2, 2]))",
                2,
                "rect(192, 108).for(3).scale(keys([0, 1], [1, 2.25], [2, 2])).centered().pos(0.5375, 0.5375)",
            ),
            ("text(\"a\", { size: big }).for(3)", 2, ""),
            ("text(\"a\", { size }).for(3)", 2, ""),
            ("rect(300, 200).for(3).pos(big / 90, 0.2)", 0, ""),
        ];
        for (n, (clip, i, want)) in edits.into_iter().enumerate() {
            let src = |clip: &str| format!("const big = 40, size = 40\nstack({clip})");
            let (view, cx) = crate::tests::window(cx, &format!("grip-code-{n}"), &src(clip));
            cx.run_until_parked();
            view.update(cx, |o, _| {
                (o.mouse, o.t, o.sel) = (true, 1., Some(0));
                pull(o, i, 0.5);
                assert_eq!(o.lines.join("\n"), src(if want.is_empty() { clip } else { want }));
                assert_eq!(o.note.contains("not a plain number"), want.is_empty(), "{clip}: {}", o.note);
            });
        }
    }

    // a corner changes only the use that is selected, whatever the shared clip and the groups around it already set: the other
    // clips and the opposite corner stay, undo brings the exact text back, and a corner that cannot do that changes nothing
    // and says why
    #[gpui::test]
    fn corners_change_one_use(cx: &mut TestAppContext) {
        let film = crate::tests::scratch("grip-uses").join("v.mp4");
        crate::tests::film(&film, "color=red:s=64x36:r=30:d=4", &[]);
        let video = format!("const s = video({:?}).trim(0, 3)", film.to_string_lossy());
        let rect = "const s = rect(300, 200).for(3)";
        let cases = [
            (format!("{video}\nstack(\n  s,\n  s.at(3),\n)"), 0, 4, "  s.pos(0, 0).scale(1.5),"),
            (
                format!("{video}\nstack(\n  s,\n  s.at(3),\n)"),
                1,
                4,
                "  s.at(3).pos(0, 0).scale(1.5),",
            ),
            (format!("{video}\nstack(\n  s.scale(3.17),\n)"), 0, 4, "  s.scale(4.755).pos("),
            (
                format!("{video}\nstack(\n  s.scale(3.17),\n  s.at(3),\n)"),
                0,
                4,
                "  s.scale(4.755).pos(",
            ),
            (
                format!("{rect}.scale(0.5).pos(0.2, 0.3)\nstack(s, s.at(3))"),
                0,
                4,
                "stack(s.scale(1.5), s.at(3))",
            ),
            (
                format!("{rect}.pos(0.2, 0.3).centered()\ncat(s, s.rotate(20))"),
                1,
                4,
                "s.rotate(20).pos(",
            ),
            (
                format!("{rect}.scale(keys([0, 0.5], [2, 1.5]))\nstack(s, s.at(3))"),
                0,
                4,
                "stack(s.centered().pos(",
            ),
            (
                format!("{rect}.pos(keys([0, 0.1], [2, 0.5]), 0.3)\nstack(s, s.at(3))"),
                0,
                1,
                "stack(s.scale(1.5), s.at(3))",
            ),
            (format!("{rect}\nconst all = [s, s.at(3)]\nstack(...all)"), 0, 4, "[s.pos("),
            (format!("{rect}\nconst g = stack(s)\nstack(g, g.at(3))"), 0, 0, ""),
            ("const t = text(\"a b\", { size: 40 }).for(3)\nstack(t, t.at(3))".into(), 0, 0, ""),
            (
                "const t = text(\"a b\", { size: 40 }).for(3)\nstack(t.scale(2))".into(),
                0,
                4,
                "size: 60",
            ),
            (
                "const t = n => text(\"a b\", { size: 40 }).for(3).at(n)\nstack(t(0).scale(2).rotate(20))".into(),
                0,
                4,
                "size: 60",
            ),
            ("stack(...[0, 3].map(n => rect(300, 200).for(3).at(n)))".into(), 0, 0, ""),
            (
                "const dot = n => rect(300, 200).for(3).at(n)\nstack(dot(0), dot(3))".into(),
                1,
                4,
                "stack(dot(0), dot(3).pos(",
            ),
            ("stack(rect(300, 200).for(1.5)).loop(2)".into(), 0, 4, ".scale(1.5)).loop(2)"),
        ];
        check(cx, "grip-use", &cases);
    }

    // in a group that is moved, scaled or turned the opposite corner stays, or the drag changes nothing and says why
    #[gpui::test]
    fn corners_hold_in_groups(cx: &mut TestAppContext) {
        let cases = [
            (
                "stack(rect(40, 20).for(3).pos(0.4, 0.4)).pos(0.6, 0.6)".into(),
                0,
                1,
                ".pos(0.4, 0.4).scale(1.5)).pos(0.6, 0.6)",
            ),
            (
                "stack(rect(40, 20).for(3).pos(0.6, 0.6)).pos(0.6, 0.6)".into(),
                0,
                1,
                ".pos(0.6, 0.6).scale(1.5)).pos(0.6, 0.6)",
            ),
            ("stack(rect(300, 200).for(3)).pos(0.6, 0.6).centered()".into(), 0, 0, ""),
            (
                "const g = stack(rect(300, 200).for(3).pos(0.2, 0.2))\ncat(g.scale(1.7).rotate(30))".into(),
                0,
                4,
                ".scale(1.5)",
            ),
            (
                "stack(rect(300, 200).for(3).pos(0.2, 0.2).scale(keys([0, 0.5], [2, 1.5]))).scale(2)".into(),
                0,
                4,
                "[1, 1.5], ",
            ),
            (
                "stack(text(\"a b\", { size: 40 }).for(3).pos(0.2, 0.2)).scale(2).rotate(30)".into(),
                0,
                4,
                "size: 60",
            ),
        ];
        check(cx, "grip-group", &cases);
    }

    fn check(cx: &mut TestAppContext, name: &str, cases: &[(String, usize, usize, &str)]) {
        for (n, (src, z, free, want)) in cases.iter().enumerate() {
            let (view, cx) = crate::tests::window(cx, &format!("{name}-{n}"), src);
            cx.run_until_parked();
            view.update(cx, |o, _| {
                let c = o.tl.clips[*z].clone();
                (o.mouse, o.t, o.sel) = (true, c.start + 1., Some(c.z));
                let rest = |o: &Origami| {
                    let all = o.tl.clips.iter().filter(|k| k.z != c.z && !src.contains("loop"));
                    all.map(|k| (k.start, k.size, k.scale.clone(), k.pos.clone(), k.mid))
                        .collect::<Vec<_>>()
                };
                let (others, mut moved) = (rest(o), 0);
                for i in 0..4 {
                    let was = pull(o, i, 0.5);
                    let (now, far, text) = (o.spots().unwrap(), (i + 2) % 4, o.lines.join("\n"));
                    assert_eq!(rest(o), others, "{text}");
                    if text == *src {
                        assert!(!o.note.is_empty(), "{src} {i}");
                        continue;
                    }
                    moved += 1;
                    let grew = (now[i] - now[far]).magnitude() / (was[i] - was[far]).magnitude();
                    assert!((now[far] - was[far]).magnitude() < 0.8, "{i}: {text}");
                    assert!((grew - 1.5).abs() < 0.03, "{i} {grew}: {text}");
                    assert!(i != 2 || text.contains(want), "{text}");
                    assert_eq!(o.past.len(), 1);
                    o.undo();
                    read(o);
                    assert_eq!(o.lines.join("\n"), *src);
                }
                assert_eq!(moved, *free, "{src}: {}", o.note);
            });
        }
    }

    // a shape that grows from its middle still does after it is dragged, unless another clip follows its place
    #[gpui::test]
    fn drags_keep_the_middle(cx: &mut TestAppContext) {
        for (more, want) in [
            (
                "",
                "const dot = rect(90, 90).for(3).scale(keys([0, 0], [2, 1])).centered().pos(0.6, 0.5)",
            ),
            (", text(\"t\").pos(dot.pos)", ".scale(keys([0, 0], [2, 1])).pos("),
        ] {
            let src = format!("const dot = rect(90, 90).for(3).scale(keys([0, 0], [2, 1]))\nstack(dot{more})");
            let (view, cx) = crate::tests::window(cx, &format!("grip-middle-{}", more.len()), &src);
            cx.run_until_parked();
            view.update(cx, |o, _| {
                (o.mouse, o.t, o.sel) = (true, 1., Some(0));
                let sheet = o.sheet();
                assert!(o.clasp(sheet.center()));
                o.slide(sheet.center() + point(sheet.size.width * 0.1, px(0.)));
                o.release();
                assert!(o.lines[0].contains(want), "{}", o.lines[0]);
            });
        }
    }

    // the handles sit on the box of what is drawn, turned or wrapped, and a clip in 3D, a clip of a merged group, a playing
    // video and full screen have none
    #[gpui::test]
    fn handles_match_the_picture(cx: &mut TestAppContext) {
        for (n, clip) in [
            "rect(300, 200).for(3).pos(0.3, 0.3).rotate(30).scale(1.3)",
            "text(\"HHHH HHHH HHHH\", { size: 90, width: 0.3, background: \"#fff\" }).for(3).pos(0.2, 0.2).rotate(20)",
        ]
        .into_iter()
        .enumerate()
        {
            let (view, cx) = crate::tests::window(cx, &format!("grip-drawn-{n}"), &format!("stack({clip})"));
            cx.run_until_parked();
            view.update(cx, |o, _| {
                (o.mouse, o.t, o.sel) = (true, 1., Some(0));
                let px = Preview::default().frame(&o.tl, 1., (1920, 1080));
                let lit = (0..px.len() / 4).filter(|i| px[i * 4 + 1] > 128).map(|i| (i % 1920, i / 1920));
                let none = [usize::MAX, usize::MAX, 0, 0];
                let seen = lit.fold(none, |b, (x, y)| [b[0].min(x), b[1].min(y), b[2].max(x + 1), b[3].max(y + 1)]);
                let at = o.marks().unwrap().corners;
                let ends = |v: [f64; 4]| (v.into_iter().fold(f64::MAX, f64::min), v.into_iter().fold(f64::MIN, f64::max));
                let ((x0, x1), (y0, y1)) = (ends(at.map(|p| p.0 * 1920.)), ends(at.map(|p| p.1 * 1080.)));
                for (a, b) in seen.into_iter().zip([x0, y0, x1, y1]) {
                    assert!((a as f64 - b).abs() < 3., "{clip}: {seen:?} {:?}", [x0, y0, x1, y1]);
                }
            });
        }
        let src = "stack(rect(90, 90).for(3).depth(0.1), stack(rect(80, 80).for(3)).merge(), rect(70, 70).for(3))";
        let (view, cx) = crate::tests::window(cx, "grip-none", src);
        cx.run_until_parked();
        view.update(cx, |o, _| {
            (o.mouse, o.t) = (true, 1.);
            let shown = |o: &mut Origami, w: u32| {
                o.sel = o.tl.clips.iter().find(|c| c.w == w).map(|c| c.z);
                (o.sel.is_some(), o.spots().is_some())
            };
            assert_eq!([90, 80, 70].map(|w| shown(o, w)), [(true, false), (true, false), (true, true)]);
            o.full = true;
            assert!(o.spots().is_none());
            (o.full, o.player) = (false, Some((std::time::Instant::now(), 1., None)));
            assert!(o.spots().is_none());
        });
    }

    // with the real mouse a corner resizes and a press inside the box still moves
    #[gpui::test]
    fn mouse_reaches_the_corners(cx: &mut TestAppContext) {
        let (view, cx) = crate::tests::window(cx, "grip-mouse", "stack(rect(400, 300).for(3))");
        cx.run_until_parked();
        let at = view.update(cx, |o, cx| {
            (o.mouse, o.t, o.sel) = (true, 1., Some(0));
            cx.notify();
            o.spots().unwrap()
        });
        cx.run_until_parked();
        for (from, want) in [(at[2], ".scale("), (middle(&at), ".pos(")] {
            cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
            cx.simulate_mouse_move(from + point(px(20.), px(15.)), MouseButton::Left, Modifiers::default());
            cx.simulate_mouse_up(from + point(px(20.), px(15.)), MouseButton::Left, Modifiers::default());
            view.update(cx, |o, _| {
                assert!(o.lines[0].contains(want) && o.past.len() == 1, "{:?}", o.lines);
                assert_eq!(want == ".pos(", !o.lines[0].contains(".scale("));
                o.undo();
                read(o);
                o.sel = Some(0);
            });
            cx.run_until_parked();
        }
    }

    fn middle(at: &[Point<Pixels>; 4]) -> Point<Pixels> {
        (at[0] + at[2]) * 0.5
    }
}
