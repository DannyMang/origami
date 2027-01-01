use crate::{
    Asset, Mode, Origami,
    fade::curve,
    feel::{ENTER, enter, press, sheen},
    fold::Region,
    full::{corners, sides},
    journal,
    keys::stamp,
    land::Carry,
    later::Act,
    lint::Issue,
    oblong::rim,
    quill::trail,
    release::{VERSION, back},
    settings::gear,
    ship::{button, hint, quiet},
    stage::{draw, letterbox},
    tracks::{bars, heard},
    windows::label,
    words::mark,
};
use gpui::{
    AnyElement, App, Bounds, ClipboardItem, Context, Div, DragMoveEvent, ElementId, ElementInputHandler, ExternalPaths, FontWeight,
    GlobalElementId, HighlightStyle, InspectorElementId, IntoElement, LayoutId, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    ObjectFit, ParentElement, Path, PathBuilder, Pixels, Render, ScrollWheelEvent, SharedString, Stateful, Styled, StyledImage, StyledText,
    Window, canvas, deferred, div, fill, img, point, prelude::*, px, relative, rgb, rgba,
};
use origami_engine::{Look, level};
use origami_lang::{Clip, Kind, Timeline};
use std::{
    borrow::Cow,
    cell::RefCell,
    collections::{HashSet, hash_map::DefaultHasher},
    hash::{Hash, Hasher},
    mem,
    ops::Range,
    panic::Location,
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

const TAGS: &str = "https://github.com/DannyMang/origami/releases/tag/";

pub type Scans = (Vec<Region>, Vec<bool>, Vec<Issue>, Vec<(usize, usize, usize)>);

pub const FONT: &str = "Paper Mono";
pub const BG: u32 = 0x282c33;
pub const PANEL: u32 = 0x2f343e;
pub const BAR: u32 = 0x3b414d;
pub const BORDER: u32 = 0x464b57;
pub const LIFT: u32 = 0xffffff14;
pub const TEXT: u32 = 0xdce0e5;
pub const MUTED: u32 = 0xa9afbc;
pub const DIM: u32 = 0x878a98;
pub const BLUE: u32 = 0x74ade8;
pub const GREEN: u32 = 0xa1c181;
pub const PURPLE: u32 = 0xb477cf;
pub const ORANGE: u32 = 0xbf956a;
pub const RED: u32 = 0xd07277;
const CODE: u32 = 0xacb2be;
pub const COMMENT: u32 = 0x5d636f;
pub const GUTTER: u32 = 0x4e5a5f;
pub const INK: u32 = 0x1b1f25;
pub const DOCS: &str = "https://origami.video/docs";
pub const HEAD: f32 = 48.;
pub const RULER: f32 = 22.;
const HELP: &str =
    "mouse: drag the ruler to move the playhead, click a clip to select, drag to move, drag edges to trim, delete removes it, shift+delete also closes the gap, cmd+z undo, cmd+shift+z redo, f full screen
l  play, then double speed     k  stop     j  back one second     home end  start, end of the video     up down  previous, next cut
right-click (two-finger click) a clip for a menu: s splits it at the playhead, cmd+x cut, cmd+c copy, cmd+v paste at the playhead, cmd+d duplicate, cmd+t dissolve into the next clip, or every cut between the selected clips     cmd+a  select every clip     esc  let the selection go
click the script to type in it, cmd+s saves and applies, esc leaves     tab  the Assets list: arrows pick a file, enter adds it at the playhead, tab or esc goes back     scroll zooms the timeline, or with cmd when its lanes scroll     drag pane edges to resize     cmd+ cmd-  code size     cmd+0  reset layout     cmd+f  search     cmd+i  import files
the red dot records a voiceover from the playhead while it plays: space or the stop square keeps it, esc discards it; the microphone picks the input
Motion tab: click a clip to open its properties, drag a number sideways to change it, click a diamond to add or remove a key at the playhead
click a key for its time, value and ease, drag it to move it, delete removes it     Graph Editor: drag keys and curve handles
drag a property's dot onto another clip's property to make it follow, or click the dot to pick one; click the chip to break it     Graph tab: what follows what
Program: click text, a shape or a placed clip to select it, drag it to move it; with keys on its position the drag sets a key at the playhead
T beside the speed, or the t key, then typing adds text in the middle of the picture at the playhead, or a click adds it there: enter keeps the words
rectangle in the + menu, or the r key, then a drag in the picture draws a rectangle there at the playhead: esc cancels
the speech bubble beside the pen, or the c key, then a click in the picture, pins a comment for a coding agent: type it, enter keeps it, esc drops it
the speech bubble beside the gear lists the comments: click one to go to its frame, the circle checks it off and takes it off the picture until clicked here, the cross deletes it
fold code with the gutter arrows, cmd+opt+[ and cmd+opt+], or za zM zR in vim keys     cmd+,  settings
vim keys, once Vim mode is on in settings: esc enters them, i goes back
h l  frame        H L  second       w b  clip boundary    0 $ gg G  start, end
j k  layer        < >  shift clip   x  delete clip    space  play, pause    m' + letter  marks
v    select       y    yank code    gd  open in editor    / n N  search    .  repeat
:1:05  :goto 1:05  :f 1800  :export out.mp4 [--dry-run]  :e file.js  :set loop  :ir  :history  :q";

fn tab(label: impl IntoElement) -> Div {
    div()
        .h(px(34.))
        .flex_none()
        .flex()
        .items_center()
        .px_3()
        .bg(rgb(PANEL))
        .border_b_1()
        .border_color(rgb(BORDER))
        .child(label)
}

pub fn tokens(s: &str) -> impl Iterator<Item = (Range<usize>, HighlightStyle)> + '_ {
    let mut i = 0;
    std::iter::from_fn(move || {
        let rest = &s[i..];
        let c = rest.chars().next()?;
        let until = |f: fn(char) -> bool| rest.find(f).unwrap_or(rest.len());
        let (n, color) = match c {
            _ if rest.starts_with("//") => (rest.len(), COMMENT),
            '"' | '\'' => (rest[1..].find(c).map_or(rest.len(), |j| j + 2), GREEN),
            _ if c.is_ascii_digit() => (until(|c| !c.is_ascii_digit() && c != '.'), ORANGE),
            _ if c.is_alphabetic() || c == '_' => {
                let n = until(|c| !c.is_alphanumeric() && c != '_');
                let key = ["const", "let", "var", "function", "return"].contains(&&rest[..n]);
                (
                    n,
                    if key {
                        PURPLE
                    } else if rest[n..].starts_with('(') {
                        BLUE
                    } else {
                        CODE
                    },
                )
            }
            _ => (until(|c| c.is_alphanumeric() || "\"'_/".contains(c)).max(c.len_utf8()), CODE),
        };
        i += n;
        Some((i - n..i, rgb(color).into()))
    })
}

pub fn faces() -> Vec<Cow<'static, [u8]>> {
    let faces: [&[u8]; 3] = [
        include_bytes!("../fonts/PaperMono-Regular.ttf"),
        include_bytes!("../fonts/PaperMono-Medium.ttf"),
        include_bytes!("../fonts/PaperMono-Bold.ttf"),
    ];
    faces.map(Cow::Borrowed).into()
}

fn chip(label: &'static str) -> Stateful<Div> {
    press(div(), label)
        .px_2()
        .rounded(px(3.))
        .bg(rgb(BAR))
        .text_color(rgb(TEXT))
        .cursor_pointer()
        .hover(|s| s.bg(rgb(BORDER)))
        .child(label)
}

pub fn header() -> Div {
    let bar = div().h(px(34.)).flex_none().flex().items_center().gap_2();
    bar.bg(rgb(BAR)).border_b_1().border_color(rgb(BORDER))
}

pub fn footer() -> Div {
    let bar = div().h(px(28.)).flex_none().flex().items_center().justify_between().px_3();
    bar.bg(rgb(BAR)).border_t_1().border_color(rgb(BORDER))
}

fn strip() -> Div {
    let bar = div().h(px(30.)).flex_none().flex().items_center().gap_2().px_3();
    bar.bg(rgb(PANEL)).border_b_1().border_color(rgb(BORDER)).text_size(px(12.))
}

fn shown(s: &str, cols: Range<usize>) -> (usize, StyledText) {
    let edge = |c: usize| s.char_indices().nth(c).map_or(s.len(), |x| x.0);
    let (lead, a, b) = (edge(cols.start.saturating_sub(1 << 12)), edge(cols.start), edge(cols.end));
    let marks = tokens(&s[lead..]).map(|(r, h)| (r.start + lead..r.end + lead, h));
    let marks = marks.skip_while(|t| t.0.end <= a).take_while(|t| t.0.start < b);
    let marks = marks.map(|(r, h)| (r.start.max(a) - a..r.end.min(b) - a, h));
    (s[..a].chars().count(), StyledText::new(s[a..b].to_string()).with_highlights(marks))
}

thread_local! {
    static WAVES: RefCell<(usize, Vec<(Bounds<Pixels>, Vec<f32>, Path<Pixels>, usize)>)> = RefCell::default();
}

pub fn wave(bars: Vec<f32>, ink: u32) -> impl IntoElement {
    let draw = move |b: Bounds<Pixels>, _, window: &mut Window, _: &mut App| {
        let kept = WAVES.with_borrow_mut(|(now, k)| {
            let k = k.iter_mut().find(|k| k.0 == b && k.1 == bars)?;
            k.3 = *now;
            Some(k.2.clone())
        });
        let shape = kept.or_else(|| {
            let w = b.size.width / bars.len().max(1) as f32;
            let edge = |i: usize, side: f32| {
                let y = b.origin.y + b.size.height * (0.5 + side * bars[i].max(0.04) / 2.);
                [point(b.origin.x + w * i as f32, y), point(b.origin.x + w * (i + 1) as f32, y)]
            };
            let top = (0..bars.len()).flat_map(|i| edge(i, -1.));
            let bottom = (0..bars.len()).rev().flat_map(|i| edge(i, 1.).into_iter().rev());
            let mut shape = PathBuilder::fill();
            shape.add_polygon(&top.chain(bottom).collect::<Vec<_>>(), true);
            let shape = shape.build().ok()?;
            WAVES.with_borrow_mut(|(now, k)| {
                k.push((b, bars, shape.clone(), *now));
                let mut over = k.len().saturating_sub(64);
                k.retain(|w| {
                    let gone = over > 0 && w.3 + 1 < *now;
                    over -= gone as usize;
                    !gone
                });
            });
            Some(shape)
        });
        if let Some(shape) = shape {
            window.paint_path(shape, rgba(ink << 8 | 0xb0));
        }
    };
    canvas(|_, _, _| (), draw).size_full()
}

pub fn tint(kind: Kind) -> u32 {
    match kind {
        Kind::Video | Kind::Image | Kind::Group | Kind::Model => BLUE,
        Kind::Sound => GREEN,
        Kind::Text => PURPLE,
        Kind::Color | Kind::Camera | Kind::Light => DIM,
        Kind::Rect | Kind::Line | Kind::Path | Kind::Star => ORANGE,
    }
}

struct Flat(AnyElement);

impl IntoElement for Flat {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}

