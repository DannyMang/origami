use crate::{
    Origami,
    clip::cut,
    mouse::Grab,
    scene::stroke,
    view::{BG, BLUE, TEXT},
};
use gpui::{
    Bounds, Context, Div, MouseButton, MouseDownEvent, PathBuilder, Pixels, SharedString, Window, canvas, div, point, prelude::*, px,
    relative, rgb, rgba,
};
use origami_engine::level;
use origami_lang::{Clip, Kind, Timeline};
use std::mem;

const NEAR: f64 = 16.;
const HIGH: f32 = 6.;
const GRIP: f32 = 16.;
const FRESH: f64 = 0.7;

struct Side {
    edge: f64,
    len: f64,
    mid: f64,
    line: u32,
    room: f64,
    span: f64,
}

pub fn curve(c: &Clip, dark: bool) -> Option<Div> {
    let mixed = !c.dissolves.is_empty() && !matches!(c.kind, Kind::Camera | Kind::Light);
    let faded = c.fade != (0., 0.) || !c.veils.is_empty() || mixed;
    let c = faded.then(|| c.clone());
    c.map(|c| {
        let draw = move |b: Bounds<Pixels>, _, window: &mut Window, _: &mut gpui::App| {
            let seen = window.content_mask().bounds.intersect(&b);
            let (left, wide, heard) = (f32::from(b.left()), f32::from(b.size.width), c.kind == Kind::Sound);
            let (from, to) = (f32::from(seen.left()), f32::from(seen.right()));
            let steps = (to - from).ceil().max(0.) as usize;
            let (mut run, mut last) = (vec![], None);
            let mut paint = |run: Vec<gpui::Point<Pixels>>| {
                let (Some(a), Some(z)) = (run.first(), run.last()) else { return };
                if dark {
                    let mut over = PathBuilder::fill();
                    let top = [point(z.x, b.top()), point(a.x, b.top())];
                    over.add_polygon(&run.iter().copied().chain(top).collect::<Vec<_>>(), true);
                    if let Ok(over) = over.build() {
                        window.paint_path(over, rgba(BG << 8 | 0xb0));
                    }
                }
                stroke(window, 1.5, rgb(TEXT), |line| {
                    line.move_to(*a);
                    run.iter().skip(1).for_each(|p| line.line_to(*p));
                });
            };
            for i in 0..=steps {
                let x = (from + i as f32).min(to);
                let k = level(&c, c.start + ((x - left) / wide) as f64 * (c.end - c.start), heard);
                let p = point(px(x), b.top() + px(1.) + (b.size.height - px(2.)) * (1. - k as f32));
                match (k < 1., run.is_empty()) {
                    (true, true) => run.extend(last.into_iter().chain([p])),
                    (true, false) => run.push(p),
                    (false, true) => {}
                    (false, false) => {
                        run.push(p);
                        paint(mem::take(&mut run));
                    }
                }
                last = Some(p);
            }
            paint(run);
        };
        div().absolute().inset_0().child(canvas(|_, _, _| (), draw).size_full())
    })
}

impl Origami {
    fn side(&self, c: &Clip, out: bool) -> Side {
        let pick = |p: (f64, f64)| if out { p.1 } else { p.0 };
        let side = |(a, b): (f64, f64), fade: (f64, f64), bend: (f64, f64, u32)| {
            let len = pick(fade);
            Side {
                edge: pick((a, b)),
                len,
                mid: if len > 0. { pick((bend.0, bend.1)) } else { FRESH },
                line: bend.2,
                room: (b - a - pick((fade.1, fade.0))).max(len),
                span: b - a,
            }
        };
        let span = |c: &Clip| (cut(c).0, cut(c).0 + cut(c).1);
        if c.fade != (0., 0.) {
            return side(span(c), c.fade, c.bend);
        }
        if let Some(v) = c.veils.last() {
            return side((c.start + v.0, c.start + v.1), (v.2, v.3), v.5);
        }
        let all = self.copies(c);
        let ends = all.iter().fold(span(c), |e, o| (e.0.min(span(o).0), e.1.max(span(o).1)));
        side(ends, (0., 0.), (0.5, 0.5, 0))
    }

