use crate::{
    Origami,
    mouse::Grab,
    view::{DIM, TEXT},
};
use gpui::{Context, Div, MouseButton, MouseDownEvent, Pixels, Window, div, prelude::*, px, rgb, rgba};
use origami_lang::{Clip, Kind, Timeline};
use std::sync::Arc;

const TOP: f64 = 2.;
const LINE: f32 = 1.5;
const REACH: f32 = 8.;

fn rise(gain: f64) -> f64 {
    (gain.min(TOP) / TOP).sqrt()
}

impl Origami {
    fn voiced(&mut self, all: &[(Clip, f64)]) -> bool {
        let made = self.revolume(all);
        if let Err(why) = &made {
            self.note.clone_from(why);
        }
        made.map(|lines| self.lines = lines).is_ok()
    }

    fn shares(&self, c: &Clip, now: f64) -> Vec<(Clip, f64)> {
        let share = |m: &Clip| match m.gain > 0. {
            _ if m.z == c.z => now,
            true if c.gain > 0. => (m.gain * now / c.gain * 1e3).round() / 1e3,
            true => m.gain,
            false if c.gain > 0. => 0.,
            false => now,
        };
        let all = self.mates.iter().map(|m| (m.clone(), share(m)));
        all.filter(|(m, to)| m.gain != *to).collect()
    }

    pub fn gains(&self, tl: &mut Timeline, c: &Clip, now: f64) {
        for (m, to) in self.shares(c, now) {
            let copies: Vec<u32> = self.copies(&m).iter().map(|o| o.z).chain([m.z]).collect();
            for o in tl.clips.iter_mut().filter(|o| copies.contains(&o.z)) {
                o.gain = to;
            }
        }
    }

    pub fn louder(&self, c: &Clip, y: Pixels, window: &Window) -> f64 {
        let (tall, up) = (self.high(false) as f64, f32::from(y - window.mouse_position().y) as f64);
        let (at, whole) = (rise(c.gain) + up / tall, rise(1.));
        if up.abs() < 3. || c.gain > TOP && at >= 1. {
            return c.gain;
        }
        let near = (at - whole).abs() * tall < 3. && !window.modifiers().platform;
        let to = if near {
            1.
        } else {
            (at.clamp(0., 1.).powi(2) * TOP * 100.).round() / 100.
        };
        let top = self.mates.iter().map(|m| m.gain).fold(c.gain, f64::max);
        if c.gain > 0. { to.min(c.gain * (TOP / top).max(1.)) } else { to }
    }

    fn pluck(&mut self, z: u32, y: Pixels) {
        let Some(c) = self.tl.clips.iter().find(|c| c.z == z).cloned() else {
            return;
        };
        if !self.many.contains(&z) {
            self.many.clear();
        }
        self.mates = self.party(&c);
        self.mates.retain(|m| m.audio || m.kind == Kind::Sound);
        self.base = self.lines.clone();
        let tried = self.behind() || self.voiced(&self.shares(&c, if c.gain > 0. { c.gain / 2. } else { 1. }));
        self.lines.clone_from(&self.base);
        match tried {
            true => self.drag = Some((Grab::Volume(y, c.gain), c, 0., 0.)),
            false => self.prime(z),
        }
    }

    pub fn volume(&mut self, c: &Clip, now: f64) {
        if self.behind() {
            return self.note = self.unread("change the volume");
        }
        let (all, mut tl, mut done) = (self.shares(c, now), self.tl.clone(), false);
        self.gains(Arc::make_mut(&mut tl), c, now);
        self.hush = self.silent(all.iter().filter(|(_, to)| *to > 0.).map(|(c, _)| c));
        self.change(|this| done = this.voiced(&all));
        if done {
            let old = Arc::as_ptr(&self.tl) as usize;
            self.read = self.read.map(|r| if r.0 == old { (Arc::as_ptr(&tl) as usize, r.1) } else { r });
            self.tl = tl;
        }
    }