impl Element for Flat {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        (self.0.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.0.prepaint(window, cx);
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        window.paint_layer(bounds, |window| self.0.paint(window, cx));
    }
}

pub fn card() -> Div {
    div().bg(rgb(PANEL)).border_1().border_color(rgb(BORDER)).rounded(px(6.))
}

impl Origami {
    pub fn timecode(&self) -> String {
        let fps = self.tl.fps.max(1) as u64;
        let f = (self.t * fps as f64).round() as u64;
        let s = f / fps;
        format!("{:02}:{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60, f % fps)
    }

    fn clip(&mut self, c: &Clip, focused: bool, per: f64, cx: &mut Context<Self>) -> Div {
        let (len, d, held, z) = (c.end - c.start, self.span(), c.clone(), c.z);
        let wide = len / per;
        let (a, b) = (c.start, c.end);
        let edge = || div().absolute().top_0().bottom_0().w(px(8.)).cursor_col_resize();
        let ring = SharedString::from(format!("fade-{z}-{}", c.kind == Kind::Sound));
        let color = tint(c.kind);
        let rim = if focused { rgb(TEXT) } else { rgba(color << 8 | 0x80) };
        let thumbs = matches!(c.kind, Kind::Video | Kind::Image) && self.prefs.thumbs;
        let body = match c.kind {
            _ if thumbs => {
                let n = ((b - a) / d * 12.).ceil().clamp(1., 48.) as usize;
                let grid = 2f64.powf((len * c.speed / n as f64).max(0.1).log2().floor());
                let at = |i| {
                    let i = if c.reverse { n - 1 - i } else { i };
                    if c.kind == Kind::Image {
                        0.
                    } else {
                        ((c.src_in + (i as f64 + 0.5) / n as f64 * len * c.speed).max(0.) / grid).floor() * grid
                    }
                };
                let thumb = |this: &mut Self, t: f64| match this.asset(format!("{}@{t:.1}", c.src), &c.src, Some(t)) {
                    Some(Asset::Thumb(i)) => div()
                        .flex_1()
                        .h_full()
                        .child(img(i.clone()).size_full().object_fit(ObjectFit::Cover)),
                    _ => div().flex_1(),
                };
                Some(
                    div()
                        .flex()
                        .size_full()
                        .children((0..n).map(|i| thumb(self, at(i))).collect::<Vec<_>>())
                        .into_any_element(),
                )
            }
            Kind::Sound if self.prefs.waves => {
                let a = (c.src_in * 20.) as usize;
                let b = (((c.src_in + len * c.speed) * 20.) as usize).max(a);
                let mut bars: Vec<f32> = match self.asset(c.src.clone(), &c.src, None) {
                    Some(Asset::Wave(w)) => w[a.min(w.len())..b.min(w.len())]
                        .chunks(((b - a) / 160).max(1))
                        .map(|c| c.iter().fold(0., |m: f32, &p| m.max(p)))
                        .collect(),
                    _ => vec![],
                };
                if c.reverse {
                    bars.reverse();
                }
                let k = len / bars.len().max(1) as f64;
                let loud = |(i, v): (usize, f32)| (v * (c.gain * level(c, c.start + (i as f64 + 0.5) * k, true)) as f32).min(1.);
                Some(wave(bars.into_iter().enumerate().map(loud).collect(), GREEN).into_any_element())
            }
            _ => None,
        };
        div()
            .debug_selector(move || format!("clip-{z}"))
            .absolute()
            .top(px(3.))
            .bottom(px(3.))
            .left(relative(((a - self.pan) / d) as f32))
            .w(relative(((b - a) / d) as f32))
            .rounded(px(3.))
            .map(|d| match wide < 3. {
                true => d.bg(rim),
                false => d
                    .border_1()
                    .border_color(rim)
                    .bg(rgba(color << 8 | if focused { 0x55 } else { 0x24 })),
            })
            .overflow_hidden()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, e: &MouseDownEvent, window, cx| {
                    match e.modifiers.shift {
                        true => this.also(&held),
                        false => {
                            this.grab(&held, e.position.x, window);
                            this.vouch(cx);
                        }
                    }
                    cx.stop_propagation();
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                    if this.mouse {
                        this.release();
                        this.prime(z);
                        (this.menu, this.pin) = ("clip", e.position);
                    }
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .group(ring.clone())
            .children(body)
            .children(curve(c, thumbs))
            .children(self.rope(c, wide, focused, cx))
            .map(|d| match wide < 16. {
                true => d.cursor_col_resize(),
                false => d.child(edge().left_0()).child(edge().right_0()),
            })
            .children((wide > 5.).then(|| {
                div()
                    .debug_selector(move || format!("label-{z}"))
                    .absolute()
                    .top(px(3.))
                    .left(px(4. + ((self.pan - a).max(0.) / per) as f32))
                    .px_1()
                    .rounded(px(3.))
                    .bg(rgba(BG << 8 | 0xd9))
                    .text_size(px(11.))
                    .whitespace_nowrap()
                    .child(c.label.clone())
            }))
            .children(self.dots(c, wide, &ring, cx))
    }

    pub fn unroll(&self, list: Div, id: &'static str) -> AnyElement {
        self.aired.set(id);
        enter(list, id, ENTER, true)
    }

    pub fn lull(&mut self) {
        self.caret = self.anchor.or(self.cursor);
        (self.cursor, self.anchor) = (None, None);
        self.kept = self.knobbed.take();
        self.wiped = self.paint.take();
        self.offers.1.clear();
        self.shut = mem::take(&mut self.menu);
        self.note.clear();
        self.seal(false);
        self.file();
        self.recalled = None;
    }

    #[track_caller]
    pub fn tool(
        &self,
        label: impl IntoElement,
        cx: &mut Context<Self>,
        f: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) -> Stateful<Div> {
        press(div(), ElementId::CodeLocation(*Location::caller()))
            .h(px(26.))
            .px(px(8.))
            .flex()
            .items_center()
            .rounded(px(4.))
            .text_color(rgb(MUTED))
            .whitespace_nowrap()
            .cursor_pointer()
            .hover(|s| s.bg(rgba(LIFT)).text_color(rgb(TEXT)))
            .on_mouse_down(
                MouseButton::Left,
                Self::touch(cx, move |this, _, window, cx| {
                    if !this.menu.is_empty() {
                        this.lull();
                    }
                    f(this, window, cx)
                }),
            )
            .child(label)
    }

    fn grip(&self, wide: bool, cx: &mut Context<Self>) -> Div {
        let grip = div().absolute().on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, _, _, cx| {
                this.pull = Some(wide);
                cx.stop_propagation();
            }),
        );
        match wide {
            true => grip.top_0().bottom_0().left(px(-3.)).w(px(6.)).cursor_col_resize(),
            false => grip.left_0().right_0().top(px(-3.)).h(px(6.)).cursor_row_resize(),
        }
    }

    pub fn list(items: Vec<Stateful<Div>>) -> Div {
        let items = items.into_iter().enumerate().map(|(n, item)| item.id(("item", n)).flex_none());
        card()
            .occlude()
            .absolute()
            .bottom(px(26.))
            .p_1()
            .flex()
            .flex_col()
            .text_size(px(13.))
            .children(items)
    }

    fn menu(&self, label: &'static str, items: Vec<Stateful<Div>>, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let room = f32::from(window.viewport_size().height) - self.dock - 72.;
        let list = || {
            div()
                .absolute()
                .bottom_0()
                .right_0()
                .child(Self::list(items).right_0().id("list").max_h(px(room.max(60.))).overflow_y_scroll())
        };
        self.tool(label, cx, move |t, _, _| t.menu = if t.shut == label { "" } else { label })
            .id(label)
            .children((self.menu == label).then(|| deferred(self.unroll(list(), label))))
    }