    pub fn copies(&self, c: &Clip) -> Vec<&Clip> {
        let mut chain = self.lines.iter().take(c.line as usize).skip((c.home as usize).saturating_sub(1));
        let looped = chain.any(|l| l.contains(".loop("));
        let all = if looped { &self.tl.clips[..] } else { &[] };
        all.iter().filter(|o| o.id == c.id && o.line == c.line).collect()
    }

    pub fn bend(&self, c: &Clip, out: bool, dt: f64, up: f32, window: &Window) -> (f64, f64) {
        let (s, per) = (self.side(c, out), self.per_px(window));
        let (dt, tall) = (if out { -dt } else { dt }, self.high(c.kind != Kind::Sound));
        let near = |v: f64| (v * 100.).round() / 100.;
        let len = match dt.abs() < 3. * per {
            true => s.len,
            false => near((s.len.min(s.span) + dt).clamp(0., s.room)),
        };
        let mid = match up.abs() < 4. {
            true => s.mid,
            false => near((s.mid + (up / tall) as f64).clamp(0.05, 0.95)),
        };
        match () {
            _ if len < 4. * per && len != s.len => (0., 0.5),
            _ if len == 0. => (0., s.mid),
            _ if (mid - 0.5).abs() < 0.03 => (len, 0.5),
            _ => (len, mid),
        }
    }

    pub fn fade(&mut self, c: &Clip, out: bool, (len, mid): (f64, f64)) {
        let s = self.side(c, out);
        if (len, mid) != (s.len, s.mid) && (len > 0. || s.len > 0.) {
            let new = if out {
                format!("_ {len} _ {mid}")
            } else {
                format!("{len} _ {mid}")
            };
            self.refade(c, s.line, new);
        }
    }

    pub fn swell(&self, tl: &mut Timeline, c: &Clip, out: bool, (len, mid): (f64, f64)) {
        let line = self.side(c, out).line;
        let set = |fade: (&mut f64, &mut f64), bend: &mut (f64, f64, u32)| match out {
            true => (*fade.1, bend.1) = (len, mid),
            false => (*fade.0, bend.0) = (len, mid),
        };
        let (looped, own) = (!self.copies(c).is_empty(), c.fade != (0., 0.) || c.veils.is_empty());
        for o in &mut tl.clips {
            if own && (o.z == c.z && !looped || line > 0 && o.bend.2 == line) {
                set((&mut o.fade.0, &mut o.fade.1), &mut o.bend);
            }
            for v in o.veils.iter_mut().filter(|v| !own && v.5.2 == line) {
                set((&mut v.2, &mut v.3), &mut v.5);
            }
        }
    }

    pub fn high(&self, video: bool) -> f32 {
        if video { 56. * self.squash - 8. } else { 46. * self.squash - 8. }
    }

