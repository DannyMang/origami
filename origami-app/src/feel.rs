use crate::{
    crash,
    view::{BAR, BLUE, BORDER, DIM, INK, MUTED, TEXT},
};
use gpui::{
    Animation, AnimationExt, AnyElement, App, Div, ElementId, MouseButton, MouseDownEvent, SharedString, Stateful, Window, div,
    ease_in_out, prelude::*, px, rgb,
};
use std::{
    process::Command,
    sync::LazyLock,
    time::{Duration, Instant},
};

pub const SLIDE: Duration = Duration::from_millis(150);
pub const ENTER: Duration = Duration::from_millis(150);
pub const DIALOG: Duration = Duration::from_millis(200);

pub type Moved = Option<(&'static str, usize, Instant)>;
pub type Hit = Box<dyn Fn(&MouseDownEvent, &mut Window, &mut App)>;

static CALM: LazyLock<bool> = LazyLock::new(|| {
    let asked = ["read", "com.apple.universalaccess", "reduceMotion"];
    !cfg!(test) && crash::reply(Command::new("/usr/bin/defaults").args(asked)) == "1"
});

pub fn calm() -> bool {
    *CALM
}

fn out(t: f32) -> f32 {
    1. - (1. - t).powi(3)
}

fn from(moved: Moved, name: &str) -> Option<usize> {
    moved.filter(|m| m.0 == name && m.2.elapsed() < SLIDE * 2 && !calm()).map(|m| m.1)
}

pub fn mix(a: u32, b: u32, t: f32) -> u32 {
    let part = |shift: u32| {
        let (a, b) = ((a >> shift & 0xff) as f32, (b >> shift & 0xff) as f32);
        ((a + (b - a) * t).round() as u32) << shift
    };
    part(16) | part(8) | part(0)
}

pub fn knob(name: &'static str, on: bool, moved: Moved) -> Div {
    let draw = |t: f32| {
        let thumb = div().size(px(14.)).ml(px(16. * t)).rounded(px(7.));
        let track = div().w(px(34.)).h(px(18.)).p(px(2.)).flex().rounded(px(9.));
        track.bg(rgb(mix(BORDER, BLUE, t))).child(thumb.bg(rgb(mix(MUTED, INK, t))))
    };
    let (to, slide) = (if on { 1. } else { 0. }, Animation::new(SLIDE).with_easing(ease_in_out));
    let shown = match from(moved, name) {
        Some(_) => div().child(draw(1. - to).with_animation((name, on as usize), slide, move |_, t| draw(1. - to + (2. * to - 1.) * t))),
        None => draw(to),
    };
    shown.flex_none().cursor_pointer()
}

fn word(label: &str, sub: Option<String>, on: bool, live: bool) -> Div {
    div()
        .h(px(24.))
        .px(px(10.))
        .flex()
        .items_center()
        .gap(px(6.))
        .rounded(px(4.))
        .whitespace_nowrap()
        .text_color(rgb(if on {
            TEXT
        } else if live {
            MUTED
        } else {
            DIM
        }))
        .when(live && !on, |d| d.cursor_pointer().hover(|s| s.text_color(rgb(TEXT))))
        .child(label.to_string())
        .children(sub.map(|s| div().text_size(px(11.)).text_color(rgb(DIM)).child(s)))
}

pub fn chip(label: &str) -> Stateful<Div> {
    press(
        word(label, None, true, true).bg(rgb(BAR)).cursor_pointer(),
        SharedString::from(label.to_string()),
    )
}

pub fn group(name: &'static str, all: Vec<(String, Option<String>, bool, Option<Hit>)>, on: Option<usize>, moved: Moved) -> Div {
    let wide = |(label, sub, ..): &(String, Option<String>, bool, Option<Hit>)| {
        let more = sub.as_ref().map_or(0., |s| 6. + s.chars().count() as f32 * 11. * 0.606);
        (20. + label.chars().count() as f32 * 13. * 0.606 + more).ceil()
    };
    let widths: Vec<f32> = all.iter().map(wide).collect();
    let spot = |i: usize| (2. + widths[..i].iter().map(|w| w + 2.).sum::<f32>(), widths[i]);
    let pill = |(x, w): (f32, f32)| {
        div()
            .absolute()
            .top(px(2.))
            .left(px(x))
            .w(px(w))
            .h(px(24.))
            .rounded(px(4.))
            .bg(rgb(BAR))
    };
    let slide = Animation::new(SLIDE).with_easing(ease_in_out);
    let under = on
        .filter(|to| *to < widths.len())
        .map(|to| match from(moved, name).filter(|was| *was != to && *was < widths.len()) {
            Some(was) => {
                let (a, b) = (spot(was), spot(to));
                let glide = move |_, t: f32| pill((a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t));
                pill(a).with_animation((name, to), slide, glide).into_any_element()
            }
            None => pill(spot(to)).into_any_element(),
        });
    let chips = all.into_iter().zip(&widths).enumerate().map(|(i, ((label, sub, live, hit), w))| {
        let chip = word(&label, sub, on == Some(i), live).relative().w(px(*w)).flex_none();
        chip.when_some(hit, |c, hit| c.on_mouse_down(MouseButton::Left, hit))
    });
    div()
        .relative()
        .flex()
        .flex_none()
        .gap(px(2.))
        .p(px(2.))
        .border_1()
        .border_color(rgb(BORDER))
        .rounded(px(6.))
        .children(under)
        .children(chips)
}

pub fn enter(el: Div, id: impl Into<ElementId>, time: Duration, soft: bool) -> AnyElement {
    match soft && !calm() {
        true => el
            .with_animation(id, Animation::new(time).with_easing(out), |el, t| el.opacity(t))
            .into_any_element(),
        false => el.into_any_element(),
    }
}

pub fn press(el: Div, id: impl Into<ElementId>) -> Stateful<Div> {
    el.id(id).active(|s| s.opacity(0.7))
}