    fn tools(&self, wide: f32, window: &Window, cx: &mut Context<Self>) -> Div {
        let pace = match self.rate {
            0.5 => "0.5x",
            2. => "2x",
            _ => "1x",
        };
        let row = |label: &'static str, key: String| {
            let line = div().flex_1().flex().justify_between().gap_4().child(label);
            line.child(div().text_color(rgb(DIM)).child(key))
        };
        let add = vec![
            self.tool(row("text", self.opener("type", "T")), cx, |t, _, _| t.write("text")),
            self.tool("caption", cx, |t, _, cx| t.caption(cx)),
            self.tool(row("rectangle", self.opener("rectangle", "R")), cx, |t, _, _| t.oblong())
                .debug_selector(|| "add-rectangle".into()),
        ];
        let more = vec![
            self.tool("zoom in", cx, |t, _, _| t.magnify(2.)),
            self.tool("zoom out", cx, |t, _, _| t.magnify(0.5)),
            self.tool("full screen", cx, |t, _, _| t.fullscreen()),
            self.tool("bigger code", cx, |t, _, _| t.scale(1.)),
            self.tool("smaller code", cx, |t, _, _| t.scale(-1.)),
            self.tool("reset layout", cx, |t, _, _| t.reset()),
            self.tool("export", cx, |t, _, _| t.ask()),
            self.quality(cx).id("quality"),
        ];
        let side = || div().flex_1().flex().items_center();
        let page = |label: &'static str, motion: bool, web: bool| {
            press(div(), label)
                .debug_selector(move || format!("page-{label}"))
                .cursor_pointer()
                .hover(|s| s.text_color(rgb(TEXT)))
                .text_color(rgb(if (self.motion, self.web) == (motion, web) { TEXT } else { DIM }))
                .on_mouse_down(
                    MouseButton::Left,
                    Self::touch(cx, move |this, _, _, _| {
                        if motion && !this.motion {
                            this.unveil();
                        }
                        (this.motion, this.web) = (motion, web);
                        if motion || web {
                            this.many.clear();
                        }
                    }),
                )
                .child(label)
        };
        let pages = div()
            .flex()
            .gap_4()
            .child(page("Timeline", false, false))
            .child(page("Motion", true, false))
            .child(page("Graph", false, true));
        let edits = (wide >= 700.).then(|| {
            div()
                .pl_4()
                .flex()
                .items_center()
                .text_size(px(20.))
                .child(self.tool("\u{21a9}", cx, |t, _, _| t.undo()))
                .child(self.tool("\u{21aa}", cx, |t, _, _| t.redo()))
                .child(self.tool("\u{2715}", cx, |t, _, cx| t.act(Act::Delete, cx)))
                .child(self.mic(cx))
        });
        let makers = (wide >= 540.).then(|| {
            div()
                .flex()
                .items_center()
                .child(self.tool(pace, cx, |t, _, _| t.pace()).text_size(px(13.)))
                .child(self.typer(cx))
                .child(self.tracer(cx))
                .child(self.commenter(cx))
                .child(self.menu("+", add, window, cx))
        });
        let clock = (wide >= 900.).then(|| {
            self.tool(format!("{} / {}", self.timecode(), stamp(self.tl.duration)), cx, |t, _, cx| {
                let s = ((t.t * t.fps()).round() / t.fps() * 1000. + 1e-6).floor() / 1000.;
                cx.write_to_clipboard(ClipboardItem::new_string(s.to_string()));
                t.note = format!("copied {s}");
            })
            .text_size(px(13.))
        });
        tab(side().debug_selector(|| "left".into()).child(pages).children(edits))
            .overflow_hidden()
            .debug_selector(|| "tools".into())
            .child(
                div()
                    .debug_selector(|| "transport".into())
                    .flex()
                    .text_size(px(16.))
                    .child(self.tool("|\u{25c0}", cx, |t, _, _| t.step(-1.)))
                    .child(
                        self.tool(if self.player.is_some() { "||" } else { "\u{25b6}" }, cx, |t, _, _| t.toggle())
                            .debug_selector(|| "play".into()),
                    )
                    .child(self.tool("\u{25b6}|", cx, |t, _, _| t.step(1.)))
                    .child(self.recorder(cx)),
            )
            .child(
                side()
                    .debug_selector(|| "right".into())
                    .justify_end()
                    .text_size(px(20.))
                    .children(makers)
                    .child(self.menu("\u{22ef}", more, window, cx))
                    .children(clock),
            )
    }

    fn strips(&mut self, tl: &Timeline, focus: Option<&Clip>, per: f64, cx: &mut Context<Self>) -> Vec<Div> {
        self.stiffen();
        let (d, pan) = (self.span(), self.pan);
        let x = |t: f64| relative(((t - pan) / d) as f32);
        let ghosts = match self.landing.filter(|_| cx.has_active_drag()) {
            Some((t, true)) => self
                .arrivals
                .1
                .iter()
                .map(|c| Clip {
                    start: c.start + t,
                    end: c.end + t,
                    ..c.clone()
                })
                .collect(),
            _ => vec![],
        };
        let sound = |c: &Clip| Clip {
            kind: Kind::Sound,
            video: false,
            ..c.clone()
        };
        let (linked, echoes): (Vec<Clip>, Vec<Clip>) = (
            bars(&tl.clips).into_iter().map(|i| sound(&tl.clips[i])).collect(),
            ghosts.iter().filter(|c| heard(c)).map(sound).collect(),
        );
        let [video, audio] = self
            .tracks
            .lay(&tl.clips, &linked, echoes.iter().chain(&ghosts), tl.fps.max(1) as f64);
        let videos = video.len();
        let rows = video.into_iter().rev().map(|l| (true, l));
        let rows: Vec<_> = rows.chain(audio.into_iter().map(|l| (false, l))).collect();
        let tall = |video: bool| if video { 56. } else { 46. };
        let live = self.growing();
        let room = rows.iter().map(|r| tall(r.0)).sum::<f32>() + live.iter().map(|_| tall(false)).sum::<f32>();
        let fit = ((self.dock - 30.) / room).clamp(0.5, 1.);
        self.squash = fit;
        self.climb.1 = (room * fit - self.dock + 30.).max(0.);
        self.climb.0 = self.climb.0.clamp(0., self.climb.1);
        let step = [1., 2., 5., 10., 15., 30., 60., 120., 300., 600.]
            .into_iter()
            .find(|s| d / s <= 10.)
            .unwrap_or(1800.);
        let ticks = ((pan / step).ceil() as usize..=((pan + d) / step) as usize).map(|i| i as f64 * step);
        let lead = self.lead();
        let label = |s: String| hint(&s).w(px(lead)).flex_none().pl_3().flex().items_center();
        let mark = |t: f64, s: String| {
            div()
                .absolute()
                .left(x(t))
                .pl_1()
                .border_l_1()
                .border_color(rgb(BORDER))
                .text_size(px(10.))
                .text_color(rgb(DIM))
                .child(s)
        };
        let lane = |name: String, video: bool, clips: Vec<Div>, new: bool, flat: bool| {
            let clips = div().flex_1().overflow_hidden().children(clips);
            div()
                .h(px(tall(video) * fit))
                .flex_none()
                .flex()
                .pr_3()
                .when(new, |l| l.bg(rgba(BLUE << 8 | 0x12)))
                .child(label(name).when(new, |l| l.text_color(rgb(BLUE))))
                .child(match flat {
                    true => Flat(clips.into_any_element()).into_any_element(),
                    false => clips.into_any_element(),
                })
        };
        let voice = live.map(|clip| lane(format!("A{}", rows.len() - videos + 1), false, vec![clip], false, false));
        let tops: Vec<f32> = rows.iter().scan(0., |y, r| Some(mem::replace(y, *y + tall(r.0) * fit))).collect();
        let rungs = rows.iter().zip(&tops).flat_map(|((video, clips), top)| {
            let (top, bottom) = (*top, top + tall(*video) * fit);
            clips.iter().filter(|c| !c.1).map(move |c| (c.0.z, top, bottom))
        });
        self.rungs = rungs.collect();
        let many: HashSet<u32> = self.several().iter().map(|c| c.z).collect();
        let rows = rows.into_iter().enumerate().map(|(i, (video, clips))| {
            let name = if video {
                format!("V{}", videos - i)
            } else {
                format!("A{}", i - videos + 1)
            };
            let new = !clips.is_empty() && clips.iter().all(|(_, g)| *g);
            let gap = self.gap().filter(|g| g.sound != video && clips.iter().any(|(c, _)| c.z == g.next));
            let mut clips: Vec<(u32, (&Clip, bool))> = clips
                .into_iter()
                .filter(|(c, _)| c.end > pan && c.start < pan + d)
                .zip(0u32..)
                .map(|(c, i)| (i.reverse_bits(), c))
                .collect();
            clips.sort_by_key(|c| c.0);
            let flat = video && clips.iter().all(|(_, (c, g))| *g || !matches!(c.kind, Kind::Video | Kind::Image));
            let mut clips: Vec<Div> = clips
                .into_iter()
                .map(|(_, (c, g))| match g {
                    true => self.phantom(c),
                    false => self.clip(c, focus.is_some_and(|f| f.z == c.z) || many.contains(&c.z), per, cx),
                })
                .collect();
            clips.extend(gap.map(|g| {
                div()
                    .debug_selector(|| "gap".into())
                    .absolute()
                    .top(px(3.))
                    .bottom(px(3.))
                    .left(x(g.from))
                    .w(relative(((g.to - g.from) / d) as f32))
                    .rounded(px(3.))
                    .border_1()
                    .border_color(rgba(TEXT << 8 | 0x60))
                    .bg(rgba(TEXT << 8 | 0x0c))
            }));
            let nth = if video { videos - 1 - i } else { i - videos };
            let pick = cx.listener(move |this, e: &MouseDownEvent, window, _| {
                if e.click_count == 1 && this.mouse && f32::from(e.position.x) >= this.lead() {
                    this.pick_gap(!video, nth, this.at(e.position.x, window));
                }
            });
            match tops[i] > self.climb.0 + self.dock || tops[i] + tall(video) * fit < self.climb.0 {
                true => div().h(px(tall(video) * fit)).flex_none(),
                false => lane(name, video, clips, new, flat).on_mouse_down(MouseButton::Left, pick),
            }
        });
        let rows: Vec<Div> = rows.chain(voice).collect();
        let ink = if self.take.is_some() { RED } else { TEXT };
        let k = ((self.t - pan) / d) as f32;
        let wedge = |w: f32| div().w(px(w)).h(px(3.)).bg(rgb(ink));
        let head = (0. ..=1.).contains(&k).then(|| {
            div()
                .absolute()
                .top_0()
                .left(relative(k))
                .ml(px(-6.))
                .w(px(13.))
                .flex()
                .flex_col()
                .items_center()
                .child(wedge(13.))
                .child(wedge(9.))
                .child(wedge(5.))
                .child(wedge(1.))
        });
        let select = match self.mode {
            Mode::Visual(a) => Some(
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .left(x(a.min(self.t)))
                    .w(relative(((a - self.t).abs() / d) as f32))
                    .bg(rgba(BLUE << 8 | 0x30)),
            ),
            _ => None,
        };
        let ruler = div()
            .h(px(RULER))
            .flex_none()
            .flex()
            .pr_3()
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, e: &MouseDownEvent, window, cx| {
                    this.scrub(e.position.x, window);
                    cx.notify();
                }),
            )
            .child(label(String::new()))
            .child(
                div()
                    .debug_selector(|| "ruler".into())
                    .flex_1()
                    .overflow_hidden()
                    .children(ticks.map(|t| mark(t, format!("{}:{:02}", t as u64 / 60, t as u64 % 60))))
                    .children(
                        self.marks
                            .iter()
                            .map(|(m, &t)| mark(t, m.to_string()).top(px(10.)).text_color(rgb(ORANGE))),
                    ),
            );
        let line = div()
            .absolute()
            .top_0()
            .bottom_0()
            .left(px(self.lead()))
            .right_3()
            .overflow_hidden()
            .children(select)
            .child(div().absolute().top_0().bottom_0().left(x(self.t)).w(px(1.)).bg(rgb(ink)))
            .children(self.landing.filter(|_| cx.has_active_drag()).map(|(t, fit)| {
                let (tone, said) = match fit {
                    true => (BLUE, stamp(t)),
                    false => (RED, "not a video, sound, picture or .srt".into()),
                };
                let chip = div().absolute().top(px(3.)).left(px(6.)).px_1().rounded(px(3.)).bg(rgb(tone));
                let chip = chip.text_size(px(11.)).text_color(rgb(INK)).whitespace_nowrap().child(said);
                div().absolute().top_0().bottom_0().left(x(t)).w(px(2.)).bg(rgb(tone)).child(chip)
            }));
        let flag = div().absolute().top_0().left(px(self.lead())).right_3().children(head);
        let rows = div().mt(px(-self.climb.0)).flex().flex_col().children(rows);
        vec![ruler, div().flex_1().overflow_hidden().child(rows), line, flag]
    }

    fn timeline(&mut self, tl: &Timeline, focus: Option<&Clip>, per: f64, wide: f32, window: &Window, cx: &mut Context<Self>) -> Div {
        let body = match (self.web, self.motion) {
            (true, _) => vec![self.web((wide, self.dock), cx)],
            (_, true) => self.scene(per, cx),
            _ => self.strips(tl, focus, per, cx),
        };
        div()
            .flex_none()
            .flex()
            .flex_col()
            .bg(rgb(PANEL))
            .border_t_1()
            .border_color(rgb(BORDER))
            .child(self.tools(wide, window, cx))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .h(px(self.dock))
                    .overflow_hidden()
                    .on_scroll_wheel(cx.listener(|this, e: &ScrollWheelEvent, window, cx| {
                        this.scroll(e, window);
                        cx.notify();
                    }))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, e: &MouseDownEvent, window, cx| {
                            if this.scrubbing || !this.mouse || this.motion || this.web {
                                return;
                            }
                            match e.click_count {
                                1 => {
                                    (this.sel, this.unpicked, this.laid) = (None, true, None);
                                    this.lasso = Some((e.position, e.position));
                                    this.many.clear();
                                }
                                2 => this.seek(this.at(e.position.x, window)),
                                _ => {}
                            }
                            cx.notify();
                        }),
                    )
                    .on_drag_move(cx.listener(|this, e: &DragMoveEvent<ExternalPaths>, window, cx| {
                        let paths = e.drag(cx).paths().to_vec();
                        this.hover(&paths, None, e.bounds, e.event.position, window, cx);
                    }))
                    .on_drag_move(cx.listener(|this, e: &DragMoveEvent<Carry>, window, cx| {
                        let Carry(path, part) = e.drag(cx);
                        let (paths, part) = ([path.clone()], *part);
                        this.hover(&paths, part, e.bounds, e.event.position, window, cx);
                    }))
                    .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| this.alight(paths.paths(), None, cx)))
                    .on_drop(cx.listener(|this, held: &Carry, _, cx| this.alight(std::slice::from_ref(&held.0), held.1, cx)))
                    .children(body),
            )
            .child(self.grip(false, cx))
    }

    pub fn scans(&self) -> Rc<Scans> {
        let (mut hash, seek) = (DefaultHasher::new(), self.seeker.as_ref().map(|s| s.as_str()));
        let script = (&self.lines, &self.folded, self.bad, &self.err, self.dirty);
        (script, self.rev, Arc::as_ptr(&self.tl), seek, &self.finding, self.modes).hash(&mut hash);
        let mut kept = self.scans.borrow_mut();
        if kept.0 != hash.finish() {
            *kept = (hash.finish(), Rc::new((self.regions(), self.hidden(), self.issues(), self.hits())));
        }
        kept.1.clone()
    }

    fn script(&self, focus: Option<&Clip>, rows: usize, cx: &mut Context<Self>) -> Div {
        let (dial, ledger, assets, adjust) = (self.dial(cx), self.ledger(rows, cx), self.piler(cx), self.adjuster(cx));
        let active = focus.map_or(0, |c| c.line as usize);
        let outline = focus.filter(|c| self.sel == Some(c.z)).map_or(vec![], |c| self.outline(c));
        let caret = self.cursor;
        let (keys, me) = (self.focus.clone(), cx.entity());
        let hear = move |at: Bounds<Pixels>, _: (), window: &mut Window, cx: &mut App| {
            window.handle_input(&keys, ElementInputHandler::new(at, me.clone()), cx)
        };
        let span = self.chosen();
        let state = match (self.dirty, self.rifts.len()) {
            (_, 1) => "1 conflict".into(),
            (_, 2..) => format!("{} conflicts", self.rifts.len()),
            (true, _) => "unsaved changes".into(),
            _ if self.saved.is_empty() => String::new(),
            _ => format!("saved {}", self.saved),
        };
        let name = self.script.file_name().unwrap_or_default().to_string_lossy().to_string();
        let scans = self.scans();
        let (regions, hidden, issues, found) = &*scans;
        let lit = self.lit();
        let playing: Vec<_> = self
            .under()
            .into_iter()
            .flat_map(|c| [c.home, c.line].map(|n| Some((self.block(regions, n)?, tint(c.kind)))))
            .flatten()
            .collect();
        let seen = (self.left / self.glyph()) as usize;
        let seen = seen.saturating_sub(64)..seen + (self.side / self.glyph()) as usize + 64;
        let row = |(i, s): (usize, &String)| {
            let (from, text) = shown(s, seen.clone());
            let on = i + 1 == active;
            let mark = playing.iter().find(|p| p.0.contains(&i)).map(|p| p.1);
            let region = regions.iter().find(|r| r.start == i);
            let shut = region.is_some() && self.folded.contains(s);
            let arrow = div()
                .id(("fold", i))
                .w(px(1.5 * self.glyph()))
                .flex_none()
                .text_color(rgb(DIM))
                .when(region.is_some(), |d| {
                    d.cursor_pointer().active(|s| s.opacity(0.7)).hover(|s| s.text_color(rgb(TEXT)))
                })
                .children(region.map(|_| if shut { "\u{25b8}" } else { "\u{25be}" }))
                .on_mouse_down(MouseButton::Left, Self::touch(cx, move |this, _, _, _| this.fold(i, None)));
            let number = div()
                .w(px(3.5 * self.glyph()))
                .flex_none()
                .text_color(rgb(match on {
                    _ if i + 1 == self.bad as usize => RED,
                    true => TEXT,
                    false => GUTTER,
                }))
                .child(format!("{:>3}", i + 1));
            div()
                .debug_selector(move || format!("line-{}", i + 1))
                .h(px(self.row()))
                .flex()
                .items_center()
                .whitespace_nowrap()
                .when(on, |d| d.bg(rgb(PANEL)))
                .when_some(self.rifts.iter().position(|r| (r.0..r.0 + r.1 + r.2).contains(&i)), |d, n| {
                    let (at, mine, _) = self.rifts[n];
                    let (tone, side) = if i < at + mine {
                        (BLUE, "current change")
                    } else {
                        (GREEN, "incoming change")
                    };
                    let label = div().absolute().top_0().bottom_0().right_0().px_3().flex().items_center();
                    let label = label.text_size(px(11.)).text_color(rgb(tone)).child(side);
                    d.bg(rgba(tone << 8 | if n == 0 { 0x30 } else { 0x18 }))
                        .children((i == at || i == at + mine).then_some(label))
                })
                .when_some(lit.filter(|l| (l.1..l.1 + l.2).contains(&i)), |d, l| {
                    d.bg(rgba(BLUE << 8 | (l.0 * 96.) as u32))
                })
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, e: &MouseDownEvent, window, cx| {
                        if !this.mouse {
                            return;
                        }
                        this.blink(cx);
                        let from = this.caret.filter(|_| e.modifiers.shift && e.click_count == 1);
                        this.place(e.position, window);
                        (this.anchor, this.picking) = (from.or(this.cursor), Some(e.position).filter(|_| e.click_count == 1));
                        this.away = true;
                        this.widen(e.click_count);
                        if e.click_count == 3 {
                            this.glance(i, cx);
                        }
                        this.grasp();
                        let hit = this
                            .tl
                            .clips
                            .iter()
                            .filter(|c| c.line as usize == i + 1)
                            .map(|c| (this.first(c.start), c.z));
                        if let Some((t, z)) = hit.min_by(|a, b| a.0.total_cmp(&b.0)) {
                            this.key = this.key.filter(|k| k.0 == z);
                            this.many.clear();
                            this.single(z);
                            if this.motion && !this.open.contains(&z) {
                                this.open.push(z);
                            }
                            this.seek(t);
                        }
                        this.ghost = None;
                        if e.click_count > 1 {
                            this.refer();
                        }
                        cx.notify();
                    }),
                )
                .children(
                    found[found.partition_point(|h| (h.0, h.1 + h.2) <= (i, seen.start))..]
                        .iter()
                        .take_while(|h| h.0 == i && h.1 < seen.end)
                        .map(|h| {
                            div()
                                .absolute()
                                .top_0()
                                .bottom_0()
                                .left(px(self.inset() + h.1 as f32 * self.glyph()))
                                .w(px(h.2 as f32 * self.glyph()))
                                .bg(rgba(ORANGE << 8 | 0x48))
                        }),
                )
                .children(outline.iter().filter(|(r, _)| *r == i).map(|(_, cols)| {
                    div()
                        .absolute()
                        .top(px(1.))
                        .bottom(px(1.))
                        .left(px(self.inset() + cols.start as f32 * self.glyph() - 2.))
                        .w(px((cols.end - cols.start) as f32 * self.glyph() + 4.))
                        .rounded(px(3.))
                        .border_1()
                        .border_color(rgba(BLUE << 8 | 0xa0))
                        .bg(rgba(BLUE << 8 | 0x18))
                }))
                .children(span.filter(|(a, b)| a.0 <= i && i <= b.0).map(|(a, b)| {
                    let from = if i == a.0 { a.1 } else { 0 };
                    let to = if i == b.0 { b.1 } else { s.chars().count() + 1 };
                    div()
                        .absolute()
                        .top_0()
                        .bottom_0()
                        .left(px(self.inset() + from as f32 * self.glyph()))
                        .w(px((to - from) as f32 * self.glyph()))
                        .bg(rgba(BLUE << 8 | 0x50))
                }))
                .children(issues.iter().filter(|x| x.row == i).flat_map(|x| {
                    let (from, wide) = (
                        self.inset() + x.span.0 as f32 * self.glyph(),
                        (x.span.1 - x.span.0) as f32 * self.glyph(),
                    );
                    let shown = ((self.side - from) / 3. + 1.) as usize;
                    ((-from / 3.).max(0.) as usize..((wide / 3.) as usize).min(shown)).map(move |n| {
                        div()
                            .absolute()
                            .bottom(px(if n % 2 == 0 { 1. } else { 3. }))
                            .left(px(from + n as f32 * 3.))
                            .size(px(2.))
                            .bg(rgb(if x.warn { ORANGE } else { RED }))
                    })
                }))
                .children(self.lined(i).map(|(a, b)| {
                    div()
                        .absolute()
                        .bottom(px(2.))
                        .left(px(self.inset() + a as f32 * self.glyph()))
                        .w(px((b - a) as f32 * self.glyph()))
                        .h(px(1.))
                        .bg(rgb(BLUE))
                }))
                .on_mouse_move(cx.listener(move |this, e: &MouseMoveEvent, window, cx| {
                    let at = this.over(e.position, window).filter(|_| this.mouse);
                    if this.hover != at {
                        let (now, warm) = (Instant::now(), this.tipped && this.hover.is_some() && at.is_some());
                        let since = now.checked_sub(Duration::from_millis(450)).filter(|_| warm).unwrap_or(now);
                        (this.hover, this.since, this.tipped) = (at, since, warm);
                        cx.notify();
                    }
                }))
                .child(div().ml(px(self.inset() + from as f32 * self.glyph())).flex_none().child(text))
                .children(region.filter(|_| shut).map(|r| {
                    let note = div().px_3().flex().items_center().text_color(rgb(DIM)).child(r.note.clone());
                    note.when(r.run, |n| n.absolute().top_0().bottom_0().right_0().bg(rgb(BG)))
                }))
                .children(caret.filter(|c| c.0 == i).map(|c| {
                    div()
                        .absolute()
                        .left(px(self.inset() + c.1 as f32 * self.glyph()))
                        .top(px(self.row() * 0.14))
                        .w(px(2.))
                        .h(px(self.row() * 0.72))
                        .bg(rgb(BLUE))
                        .child(canvas(|_, _, _| (), hear.clone()).size_full())
                }))
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .bottom_0()
                        .left_0()
                        .w(px(self.gutter()))
                        .pl_3()
                        .flex()
                        .items_center()
                        .bg(rgb(if on { PANEL } else { BG }))
                        .children(mark.map(|t| div().absolute().top_0().bottom_0().left(px(4.)).w(px(3.)).bg(rgb(t))))
                        .children(self.prefs.numbers.then_some(number))
                        .child(arrow),
                )
        };
        let on = assets.is_some() || adjust.is_some();
        let pick = |label: String, lit: bool, id: &'static str| {
            press(div(), id)
                .h_full()
                .flex()
                .items_center()
                .gap_2()
                .cursor_pointer()
                .hover(|s| s.text_color(rgb(TEXT)))
                .text_color(rgb(if lit { TEXT } else { DIM }))
                .when(lit, |d| d.border_b_1().border_color(rgb(BLUE)))
                .debug_selector(move || id.into())
                .child(label)
        };
        let code = pick(name, !on, "tab-script")
            .children(self.dirty.then(|| div().size(px(7.)).rounded_full().bg(rgb(TEXT))))
            .on_mouse_down(
                MouseButton::Left,
                Self::touch(cx, |this, _, _, _| (this.media.open, this.adjust) = (false, false)),
            );
        let media = pick("Assets".into(), assets.is_some(), "tab-assets")
            .on_mouse_down(MouseButton::Left, Self::touch(cx, |this, _, _, cx| this.pile(cx)));
        let media = media
            .drag_over::<ExternalPaths>(|s, _, _, _| s.text_color(rgb(TEXT)).bg(rgba(BLUE << 8 | 0x33)))
            .on_drag_move(cx.listener(|this, e: &DragMoveEvent<ExternalPaths>, _, cx| this.beckon(e, cx)))
            .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
                this.pile(cx);
                this.ingest(paths.paths().to_vec(), None, cx);
            }));
        let tuned = pick("Adjust".into(), self.adjust, "tab-adjust")
            .on_mouse_down(MouseButton::Left, Self::touch(cx, |this, _, _, cx| this.adjusting(cx)));
        let state = div()
            .text_size(px(11.))
            .text_color(rgb(if self.dirty { ORANGE } else { DIM }))
            .child(state);
        div()
            .w(px(self.side))
            .flex_none()
            .flex()
            .flex_col()
            .border_l_1()
            .border_color(rgb(BORDER))
            .child(
                tab(code)
                    .gap_3()
                    .pr(px(6.))
                    .child(media)
                    .child(tuned)
                    .child(div().flex_1())
                    .child(state)
                    .children((!on).then_some(dial)),
            )
            .children(self.clash.then(|| {
                let pick = |label: &'static str, mine: bool| {
                    chip(label).on_mouse_down(
                        MouseButton::Left,
                        Self::touch(cx, move |this, _, _, cx| {
                            this.stay();
                            this.dirty = mine;
                            match mine {
                                true => this.store(),
                                false => {
                                    this.shelve(this.text());
                                    this.load(cx)
                                }
                            }
                        }),
                    )
                };
                let (told, mine, theirs) = match self.rifts.is_empty() {
                    true => ("your code differs from the file on disk", "keep mine", "use disk"),
                    false => ("changed on disk", "accept all current", "accept all incoming"),
                };
                strip()
                    .child(div().text_color(rgb(ORANGE)).child(told))
                    .child(div().flex_1())
                    .child(pick(mine, true))
                    .child(pick(theirs, false))
            }))
            .children((!self.rifts.is_empty()).then(|| {
                let pick = |label: &'static str, mine: bool, theirs: bool| {
                    chip(label).on_mouse_down(MouseButton::Left, Self::touch(cx, move |this, _, _, _| this.accept(mine, theirs)))
                };
                strip()
                    .child(
                        div()
                            .text_color(rgb(DIM))
                            .child(format!("conflict {} of {}", self.rifted + 1 - self.rifts.len(), self.rifted)),
                    )
                    .child(div().flex_1())
                    .child(pick("accept current", true, false))
                    .child(pick("accept incoming", false, true))
                    .child(pick("accept both", true, true))
            }))
            .children(self.finding.as_ref().map(|q| {
                let hits = found.len();
                let step = |label: &'static str, on: bool| {
                    press(div(), label)
                        .px_2()
                        .rounded(px(3.))
                        .text_color(rgb(MUTED))
                        .cursor_pointer()
                        .hover(|s| s.bg(rgb(BAR)).text_color(rgb(TEXT)))
                        .child(label)
                        .on_mouse_down(MouseButton::Left, Self::touch(cx, move |this, _, _, _| this.hunt(Some(on))))
                };
                let mode = |label: &'static str, i: usize| {
                    press(div(), label)
                        .px_1()
                        .rounded(px(3.))
                        .text_size(px(12.))
                        .text_color(rgb(if self.modes[i] { TEXT } else { MUTED }))
                        .hover(|s| s.text_color(rgb(TEXT)))
                        .when(self.modes[i], |d| d.bg(rgba(BLUE << 8 | 0x40)))
                        .cursor_pointer()
                        .child(label)
                        .on_mouse_down(MouseButton::Left, Self::touch(cx, move |this, _, _, _| this.flip(i)))
                };
                let bad = self.seeker.is_none() && !q.is_empty();
                strip()
                    .text_size(px(13.))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.away = false;
                            cx.notify();
                        }),
                    )
                    .child(
                        div()
                            .cursor_text()
                            .flex()
                            .items_center()
                            .when(q.is_empty(), |d| d.flex_row_reverse().text_color(rgb(DIM)))
                            .when(bad, |d| d.text_color(rgb(RED)))
                            .child(if q.is_empty() { "Search\u{2026}".into() } else { q.clone() })
                            .when(!self.away, |d| d.child(div().w(px(1.)).h(px(14.)).bg(rgb(BLUE)))),
                    )
                    .child(div().flex_1())
                    .child(mode("Aa", 0))
                    .child(mode("wd", 1))
                    .child(mode(".*", 2))
                    .child(hint(&format!("{}/{hits}", (self.hit + 1).min(hits))))
                    .child(step("\u{2039}", false))
                    .child(step("\u{203a}", true))
            }))
            .children(ledger)
            .children(assets)
            .children(adjust)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .when(self.comparing() || on, |d| d.hidden())
                    .pt_2()
                    .text_size(px(self.prefs.font))
                    .when(self.mouse, |d| d.cursor_text())
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, e: &MouseDownEvent, _, cx| {
                            if this.mouse && this.line_at(e.position).is_none() {
                                this.blink(cx);
                                this.reveal(usize::MAX);
                                let from = this.caret.filter(|_| e.modifiers.shift);
                                this.all();
                                (this.anchor, this.picking, this.away) = (from.or(this.cursor), Some(e.position), true);
                                cx.notify();
                            }
                        }),
                    )
                    .on_scroll_wheel(cx.listener(|this, e: &ScrollWheelEvent, _, cx| {
                        let by = e.delta.pixel_delta(px(22.));
                        match by.x.abs() > by.y.abs() {
                            true => this.sway(f32::from(by.x)),
                            false => this.roll(f32::from(by.y) / this.row()),
                        }
                        this.hover = None;
                        cx.notify();
                    }))
                    .children(
                        self.lines
                            .iter()
                            .enumerate()
                            .skip(self.top as usize)
                            .filter(|(i, _)| !hidden[*i])
                            .take(rows)
                            .map(row),
                    ),
            )
            .child(self.grip(true, cx))
    }

    fn aside(&self) -> Option<String> {
        Some(self.note.clone()).filter(|n| self.take.is_none() && !self.err.is_empty() && !n.is_empty())
    }

    fn status(&self, focus: Option<&Clip>, cx: &mut Context<Self>) -> Div {
        let (tag, hint) = self.lens();
        let mode = match &self.mode {
            _ if self.take.is_some() => "-- REC --".into(),
            _ if !tag.is_empty() => tag,
            Mode::Command(s) => format!(":{s}"),
            Mode::Search(s) => format!("/{s}"),
            Mode::Visual(_) => "-- VISUAL --".into(),
            Mode::Normal if self.words.is_some() => "-- TEXT --".into(),
            Mode::Normal if self.writing.is_some() => "-- COMMENT --".into(),
            Mode::Normal if self.cursor.is_some() => "-- EDIT --".into(),
            Mode::Normal if self.mouse => "-- MOUSE --".into(),
            Mode::Normal => "-- NORMAL --".into(),
        };
        let (color, info) = match (&self.take, focus, self.filmed()) {
            (Some(take), ..) => (RED, take.about()),
            _ if !self.failed.is_empty() => (RED, format!("export failed: {}", self.failed)),
            _ if !hint.is_empty() && self.note.is_empty() => (TEXT, hint.into()),
            _ if !self.err.is_empty() => (RED, self.err.clone()),
            _ if !self.note.is_empty() => (TEXT, self.note.clone()),
            (.., Some(film)) => film,
            _ if !self.tl.note.is_empty() => (TEXT, self.tl.note.clone()),
            (_, Some(c), _) => (MUTED, format!("{}  line {}", self.code(c, c.start, c.end), c.line)),
            _ => (MUTED, String::new()),
        };
        let broken = !self.prefs.panel && self.failed.is_empty() && !self.err.is_empty();
        let keys = format!("{}{}", self.count, self.pending.map(String::from).unwrap_or_default());
        footer()
            .child(
                div()
                    .min_w_0()
                    .flex()
                    .gap_4()
                    .child(
                        div()
                            .id("mode")
                            .flex()
                            .flex_none()
                            .gap_4()
                            .when(self.prefs.vim, |d| {
                                d.cursor_pointer().active(|s| s.opacity(0.7)).hover(|s| s.bg(rgba(LIFT)))
                            })
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _, _, cx| {
                                    (this.mouse, this.mode) = (!this.mouse || !this.prefs.vim, Mode::Normal);
                                    cx.notify();
                                }),
                            )
                            .child(div().font_weight(FontWeight::MEDIUM).child(mode))
                            .children((!self.mouse).then(|| div().text_color(rgb(DIM)).child("i or click here for mouse"))),
                    )
                    .children(self.aside())
                    .child(div().min_w_0().truncate().text_color(rgb(color)).child(info))
                    .children((!self.failed.is_empty()).then(|| {
                        let help = div().flex_none().text_color(rgb(DIM)).child("esc dismisses");
                        help.debug_selector(|| "dismiss".into())
                    }))
                    .children(broken.then(|| {
                        let label = if self.bad > 0 {
                            format!("show line {}", self.bad)
                        } else {
                            "show the code".into()
                        };
                        let link = quiet(&label).flex_none().debug_selector(|| "show-error".into());
                        link.on_mouse_down(
                            MouseButton::Left,
                            Self::touch(cx, |this, _, _, _| {
                                (this.media.open, this.adjust) = (false, false);
                                this.untuck();
                                this.reveal((this.bad as usize).saturating_sub(1));
                            }),
                        )
                    })),
            )
            .child(
                div()
                    .debug_selector(|| "position".into())
                    .flex_none()
                    .pl_4()
                    .flex()
                    .gap_4()
                    .text_color(rgb(MUTED))
                    .child(keys)
                    .child(if self.prefs.looping { "loop" } else { "" })
                    .child(div().text_color(rgb(TEXT)).child(self.timecode())),
            )
    }

    pub fn hollow(&self) -> bool {
        self.image.is_none() && self.boot.is_none() && self.tl.size.0 > 0
    }

    pub fn opener(&self, id: &str, vim: &str) -> String {
        if self.mouse { self.prefs.said(id) } else { vim.into() }
    }

    pub fn invite(&self) -> Option<String> {
        let busy = self.full || self.laden || self.words.is_some() || self.trace.is_some() || self.oblong.is_some();
        if busy || !self.hollow() || !self.tl.clips.is_empty() || !self.err.is_empty() {
            return None;
        }
        let key = self.opener("type", "T");
        Some(match key.is_empty() {
            true => "Drop a video here".into(),
            false => format!("Drop a video here, or press {key} to add a title"),
        })
    }

    pub fn wait(&self) -> Option<String> {
        self.boot.filter(|b| b.0.elapsed() > Duration::from_millis(100))?;
        let name = self.script.file_name().unwrap_or_default().to_string_lossy();
        Some(match self.reading {
            true => format!("loading {name}"),
            false => "drawing the first frame".into(),
        })
    }

    fn launch(&self, cx: &mut Context<Self>) -> Div {
        let button = |label: &'static str| {
            press(div(), label)
                .h(px(36.))
                .px(px(18.))
                .flex()
                .items_center()
                .rounded(px(6.))
                .cursor_pointer()
                .child(label)
        };
        let news = |said: String| {
            press(div(), SharedString::from(said.clone()))
                .hover(|s| s.text_color(rgb(TEXT)))
                .text_size(px(12.))
                .text_color(rgb(BLUE))
                .underline()
                .cursor_pointer()
                .child(said)
        };
        let recent = self.recent.iter().filter(|p| p.exists()).enumerate().map(|(n, p)| {
            let (path, (name, dir)) = (p.clone(), label(p));
            press(div(), ("recent", n))
                .w(px(420.))
                .h(px(30.))
                .px_3()
                .flex()
                .items_center()
                .justify_between()
                .gap_4()
                .rounded(px(6.))
                .cursor_pointer()
                .hover(|s| s.bg(rgb(PANEL)))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, window, cx| this.switch(path.clone(), window, cx)),
                )
                .child(name)
                .child(hint(&dir))
        });
        let recent: Vec<_> = recent.collect();
        self.listen(cx)
            .items_center()
            .justify_center()
            .gap(px(28.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(4.))
                    .child(div().text_size(px(22.)).child("origami"))
                    .child(match self.latest.clone() {
                        Some((tag, url, _)) => news(if back(&tag) {
                            format!("v{VERSION} withdrawn \u{b7} get v{tag}")
                        } else {
                            format!("v{VERSION} \u{b7} v{tag} available")
                        })
                        .on_mouse_down(MouseButton::Left, move |_, _, cx| cx.open_url(&url)),
                        None => press(div(), "version")
                            .hover(|s| s.text_color(rgb(TEXT)))
                            .text_size(px(12.))
                            .text_color(rgb(DIM))
                            .cursor_pointer()
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.open_url(&format!("{TAGS}v{VERSION}")))
                            .child(format!("v{VERSION}")),
                    })
                    .children(self.crashed.then(|| {
                        news("Origami quit unexpectedly last time \u{b7} Report a Bug".into())
                            .debug_selector(|| "crashed".into())
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.open_url(&journal::mail()))
                    })),
            )
            .child(
                div()
                    .flex()
                    .gap(px(10.))
                    .text_size(px(14.))
                    .child(
                        button("New project")
                            .bg(rgb(BLUE))
                            .text_color(rgb(INK))
                            .relative()
                            .child(sheen(6.))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _, _, cx| {
                                    this.create();
                                    cx.notify();
                                }),
                            ),
                    )
                    .child(
                        button("Open\u{2026}")
                            .hover(|s| s.bg(rgba(LIFT)))
                            .border_1()
                            .border_color(rgb(BORDER))
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _, window, cx| this.browse(false, None, window, cx, Self::switch)),
                            ),
                    )
                    .child(
                        button("Docs")
                            .hover(|s| s.bg(rgba(LIFT)))
                            .border_1()
                            .border_color(rgb(BORDER))
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.open_url(DOCS)),
                    ),
            )
            .children((!recent.is_empty()).then(|| {
                div()
                    .flex()
                    .flex_col()
                    .text_size(px(13.))
                    .child(hint("Recent").px_3().pb_1())
                    .children(recent)
            }))
            .children(self.consent(cx))
            .child(
                div()
                    .absolute()
                    .top(px(4.))
                    .right(px(6.))
                    .child(self.tool(gear(), cx, |t, _, cx| t.tuning(cx))),
            )
            .child(
                press(quiet("created by daniel ung"), "author")
                    .absolute()
                    .bottom(px(20.))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.open_url("https://x.com/danielung19")),
            )
            .children(self.starter(cx))
            .children(self.doubter(cx))
    }
}