    pub fn dots(&self, c: &Clip, wide: f64, ring: &SharedString, cx: &Context<Self>) -> Vec<Div> {
        if wide < if c.kind == Kind::Sound { 64. } else { 48. } || !self.mouse {
            return vec![];
        }
        let (len, per) = (c.end - c.start, (c.end - c.start) / wide);
        let tall = self.high(c.kind != Kind::Sound);
        let seat = |out: bool| {
            let s = self.side(c, out);
            let reach = s.len.min(s.span);
            let at = s.edge + if out { -reach } else { reach } - c.start;
            let here = match s.len > 0. {
                true if out => at > -1e-6 && at < len - 1e-6,
                true => at > 1e-6 && at < len + 1e-6,
                false => s.room > 4. * per && (at - if out { len - c.handles.1 } else { c.handles.0 }).abs() < 1e-6,
            };
            let y = if s.len > 0. { HIGH } else { (tall - 12.).max(tall / 2.) };
            here.then(|| ((at / per).clamp(NEAR, wide - NEAR) as f32, y, s))
        };
        let mut seats = [seat(false), seat(true)];
        if let [Some(a), Some(b)] = &mut seats
            && (a.0 - b.0).abs() < GRIP
            && (a.1 - b.1).abs() < GRIP
        {
            let mid = ((a.0 + b.0) / 2.).clamp(1.5 * GRIP, wide as f32 - 1.5 * GRIP);
            (a.0, b.0) = (mid - GRIP / 2., mid + GRIP / 2.);
        }
        let dot = |(out, seat): (bool, Option<(f32, f32, Side)>)| {
            let (x, y, s) = seat?;
            let same = |d: &Clip| {
                let from = self.side(d, out);
                let kin = s.line > 0 && s.line == from.line || self.copies(c).iter().any(|o| o.z == d.z);
                d.z == c.z || kin && (from.edge - s.edge).abs() < 1e-6
            };
            let held = matches!(&self.drag, Some((Grab::Fade(o, ..), d, ..)) if *o == out && d.kind == c.kind && same(d));
            let (d, z, now) = (c.clone(), c.z, (s.len, s.mid));
            let grab = cx.listener(move |this, e: &MouseDownEvent, window, cx| {
                if this.mouse {
                    this.drag = Some((Grab::Fade(out, e.position.y, now), d.clone(), this.at(e.position.x, window), 0.));
                    (this.base, this.held) = (this.lines.clone(), Some(this.tl.duration));
                }
                cx.stop_propagation();
            });
            let core = div().size(px(9.)).rounded_full().bg(rgb(TEXT)).border_1().border_color(rgb(BG));
            Some(
                div()
                    .debug_selector(move || format!("fade-{}-{z}", if out { "out" } else { "in" }))
                    .absolute()
                    .left(relative(x / wide as f32))
                    .top(px(y))
                    .ml(px(-GRIP / 2.))
                    .mt(px(-GRIP / 2.))
                    .size(px(GRIP))
                    .rounded_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_move()
                    .map(|d| match held {
                        true => d.bg(rgb(BLUE)),
                        false => d.invisible().group_hover(ring.clone(), |s| s.visible()),
                    })
                    .on_mouse_down(MouseButton::Left, grab)
                    .child(core),
            )
        };
        [false, true].into_iter().zip(seats).filter_map(dot).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::NEAR;
    use crate::tests::{film, window};
    use gpui::{Modifiers, MouseButton::Left, TestAppContext, point, px};
    use origami_lang::Kind;
    use std::{env, fs, thread};

    fn pull(cx: &mut TestAppContext, src: &str, dot: &'static str, (dx, dy): (f32, f32)) -> (String, usize, usize, String) {
        let (view, cx) = window(cx, thread::current().name().unwrap().rsplit("::").next().unwrap(), src);
        cx.run_until_parked();
        let at = cx.debug_bounds(dot).unwrap_or_else(|| panic!("{src}: no {dot}")).center();
        cx.simulate_mouse_move(at, None, Modifiers::default());
        cx.run_until_parked();
        cx.simulate_mouse_down(at, Left, Modifiers::default());
        for k in [0.4, 1.] {
            cx.simulate_mouse_move(at + point(px(dx * k), px(dy * k)), Some(Left), Modifiers::default());
        }
        cx.simulate_mouse_up(at + point(px(dx), px(dy)), Left, Modifiers::default());
        let (text, script, past, note) = view.update(cx, |o, _| (o.lines.join("\n"), o.script.clone(), o.past.len(), o.note.clone()));
        fs::write(&script, &text).unwrap();
        let made = origami_lang::eval(&script, false, origami_engine::footprint).unwrap();
        (text, past, made.clips.len(), note)
    }

    fn args(text: &str) -> Vec<f64> {
        let all = text.rsplit_once(".fade(").unwrap().1.split(')').next().unwrap();
        all.split(", ").map(|v| v.parse().unwrap()).collect()
    }

    // dragging a fade's dot sideways changes how long that fade is and leaves the other end and both curves alone, and
    // dragging it up or down bends only that fade, each as one undo step
    #[gpui::test]
    fn dots_set_length_and_bend(cx: &mut TestAppContext) {
        let src = "text(\"a\").for(10).fade(2, 4)";
        let (text, past, ..) = pull(cx, src, "fade-out-0", (-60., 0.));
        let long = args(&text);
        assert!(long.len() == 2 && long[0] == 2. && long[1] > 4.2 && past == 1, "{text}");
        let (text, past, ..) = pull(cx, src, "fade-out-0", (0., 15.));
        let low = args(&text);
        assert!(low.len() == 4 && low[..3] == [2., 4., 0.5] && low[3] < 0.3 && past == 1, "{text}");
        let (text, ..) = pull(cx, src, "fade-in-0", (0., -12.));
        let high = args(&text);
        assert!(high[..2] == [2., 4.] && high[2] > 0.65 && high[3] == 0.5, "{text}");
        let (text, past, ..) = pull(cx, src, "fade-in-0", (0., 0.));
        assert_eq!((text.as_str(), past), (src, 0));
        let (text, ..) = pull(cx, "text(\"a\").for(10).fade(0.1)", "fade-in-0", (-14., 0.));
        assert_eq!(text, "text(\"a\").for(10).fade(0, 0.1)");
        let (text, ..) = pull(cx, "text(\"a\").for(10).fade(0.1, 0)", "fade-in-0", (-14., 0.));
        assert_eq!(text, "text(\"a\").for(10)");
    }

    // dragging a dot in from the corner of a clip makes a gently curved fade, and a click there makes none
    #[gpui::test]
    fn corners_make_a_fade(cx: &mut TestAppContext) {
        let src = "stack(\n  color(\"#203040\").for(10),\n  text(\"a\").for(8),\n)";
        let (text, past, _, note) = pull(cx, src, "fade-in-1", (50., 0.));
        let made = args(&text);
        assert!(
            made[0] > 0.3 && made[1..] == [0., 0.7, 0.5] && past == 1 && note.is_empty(),
            "{text} {note}"
        );
        assert!(text.contains("text(\"a\").for(8).fade("), "{text}");
        let (text, ..) = pull(cx, src, "fade-out-1", (-50., 0.));
        let made = args(&text);
        assert!(made[0] == 0. && made[1] > 0.3 && made[2..] == [0.5, 0.7], "{text}");
        assert_eq!(pull(cx, src, "fade-in-1", (0., 0.)).0, src);
    }

    // beside a dissolve the dots sit on the cut the script names, where the clip's own fade starts, and a fade drags no
    // longer than the clip is between its cuts
    #[gpui::test]
    fn dots_sit_on_the_cut(cx: &mut TestAppContext) {
        let src = "cat(text(\"a\").for(4), dissolve(2), text(\"b\").for(6))";
        let (_, shown) = window(cx, "dots-cut", src);
        shown.run_until_parked();
        let [a, b] = ["fade-out-0", "fade-in-1"].map(|dot| shown.debug_bounds(dot).unwrap().center().x);
        assert!((a - b).abs() < px(1.5), "{a} {b}");
        let (text, ..) = pull(cx, &src.replace("for(6)", "for(6).fade(0, 5)"), "fade-in-1", (200., 0.));
        assert_eq!(args(&text)[..2], [1., 5.], "{text}");
    }

    // the dot sits where the fade ends, at the top of the curve, and moving it a second changes the fade by a second
    #[gpui::test]
    fn dots_follow_the_hand(cx: &mut TestAppContext) {
        for (fade, dot, end, by, want) in [
            (".fade(2, 3)", "fade-in-0", 2., 1., vec![3., 3.]),
            (".fade(2, 3)", "fade-in-0", 2., -1., vec![1., 3.]),
            (".fade(2, 3)", "fade-out-0", 7., -1., vec![2., 4.]),
            (".fade(2, 3)", "fade-out-0", 7., 1., vec![2., 2.]),
            (".fade(2, 3, 0.2, 0.9)", "fade-in-0", 2., 1., vec![3., 3., 0.2, 0.9]),
            (".fade(10, 0)", "fade-in-0", 10., -1., vec![9., 0.]),
            ("", "fade-in-0", 0., 1., vec![1., 0., 0.7, 0.5]),
            ("", "fade-out-0", 10., -1., vec![0., 1., 0.5, 0.7]),
        ] {
            let src = format!("text(\"a\").for(10){fade}");
            let (_, shown) = window(cx, "dots-hand", &src);
            shown.run_until_parked();
            let (bar, at) = (shown.debug_bounds("clip-0").unwrap(), shown.debug_bounds(dot).unwrap().center());
            let (second, inset) = (f32::from(bar.size.width) / 10., NEAR as f32);
            let x = (end * second).clamp(inset, 10. * second - inset);
            assert!((f32::from(at.x - bar.left()) - x).abs() < 2., "{src} {at:?} {bar:?}");
            assert_eq!(at.y < bar.top() + px(10.), !fade.is_empty(), "{src} {at:?} {bar:?}");
            let (text, past, ..) = pull(cx, &src, dot, (by * second, 0.));
            let got = args(&text);
            assert!(got.len() == want.len() && past == 1, "{text}");
            assert!(got.iter().zip(&want).all(|(a, b)| (a - b).abs() < 0.03), "{text} {want:?}");
        }
    }

    // on wide and narrow clips and on high and low bars every dot is inside its clip, clear of the trim edges and of the
    // other dot, also where two fades meet or one is as long as the clip, and a corner dot is clear of a sound's line at
    // full volume and at silence
    #[gpui::test]
    fn dots_keep_apart(cx: &mut TestAppContext) {
        film(&env::temp_dir().join("origami-dot-apart.wav"), "sine=d=10", &[]);
        let (sound, text) = ("sound(\"origami-dot-apart.wav\")", "text(\"a\").for(10)");
        for (item, both) in [
            (text.to_string(), true),
            (format!("{text}.fade(5, 5)"), true),
            (format!("{text}.fade(9.9, 0.1)"), true),
            (format!("{text}.fade(0.01, 0.01)"), true),
            (format!("{text}.fade(10, 0)"), false),
            (format!("{text}.fade(20, 0)"), false),
            (sound.to_string(), true),
            (format!("{sound}.volume(0)"), true),
            (format!("{sound}.fade(5, 5)"), true),
        ] {
            for (long, dock) in [(10, 300.), (120, 300.), (10, 70.)] {
                let (view, cx) = window(cx, "dots-apart", &format!("stack({item}, color(\"#111\").for({long}))"));
                view.update(cx, |o, cx| {
                    o.dock = dock;
                    cx.notify();
                });
                cx.run_until_parked();
                let z = view.update(cx, |o, _| o.tl.clips.iter().find(|c| c.kind != Kind::Color).unwrap().z);
                assert_eq!(z, 0);
                let bar = cx.debug_bounds("clip-0").unwrap();
                let tall = view.update(cx, |o, _| o.high(item.starts_with("text")));
                let [a, b] = ["fade-in-0", "fade-out-0"].map(|dot| cx.debug_bounds(dot));
                let all: Vec<_> = a.into_iter().chain(b).collect();
                assert_eq!(all.len(), 1 + both as usize, "{item} {long} {dock} {bar:?}");
                for dot in &all {
                    assert!(
                        dot.left() >= bar.left() + px(8.) && dot.right() <= bar.right() - px(8.),
                        "{item} {long} {bar:?} {dot:?}"
                    );
                    assert!(
                        dot.center().y > bar.top() && dot.center().y < bar.bottom(),
                        "{item} {dock} {bar:?} {dot:?}"
                    );
                }
                assert!(
                    !both || all[0].right() < all[1].left() + px(1.) || all[0].bottom() < all[1].top() + px(1.),
                    "{item} {long} {dock} {all:?}"
                );
                if item.starts_with("sound") && !item.contains("fade") && tall > 36. {
                    let line = cx.debug_bounds("volume-0").unwrap();
                    let over = |d: &gpui::Bounds<gpui::Pixels>| d.top() < line.bottom() - px(1.) && line.top() < d.bottom() - px(1.);
                    assert!(!all.iter().any(over), "{item} {line:?} {all:?}");
                }
            }
        }
    }

    // with several clips selected a dot changes only the fade of its own clip
    #[gpui::test]
    fn dots_leave_the_selection_alone(cx: &mut TestAppContext) {
        let src = "stack(\n  text(\"a\").for(8).fade(2, 0),\n  text(\"b\").for(8).fade(2, 0),\n)";
        let (view, cx) = window(cx, "dots-many", src);
        view.update(cx, |o, cx| {
            (o.many, o.sel) = (vec![0, 1], Some(1));
            cx.notify();
        });
        cx.run_until_parked();
        let at = cx.debug_bounds("fade-in-0").unwrap().center();
        cx.simulate_mouse_move(at, None, Modifiers::default());
        cx.run_until_parked();
        cx.simulate_mouse_down(at, Left, Modifiers::default());
        cx.simulate_mouse_move(at + point(px(60.), px(0.)), Some(Left), Modifiers::default());
        cx.simulate_mouse_up(at + point(px(60.), px(0.)), Left, Modifiers::default());
        let lines = view.update(cx, |o, _| o.lines.clone());
        assert!(
            args(&lines[1])[0] > 2.2 && lines[2] == "  text(\"b\").for(8).fade(2, 0),",
            "{lines:?}"
        );
    }

    // a dot changes the fade call that made its curve wherever it is written: on a group, on a definition, on a line of its
    // own, or after loop, where a new fade runs once over all the repeats
    #[gpui::test]
    fn dots_find_their_call(cx: &mut TestAppContext) {
        film(&env::temp_dir().join("origami-dot-test.wav"), "sine=d=2", &[]);
        for (src, dot, by, want) in [
            (
                "cat(text(\"a\").for(4), text(\"b\").for(4)).fade(1, 2)",
                "fade-out-1",
                -40.,
                "text(\"b\").for(4)).fade(1, ",
            ),
            (
                "const a = text(\"a\").for(6).fade(1, 2)\nstack(a, text(\"b\").for(8))",
                "fade-in-0",
                40.,
                ", 2)\nstack(a, ",
            ),
            (
                "text(\"a\")\n  .for(6)\n  .fade(1, 2)\n  .pos(0.1, 0.1)",
                "fade-in-0",
                40.,
                ", 2)\n  .pos(",
            ),
            ("sound(\"origami-dot-test.wav\").loop(4)", "fade-out-3", -40., ".loop(4).fade(0, "),
            (
                "sound(\"origami-dot-test.wav\").loop(4).fade(0, 1)",
                "fade-in-0",
                40.,
                ", 1, 0.7, 0.5)",
            ),
            (
                "sound(\"origami-dot-test.wav\").loop(4).fade(0, 3)",
                "fade-out-2",
                -40.,
                ".loop(4).fade(0, ",
            ),
        ] {
            let (text, past, _, note) = pull(cx, src, dot, (by, 0.));
            assert!(
                text.contains(want) && text.matches(".fade(").count() == 1 && past == 1,
                "{src}\n{text}\n{note}"
            );
            assert_ne!(text, src);
        }
    }
}