    pub fn stiffen(&mut self) {
        if self.stiff.0 == self.rev {
            return;
        }
        let odd = |l: &String| {
            let mut args = l.split(".volume(").skip(1).filter_map(|rest| rest.split(')').next());
            args.any(|arg| arg.trim().parse::<f64>().is_err())
        };
        let odd: Vec<bool> = self.lines.iter().map(odd).collect();
        let named = |c: &&Clip| {
            let rows = (c.home as usize).saturating_sub(1)..(c.line as usize).min(odd.len());
            (c.audio || c.kind == Kind::Sound) && odd.get(rows).is_some_and(|rows| rows.contains(&true))
        };
        let all: Vec<Clip> = self.tl.clips.iter().filter(named).cloned().collect();
        let (lines, note) = (self.lines.clone(), self.note.clone());
        let mut stuck = |c: &Clip| {
            let free = self.voiced(&[(c.clone(), if c.gain > 0. { c.gain / 2. } else { 1. })]);
            self.lines.clone_from(&lines);
            !free
        };
        let stiff = all.iter().filter(|c| stuck(c)).map(|c| c.z).collect();
        (self.stiff, self.note) = ((self.rev, stiff), note);
    }

    pub fn rope(&self, c: &Clip, wide: f64, focused: bool, cx: &Context<Self>) -> Vec<Div> {
        if c.kind != Kind::Sound || wide < 3. {
            return vec![];
        }
        let (z, tall) = (c.z, self.high(false));
        let y = (tall - LINE) * (1. - rise(c.gain) as f32);
        let ink = match self.stiff.1.contains(&z) {
            true => rgb(DIM),
            false if focused => rgb(TEXT),
            false => rgba(TEXT << 8 | 0xa0),
        };
        let line = div().absolute().left_0().right_0().top(px(y)).h(px(LINE)).bg(ink);
        let pull = cx.listener(move |this, e: &MouseDownEvent, _, cx| {
            if !e.modifiers.shift {
                this.pluck(z, e.position.y);
                cx.stop_propagation();
            }
        });
        let grip = (self.mouse && wide >= 32. && tall >= 24.).then(|| {
            div()
                .debug_selector(move || format!("volume-{z}"))
                .absolute()
                .left(px(8.))
                .right(px(8.))
                .top(px(y + (LINE - REACH) / 2.))
                .h(px(REACH))
                .cursor_ns_resize()
                .on_mouse_down(MouseButton::Left, pull)
        });
        [line].into_iter().chain(grip).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{film, scratch, settle, shown};
    use gpui::{Entity, Modifiers, TestAppContext, VisualTestContext, point, size};

    fn open<'a>(cx: &'a mut TestAppContext, name: &str) -> (Entity<Origami>, &'a mut VisualTestContext) {
        let path = scratch(&format!("loud-{name}")).join("edit.js");
        film(&path.with_file_name("s.wav"), "sine=d=4", &[]);
        film(
            &path.with_file_name("v.mp4"),
            "color=red:s=64x36:r=30:d=4",
            &["-f", "lavfi", "-i", "sine=d=4"],
        );
        std::fs::write(&path, "stack()").unwrap();
        let (view, cx) = shown(cx, true, |o, cx| o.open(path, cx));
        cx.simulate_resize(size(px(1512.), px(900.)));
        (view, cx)
    }

    fn write(view: &Entity<Origami>, cx: &mut VisualTestContext, src: &str) {
        settle(view, cx);
        view.update(cx, |o, _| {
            (o.lines, o.past, o.sel, o.note) = (src.lines().map(String::from).collect(), Default::default(), None, String::new());
            o.many.clear();
            o.store();
        });
        settle(view, cx);
        view.update(cx, |_, cx| cx.notify());
        cx.run_until_parked();
    }

    fn press(cx: &mut VisualTestContext, line: &'static str, up: f32, let_go: bool) {
        let at = cx.debug_bounds(line).unwrap_or_else(|| panic!("no {line}")).center();
        cx.simulate_mouse_move(at, None, Modifiers::default());
        cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
        for k in [0.5, 1.] {
            cx.simulate_mouse_move(at - point(px(0.), px(up * k)), Some(MouseButton::Left), Modifiers::default());
        }
        if let_go {
            cx.simulate_mouse_up(at - point(px(0.), px(up)), MouseButton::Left, Modifiers::default());
        }
    }

    fn arg(text: &str) -> f64 {
        text.split(".volume(").nth(1).unwrap().split(')').next().unwrap().parse().unwrap()
    }