impl Render for Origami {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        WAVES.with_borrow_mut(|w| w.0 += 1);
        if !window.is_fullscreen() {
            let (seen, at) = (window.viewport_size(), window.bounds().origin);
            self.prefs.window = (f32::from(seen.width), f32::from(seen.height));
            self.prefs.spot = Some((f32::from(at.x), f32::from(at.y)));
        }
        if self.titled != self.script {
            self.titled.clone_from(&self.script);
            let name = label(&self.script).0;
            window.set_window_title(if name.is_empty() { "origami" } else { &name });
        }
        self.veil(window);
        self.heard = self.focus.is_focused(window) && self.hears();
        if self.desk.is_some() {
            return self.settings(cx).children(self.doubter(cx));
        }
        if self.script.as_os_str().is_empty() {
            return self.launch(cx);
        }
        if let Some(x) = self.push.filter(|_| mem::take(&mut self.again)) {
            self.drag_to(x, window);
        }
        self.reseat(cx);
        self.resume(window, cx);
        self.settle(window);
        let tl = self.ahead();
        let focus = self.focused().cloned();
        let help = div().absolute().inset_0().p_4().flex().items_center().justify_center().child(
            card()
                .id("help")
                .debug_selector(|| "help".into())
                .occlude()
                .min_w_0()
                .max_h_full()
                .overflow_y_scroll()
                .p_4()
                .children(HELP.lines().map(|l| div().child(l.to_string())))
                .children(self.prefs.moved().map(|l| div().text_color(rgb(BLUE)).child(l))),
        );
        let h = f32::from(window.viewport_size().height);
        let rows = ((h - self.head() - 28.) / self.row()).ceil().max(0.) as usize;
        let (me, image, flat) = (cx.weak_entity(), self.image.clone(), self.look.is_none());
        let (marks, caret) = (self.marks().filter(|_| flat), self.caret().filter(|_| flat));
        let (trace, ghost) = (self.trace.clone().filter(|_| flat), self.ghost.clone().filter(|_| flat));
        let oblong = self.oblong.clone().filter(|_| flat);
        let (pad, size) = (if self.full { 0. } else { 12. }, (tl.size.0 as usize, tl.size.1 as usize));
        let seen = move |b: Bounds<Pixels>, window: &mut Window, cx: &mut App| {
            let _ = me.update(cx, |this, cx| {
                let first = this.stage.size.width <= px(0.);
                (this.stage, this.dense) = (b, window.scale_factor());
                if first {
                    this.refresh(cx);
                }
            });
        };
        let hollow = self.hollow();
        let show = move |b: Bounds<Pixels>, _, window: &mut Window, _: &mut App| {
            let sheet = letterbox(b, pad, size);
            if hollow {
                window.paint_quad(fill(sheet, rgb(0)));
            }
            if let Some(image) = image {
                let _ = window.paint_image(sheet, Default::default(), image, 0, false);
            }
            if let Some(marks) = &marks {
                draw(marks, sheet, window);
            }
            if let Some((bar, all)) = caret {
                mark(bar, all, sheet, window);
            }
            if let Some(points) = &trace {
                trail(points, sheet, window, false);
            }
            if let Some(points) = &oblong {
                rim(points, sheet, window);
            }
            if let Some(points) = &ghost {
                trail(points, sheet, window, true);
            }
        };
        let stage = div()
            .flex_1()
            .min_h_0()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, e: &MouseDownEvent, _, cx| {
                    if let Some(look) = this.look {
                        this.orbit = match look {
                            Look::Free(yaw, pitch) => Some((e.position, yaw, pitch)),
                            _ => None,
                        };
                    } else if this.trace.is_some() && !this.full {
                        this.dot(e.position, e.click_count);
                    } else if this.oblong.is_some() && !this.full {
                        this.spread(e.position);
                    } else if this.commenting && !this.full {
                        this.post(e.position);
                    } else if this.pen && !this.full {
                        this.print(e.position, cx);
                    } else if !(e.click_count == 2 && !this.full && this.retype(e.position)) && this.mouse && !this.clasp(e.position) {
                        this.press = Some(e.position);
                    }
                    cx.notify();
                }),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, e: &MouseUpEvent, _, cx| {
                    if this.press.take().is_some_and(|p| (e.position - p).magnitude() <= 3.) {
                        this.toggle();
                        cx.notify();
                    }
                }),
            )
            .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| this.insert(paths.paths(), None, cx)))
            .on_drop(cx.listener(|this, held: &Carry, _, cx| this.insert(std::slice::from_ref(&held.0), held.1, cx)))
            .when((self.pen || self.trace.is_some() || self.oblong.is_some()) && !self.full, |d| {
                d.cursor_crosshair()
            })
            .overflow_hidden()
            .child(canvas(seen, show).size_full())
            .children(self.cuffs())
            .children(self.pins())
            .children(self.marker(window, cx))
            .children(self.invite().map(|said| {
                let (wide, note) = (
                    self.sheet().size.width,
                    div().absolute().inset_0().flex().items_center().justify_center(),
                );
                let line = div()
                    .px_3()
                    .text_center()
                    .text_color(rgb(MUTED))
                    .when(wide > px(0.), |d| d.max_w(wide));
                note.child(line.debug_selector(|| "invite".into()).child(said))
            }))
            .children(self.wait().map(|said| {
                let note = div().absolute().inset_0().flex().items_center().justify_center();
                note.text_color(rgb(DIM)).child(said)
            }));
        let up = |this: &mut Self, e: &MouseUpEvent, _: &mut Window, cx: &mut Context<Self>| {
            if this.spanning() {
                this.spread(e.position);
            }
            this.release();
            this.reseat(cx);
            this.retrack(cx);
            this.stir = Instant::now();
            cx.notify();
        };
        let root = self
            .listen(cx)
            .bg(rgb(if self.full { 0 } else { BG }))
            .capture_any_mouse_down(cx.listener(|this, e: &MouseDownEvent, _, cx| {
                this.down = e.button == MouseButton::Left;
                this.pinned();
                this.lull();
                this.later.retain(Act::firm);
                (this.press, this.media.held, this.spent) = (None, false, false);
                this.stir = Instant::now();
                cx.notify();
            }))
            .on_mouse_move(cx.listener(|this, e: &MouseMoveEvent, window, cx| {
                if e.pressed_button != Some(MouseButton::Left) {
                    this.release();
                    this.retrack(cx);
                }
                if this.full {
                    this.stir = Instant::now();
                    cx.notify();
                }
                this.outside = false;
                if this.commenting {
                    cx.notify();
                }
                if this.hover.is_some() && this.over(e.position, window).is_none() {
                    this.hover = None;
                    cx.notify();
                }
                if this.spanning() {
                    this.spread(e.position);
                    cx.notify();
                } else if this.orbit.is_some() {
                    this.orbit(e.position);
                    this.watch(cx);
                    cx.notify();
                } else if this.eyeing {
                    this.scan(e.position.x, window);
                    cx.notify();
                } else if let Some(wide) = this.pull {
                    this.resize(wide, e.position.x, e.position.y, window);
                    cx.notify();
                } else if this.turning.is_some() {
                    this.turn(e.position, window);
                    this.watch(cx);
                    cx.notify();
                } else if this.cord.is_some() {
                    this.haul(e.position, window);
                    cx.notify();
                } else if this.slip.is_some() {
                    this.slide(e.position);
                    this.watch(cx);
                    cx.notify();
                } else if this
                    .picking
                    .is_some_and(|p| this.chosen().is_some() || (e.position - p).magnitude() > 3.)
                {
                    this.place(e.position, window);
                    cx.notify();
                } else if this.full && this.scrubbing {
                    this.glide(e.position.x, window);
                    cx.notify();
                } else if this.lasso.is_some() {
                    this.sweep(e.position, window);
                    cx.notify();
                } else if this.scrubbing || this.drag.is_some() {
                    this.drag_to(e.position.x, window);
                    this.watch(cx);
                    cx.notify();
                }
            }))
            .on_mouse_up(MouseButton::Left, cx.listener(up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(up));
        if self.full {
            return root.child(stage).children(self.bar(window, cx));
        }
        root.child(
            header()
                .pl(px(72.))
                .child(
                    div()
                        .min_w_0()
                        .flex()
                        .items_center()
                        .child(self.projects(cx))
                        .child(div().flex_none().text_color(rgb(DIM)).child("origami")),
                )
                .child(div().flex_1())
                .child(self.inbox(cx))
                .child(
                    self.tool(sides(self.prefs.panel), cx, |t, _, cx| t.tuck(cx))
                        .debug_selector(|| "panel".into()),
                )
                .child(self.tool(gear(), cx, |t, _, cx| t.tuning(cx)))
                .child(
                    button("Export", true)
                        .id("export-open")
                        .debug_selector(|| "export-open".into())
                        .flex_none()
                        .h(px(24.))
                        .px(px(12.))
                        .mr(px(10.))
                        .on_mouse_down(MouseButton::Left, Self::touch(cx, |t, _, _, _| t.ask())),
                ),
        )
        .child(
            div()
                .flex()
                .flex_1()
                .min_h_0()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w_0()
                        .child(
                            tab("Program")
                                .child(div().flex_1())
                                .children(self.views().then(|| {
                                    let name = match self.look {
                                        None => "camera",
                                        Some(Look::Free(..)) => "free view",
                                        Some(Look::Top) => "top",
                                        Some(Look::Front) => "front",
                                        Some(Look::Side) => "side",
                                    };
                                    self.tool(name, cx, |t, _, _| t.view())
                                }))
                                .child(self.tool(corners(true), cx, |t, _, _| t.fullscreen())),
                        )
                        .child(stage)
                        .child(self.timeline(
                            &tl,
                            focus.as_ref(),
                            self.per_px(window),
                            f32::from(window.viewport_size().width) - self.side,
                            window,
                            cx,
                        )),
                )
                .children(self.prefs.panel.then(|| self.script(focus.as_ref(), rows, cx))),
        )
        .child(self.status(focus.as_ref(), cx))
        .children(self.popup(window, cx).map(|list| {
            list.occlude().on_scroll_wheel(cx.listener(|this, e: &ScrollWheelEvent, _, cx| {
                this.skim(f32::from(e.delta.pixel_delta(px(22.)).y) / this.row());
                cx.notify();
            }))
        }))
        .children(self.knobs(window, cx))
        .children(self.keyed(window, cx))
        .children(self.fonts(window, cx))
        .children(self.actions(window, cx))
        .children(self.hiding(window, cx))
        .children(self.band())
        .children(self.vista(window, cx))
        .children(self.wires(window, cx))
        .children(self.cable())
        .children(self.tip(window).map(|(at, tip, text)| {
            at.child(press(tip.occlude(), "tip").cursor_pointer().on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(text.clone()));
                    this.note = format!("copied the note: {text}");
                    cx.notify();
                }),
            ))
        }))
        .children(self.peep(window, cx))
        .children(self.help.then_some(help))
        .children(self.finished(cx))
        .children(self.dialog(cx))
        .children(self.starter(cx))
        .children(self.doubter(cx))
        .map(|root| {
            if self.aired.take() != self.menu {
                self.menu = "";
            }
            root
        })
    }
}

#[cfg(test)]
mod tests {
    use std::{fs, rc::Rc};

    // the built-in code font has the letter width the editor assumes, so the text cursor lines up with the text
    #[test]
    fn built_in_font_fits() {
        let face = &super::faces()[0];
        let word = |at: usize| u16::from_be_bytes([face[at], face[at + 1]]);
        let table = |tag: &[u8]| {
            let mut rows = (0..word(4) as usize).map(|i| &face[12 + 16 * i..28 + 16 * i]);
            let row = rows.find(|r| r[..4] == *tag).unwrap();
            u32::from_be_bytes([row[8], row[9], row[10], row[11]]) as usize
        };
        assert_eq!((word(table(b"hmtx")), word(table(b"head") + 18)), (606, 1000));
    }

    // a waveform that has not moved is not rebuilt on every redraw, only a limited number are kept, and each is as tall
    // as its clip is loud
    #[gpui::test]
    fn waves_keep_their_shape(cx: &mut gpui::TestAppContext) {
        let dir = std::env::temp_dir().join("origami-waves-test");
        fs::create_dir_all(&dir).unwrap();
        crate::tests::film(&dir.join("s.wav"), "anullsrc", &["-t", "4"]);
        let (path, src) = (dir.join("edit.js"), "stack(sound(\"s.wav\"))");
        fs::write(&path, src).unwrap();
        let tl = origami_lang::eval(&path, false, origami_engine::footprint).unwrap();
        let (view, cx) = crate::tests::shown(cx, false, |app, _| {
            (app.script, app.lines, app.tl) = (path.clone(), vec![src.into()], std::sync::Arc::new(tl));
            app.assets
                .insert(app.tl.clips[0].src.clone(), Some(crate::Asset::Wave(vec![0.5; 80])));
        });
        let mut draw = |f: &dyn Fn(&mut crate::Origami)| {
            view.update(cx, |o, cx| {
                f(o);
                cx.notify();
            });
            cx.run_until_parked();
            super::WAVES.with_borrow(|k| k.1.len())
        };
        let first = draw(&|_| {});
        assert!(first > 0);
        assert!((1..6).all(|i| draw(&|o| o.t = i as f64 / 30.) == first));
        for (gain, tall) in [(0.5, 0.25), (0., 0.), (4., 1.)] {
            draw(&|o| std::sync::Arc::make_mut(&mut o.tl).clips[0].gain = gain);
            assert!(super::WAVES.with_borrow(|k| k.1.last().unwrap().1.iter().all(|v| *v == tall)));
        }
        let first = draw(&|o| std::sync::Arc::make_mut(&mut o.tl).clips[0].gain = 1.);
        let zoomed: Vec<usize> = (1..100).map(|i| draw(&|o| o.zoom = 1. + i as f64 / 20.)).collect();
        assert_eq!((zoomed[0], zoomed[98]), (first + 1, 64));
    }