    // a drag on the line writes the volume once, on release, as one undo step: it changes a value in place, takes it away
    // at 100 %, undoes a mute, reaches silence and 200 %, and works on a named clip, a video's sound, a loop and a line
    // shared with other clips
    #[gpui::test]
    fn the_line_sets_the_volume(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "line");
        let s = "sound(\"s.wav\")";
        for (src, line, up, want) in [
            (format!("stack(\n  {s},\n)"), "volume-0", -90., ".volume(0),\n"),
            (format!("stack(\n  {s},\n)"), "volume-0", 90., ".volume(2),\n"),
            (format!("stack(\n  {s},\n)"), "volume-0", -10., "sound(\"s.wav\").volume("),
            (
                format!("stack(\n  {s}.volume(0.5).at(1),\n)"),
                "volume-0",
                90.,
                ".volume(2).at(1),\n",
            ),
            (
                format!("stack(\n  {s}.volume(0.5).at(1),\n)"),
                "volume-0",
                8.,
                "sound(\"s.wav\").at(1),\n",
            ),
            (
                format!("stack(\n  {s}\n    .volume(0.5)\n    .at(1),\n)"),
                "volume-0",
                8.,
                "wav\")\n    .at(1),\n",
            ),
            (format!("stack(\n  {s}.mute(),\n)"), "volume-0", 90., "wav\").volume(2),\n"),
            (
                format!("const a = {s}.volume(0.5)\nstack(\n  a.at(1),\n)"),
                "volume-0",
                90.,
                "wav\").volume(2)\nstack(\n  a.at(1)",
            ),
            (
                format!("const a = {s}.volume(0.5)\nstack(\n  a,\n  a.at(5),\n)"),
                "volume-1",
                90.,
                "  a,\n  a.at(5).volume(4),",
            ),
            (
                "stack(\n  video(\"v.mp4\").trim(0, 2),\n)".into(),
                "volume-0",
                -90.,
                "trim(0, 2).volume(0),",
            ),
            (
                "stack(\n  video(\"v.mp4\").volume(0),\n)".into(),
                "volume-0",
                90.,
                "\"v.mp4\").volume(2),",
            ),
            (
                format!("stack({s}, {s}.at(4))"),
                "volume-1",
                -90.,
                "s.wav\"), sound(\"s.wav\").at(4).volume(0))",
            ),
            (format!("stack(\n  {s}.loop(3),\n)"), "volume-1", -90., ".loop(3).volume(0),"),
            (
                format!("cat(\n  color(\"#111\").for(4),\n  {s}.volume(0.2),\n).volume(0.5)"),
                "volume-1",
                90.,
                "wav\").volume(4),",
            ),
        ] {
            write(&view, cx, &src);
            press(cx, line, up, false);
            assert_eq!(view.update(cx, |o, _| o.lines.join("\n")), src);
            let at = cx.debug_bounds(line).unwrap().center();
            cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
            let after = |o: &Origami| (o.lines.join("\n"), o.past.len(), o.note.clone());
            let (text, past, note) = view.update(cx, |o, _| after(o));
            assert!(text.contains(want) && past == 1 && note.is_empty(), "{src}\n{text}\n{note}");
            let shown = view.update(cx, |o, _| o.tl.clips.iter().map(|c| c.gain).collect::<Vec<_>>());
            settle(&view, cx);
            let real = view.update(cx, |o, _| o.tl.clips.iter().map(|c| c.gain).collect::<Vec<_>>());
            assert!(
                shown.iter().zip(&real).all(|(a, b)| (a - b).abs() < 0.01),
                "{text} {shown:?} {real:?}"
            );
            view.update(cx, |o, _| o.undo());
            assert_eq!(view.update(cx, |o, _| o.lines.join("\n")), src);
        }
    }

    // a volume written as a name or a sum, one of many clips a line makes and one silenced by its group are not
    // overwritten: the press says why, and a line with such a volume is grey
    #[gpui::test]
    fn computed_volumes_stay(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "stay");
        for (src, stiff, why) in [
            (
                "const v = 0.5\nstack(\n  sound(\"s.wav\").volume(v),\n)",
                true,
                "not written as a plain number",
            ),
            (
                "stack(\n  sound(\"s.wav\").volume(0.5 / 2),\n)",
                true,
                "not written as a plain number",
            ),
            (
                "const v = 0.5\nconst a = sound(\"s.wav\").volume(v)\nstack(\n  a,\n)",
                true,
                "not written as a plain number",
            ),
            ("stack(...[0, 4].map(t => sound(\"s.wav\").at(t)))", false, "is one of 2 clips"),
            ("stack(\n  sound(\"s.wav\"),\n).volume(0)", false, "set somewhere else"),
        ] {
            write(&view, cx, src);
            assert_eq!(view.update(cx, |o, _| o.stiff.1.contains(&0)), stiff, "{src}");
            press(cx, "volume-0", -12., true);
            let got = view.update(cx, |o, _| (o.lines.join("\n"), o.past.len(), o.sel, o.note.clone()));
            assert!(got.0 == src && got.1 == 0 && got.2 == Some(0) && got.3.contains(why), "{got:?}");
        }
    }

    // several selected clips change by the same ratio in one step and stop together at 200 %, a small catch holds at
    // 100 %, escape puts the line back, and a click on the line selects the clip and writes nothing
    #[gpui::test]
    fn lines_move_together(cx: &mut TestAppContext) {
        let src = "stack(\n  sound(\"s.wav\").volume(0.8),\n  sound(\"s.wav\").volume(0.4).at(4),\n  sound(\"s.wav\").at(8),\n)";
        let (view, cx) = open(cx, "together");
        write(&view, cx, src);
        let lines = |cx: &mut VisualTestContext| view.update(cx, |o, _| (o.lines.clone(), o.past.len()));
        let pick = |cx: &mut VisualTestContext, many: &[u32]| {
            view.update(cx, |o, cx| {
                (o.many, o.sel) = (many.to_vec(), many.last().copied());
                cx.notify();
            });
            cx.run_until_parked();
        };
        pick(cx, &[0, 1]);
        press(cx, "volume-0", -8., false);
        let ahead = view.update(cx, |o, _| o.ahead().clips.iter().map(|c| c.gain).collect::<Vec<_>>());
        assert!(
            ahead[0] < 0.7 && (ahead[1] - ahead[0] / 2.).abs() < 0.002 && ahead[2] == 1.,
            "{ahead:?}"
        );
        cx.simulate_keystrokes("escape");
        assert_eq!(lines(cx), (src.lines().map(String::from).collect(), 0));
        press(cx, "volume-0", -8., true);
        let (got, past) = lines(cx);
        assert_eq!(
            (arg(&got[1]), arg(&got[2]), got[3].as_str(), past),
            (ahead[0], ahead[1], "  sound(\"s.wav\").at(8),", 1)
        );
        write(&view, cx, src);
        pick(cx, &[0, 1]);
        press(cx, "volume-1", 90., true);
        let (got, _) = lines(cx);
        assert_eq!((arg(&got[1]), got[2].as_str()), (2., "  sound(\"s.wav\").at(4),"));
        write(&view, cx, src);
        press(cx, "volume-2", 0., true);
        assert_eq!((lines(cx).1, view.update(cx, |o, _| o.sel)), (0, Some(2)));
        let y = view.update(cx, |o, _| (rise(1.) - rise(0.8)) as f32 * o.high(false));
        press(cx, "volume-0", y + 2., true);
        assert_eq!(lines(cx).0[1], "  sound(\"s.wav\"),");
    }

    // a drag just beside the line moves the clip, the ends still trim, and a bar too low to use has no grip
    #[gpui::test]
    fn the_line_leaves_the_clip_alone(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "beside");
        let src = "stack(\n  sound(\"s.wav\").trim(0, 2).at(1),\n  color(\"#111\").for(8),\n)";
        for (side, low, want) in [(0.5, 9., ".shift("), (0., 0., ".trim(0."), (0.5, 0., ".at(1),")] {
            write(&view, cx, src);
            let (clip, line) = (cx.debug_bounds("clip-0").unwrap(), cx.debug_bounds("volume-0").unwrap());
            let at = point(clip.left() + clip.size.width * side + px(2.), line.center().y + px(low));
            cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
            cx.simulate_mouse_move(at + point(px(60.), px(0.)), Some(MouseButton::Left), Modifiers::default());
            cx.simulate_mouse_up(at + point(px(60.), px(0.)), MouseButton::Left, Modifiers::default());
            let text = view.update(cx, |o, _| o.lines[1].clone());
            assert!(text.contains(want), "{side} {low}: {text}");
        }
        write(&view, cx, src);
        view.update(cx, |o, cx| {
            o.dock = 70.;
            cx.notify();
        });
        cx.run_until_parked();
        assert!(view.update(cx, |o, _| o.high(false)) < 24.);
        let clip = cx.debug_bounds("clip-0").unwrap();
        for y in (1..f32::from(clip.size.height) as usize).step_by(2) {
            let at = point(clip.center().x, clip.top() + px(y as f32));
            cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
            assert!(view.update(cx, |o, _| matches!(o.drag, Some((Grab::Move, ..)))), "{y}");
            cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
        }
    }
}