    // more waveforms than the cache usually keeps stay kept while they are all on screen, so a redraw builds none again
    #[gpui::test]
    fn crowded_waves_stay_cached(cx: &mut gpui::TestAppContext) {
        let dir = crate::tests::scratch("crowded-waves");
        crate::tests::film(&dir.join("s.wav"), "anullsrc", &["-t", "1"]);
        let src = format!(
            "stack({})",
            (0..100)
                .map(|i| format!("sound(\"s.wav\").trim(0, 0.5).at({})", i as f64 / 2.))
                .collect::<Vec<_>>()
                .join(", ")
        );
        let path = dir.join("edit.js");
        fs::write(&path, &src).unwrap();
        let tl = origami_lang::eval(&path, false, origami_engine::footprint).unwrap();
        let (view, cx) = crate::tests::shown(cx, false, |app, _| {
            (app.script, app.lines, app.tl) = (path.clone(), vec![src.clone()], std::sync::Arc::new(tl));
            app.assets
                .insert(app.tl.clips[0].src.clone(), Some(crate::Asset::Wave(vec![0.5; 80])));
        });
        let mut draw = || {
            view.update(cx, |_, cx| cx.notify());
            cx.run_until_parked();
            super::WAVES.with_borrow(|k| k.1.len())
        };
        let first = draw();
        assert!(first >= 100 && draw() == first, "{first}");
    }

    // at every allowed window and panel size the timeline toolbar's groups sit side by side without overlapping,
    // and the play controls are centred at the default size
    #[gpui::test]
    fn toolbar_fits(cx: &mut gpui::TestAppContext) {
        let path = std::env::temp_dir().join("origami-toolbar-test.js");
        fs::write(&path, "color('#000').for(700)").unwrap();
        let tl = origami_lang::eval(&path, false, origami_engine::footprint).unwrap();
        let (view, cx) = crate::tests::shown(cx, false, |app, _| (app.script, app.tl) = (path.clone(), std::sync::Arc::new(tl)));
        let mut laid = |w: f32, side: f32| {
            cx.simulate_resize(gpui::size(gpui::px(w), gpui::px(600.)));
            view.update(cx, |o, cx| {
                o.side = side;
                cx.notify();
            });
            cx.run_until_parked();
            let edges = ["tools", "left", "transport", "right"].map(|name| {
                let b = cx.debug_bounds(name).unwrap();
                (f32::from(b.left()), f32::from(b.right()))
            });
            (edges, w - view.update(cx, |o, _| o.side))
        };
        for (w, side) in (680..2000)
            .step_by(20)
            .flat_map(|w| (260..1600).step_by(20).map(move |side| (w as f32, side as f32)))
        {
            let ([bar, left, mid, right], pane) = laid(w, side);
            let inside = bar == (0., pane) && bar.0 <= left.0 && right.1 <= bar.1;
            assert!(
                inside && left.1 <= mid.0 && mid.1 <= right.0,
                "{w} {side} {bar:?} {left:?} {mid:?} {right:?}"
            );
        }
        let ([_, _, mid, _], pane) = laid(1512., 520.);
        assert!(((mid.0 + mid.1) / 2. - pane / 2.).abs() < 1., "{mid:?} {pane}");
    }

    // Export at the top right opens the dialog that cmd+shift+e opens, and stays in the window beside the other buttons at
    // the smallest size, also when the project's name is long
    #[gpui::test]
    fn export_has_a_button(cx: &mut gpui::TestAppContext) {
        let path = crate::tests::scratch("export-button").join(format!("{}.js", "long".repeat(40)));
        fs::write(&path, "color('#000').for(1)").unwrap();
        let (view, cx) = crate::tests::shown(cx, true, |o, cx| o.open(path, cx));
        crate::tests::settle(&view, cx);
        for w in [680., 1512.] {
            cx.simulate_resize(gpui::size(gpui::px(w), gpui::px(600.)));
            cx.run_until_parked();
            let [name, notes, panel, export] =
                ["projects", "comments", "panel", "export-open"].map(|name| cx.debug_bounds(name).unwrap_or_else(|| panic!("no {name}")));
            assert!(
                name.right() <= notes.left() && notes.right() <= panel.left(),
                "{w} {name:?} {notes:?}"
            );
            assert!(
                panel.right() < export.left() && export.right() == gpui::px(w - 10.),
                "{w} {export:?}"
            );
            assert!(export.top() > gpui::px(0.) && export.bottom() < gpui::px(34.), "{export:?}");
            assert!(view.update(cx, |o, _| o.ship.is_none()));
            cx.simulate_click(export.center(), Default::default());
            assert!(cx.debug_bounds("export-go").is_some() && view.update(cx, |o, _| o.ship.is_some()));
            cx.simulate_keystrokes("escape");
        }
    }

    // the help panel stays inside the window with a margin, at the default and the smallest window size
    #[gpui::test]
    fn help_fits(cx: &mut gpui::TestAppContext) {
        let (view, cx) = crate::tests::shown(cx, true, |app, _| app.script = "edit.js".into());
        cx.simulate_keystrokes("escape : h e l p enter");
        assert!(view.update(cx, |o, _| o.help));
        for (w, h) in [(1512., 900.), (680., 330.)] {
            cx.simulate_resize(gpui::size(gpui::px(w), gpui::px(h)));
            cx.run_until_parked();
            let b = cx.debug_bounds("help").unwrap();
            let edges = [b.left(), b.top(), b.right(), b.bottom()].map(f32::from);
            assert!(
                edges[0] >= 16. && edges[1] >= 16. && edges[2] <= w - 16. && edges[3] <= h - 16.,
                "{edges:?}"
            );
        }
    }

    // when an export finishes while the script has an error, the status bar shows the export result too
    #[gpui::test]
    fn export_result_shows_beside_an_error(cx: &mut gpui::TestAppContext) {
        let (view, cx) = crate::tests::shown(cx, false, |_, _| {});
        let said = view.update_in(cx, |o, window, cx| {
            let job = ("exported out.mp4".to_string(), true);
            (o.err, o.export) = ("line 1: wrong".into(), Some(std::sync::Arc::new(std::sync::Mutex::new(job))));
            o.tick(window, cx);
            let both = (o.export.is_none(), o.aside());
            o.err.clear();
            (both, o.aside(), o.note.clone())
        });
        let done = "exported out.mp4".to_string();
        assert_eq!(said, ((true, Some(done.clone())), None, done));
    }

    // a failed export stays in the status bar as an error through other keys, until escape or the next export,
    // and a long reason is cut short so the way to dismiss it and the playhead's time stay in view.
    // the export's progress does not come back once the error is dismissed
    #[gpui::test]
    fn failed_export_stays_until_dismissed(cx: &mut gpui::TestAppContext) {
        let (view, cx) = crate::tests::window(cx, "failed", "color('#ff0000').for(1)");
        let fail = |cx: &mut gpui::VisualTestContext| {
            view.update_in(cx, |o, window, cx| {
                o.note = "exporting 40%".into();
                o.export = Some(std::sync::Arc::new(std::sync::Mutex::new(("disk full".to_string(), true))));
                o.tick(window, cx);
            });
        };
        view.update_in(cx, |o, window, _| window.focus(&o.focus));
        fail(cx);
        assert_eq!(view.update(cx, |o, _| o.note.clone()), "");
        cx.simulate_keystrokes("j k");
        let kept = view.update(cx, |o, _| (o.failed.clone(), o.export.is_some()));
        assert_eq!(kept, ("disk full".into(), false));
        view.update(cx, |o, cx| {
            o.failed = "a long reason ".repeat(60);
            cx.notify();
        });
        cx.run_until_parked();
        let (help, end) = (cx.debug_bounds("dismiss").unwrap(), cx.debug_bounds("position").unwrap());
        let wide = cx.update(|window, _| window.viewport_size().width);
        assert!(help.right() <= end.left() && end.right() <= wide, "{help:?} {end:?} {wide:?}");
        cx.simulate_keystrokes("escape");
        assert_eq!(view.update(cx, |o, _| o.failed.clone()), "");
        fail(cx);
        let out = std::env::temp_dir().join("origami-failed-test.mp4").to_string_lossy().to_string();
        view.update(cx, |o, cx| o.send(out, Default::default(), cx));
        assert_eq!(
            view.update(cx, |o, _| (o.failed.clone(), o.export.is_some())),
            (String::new(), true)
        );
    }

    // thumbnails not shown recently are let go so memory does not keep growing, while waveforms are kept
    #[gpui::test]
    fn thumbnails_stay_bounded(cx: &mut gpui::TestAppContext) {
        let (view, cx) = crate::tests::shown(cx, false, |_, _| {});
        let (held, kept) = view.update_in(cx, |o, window, cx| {
            o.assets.insert("s.wav".into(), Some(crate::Asset::Wave(vec![0.5])));
            let show = |o: &mut crate::Origami, i: usize| {
                let key = format!("a.mp4@{i}.0");
                if o.asset(key.clone(), "a.mp4", Some(i as f64)).is_none() {
                    o.assets.insert(key, Some(crate::Asset::Thumb(crate::bitmap(vec![0; 64], 4, 4))));
                }
            };
            for i in 1..5000 {
                show(o, i);
                show(o, 0);
                o.jobs.clear();
                o.tick(window, cx);
            }
            let kept = matches!(o.asset("a.mp4@0.0".into(), "a.mp4", Some(0.)), Some(crate::Asset::Thumb(_)))
                && matches!(o.asset("s.wav".into(), "s.wav", None), Some(crate::Asset::Wave(_)));
            (o.assets.len() + o.aged.len(), kept && o.jobs.is_empty())
        });
        assert!(held <= 1002 && kept, "{held}");
    }

    // when a thumbnail finishes, the next one waiting starts at once instead of at the next frame
    #[gpui::test]
    fn thumbnails_start_as_others_finish(cx: &mut gpui::TestAppContext) {
        let (view, cx) = crate::tests::shown(cx, false, |_, _| {});
        view.update(cx, |o, cx| {
            o.jobs = (0..6)
                .map(|i| (format!("gone.mp4@{i}.0"), "gone.mp4".into(), Some(i as f64)))
                .collect();
            o.fill(cx);
        });
        cx.run_until_parked();
        assert_eq!(view.update(cx, |o, _| (o.jobs.len(), o.loading, o.assets.len())), (0, 0, 6));
    }

    // folds, warnings and search matches in the code update when the script, a fold, the error or the search changes
    #[gpui::test]
    fn scans_follow_the_script(cx: &mut gpui::TestAppContext) {
        let (view, cx) = crate::tests::shown(cx, false, |app, _| {
            app.lines = ["stack(", "  text('a')),", "  text('b'),", ")"].map(String::from).into()
        });
        view.update(cx, |o, _| {
            let first = o.scans();
            assert!(Rc::ptr_eq(&first, &o.scans()));
            assert_eq!((first.1.clone(), first.2.len(), first.3.len()), (vec![false; 4], 1, 0));
            o.lines[1] = "  text('a'),".into();
            assert_eq!(o.scans().2.len(), 0);
            o.fold(0, Some(true));
            assert_eq!(o.scans().1, [false, true, true, true]);
            (o.bad, o.err, o.finding) = (2, "wrong".into(), Some("text".into()));
            o.aim();
            assert_eq!((o.scans().2[0].row, o.scans().3.len()), (1, 2));
        });
    }

    // warnings remembered between edits always match warnings worked out from scratch
    #[gpui::test]
    fn kept_warnings_match_fresh(cx: &mut gpui::TestAppContext) {
        let path = std::env::temp_dir().join("origami-kept-warnings-test.js");
        std::fs::write(&path, "color('#000').for(1)").unwrap();
        let mut tl = origami_lang::eval(&path, false, origami_engine::footprint).unwrap();
        (tl.clips[0].kind, tl.clips[0].total, tl.clips[0].line) = (origami_lang::Kind::Video, 5., 5);
        let (view, cx) = crate::tests::shown(cx, false, |app, _| {
            let src = [
                "stack(",
                "  text('a').opacity(3),",
                "  video('a.mp4').trim(2, 1),",
                "  video('b.mp4').trim(0, 9),",
                ")",
            ];
            app.lines = src.map(String::from).into();
        });
        view.update(cx, |o, _| {
            let all = |o: &crate::Origami| o.issues().into_iter().map(|i| (i.row, i.span, i.text)).collect::<Vec<_>>();
            let check = |o: &crate::Origami| {
                let kept = all(o);
                o.linted.take();
                assert_eq!(kept, all(o));
                kept.len()
            };
            assert_eq!(check(o), 2);
            o.lines[1] = "  text('a').opacity(0.5),".into();
            assert_eq!(check(o), 1);
            o.lines.insert(0, "let x = 1".into());
            assert_eq!(check(o), 1);
            (o.tl, o.rev) = (std::sync::Arc::new(tl), o.rev + 1);
            assert_eq!(check(o), 2);
        });
    }

    // pressing on a timeline row crowded with clips picks up the clip drawn at that spot
    #[gpui::test]
    fn crowded_lanes_pick_the_pressed_clip(cx: &mut gpui::TestAppContext) {
        use gpui::{Modifiers, MouseButton, point, px, size};
        let clips: Vec<String> = (0..64).map(|i| format!("text(\"{i}\").for(1)")).collect();
        let (view, cx) = crate::tests::window(cx, "crowd", &format!("cat({})\n", clips.join(", ")));
        cx.simulate_resize(size(px(1512.), px(900.)));
        cx.run_until_parked();
        for k in [0, 5, 31, 62, 63] {
            let x = view.update_in(cx, |o, window, _| px(o.lead() + ((k as f64 + 0.5) / o.per_px(window)) as f32));
            let picked = (0..40).find_map(|row| {
                let at = point(x, px(890. - row as f32 * 6.));
                cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
                let held = view.update(cx, |o, _| o.drag.as_ref().map(|d| d.1.z));
                cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
                held
            });
            assert_eq!(picked, Some(k));
        }
    }

    // the code editor stays fast on one enormous line, with an error, many search matches or many words
    #[gpui::test]
    fn huge_lines_draw_quickly(cx: &mut gpui::TestAppContext) {
        let (view, cx) = crate::tests::shown(cx, false, |_, _| {});
        view.update(cx, |o, cx| {
            let mut took = |o: &mut crate::Origami, line: &str, n: usize| {
                o.lines = vec![line.repeat(n)];
                o.scans();
                let at = crate::tests::spent();
                o.script(None, 40, cx);
                crate::tests::spent() - at
            };
            for left in [0., 100_000.] {
                o.left = left * o.glyph();
                (o.bad, o.err, o.finding) = (1, "wrong".into(), None);
                o.aim();
                let a = took(o, "x ", 200_000);
                (o.bad, o.finding) = (0, Some("x".into()));
                o.aim();
                let b = took(o, "x ", 500_000);
                o.finding = None;
                o.aim();
                let c = took(o, "a(", 3_000_000);
                let most = if cfg!(debug_assertions) { 0.2 } else { 0.04 };
                assert!([a, b, c].iter().all(|&t| t < most), "{left} {a} {b} {c}");
            }
        });
    }
}
