use crate::{
    Origami,
    clip::{between, cut, short, takes},
    complete::{called, family},
    feel::{ENTER, enter, group, press},
    knob::{SMALL, ink},
    later::Act,
    motion::{Call, Entry, Pull, UNQUOTABLE, arg, bare, literal, makes, parse, splice, surplus, trail, unquotable, written},
    mouse::Grab,
    prefs::Prefs,
    pulse,
    scene::{gem, stem, stroke, title, typing},
    several::mark,
    ship::button,
    site::{Page, Place, blank, bred, every, outer, without},
    tune::{told, tuned},
    view::{self, BAR, BG, BLUE, BORDER, DIM, MUTED, PANEL, RED, TEXT},
    windows::label,
};
use gpui::{
    Anchored, AnyElement, App, Bounds, Context, Corner, Div, FontWeight, MouseButton, MouseDownEvent, Pixels, Point, ScrollStrategy,
    SharedString, Stateful, Window, anchored, canvas, deferred, div, point, prelude::*, px, rgb, rgba, uniform_list,
};
use origami_engine::tone;
use origami_lang::{Clip, Fx, Grade, Kind, Timeline, Val};
use std::{
    cell::Cell,
    collections::{BTreeMap, HashSet},
    ops::Range,
    rc::Rc,
    sync::Arc,
    time::Instant,
};

#[derive(Clone, Copy, PartialEq)]
enum Look {
    Percent,
    Times,
    Plain,
    Adds,
    Switch,
    Fit,
    Still,
    Ink,
    Face,
    Spot,
    Grow,
    Turn,
    Clear,
}

#[derive(Clone, Copy)]
struct Row {
    section: &'static str,
    name: &'static str,
    call: &'static str,
    span: (f64, f64),
    rest: f64,
    look: Look,
    now: fn(&Clip) -> f64,
}

const fn row(
    section: &'static str,
    name: &'static str,
    call: &'static str,
    span: (f64, f64),
    rest: f64,
    look: Look,
    now: fn(&Clip) -> f64,
) -> Row {
    Row {
        section,
        name,
        call,
        span,
        rest,
        look,
        now,
    }
}

fn dye(c: &Clip, f: fn(&Grade) -> f64, rest: f64) -> f64 {
    c.grade.as_ref().map_or(rest, f)
}

fn blurred(c: &Clip) -> f64 {
    let by = c.fx.iter().map(|f| match f {
        Fx::Blur(Val::Fixed(v)) => v.max(0.),
        Fx::Blur(_) => f64::NAN,
        _ => 0.,
    });
    by.sum()
}

fn inked(set: &str) -> f64 {
    tone(set).map_or(-1., |ink| u32::from_be_bytes(ink) as f64)
}

fn dyed(v: f64) -> String {
    ink((v as u32 >> 8) as f64, (v as u32 & 255) as f64 / 255.)
}

const ADDED: &str = "Added by you";
const ROWS: [Row; 32] = [
    row("Text", "Font", "font", (0., 0.), 0., Look::Face, |_| 0.),
    row("Text", "Size", "size", (8., 432.), 72., Look::Still, |c| c.size),
    row("Text", "Text colour", "color", (0., 0.), -1., Look::Ink, |c| inked(&c.color)),
    row("Text", "Background", "background", (0., 0.), -1., Look::Ink, |c| {
        inked(&c.background)
    }),
    row("Text", "Outline", "outline", (0., 0.), -1., Look::Ink, |c| inked(&c.outline)),
    row("Text", "Outline width", "outlineWidth", (0., 50.), 0., Look::Still, |c| {
        c.outline_width
    }),
    row("Shape", "Fill", "color", (0., 0.), -1., Look::Ink, |c| inked(&c.color)),
    row("Shape", "Width", "width", (1., 1920.), 1., Look::Still, |c| c.w as f64),
    row("Shape", "Height", "height", (1., 1080.), 1., Look::Still, |c| c.h as f64),
    row("Shape", "Corners", "radius", (0., 100.), 0., Look::Still, |c| c.radius),
    row("Placement", "Position x", "pos", (0., 1.), 0., Look::Spot, |c| fixed(&c.pos.0)),
    row("Placement", "Position y", "pos", (0., 1.), 0., Look::Spot, |c| fixed(&c.pos.1)),
    row("Placement", "Scale", "scale", (0., 4.), 1., Look::Grow, grown),
    row("Placement", "Rotation", "rotate", (-180., 180.), 0., Look::Turn, |c| {
        still(&c.rotate)
    }),
    row("Placement", "Opacity", "opacity", (0., 1.), 1., Look::Clear, |c| still(&c.opacity)),
    row("Size", "In the frame", "scale", (0., 1.), 0., Look::Fit, grown),
    row("Sound", "Volume", "volume", (0., 2.), 1., Look::Percent, |c| c.gain),
    row("Sound", "Mute", "mute", (0., 1.), 0., Look::Switch, |c| (c.gain == 0.) as u8 as f64),
    row("Speed", "Speed", "speed", (0.25, 4.), 1., Look::Times, |c| c.speed),
    row("Speed", "Backwards", "reverse", (0., 1.), 0., Look::Switch, |c| {
        c.reverse as u8 as f64
    }),
    row("Colour", "Exposure", "exposure", (-5., 5.), 0., Look::Plain, |c| {
        dye(c, |g| g.exposure, 0.)
    }),
    row("Colour", "Contrast", "contrast", (-100., 100.), 0., Look::Plain, |c| {
        dye(c, |g| g.contrast, 0.)
    }),
    row("Colour", "Saturation", "saturation", (0., 200.), 100., Look::Plain, |c| {
        dye(c, |g| g.saturation.unwrap_or(100.), 100.)
    }),
    row("Colour", "Temperature", "temperature", (-100., 100.), 0., Look::Plain, |c| {
        dye(c, |g| g.temperature, 0.)
    }),
    row("Colour", "Tint", "tint", (-100., 100.), 0., Look::Plain, |c| dye(c, |g| g.tint, 0.)),
    row(ADDED, "Blur", "blur", (0., 30.), 0., Look::Adds, blurred),
    row(ADDED, "Vibrance", "vibrance", (-100., 100.), 0., Look::Plain, |c| {
        dye(c, |g| g.vibrance, 0.)
    }),
    row(ADDED, "Highlights", "highlights", (-100., 100.), 0., Look::Plain, |c| {
        dye(c, |g| g.highlights, 0.)
    }),
    row(ADDED, "Shadows", "shadows", (-100., 100.), 0., Look::Plain, |c| {
        dye(c, |g| g.shadows, 0.)
    }),
    row(ADDED, "Whites", "whites", (-100., 100.), 0., Look::Plain, |c| {
        dye(c, |g| g.whites, 0.)
    }),
    row(ADDED, "Blacks", "blacks", (-100., 100.), 0., Look::Plain, |c| {
        dye(c, |g| g.blacks, 0.)
    }),
    row(ADDED, "Faded film", "fadedFilm", (0., 100.), 0., Look::Plain, |c| {
        dye(c, |g| g.faded_film, 0.)
    }),
];
const UNSAVED: &str = "the code has unsaved changes, cmd+s saves them so you can use Adjust";
pub const CODE: &str = "code";
const LENGTH: &str = "length";
const FONT: usize = 0;
const VOLUME: usize = 16;
const FACES: usize = 8;
const SHAPES: [(&str, u32, u32); 4] = [("16:9", 16, 9), ("9:16", 9, 16), ("1:1", 1, 1), ("4:5", 4, 5)];
const SIZES: [(&str, u32); 3] = [("720p", 720), ("1080p", 1080), ("4K", 2160)];
const DAY: f64 = 86400.;
const RATES: [u32; 4] = [24, 25, 30, 60];

pub type Sets = Vec<(usize, Option<f64>)>;
pub type Seen = Vec<(usize, Vec<Result<f64, String>>, usize)>;
pub type Dials = (((Vec<u32>, BTreeMap<String, bool>), u64, usize, bool), Rc<Seen>, Rc<Seen>);
pub type Edit = (usize, usize, Option<String>);

struct Code {
    place: Place,
    made: Option<Vec<Call>>,
}

pub type Dye = (Option<u32>, Option<u32>);

pub struct Paint {
    row: usize,
    held: Hold,
    area: Rc<Cell<Bounds<Pixels>>>,
    pub wet: Option<u32>,
}

struct Pose {
    own: Option<Range<usize>>,
    spans: [Option<(usize, usize)>; 2],
    end: usize,
    args: [String; 2],
    now: f64,
    bred: bool,
}

struct Site {
    own: Option<Range<usize>>,
    end: usize,
    was: f64,
    times: f64,
    keep: bool,
    now: f64,
    mutes: Vec<Range<usize>>,
}

pub struct Held {
    pub tl: Arc<Timeline>,
    pub all: Vec<Clip>,
}

pub type Hold = Option<Rc<Held>>;

pub struct Hand {
    from: Option<f64>,
    held: Hold,
    tl: Arc<Timeline>,
    all: Vec<Clip>,
}

impl Hand {
    pub fn began(&self) -> bool {
        self.from.is_some()
    }
}

fn percent(ink: u32) -> f32 {
    ((ink & 255) as f32 / 2.55).round()
}

fn blend(i: usize, inks: &[f64], (rgb, strength): Dye) -> Vec<f64> {
    let some = inks.iter().any(|v| *v >= 0.);
    let one = |v: &f64| {
        if *v < 0. && rgb.is_none() && some {
            return *v;
        }
        let now = if *v < 0. { ROWS[i].fresh() } else { *v } as u32;
        let strength = strength.filter(|s| *v < 0. || rgb.is_some() || percent(*s) != percent(now));
        (rgb.unwrap_or(now >> 8) << 8 | strength.unwrap_or(now & 255)) as f64
    };
    inks.iter().map(one).collect()
}

fn dyes(i: usize, all: &[Clip], dye: Dye) -> Vec<Sets> {
    let inks: Vec<f64> = all.iter().map(ROWS[i].now).collect();
    let set = |v: &f64| if *v < 0. { vec![] } else { vec![(i, Some(*v))] };
    blend(i, &inks, dye).iter().map(set).collect()
}

pub fn changed(e: &Entry) -> bool {
    let ink = e.dial.is_some_and(|i| ROWS[i].look == Look::Ink);
    let same = e.text == e.was || ink && e.text == e.was.trim_end_matches('%');
    !(e.all && (same || e.text.is_empty()) || same && !ink)
}

fn boxed(on: bool) -> Div {
    let line = div().flex().flex_none().items_center().rounded(px(4.)).bg(rgb(PANEL));
    line.border_1().border_color(rgb(if on { BLUE } else { BORDER })).cursor_text()
}

fn still(v: &Val) -> f64 {
    if let Val::Fixed(v) = v { *v } else { f64::NAN }
}

fn fixed(v: &Option<Val>) -> f64 {
    v.as_ref().map_or(0., still)
}

fn grown(c: &Clip) -> f64 {
    still(&c.scale)
}

pub fn last(text: &str, item: &Range<usize>) -> usize {
    let solid = |c: &u8| !c.is_ascii_whitespace() && *c != b',';
    item.start + blank(&text[item.clone()]).iter().rposition(solid).map_or(0, |i| i + 1)
}

fn find(text: &str, r: &Range<usize>, op: &str) -> Option<Range<usize>> {
    outer(&text[r.clone()], op).map(|a| r.start + a.start..r.start + a.end)
}

fn near(v: f64, places: i32) -> f64 {
    (v * 10f64.powi(places)).round() / 10f64.powi(places) + 0.
}

fn even(v: f64) -> u32 {
    (v / 2.).round() as u32 * 2
}

fn has(text: &str, homes: &[Range<usize>], call: &str) -> bool {
    homes.iter().any(|r| outer(&text[r.clone()], call).is_some())
}

fn homes(place: &Place) -> Vec<Range<usize>> {
    let homes = place.iter().flat_map(|(item, made)| [Some(item), made.as_ref()]);
    homes.flatten().cloned().collect()
}

pub fn units(call: &str) -> &'static [&'static str] {
    match call {
        "rotate" | "rotateX" | "rotateY" => &["\u{b0}", "deg"],
        "size" | "width" | "height" | "radius" | "outlineWidth" | "blur" => &["px"],
        "scale" | "speed" => &["x"],
        "volume" => &["%"],
        LENGTH => &["s"],
        _ => &[],
    }
}

pub fn marks(i: usize) -> &'static [&'static str] {
    match ROWS[i].look {
        Look::Clear | Look::Ink => &["%"],
        _ => units(ROWS[i].call),
    }
}

pub fn fold(text: String, mut edits: Vec<Edit>) -> Result<Vec<String>, String> {
    edits.sort_by(|a, b| b.cmp(a));
    edits.dedup();
    if edits.windows(2).any(|w| w[1].1 > w[0].0) {
        return Err("two of these clips share one piece of code, edit the script to change them".into());
    }
    let text = edits.into_iter().fold(text, |mut text, (a, b, new)| match new {
        None => without(&text, a, b),
        Some(new) => {
            text.replace_range(a..b, &new);
            text
        }
    });
    Ok(text.split('\n').map(String::from).collect())
}

impl Pose {
    fn edit(mut self, text: &str, row: &Row, want: Option<f64>, rest: [&str; 2]) -> Option<Edit> {
        if want.is_some_and(|v| (v - self.now).abs() < 1e-9) {
            return None;
        }
        let n = (row.attr() == "y") as usize;
        let value = want.map_or(rest[n].into(), |v| short(near(v, 4)));
        self.args[n] = value.clone();
        let gone = self.args == rest && !self.bred;
        let [x, y] = self.args;
        let new = if y == "null" { x } else { format!("{x}, {y}") };
        match (self.own, self.spans[0], self.spans[n]) {
            (Some(own), ..) if gone => Some((own.start - 5, own.end + 1, None)),
            (Some(_), Some((_, a)), Some((b, end))) if n == 1 && value == "null" && text[a..b].trim() == "," => {
                Some((a, end, Some(String::new())))
            }
            (Some(_), _, Some((a, b))) => Some((a, b, Some(value))),
            (Some(own), ..) => {
                let (a, b) = bare(text, own.start, own.end);
                Some((a, b, Some(new)))
            }
            (None, ..) => (!gone).then(|| (self.end, self.end, Some(format!(".pos({new})")))),
        }
    }
}

impl Row {
    fn attr(&self) -> &'static str {
        match self.name {
            "Position x" => "x",
            "Position y" => "y",
            _ => self.call,
        }
    }

    fn key(&self) -> &'static str {
        match self.name {
            "Scale" => "grow",
            "Fill" => "fill",
            _ => self.attr(),
        }
    }

    fn fresh(&self) -> f64 {
        match self.call {
            "background" => 0x88 as f64,
            "outline" => 0xff as f64,
            _ => 0xffffffff_u32 as f64,
        }
    }

    fn clearable(&self) -> bool {
        matches!(self.call, "background" | "outline")
    }

    fn option(&self) -> bool {
        matches!(self.look, Look::Still | Look::Ink | Look::Face)
    }

    fn keys(&self, page: &Page, place: &Place) -> Option<usize> {
        let (item, made) = place.as_ref().ok()?;
        let own = find(page.text, item, self.call).or_else(|| find(page.text, made.as_ref()?, self.call))?;
        let (a, b) = arg(page.text, own.start - 1, own.end, (self.attr() == "y") as usize)?;
        Some(parse(&page.text[a..b])?.len())
    }

    fn unplain(&self, c: &Clip) -> String {
        format!(
            "{}( ) of {} is not written as a plain number, edit the script to change it",
            self.call,
            c.name()
        )
    }

    fn odd(&self, c: &Clip) -> String {
        let (name, what) = match self.look {
            Look::Ink => (self.name.to_lowercase(), "colour"),
            Look::Face => ("font".into(), "name"),
            _ => (title(self.call).into(), "number"),
        };
        let name = if self.clearable() { &format!("{name} colour") } else { &name };
        format!(
            "the {name} of {} is not written as a plain {what}, edit the script to change it",
            c.name()
        )
    }

    fn kind(&self) -> &'static str {
        match self.section {
            ADDED if self.look == Look::Adds => "Effect",
            ADDED => "Colour",
            section => section,
        }
    }

    fn widest(&self) -> (f64, f64) {
        match self.look {
            Look::Percent => (0., 1000.),
            Look::Times => (0.001, 1000.),
            Look::Adds => (0., 16384.),
            Look::Still => match self.call {
                "size" => (1., 1000.),
                "radius" => (0., 16384.),
                "outlineWidth" => (0., 1000.),
                _ => (1., 16384.),
            },
            Look::Grow => (0.01, 16384.),
            Look::Spot | Look::Turn => (-16384., 16384.),
            _ => self.span,
        }
    }

    fn part(&self, v: f64) -> f64 {
        let (lo, hi) = self.span;
        let part = match self.look {
            Look::Times => (v / lo).ln() / (hi / lo).ln(),
            _ => (v - lo) / (hi - lo),
        };
        part.clamp(0., 1.)
    }

    fn at(&self, part: f64) -> f64 {
        let ((lo, hi), part) = (self.span, part.clamp(0., 1.));
        match self.look {
            Look::Times => near(lo * (hi / lo).powf(part), 2),
            Look::Grow => near(hi * part, 2).max(self.widest().0),
            _ => near(lo + (hi - lo) * part, if hi - lo < 50. { 2 } else { 0 }),
        }
    }

    fn unit(&self) -> (f64, &'static str) {
        match self.look {
            Look::Percent | Look::Clear => (100., "%"),
            Look::Turn => (1., "\u{b0}"),
            Look::Times => (1., "x"),
            _ => (1., ""),
        }
    }

    fn typed(&self, v: f64) -> f64 {
        let (lo, hi) = self.widest();
        (v / self.unit().0).clamp(lo, hi)
    }

    fn edit(&self, text: &str, site: Site, want: f64) -> Option<Edit> {
        let gone = |r: Range<usize>| (r.start - self.call.len() - 2, r.end + 1, None);
        if (want - site.now).abs() < 1e-9 {
            return None;
        }
        let v = near(want / site.times, 4);
        match (site.own, self.look) {
            (Some(own), Look::Switch) => Some(gone(own)),
            (None, Look::Switch) => Some((site.end, site.end, Some(format!(".{}()", self.call)))),
            (own, _) if v == near(self.start(), 4) && !site.keep => own.map(gone),
            (Some(own), _) => {
                let (a, b) = bare(text, own.start, own.end);
                Some((a, b, Some(short(v))))
            }
            (None, _) => Some((site.end, site.end, Some(format!(".{}({})", self.call, short(v))))),
        }
    }

    fn start(&self) -> f64 {
        if self.look == Look::Fit { 1. } else { self.rest }
    }
}

impl Origami {
    fn cover(&self, c: &Clip) -> Option<f64> {
        let (w, h) = (self.tl.size.0 as f64, self.tl.size.1 as f64);
        let shape = (c.w as f64 / c.h.max(1) as f64) / (w / h.max(1.));
        let by = (shape.max(1. / shape) * 100.).ceil() / 100.;
        let still = matches!(c.kind, Kind::Video | Kind::Image) && c.video && c.w > 0;
        Some(by).filter(|_| still && (shape - 1.).abs() > 0.01)
    }

    fn fits(&self, row: &Row, c: &Clip) -> bool {
        match row.section {
            "Size" => self.cover(c).is_some(),
            "Sound" => c.audio,
            "Speed" => matches!(c.kind, Kind::Video | Kind::Sound),
            "Text" => c.kind == Kind::Text && (row.call != "outlineWidth" || !c.outline.is_empty()),
            "Shape" => c.kind == Kind::Rect || c.kind == Kind::Path && row.call == "color",
            _ => c.video && !matches!(c.kind, Kind::Camera | Kind::Light),
        }
    }

    fn subjects(&self) -> Vec<Clip> {
        let hand = self.hand.as_ref().and_then(|h| h.held.as_ref());
        let held = hand.or(self.entry.as_ref().and_then(|e| e.held.as_ref()));
        let held = held.or(self.paint.as_ref().and_then(|p| p.held.as_ref()));
        let held = held.or(self.seekers.as_ref().filter(|_| self.seeking()));
        held.and_then(|h| self.regained(h).ok()).unwrap_or_else(|| self.outlined())
    }

    fn seeking(&self) -> bool {
        ["control", "face"].contains(&self.menu)
    }

    fn regained(&self, held: &Held) -> Result<Vec<Clip>, String> {
        let (old, new) = (&held.tl.clips, &self.tl.clips);
        if Arc::ptr_eq(&held.tl, &self.tl) {
            return Ok(held.all.clone());
        }
        let named = |a: &Clip, b: &Clip| a.kind == b.kind && a.name() == b.name();
        let near = |a: f64, b: f64| (a - b).abs() < 1e-3;
        let alike = |a: &Clip, b: &Clip| named(a, b) && near(a.src_in, b.src_in) && near(a.end - a.start, b.end - b.start);
        let steady = old.len() == new.len() && old.iter().zip(new).all(|(a, b)| named(a, b));
        let find = |was: &Clip| {
            if steady {
                return new.iter().find(|c| c.z == was.z);
            }
            let lone = old.iter().filter(|c| alike(was, c)).count() == 1;
            let mut all = new.iter().filter(|c| lone && alike(was, c));
            let first = all.next()?;
            match all.next() {
                None => Some(first),
                Some(_) => new.iter().find(|c| alike(was, c) && near(c.start, was.start)),
            }
        };
        let lost = |c: &Clip| format!("{} changed in the meantime, so nothing was adjusted: try again", c.name());
        held.all.iter().map(|c| find(c).cloned().ok_or_else(|| lost(c))).collect()
    }

    fn unsettled(&self) -> bool {
        self.carry.is_some()
            || self.follow.as_ref().is_some_and(|f| f.0 == self.sel)
            || self.many.iter().any(|z| *z as usize >= self.tl.clips.len())
    }

    fn holding(&self) -> Hold {
        let (tl, all) = (self.tl.clone(), self.subjects());
        (!self.unsettled() && !all.is_empty()).then(|| Rc::new(Held { tl, all }))
    }

    pub fn regrasp(&mut self) {
        let held = self.holding();
        if let Some(e) = self.entry.as_mut().filter(|e| e.held.is_none()) {
            e.held = held;
        }
        if self.hand.is_some() || self.behind() {
            return;
        }
        let still = self.hush.take().and_then(|h| self.regained(&h).ok()).unwrap_or_default();
        if let Some(c) = still.iter().find(|c| c.gain == 0.) {
            self.note = format!("{} is also silenced somewhere else in the script, change it there", c.name());
        }
    }

    fn unmuting(&self, all: &[Clip], sets: &Sets) -> Hold {
        let loud = |(i, want): &(usize, Option<f64>)| match ROWS[*i].look {
            Look::Percent => want.is_none_or(|v| v > 0.),
            _ => ROWS[*i].call == "mute" && want.is_none_or(|v| v == 0.),
        };
        self.silent(all.iter().filter(|_| sets.iter().any(loud)))
    }

    pub fn silent<'a>(&self, all: impl Iterator<Item = &'a Clip>) -> Hold {
        let (tl, all) = (self.tl.clone(), all.filter(|c| c.gain == 0.).cloned().collect::<Vec<_>>());
        (!all.is_empty()).then(|| Rc::new(Held { tl, all }))
    }

    pub fn outlined(&self) -> Vec<Clip> {
        match self.banded() {
            true => self.team(),
            false => self.focused().cloned().into_iter().collect(),
        }
    }

    fn coded(&self, c: &Clip, page: &Page) -> Code {
        let fits = |m: &Vec<Call>| {
            let word = &page.text[m[0].0..m[0].1];
            makes(word, c.kind) || word == "captions" && c.kind == Kind::Text
        };
        let optional = matches!(c.kind, Kind::Text | Kind::Rect | Kind::Path);
        let made = || trail(&page.code, self.root_in(c, page)?).filter(fits);
        Code {
            place: self.seats(c, page),
            made: optional.then(made).flatten(),
        }
    }

    fn level(&self, c: &Clip, page: &Page, code: &Code, row: &Row) -> Result<f64, String> {
        if row.look == Look::Spot {
            return Ok(self.pose(c, page, &code.place, row)?.now);
        }
        if !row.option() {
            return Ok(self.stance(c, page, &code.place, row)?.now);
        }
        let old = code.made.as_ref().and_then(|m| written(page.text, m, row.call));
        let plain = |old: &str| match (old, row.look) {
            ("", _) => Some((row.now)(c)),
            (_, Look::Still) => old.parse().ok(),
            (_, Look::Ink) => literal(old).map(inked).filter(|v| *v >= 0.),
            _ => literal(old).map(|_| 0.),
        };
        let Some(v) = old.and_then(plain) else {
            return Err(match &code.place {
                Err(why) if c.home as usize > self.sure() => why.clone(),
                _ => row.odd(c),
            });
        };
        let real = match row.look {
            _ if matches!(row.call, "width" | "height") => true,
            Look::Face => self.lettered_as(c, page, code, old.and_then(literal).unwrap_or_default()),
            _ => (v - (row.now)(c)).abs() < 1e-3,
        };
        if real { Ok(v) } else { Err(self.astray(c, row)) }
    }

    fn astray(&self, c: &Clip, row: &Row) -> String {
        match self.dirty {
            true => UNSAVED.into(),
            false => format!(
                "the {} of {} is set somewhere else in the script, change it there",
                row.name.to_lowercase(),
                c.name()
            ),
        }
    }

    fn lettered_as(&self, c: &Clip, page: &Page, code: &Code, name: &str) -> bool {
        let mixed = code.made.as_ref().is_some_and(|m| page.code[m[0].1..m[0].2].contains("..."));
        let dir = self.script.parent().unwrap_or(&self.script);
        !mixed || name.is_empty() || origami_lang::face(dir, name).is_some_and(|f| f.0.as_os_str() == c.font.as_str() && f.1 == c.face)
    }

    fn reword(&self, c: &Clip, page: &Page, row: &Row, new: Option<String>) -> Result<Option<Edit>, String> {
        let code = self.coded(c, page);
        self.level(c, page, &code, row)?;
        let (Some(made), Some(new)) = (&code.made, new) else {
            let gone = code
                .made
                .filter(|_| !matches!(row.call, "width" | "height"))
                .and_then(|m| surplus(page.text, &m, row.call));
            if gone.is_none() && row.clearable() && (row.now)(c) >= 0. {
                return Err(self.astray(c, row));
            }
            return Ok(gone.map(|(a, b)| (a, b, Some(String::new()))));
        };
        if written(page.text, made, row.call) == Some(&new) {
            return Ok(None);
        }
        let edit = splice(page.text, made, row.call, &new).ok_or_else(|| row.odd(c))?;
        Ok(Some((edit.0, edit.1, Some(edit.2))))
    }

    fn scoped(&self, i: usize, all: &[Clip]) -> Row {
        let (mut row, (w, h)) = (ROWS[i], self.tl.size);
        row.span.1 = match (row.call, all.last()) {
            ("width", _) => w.max(2) as f64,
            ("height", _) => h.max(2) as f64,
            ("radius", Some(c)) => (c.w.min(c.h) as f64 / 2.).max(1.),
            _ => row.span.1,
        };
        row
    }

    fn far(&self, c: &Clip, call: &str) -> String {
        match self.dirty {
            true => UNSAVED.into(),
            false => format!("{call}( ) of {} is set somewhere else in the script, change it there", c.name()),
        }
    }

    fn pose(&self, c: &Clip, page: &Page, place: &Place, row: &Row) -> Result<Pose, String> {
        let (text, n) = (page.text, (row.attr() == "y") as usize);
        let (item, made) = place.clone()?;
        let own = find(text, &item, "pos").or_else(|| find(text, made.as_ref()?, "pos"));
        let bred = bred(page, &item, "pos");
        let live = [&c.pos.0, &c.pos.1].map(|v| v.as_ref().map(still));
        let spans = [0, 1].map(|n| own.as_ref().and_then(|own| arg(text, own.start - 1, own.end, n)));
        let (odd, far) = (|| row.unplain(c), || self.far(c, "pos"));
        let free = own.is_some() || bred || live == [None; 2] || c.kind == Kind::Text && live == [None, Some(0.84)];
        let args = match &own {
            Some(_) => spans.map(|s| s.map_or("null", |(a, b)| &text[a..b]).to_string()),
            None if live.iter().flatten().any(|v| v.is_nan()) => return Err(odd()),
            None => live.map(|v| v.map_or("null".into(), short)),
        };
        let now = match (args[n].parse::<f64>(), live[n]) {
            (Ok(v), Some(l)) if free && (v - l).abs() < 1e-3 => v,
            (Ok(_), _) => return Err(far()),
            _ if args[n] != "null" || args[0].ends_with(".pos") => return Err(odd()),
            (_, None) => self.centre(c, row.attr()),
            _ => return Err(far()),
        };
        let end = last(text, &item);
        Ok(Pose {
            own,
            spans,
            end,
            args,
            now,
            bred,
        })
    }

    fn stance(&self, c: &Clip, page: &Page, place: &Place, row: &Row) -> Result<Site, String> {
        let text = page.text;
        let (item, made) = place.clone()?;
        let hush = |r: &Range<usize>, op: &str| {
            every(&text[r.clone()], op)
                .into_iter()
                .map(|a| r.start + a.start..r.start + a.end)
                .collect()
        };
        let silent = row.look == Look::Percent && c.gain == 0.;
        let mut mutes: Vec<Range<usize>> = if silent { hush(&item, "mute") } else { vec![] };
        mutes.extend(made.iter().filter(|_| silent).flat_map(|m| hush(m, "mute")));
        let made = made.map(|m| (find(text, &m, row.call), m));
        let (own, item) = match (find(text, &item, row.call), made) {
            (None, Some((own, made))) if own.is_some() || row.look == Look::Fit => (own, made),
            (own, _) => (own, item),
        };
        let (live, odd) = ((row.now)(c), || row.unplain(c));
        let was = match &own {
            Some(arg) if row.look != Look::Switch => {
                let (a, b) = bare(text, arg.start, arg.end);
                text[a..b].parse::<f64>().map_err(|_| odd())?
            }
            _ => row.start(),
        };
        if live.is_nan() {
            return Err(odd());
        }
        let mut site = Site {
            end: last(text, &item),
            was,
            times: 1.,
            keep: false,
            now: live,
            own,
            mutes,
        };
        let far = || self.far(c, row.call);
        match row.look {
            Look::Switch if row.call == "mute" && live == 1. && site.own.is_none() => {
                let silent = find(text, &item, "volume").is_some_and(|a| text[a].trim().parse() == Ok(0.));
                site.now = if silent { 0. } else { return Err(far()) };
            }
            Look::Switch => {}
            Look::Plain | Look::Adds | Look::Turn => {
                let bred = bred(page, &item, row.call);
                let twice = site.own.as_ref().is_some_and(|own| {
                    let head = item.start..own.start - row.call.len() - 2;
                    find(text, &head, row.call).is_some()
                });
                let (shared, (lo, hi)) = (site.own.is_none() && bred, row.widest());
                let seen = match row.look {
                    Look::Plain | Look::Turn if shared => live,
                    _ => was.clamp(lo, hi),
                };
                if (seen - live).abs() > 1e-6 {
                    return Err(far());
                }
                site.keep = bred || twice;
            }
            _ => {
                let hidden = matches!(row.look, Look::Grow | Look::Clear) && live == 0.;
                if (silent && site.mutes.is_empty() || hidden) && was != 0. {
                    return Err(far());
                }
                site.times = if was == 0. || live == 0. { 1. } else { live / was };
                site.now = if silent { 0. } else { site.was * site.times };
            }
        }
        Ok(site)
    }

    fn revise<'a>(&self, all: impl IntoIterator<Item = (&'a Clip, &'a Sets)>) -> Result<Vec<String>, String> {
        let (text, mut edits) = (self.lines.join("\n"), vec![]);
        let page = Page::new(&text);
        for (c, sets) in all {
            let (options, rest): (Sets, Sets) = sets.iter().partition(|s| ROWS[s.0].option());
            for (row, want) in options.iter().map(|(i, want)| (&ROWS[*i], want)) {
                let new = want.map(|v| if row.look == Look::Ink { dyed(v) } else { short(v) });
                edits.extend(self.reword(c, &page, row, new)?);
            }
            if rest.is_empty() {
                continue;
            }
            let place = self.seats(c, &page);
            for (row, want) in rest.iter().map(|(i, want)| (&ROWS[*i], want)) {
                if row.look == Look::Spot {
                    let caption = want.is_none() && self.root(c, &text).is_some_and(|at| text[at..].starts_with("caption"));
                    let rest = ["null", if caption { "0.84" } else { "null" }];
                    edits.extend(self.pose(c, &page, &place, row)?.edit(&text, row, *want, rest));
                    continue;
                }
                let site = match self.stance(c, &page, &place, row) {
                    Err(_) if want.is_none() && !has(&text, &homes(&place), row.call) => continue,
                    site => site?,
                };
                let want = match (want, self.cover(c)) {
                    (None, _) => row.start(),
                    (Some(v), Some(fill)) if row.look == Look::Fit => {
                        if *v > 0. {
                            fill
                        } else {
                            1.
                        }
                    }
                    (Some(v), _) => *v,
                };
                let (mut paced, by) = (c.clone(), c.speed / want);
                paced.handles = (c.handles.0 * by, c.handles.1 * by);
                let (lead, tail) = takes(&paced);
                if row.look == Look::Times && lead + tail > 0. && cut(c).1 * by < lead + tail {
                    return Err(format!("{} would be shorter than the dissolve it is in", c.name()));
                }
                if (want - site.now).abs() > 1e-9 {
                    edits.extend(site.mutes.iter().map(|m| (m.start - 6, m.end + 1, None)));
                }
                if row.look == Look::Clear && want / site.times > 1. + 1e-9 {
                    let most = near(site.times * 100., 0);
                    return Err(format!(
                        "{} cannot show more than {most}%: opacity( ) is also set somewhere else in the script",
                        c.name()
                    ));
                }
                edits.extend(row.edit(&text, site, want));
            }
        }
        fold(text.clone(), edits)
    }

    pub fn unyielding<'a>(&self, all: impl Iterator<Item = &'a Clip>) -> HashSet<u32> {
        let text = self.lines.join("\n");
        let page = Page::new(&text);
        let odd = |c: &&Clip| self.stance(c, &page, &self.seats(c, &page), &ROWS[VOLUME]).is_err();
        all.filter(odd).map(|c| c.z).collect()
    }

    pub fn revolume(&self, all: &[(Clip, f64)]) -> Result<Vec<String>, String> {
        let all: Vec<(&Clip, Sets)> = all.iter().map(|(c, to)| (c, vec![(VOLUME, Some(*to))])).collect();
        self.revise(all.iter().map(|(c, sets)| (*c, sets)))
    }

    fn worn(&self, row: &Row) -> bool {
        self.prefs.controls.get(row.key()).copied().unwrap_or(row.section != ADDED)
    }

    fn prefer(&mut self, change: impl FnOnce(&mut BTreeMap<String, bool>)) {
        let mut disk = Prefs::disk().unwrap_or(self.prefs.clone());
        change(&mut disk.controls);
        disk.save();
        self.prefs.controls = disk.controls;
    }

    fn wear(&mut self, i: usize, on: bool) {
        let row = &ROWS[i];
        self.prefer(|all| match on == (row.section != ADDED) {
            true => drop(all.remove(row.key())),
            false => drop(all.insert(row.key().into(), on)),
        });
        if !on && self.seen(&self.subjects()).iter().any(|r| r.0 == i) {
            self.note = format!("{} still shows for this clip, because the script uses it", row.name);
        }
    }

    fn addable(&self, all: &[Clip], want: &str) -> Vec<usize> {
        let (shown, want) = (self.seen(all), want.to_lowercase());
        let free = |i: usize| all.iter().all(|c| self.fits(&ROWS[i], c)) && shown.iter().all(|r| r.0 != i);
        let added = |i: &usize| ROWS[*i].section != ADDED;
        let mut out: Vec<usize> = (0..ROWS.len())
            .filter(|i| free(*i) && ROWS[*i].name.to_lowercase().contains(&want))
            .collect();
        out.sort_by_key(added);
        out
    }

    pub fn sought(&mut self, k: &str) -> bool {
        if !self.seeking() {
            return false;
        }
        if self.menu == "face" {
            return self.riffled(k);
        }
        let found = self.addable(&self.subjects(), &self.sift.0);
        let at = self.sift.1 as usize;
        match k {
            "up" | "down" => {
                let to = if k == "up" { at.saturating_sub(1) } else { at + 1 }.min(found.len().saturating_sub(1));
                self.sift.1 = to as f32;
                self.reel.scroll_to_item(to);
            }
            "escape" => self.menu = "",
            "enter" => {
                if let Some(i) = found.get(at) {
                    self.wear(*i, true);
                    self.menu = "";
                }
            }
            _ => self.sieve(k),
        }
        true
    }

    fn riffled(&mut self, k: &str) -> bool {
        let (all, at) = (self.shelf(), self.sift.1 as usize);
        match k {
            "up" | "down" => {
                let to = if k == "up" { at.saturating_sub(1) } else { at + 1 }.min(all.len().saturating_sub(1));
                self.sift.1 = to as f32;
                self.rack.scroll_to_item(to, ScrollStrategy::Center);
            }
            "escape" => self.menu = "",
            "enter" => {
                if let Some(name) = all.get(at) {
                    self.menu = "";
                    self.reface(self.seekers.clone(), name.clone());
                }
            }
            _ => self.sieve(k),
        }
        true
    }

    pub fn reface(&mut self, held: Hold, name: String) {
        if self.waits() {
            return self.park(Act::Face(held, name));
        }
        if unquotable(&name) {
            return self.note = UNQUOTABLE.into();
        }
        let Some(all) = self.grasped(held) else { return };
        let text = self.lines.join("\n");
        let page = Page::new(&text);
        let new = Some(format!("\"{name}\"")).filter(|_| !name.is_empty());
        let edits = all.iter().map(|c| self.reword(c, &page, &ROWS[FONT], new.clone()));
        let edits: Result<Vec<Option<Edit>>, String> = edits.collect();
        match edits.and_then(|edits| fold(text.clone(), edits.into_iter().flatten().collect())) {
            Ok(lines) => {
                self.change(|this| this.lines = lines);
                pulse::beat("font picked");
            }
            Err(why) => self.balk(why, all.len()),
        }
    }

    fn balk(&mut self, why: String, many: usize) {
        self.note = if many > 1 { format!("{why} \u{b7} nothing changed") } else { why };
    }

    pub fn grasped(&mut self, held: Hold) -> Option<Vec<Clip>> {
        if self.locked() {
            return None;
        }
        let why = match held.map_or_else(|| Ok(self.outlined()), |h| self.regained(&h)) {
            Ok(all) if all.is_empty() => "the clip is gone, so nothing was adjusted".into(),
            Ok(_) if self.behind() => self.unread("adjust"),
            Ok(all) => return Some(all),
            Err(why) => why,
        };
        self.note = why;
        None
    }

    fn latch(&mut self) {
        if !self.unsettled() {
            self.borrow();
            self.sel = self.sel.or(self.focused().map(|c| c.z));
        }
    }

    fn dictate(&mut self, held: Hold, sets: Sets) {
        self.latch();
        let held = held.filter(|_| !self.unsettled());
        match self.waits() {
            true => self.park(Act::Adjust(held, sets)),
            false => self.obey(held, sets),
        }
    }

    pub fn obey(&mut self, held: Hold, sets: Sets) {
        let Some(all) = self.grasped(held) else { return };
        let text = self.lines.join("\n");
        let level = |c: &Clip, page: &Page, row: usize| self.level(c, page, &self.coded(c, page), &ROWS[row]);
        let taken = |page: &Page, row: usize| all.iter().find_map(|c| level(c, page, row).err());
        let stuck = |page: &Page| sets.iter().filter(|s| s.1.is_none()).find_map(|s| taken(page, s.0));
        let made = self.revise(all.iter().map(|c| (c, &sets)));
        let made = made.and_then(|lines| match lines == self.lines {
            true => stuck(&Page::new(&text)).map_or(Ok(lines), Err),
            false => Ok(lines),
        });
        match made {
            Ok(lines) => {
                let hush = self.unmuting(&all, &sets);
                if lines == self.lines {
                    if let Some(c) = hush.iter().flat_map(|h| &h.all).find(|c| c.gain == 0.) {
                        self.note = format!("{} is not muted, it is silent because of a volume of 0", c.name());
                    }
                    return;
                }
                self.hush = hush;
                self.change(|this| this.lines = lines);
            }
            Err(why) => self.balk(why, all.len()),
        }
    }

    fn span_box(&self, c: &Clip, cx: &Context<Self>) -> Div {
        let entry = self.entry.as_ref().filter(|e| e.name == LENGTH);
        let (now, grip) = (format!("{:.2}", cut(c).1), self.holding());
        boxed(entry.is_some())
            .debug_selector(|| "adjust-length".into())
            .min_w(px(64.))
            .h(px(22.))
            .px(px(6.))
            .justify_center()
            .child(entry.map_or_else(|| div().child(format!("{now} s")), typing))
            .on_mouse_down(
                MouseButton::Left,
                Self::touch(cx, move |this, _, _, _| {
                    this.latch();
                    this.entry = Some(Entry {
                        name: LENGTH,
                        text: now.clone(),
                        all: true,
                        was: now.clone(),
                        held: grip.clone().filter(|_| !this.unsettled()),
                        dial: None,
                    });
                }),
            )
    }

    pub fn lengthen(&mut self, held: Hold, secs: f64) {
        if self.waits() || self.dirty {
            return self.park(Act::Length(held, secs));
        }
        self.relength(held, secs);
    }

    pub fn relength(&mut self, held: Hold, secs: f64) {
        let Some(c) = self.grasped(held).and_then(|all| all.into_iter().next()) else {
            return;
        };
        let own = between(&c);
        let (room, end) = match own.reverse {
            true => (own.src_in + (own.end - own.start) * own.speed, "start"),
            false => (own.total - own.src_in, "end"),
        };
        let filed = matches!(c.kind, Kind::Video | Kind::Sound) && c.total > 0.;
        let more = if filed { secs.min(room / c.speed) } else { secs } - cut(&c).1;
        let times = self.copies(&c).len().max(1) as f64;
        let pushed = if self.rides(&c) { self.tl.duration } else { c.end };
        if more > 0. && pushed + more * times > DAY + 1e-6 {
            return self.note = "a project can be up to 24 hours long, so the length stays as it was".into();
        }
        self.note.clear();
        self.change(|this| this.reshape(&Grab::Right, &c, secs - cut(&c).1));
        if filed && self.note.is_empty() && secs > room / c.speed + 0.005 {
            self.note = format!("{} stops at the {end} of its file, {:.2} s long", c.name(), room / c.speed);
        }
    }

    pub fn entered(&mut self, e: &Entry, v: f64) -> bool {
        if e.name == LENGTH {
            match v > 0. {
                true => {
                    self.latch();
                    self.lengthen(e.held.clone().filter(|_| !self.unsettled()), v);
                }
                false => self.note = format!("length has to be above 0, so it stays {}", e.was),
            }
            return true;
        }
        let Some(i) = e.dial else { return false };
        if ROWS[i].look == Look::Ink {
            self.stain(e.held.clone(), i, (None, Some((v.clamp(0., 100.) * 255. / 100.).round() as u32)));
            return true;
        }
        if ROWS[i].look == Look::Times && v <= 0. {
            self.note = format!("{} has to be above 0, so it stays {}", ROWS[i].call, e.was);
        } else {
            self.dictate(e.held.clone(), vec![(i, Some(ROWS[i].typed(v)))]);
        }
        true
    }

    pub fn recolour(&mut self, e: Entry) {
        let Some(i) = e.dial else { return };
        let code = e.text.trim().trim_start_matches('#');
        let plain = [3, 6, 8].contains(&code.len()) && code.bytes().all(|c| c.is_ascii_hexdigit());
        let Some(dye) = Some(inked(code) as u32).filter(|_| plain) else {
            let name = ROWS[i].name.to_lowercase();
            return self.note = format!("{name} needs a colour code, like #ff8800, so it stays {}", e.was);
        };
        self.stain(e.held, i, (Some(dye >> 8), Some(dye & 255).filter(|_| code.len() == 8)));
    }

    fn stain(&mut self, held: Hold, i: usize, dye: Dye) {
        self.latch();
        let held = held.filter(|_| !self.unsettled());
        self.foresee(i, |inks| blend(i, inks, dye));
        match self.waits() {
            true => self.park(Act::Dye(held, i, dye)),
            false => self.infuse(held, i, dye),
        }
    }

    fn foresee(&self, i: usize, to: impl Fn(&[f64]) -> Vec<f64>) {
        let mut kept = self.dials.borrow_mut();
        kept.0.1 = 0;
        if let Some(row) = Rc::make_mut(&mut kept.1).iter_mut().find(|r| r.0 == i) {
            let now: Vec<f64> = row.1.iter().map(|v| *v.as_ref().unwrap_or(&-1.)).collect();
            row.1 = to(&now).into_iter().map(Ok).collect();
        }
    }

    pub fn infuse(&mut self, held: Hold, i: usize, dye: Dye) {
        let Some(all) = self.grasped(held) else { return };
        let sets = dyes(i, &all, dye);
        match self.revise(all.iter().zip(&sets)) {
            Ok(lines) if lines != self.lines => self.change(|this| this.lines = lines),
            Ok(_) => {}
            Err(why) => self.balk(why, all.len()),
        }
    }

    fn fasten(&mut self, i: usize) -> Option<f64> {
        let hand = self.hand.as_ref()?;
        if hand.from.is_some() {
            return hand.from;
        }
        let waits = self.waits();
        let found = match hand.held.as_ref().map_or_else(|| Ok(self.outlined()), |h| self.regained(h)) {
            _ if waits => return None,
            Ok(_) if self.behind() => Err(self.unread("adjust")),
            found => found,
        };
        let began = found.and_then(|all| {
            let main = all.iter().find(|c| Some(c.z) == self.sel).or(all.last());
            let Some(c) = main else { return Ok(None) };
            let text = self.lines.join("\n");
            let page = Page::new(&text);
            let now = self.level(c, &page, &self.coded(c, &page), &ROWS[i])?;
            Ok(Some((self.scoped(i, &all).part(now), all)))
        });
        let (from, all) = match began {
            Ok(began) => began?,
            Err(why) => {
                self.note = why;
                return None;
            }
        };
        let tl = self.tl.clone();
        let held = Some(Rc::new(Held {
            tl: tl.clone(),
            all: all.clone(),
        }));
        self.hand = Some(Hand {
            from: Some(from),
            held,
            tl,
            all,
        });
        self.base = self.lines.clone();
        if self.turning.is_some() {
            self.log(self.lines.clone());
        }
        Some(from)
    }

    pub fn twist(&mut self, i: usize, by: f64) {
        if let Some(from) = self.fasten(i) {
            let row = self.scoped(i, self.hand.as_ref().map_or(&[], |h| &h.all));
            let want = row.at(from + by);
            let many = self.hand.as_ref().map_or(0, |h| h.all.len());
            if self.redraw(&vec![vec![(i, Some(want))]; many]) {
                self.foresee(i, |all| vec![want; all.len()]);
            }
        }
    }

    fn redraw(&mut self, sets: &[Sets]) -> bool {
        let Some(hand) = self.hand.take() else { return false };
        let old = std::mem::replace(&mut self.lines, self.base.clone());
        let now = std::mem::replace(&mut self.tl, hand.tl.clone());
        let made = self.revise(hand.all.iter().zip(sets));
        self.hush = self.unmuting(&hand.all, &sets[0]);
        (self.tl, self.hand) = (now, Some(hand));
        self.note.clear();
        let done = made.is_ok();
        match made {
            Ok(lines) => self.lines = lines,
            Err(why) => (self.lines, self.note) = (old.clone(), why),
        }
        if self.lines != old {
            self.store();
        }
        done
    }

    fn seen(&self, all: &[Clip]) -> Rc<Seen> {
        let picked: Vec<u32> = all.iter().map(|c| c.z).collect();
        let key = (
            (picked, self.prefs.controls.clone()),
            mark(&self.lines),
            Arc::as_ptr(&self.tl) as usize,
            self.dirty,
        );
        let mut kept = self.dials.borrow_mut();
        let late = self.reading || self.behind() || self.hand.is_some() || !self.later.is_empty();
        if !self.err.is_empty() && !self.reading && self.later.is_empty() && kept.0.1 == 0 {
            kept.1 = kept.2.clone();
        }
        if kept.0 == key || late && kept.0.0 == key.0 {
            return kept.1.clone();
        }
        let (text, behind) = (self.lines.join("\n"), self.behind());
        let page = Page::new(&text);
        let codes: Vec<Code> = all.iter().map(|c| self.coded(c, &page)).collect();
        let value = |(c, code): (&Clip, &Code), row: &Row| {
            if behind {
                return Err(self.unread("adjust"));
            }
            let now = self.level(c, &page, code, row)?;
            Ok(match row.look {
                Look::Fit if now == 1. => 0.,
                Look::Fit if self.cover(c).is_some_and(|f| (f - now).abs() < 0.011) => 1.,
                Look::Fit => -1.,
                _ => now,
            })
        };
        let homes: Vec<_> = codes.iter().map(|c| homes(&c.place)).collect();
        let used = |row: &Row| {
            if row.option() {
                let set = |code: &Code| written(&text, code.made.as_ref()?, row.call).map(|old| !old.is_empty());
                return codes.iter().any(|c| set(c).unwrap_or(true));
            }
            all.iter().zip(&homes).any(|(c, homes)| {
                let live = (row.now)(c);
                has(&text, homes, row.call)
                    || match row.call {
                        "volume" => live != 0. && live != 1.,
                        "mute" => live != 0. && !has(&text, homes, "volume"),
                        _ => live != row.start(),
                    }
            })
        };
        let fit = |r: &Row| all.iter().all(|c| self.fits(r, c)) && (self.worn(r) || used(r));
        let rows = ROWS.iter().enumerate().filter(|(_, r)| fit(r));
        let keys = |r: &Row| {
            let mut found = codes.iter().map(|code| r.keys(&page, &code.place));
            let first = found.next().flatten().filter(|_| r.section == "Placement" && !behind);
            first.filter(|n| found.all(|m| m == Some(*n))).unwrap_or(0)
        };
        let rows = rows.map(|(i, r)| (i, all.iter().zip(&codes).map(|c| value(c, r)).collect(), keys(r)));
        let rows = Rc::new(rows.collect());
        *kept = (key, Rc::clone(&rows), rows);
        kept.1.clone()
    }

    fn facing(&mut self, whole: bool) {
        self.whole = whole;
        self.unpicked &= whole;
        if !whole && self.focused().is_none() {
            let far = |c: &&Clip| (c.start - self.t).max(self.t - c.end).max(0.);
            let near = self.tl.clips.iter().min_by(|a, b| far(a).total_cmp(&far(b))).map(|c| c.z);
            self.borrow();
            self.sel = near;
        }
    }

    pub fn adjusting(&mut self, cx: &mut Context<Self>) {
        self.lull();
        if !self.adjust {
            self.whole = self.focused().is_none();
        }
        self.blink(cx);
        (self.finding, self.seeker, self.away, self.saves, self.hover) = (None, None, false, None, None);
        (self.media.open, self.adjust) = (false, true);
        self.untuck();
    }

    pub fn reframe(&mut self, what: &'static str, n: usize) {
        if self.waits() {
            return self.park(Act::Frame(what, n));
        }
        let (w, h) = (self.tl.size.0 as f64, self.tl.size.1 as f64);
        let sized = |w: f64, h: f64| Some(format!("[{}, {}]", even(w), even(h)));
        let (name, to) = match what {
            "shape" => {
                let (a, b) = (SHAPES[n].1 as f64, SHAPES[n].2 as f64);
                let k = w.min(h) / a.min(b);
                ("size", sized(a * k, b * k))
            }
            "size" => {
                let k = SIZES[n].1 as f64 / w.min(h);
                ("size", sized(w * k, h * k))
            }
            _ => ("fps", Some(RATES[n].to_string()).filter(|_| RATES[n] != 30)),
        };
        let text = self.lines.join("\n");
        let plain = |old: &str| old.chars().all(|c| c.is_ascii_digit() || c.is_whitespace() || "[],.".contains(c));
        let made = told(&text, name)
            .filter(|old| plain(old))
            .and_then(|_| tuned(&text, name, to.as_deref()));
        let Some(text) = made else {
            return self.note = format!("{name} in settings( ) is not written as plain numbers, edit the script to change it");
        };
        self.change(|this| {
            this.lines = text.split('\n').map(String::from).collect();
            this.ours = Some(false);
        });
    }

    fn bared(&mut self, picked: &[Clip], cx: &mut Context<Self>) {
        let mut tl = (*self.tl).clone();
        for c in tl
            .clips
            .iter_mut()
            .filter(|c| picked.iter().any(|p| (p.id, p.line) == (c.id, c.line)))
        {
            c.grade = None;
        }
        (self.before, self.rev) = (Some(Arc::new(tl)), self.rev + 1);
        self.refresh(cx);
    }

    fn slider(&self, row: Row, i: usize, all: &[Result<f64, String>], held: Hold, room: f32, cx: &Context<Self>) -> Div {
        let first = all.last().and_then(|v| v.as_ref().ok()).copied().unwrap_or(row.rest);
        let same = all.iter().all(|v| v.as_ref().is_ok_and(|v| near(*v, 4) == near(first, 4)));
        let (by, unit) = row.unit();
        let said = match row.look {
            Look::Spot => format!("{:.2}", near(first, 2)),
            _ => near(first * by, 2).to_string(),
        };
        let at = row.part(first) as f32;
        let rest = match row.look {
            Look::Plain | Look::Grow | Look::Turn => row.part(row.rest) as f32,
            Look::Still | Look::Spot => at,
            _ => 0.,
        };
        let bar = |from: f32, wide: f32, ink: u32| {
            let bar = div().absolute().top(px(10.)).left(px(from)).w(px(wide)).h(px(4.)).rounded(px(2.));
            bar.bg(rgb(ink))
        };
        let thumb = div().absolute().top(px(6.)).left(px(at * room - 6.)).size(px(12.)).rounded_full();
        let grip = held.clone();
        let track = div()
            .debug_selector(|| format!("adjust-{}", row.key()))
            .relative()
            .w(px(room))
            .h(px(24.))
            .flex_none()
            .cursor_pointer()
            .child(bar(0., room, BORDER))
            .when(same, |d| {
                d.child(bar(at.min(rest) * room, (at - rest).abs() * room, BLUE))
                    .child(thumb.bg(rgb(TEXT)))
            })
            .on_mouse_down(
                MouseButton::Left,
                Self::touch(cx, move |this, e: &MouseDownEvent, _, _| match e.click_count {
                    2 => this.dictate(held.clone(), vec![(i, None)]),
                    _ => {
                        this.latch();
                        this.hand = Some(Hand {
                            from: None,
                            held: held.clone().filter(|_| !this.unsettled()),
                            tl: this.tl.clone(),
                            all: vec![],
                        });
                        this.seize(e.position, [1. / room as f64, 0., 0.], Pull::Dial(i));
                    }
                }),
            );
        let entry = self.entry.as_ref().filter(|e| e.dial == Some(i));
        let (text, was) = (
            if same { said.clone() } else { String::new() },
            if same { said.clone() } else { "\u{2013}".into() },
        );
        let field = boxed(entry.is_some())
            .debug_selector(|| format!("adjust-{}-value", row.key()))
            .w(px(64.))
            .h(px(22.))
            .justify_center()
            .child(match entry {
                Some(e) => typing(e),
                None if same => div().child(format!("{said}{unit}")),
                None => div().child("\u{2013}"),
            })
            .on_mouse_down(
                MouseButton::Left,
                Self::touch(cx, move |this, _, _, _| {
                    this.latch();
                    this.base = this.lines.clone();
                    this.entry = Some(Entry {
                        name: ROWS[i].attr(),
                        text: text.clone(),
                        all: true,
                        was: was.clone(),
                        held: grip.clone().filter(|_| !this.unsettled()),
                        dial: Some(i),
                    });
                }),
            );
        div().flex().items_center().justify_between().flex_1().child(track).child(field)
    }

    fn choice(&self, i: usize, all: &[Result<f64, String>], held: Hold, cx: &Context<Self>) -> Div {
        let row = &ROWS[i];
        let first = all.first().and_then(|v| v.as_ref().ok()).copied().unwrap_or(-1.);
        let same = all.iter().all(|v| v.as_ref().is_ok_and(|v| *v == first));
        let on = Some(first as usize).filter(|_| same && first >= 0.);
        let parts = if row.look == Look::Fit { ["Fit", "Fill"] } else { ["Off", "On"] };
        let parts = parts.iter().enumerate().map(|(n, label)| {
            let held = held.clone();
            let pick = Self::touch(cx, move |this, _, _, _| {
                this.moved = on.map(|on| (ROWS[i].call, on, Instant::now()));
                this.dictate(held.clone(), vec![(i, Some(n as f64))]);
            });
            (label.to_string(), None, true, Some(Box::new(pick) as _))
        });
        let group = group(row.call, parts.collect(), on, self.moved);
        let dash = div().child("\u{2013}").text_color(rgb(MUTED));
        let line = div()
            .flex()
            .items_center()
            .gap_3()
            .child(group.debug_selector(|| format!("adjust-{}", row.key())));
        line.when(!same && all.len() > 1, |d| d.child(dash))
    }

    fn inks(&self, p: &Paint) -> Vec<f64> {
        let dials = self.dials.borrow();
        let all = dials.1.iter().find(|r| r.0 == p.row).map_or(&[][..], |r| &r.1);
        let now: Vec<f64> = all.iter().filter_map(|v| v.as_ref().ok().copied()).collect();
        match p.wet {
            Some(rgb) => blend(p.row, &now, (Some(rgb), None)),
            None => now,
        }
    }

    pub fn tone(&self, p: &Paint) -> f64 {
        let now = self.inks(p).last().copied().filter(|v| *v >= 0.);
        (now.unwrap_or(ROWS[p.row].fresh()) as u32 >> 8) as f64
    }

    pub fn dip(&mut self) {
        let Some(held) = self.paint.as_ref().map(|p| p.held.clone()) else {
            return;
        };
        self.latch();
        let tl = self.tl.clone();
        self.hand = Some(Hand {
            from: None,
            held,
            tl,
            all: vec![],
        });
    }

    pub fn brush(&mut self, at: Point<Pixels>) {
        let (Some(turn), Some(p)) = (self.turning, &self.paint) else {
            return;
        };
        let (row, area, was) = (p.row, p.area.get(), self.tone(p));
        let far = |at: Pixels, from: Pixels, wide: f32| (f32::from(at - from) / wide).clamp(0., 1.);
        let spot = (far(at.x, area.left(), SMALL.0), far(at.y, area.top(), SMALL.1));
        let rgb = self.mixed(turn, was, spot) as u32;
        let dye = (Some(rgb), None);
        let held = self.fasten(row).is_some();
        let sets = self.hand.as_ref().filter(|_| held).map(|h| dyes(row, &h.all, dye));
        if sets.is_some_and(|sets| self.redraw(&sets)) {
            self.foresee(row, |inks| blend(row, inks, dye));
        }
        let waits = !held && self.waits();
        if let Some(p) = &mut self.paint {
            p.wet = Some(rgb).filter(|_| waits);
        }
    }

    pub fn speck(&mut self, rgb: u32) {
        let Some(p) = &self.paint else { return };
        self.stain(p.held.clone(), p.row, (Some(rgb), None));
    }

    pub fn dried(&mut self) {
        let wet = self.paint.as_mut().and_then(|p| Some((p.held.clone(), p.row, p.wet.take()?)));
        if let Some((held, row, rgb)) = wet {
            self.hand = None;
            self.stain(held, row, (Some(rgb), None));
        }
    }

    fn palette(&self, p: &Paint, cx: &Context<Self>) -> Anchored {
        let (i, area) = (p.row, p.area.clone());
        let inks = self.inks(p);
        let none = inks.iter().all(|v| *v < 0.);
        let shown = |what: fn(u32) -> String| {
            let mut all = inks.iter().map(|v| if *v < 0. { String::new() } else { what(*v as u32) });
            let first = all.next().filter(|s| !s.is_empty());
            first.filter(|s| all.all(|o| o == *s))
        };
        let mark = canvas(move |b, _, _| area.set(b), |_, _, _, _| ()).absolute().size_full();
        let (held, last) = (p.held.clone(), inks.last().filter(|v| **v >= 0.).map(|v| (*v as u32 >> 8) as f64));
        let lead = ROWS[i].clearable().then(|| {
            let slash = |b: Bounds<Pixels>, _, window: &mut Window, _: &mut App| {
                stroke(window, 1.5, rgb(RED), |line| {
                    line.move_to(point(b.left() + px(3.), b.bottom() - px(3.)));
                    line.line_to(point(b.right() - px(3.), b.top() + px(3.)));
                })
            };
            let clear = Self::touch(cx, move |this, _, _, _| {
                this.paint = this.wiped.take();
                this.foresee(i, |inks| vec![-1.; inks.len()]);
                this.dictate(held.clone(), vec![(i, None)]);
            });
            press(div(), "none")
                .debug_selector(|| "palette-none".into())
                .size(px(22.))
                .rounded(px(4.))
                .border_1()
                .border_color(rgb(if none { BLUE } else { MUTED }))
                .cursor_pointer()
                .child(canvas(|_, _, _| (), slash).size_full())
                .on_mouse_down(MouseButton::Left, clear)
        });
        let board = div().relative().child(mark).child(self.shade(last, SMALL, lead, cx));
        let code = shown(|v| format!("#{:06x}", v >> 8));
        let strength = shown(|v| percent(v).to_string());
        let said = div()
            .flex()
            .justify_between()
            .child(self.cell(p, CODE, code, none, cx).w(px(162.)).px(px(10.)))
            .child(self.cell(p, "opacity", strength, none, cx).w(px(64.)).justify_center());
        let sheet = view::card().w(px(SMALL.0 + 26.)).p(px(12.)).text_color(rgb(TEXT));
        let sheet = sheet
            .debug_selector(|| "palette".into())
            .on_scroll_wheel(|_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Left, Self::touch(cx, |this, _, _, _| this.paint = this.wiped.take()))
            .child(board)
            .child(said);
        anchored()
            .snap_to_window_with_margin(px(8.))
            .child(enter(sheet, "palette", ENTER, true))
    }

    fn cell(&self, p: &Paint, name: &'static str, now: Option<String>, none: bool, cx: &Context<Self>) -> Div {
        let (i, held) = (p.row, p.held.clone());
        let entry = self.entry.as_ref().filter(|e| e.dial == Some(i) && e.name == name);
        let was = match &now {
            Some(now) if name == CODE => now.clone(),
            Some(now) => format!("{now}%"),
            None if none && name == CODE => "none".into(),
            None => "\u{2013}".into(),
        };
        let shown = entry.map_or(div().child(was.clone()), typing);
        boxed(entry.is_some())
            .debug_selector(|| format!("palette-{name}"))
            .h(px(24.))
            .child(shown)
            .on_mouse_down(
                MouseButton::Left,
                Self::touch(cx, move |this, _, _, _| {
                    this.paint = this.wiped.take();
                    this.entry = Some(Entry {
                        name,
                        text: now.clone().unwrap_or_default(),
                        all: true,
                        was: was.clone(),
                        held: held.clone(),
                        dial: Some(i),
                    });
                }),
            )
    }

    fn swatch(&self, i: usize, all: &[Result<f64, String>], held: Hold, cx: &Context<Self>) -> Div {
        let row = &ROWS[i];
        let first = all.last().and_then(|v| v.as_ref().ok()).copied().unwrap_or(-1.);
        let same = all.iter().all(|v| v.as_ref().is_ok_and(|v| *v == first));
        let said = match first >= 0. {
            _ if !same => "\u{2013}".into(),
            true => dyed(first).trim_matches('"').to_string(),
            false => "none".into(),
        };
        let chip = press(div(), row.key()).size(px(20.)).flex_none().rounded(px(4.));
        let chip = chip.border_1().border_color(rgb(BORDER));
        let chip = chip.when(same && first >= 0., |d| d.bg(rgba(first as u32)));
        let open = Self::touch(cx, move |this, _, _, _| {
            if this.wiped.as_ref().is_none_or(|p| p.row != i) {
                this.latch();
                this.paint = Some(Paint {
                    row: i,
                    held: held.clone().filter(|_| !this.unsettled()),
                    area: Rc::default(),
                    wet: None,
                });
            }
        });
        let sheet = self.paint.as_ref().filter(|p| p.row == i).map(|p| deferred(self.palette(p, cx)));
        div()
            .debug_selector(|| format!("adjust-{}", row.key()))
            .relative()
            .h(px(24.))
            .flex()
            .items_center()
            .gap(px(11.))
            .cursor_pointer()
            .on_mouse_down(MouseButton::Left, open)
            .child(chip)
            .child(said)
            .child(div().absolute().top(px(28.)).left_0().children(sheet))
    }

    fn faces(&self, wide: f32, cx: &Context<Self>) -> Anchored {
        let want = &self.sift.0;
        let find = div().h(px(32.)).mb(px(5.)).px(px(10.)).flex().flex_none().items_center();
        let find = find
            .border_b_1()
            .border_color(rgb(BORDER))
            .cursor_text()
            .child(match want.is_empty() {
                true => div().text_color(rgb(DIM)).child("Search fonts"),
                false => self.wanted(),
            });
        let count = self.shelf().len();
        let items = uniform_list(
            "faces",
            count,
            cx.processor(|this: &mut Self, range: Range<usize>, _, cx| {
                let now = Self::lettering(&this.subjects());
                let all = this.shelf().into_iter().enumerate().skip(range.start).take(range.len());
                all.map(|(n, name)| this.face_row(n, name, now.as_deref(), cx)).collect::<Vec<_>>()
            }),
        );
        let items = items.track_scroll(self.rack.clone()).h(px(count.min(FACES) as f32 * 30.));
        let list = view::card().occlude().w(px(wide)).p(px(6.)).flex().flex_col().text_color(rgb(TEXT));
        let list = list.debug_selector(|| "faces".into()).child(find).child(items);
        anchored().snap_to_window_with_margin(px(8.)).child(self.unroll(list, "face"))
    }

    fn lettering(all: &[Clip]) -> Option<String> {
        let c = all.last()?;
        let same = all.iter().all(|o| (&o.font, o.face) == (&c.font, c.face));
        same.then(|| called(&c.font, c.face))
    }

    fn lettered(&self, name: &str, cx: &Context<Self>) -> Div {
        let dir = self.script.parent().unwrap_or(&self.script);
        let line = div().flex_1().min_w_0().truncate().text_size(px(14.));
        match name {
            "" => line.child("default"),
            name => line.font(family(dir, name, cx)).child(stem(name)),
        }
    }

    fn face_row(&self, n: usize, name: String, now: Option<&str>, cx: &Context<Self>) -> Stateful<Div> {
        let on = now == Some(&stem(&name));
        let line = press(div(), ("face", n)).w_full().h(px(30.)).px(px(10.)).flex().items_center();
        let line = line.rounded(px(4.)).cursor_pointer().child(self.lettered(&name, cx));
        line.debug_selector(|| format!("face-{n}"))
            .when(n == self.sift.1 as usize, |d| d.bg(rgb(BAR)))
            .children(on.then(|| div().text_color(rgb(BLUE)).child("\u{2713}")))
            .on_mouse_move(cx.listener(move |this, _, _, cx| {
                if this.sift.1 != n as f32 {
                    this.sift.1 = n as f32;
                    cx.notify();
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                Self::touch(cx, move |this, _, _, _| {
                    this.lull();
                    this.reface(this.seekers.clone(), name.clone());
                }),
            )
    }

    fn typeset(&self, all: &[Clip], held: Hold, wide: f32, cx: &Context<Self>) -> Div {
        let name = Self::lettering(all);
        let open = Self::touch(cx, move |this, _, _, _| {
            if this.shut != "face" {
                this.latch();
                this.sift = Default::default();
                let now = Self::lettering(&this.subjects());
                let at = this.shelf().iter().position(|n| Some(stem(n)) == now).unwrap_or(0);
                (this.menu, this.sift.1, this.seekers) = ("face", at as f32, held.clone());
                this.rack.scroll_to_item(at, ScrollStrategy::Center);
            }
        });
        let list = (self.menu == "face").then(|| deferred(self.faces(wide, cx)));
        div()
            .debug_selector(|| "adjust-font".into())
            .relative()
            .w(px(wide))
            .h(px(24.))
            .px(px(10.))
            .flex()
            .items_center()
            .rounded(px(4.))
            .bg(rgb(PANEL))
            .border_1()
            .border_color(rgb(BORDER))
            .cursor_pointer()
            .on_mouse_down(MouseButton::Left, open)
            .child(match name {
                Some(name) => self.lettered(&name, cx),
                None => div().flex_1().child("\u{2013}"),
            })
            .child(div().text_color(rgb(MUTED)).child("\u{25be}"))
            .child(div().absolute().top(px(26.)).left(px(-1.)).children(list))
    }

    fn animated(&self, keys: usize, z: u32, cx: &Context<Self>) -> Div {
        let show = Self::touch(cx, move |this, _, _, _| {
            this.pick(z);
            if !this.motion {
                this.unveil();
            }
            (this.motion, this.web) = (true, false);
        });
        let button = button("Show in Motion", false).h(px(24.)).px(px(10.)).flex_none();
        let line = div().flex().items_center().gap(px(10.)).whitespace_nowrap().child(gem(true, BLUE));
        line.child(format!("animated, {keys} {}", if keys == 1 { "key" } else { "keys" }))
            .child(
                button
                    .debug_selector(|| "adjust-motion".into())
                    .on_mouse_down(MouseButton::Left, show),
            )
    }

    fn control(&self, i: usize, (all, keys): (&[Result<f64, String>], usize), clips: &[Clip], held: Hold, cx: &Context<Self>) -> Div {
        let (row, tight) = (&ROWS[i], self.side < 420.);
        let label = if tight { 104. } else { 124. };
        let why = all.iter().find_map(|v| v.as_ref().err().cloned()).filter(|_| keys == 0);
        let control = match row.look {
            _ if keys > 0 => self.animated(keys, clips.last().map_or(0, |c| c.z), cx),
            Look::Switch | Look::Fit => self.choice(i, all, held, cx),
            Look::Ink => self.swatch(i, all, held, cx),
            Look::Face => self.typeset(clips, held, (self.side - 41. - label).max(104.), cx),
            _ => self.slider(self.scoped(i, clips), i, all, held, (self.side - 41. - label - 80.).max(24.), cx),
        };
        let ask = || {
            Self::touch(cx, move |this, e: &MouseDownEvent, _, _| {
                (this.menu, this.pin, this.about) = ("control-menu", e.position, i);
            })
        };
        let line = div().h(px(34.)).flex().flex_none().items_center();
        let line = line
            .debug_selector(|| format!("adjust-{}-row", row.key()))
            .on_mouse_down(MouseButton::Right, ask())
            .child(div().w(px(label)).flex_none().text_color(rgb(MUTED)).child(row.name))
            .child(control);
        line.when_some(why, |d, why| {
            let tell = Self::touch(cx, move |this, _, _, _| {
                this.lull();
                this.note = why.clone();
            });
            let cover = div().absolute().inset_0().occlude().on_mouse_down(MouseButton::Left, tell);
            let cover = cover.on_mouse_down(MouseButton::Right, ask());
            d.relative()
                .opacity(0.5)
                .child(cover.debug_selector(|| format!("adjust-{}-held", row.key())))
        })
    }

    fn heading(name: &'static str) -> Div {
        let line = div().h(px(24.)).mt(px(14.)).flex().flex_none().items_center();
        line.text_size(px(12.)).text_color(rgb(DIM)).child(name)
    }

    fn pulled(&self, i: usize, all: &[Clip]) -> Option<Vec<Result<f64, String>>> {
        let held = matches!(self.drag, Some((Grab::Volume(..), ..))) && ROWS[i].look == Look::Percent;
        let tl = held.then(|| self.ahead())?;
        let now = |c: &Clip| tl.clips.iter().find(|o| o.z == c.z).unwrap_or(c).gain;
        Some(all.iter().map(|c| Ok(now(c))).collect())
    }

    fn clipped(&self, all: &[Clip], cx: &Context<Self>) -> Vec<Div> {
        let (rows, held, mut last, mut out) = (self.seen(all), self.holding(), "", vec![]);
        for (i, values, keys) in rows.iter() {
            if last != ROWS[*i].section {
                last = ROWS[*i].section;
                out.push(Self::heading(last));
            }
            let pulled = self.pulled(*i, all);
            out.push(self.control(*i, (pulled.as_ref().unwrap_or(values), *keys), all, held.clone(), cx));
        }
        let tinted = rows.iter().any(|(i, ..)| ROWS[*i].kind() == "Colour");
        let more = !self.addable(all, "").is_empty();
        let small = |label: &'static str| button(label, false).h(px(28.)).px(px(12.));
        let mut line = div().relative().mt(px(12.)).flex().flex_none().flex_wrap().gap(px(10.));
        if tinted {
            let seen = all.to_vec();
            let hold = small("Hold to see before")
                .debug_selector(|| "adjust-before".into())
                .when(self.before.is_some(), |d| d.bg(rgb(BAR)))
                .on_mouse_down(MouseButton::Left, Self::touch(cx, move |this, _, _, cx| this.bared(&seen, cx)));
            let reset = small("Reset colour").debug_selector(|| "adjust-reset".into()).on_mouse_down(
                MouseButton::Left,
                Self::touch(cx, move |this, _, _, _| {
                    let shown = ROWS.iter().enumerate().filter(|(_, r)| r.kind() == "Colour");
                    this.dictate(held.clone(), shown.map(|(i, _)| (i, None)).collect());
                }),
            );
            line = line.child(hold).child(reset);
        }
        if more {
            let add = small("+ Add control").debug_selector(|| "adjust-add".into()).on_mouse_down(
                MouseButton::Left,
                Self::touch(cx, |this, _, _, _| {
                    if this.shut != "control" {
                        (this.menu, this.sift, this.seekers) = ("control", Default::default(), this.holding());
                        this.reel.scroll_to_item(0);
                    }
                }),
            );
            let list = (self.menu == "control").then(|| deferred(self.finder(cx)));
            line = line
                .child(add.border_dashed().text_color(rgb(MUTED)))
                .child(div().absolute().top(px(2.)).right(px(20.)).children(list));
        }
        out.extend((tinted || more).then_some(line));
        out
    }

    pub fn wanted(&self) -> Div {
        let line = div().border_r_1().border_color(rgb(TEXT)).child(self.sift.0.clone());
        line.when(self.sift.2, |d| d.bg(rgba(BLUE << 8 | 0x66)))
    }

    fn finder(&self, cx: &Context<Self>) -> Anchored {
        let want = &self.sift.0;
        let find = div().h(px(26.)).mb(px(6.)).px(px(8.)).flex().flex_none().items_center();
        let find = find
            .rounded(px(4.))
            .bg(rgb(BG))
            .border_1()
            .border_color(rgb(BLUE))
            .cursor_text()
            .child(match want.is_empty() {
                true => div().text_color(rgb(DIM)).child("Search controls"),
                false => self.wanted(),
            });
        let items = self.addable(&self.subjects(), want).into_iter().enumerate().map(|(n, i)| {
            let row = &ROWS[i];
            press(div(), SharedString::from(row.key()))
                .debug_selector(|| format!("add-{}", row.key()))
                .h(px(26.))
                .px(px(8.))
                .flex()
                .flex_none()
                .items_center()
                .justify_between()
                .rounded(px(4.))
                .cursor_pointer()
                .when(n == self.sift.1 as usize, |d| d.bg(rgb(BAR)))
                .child(row.name)
                .child(div().text_color(rgb(DIM)).child(row.kind()))
                .on_mouse_move(cx.listener(move |this, _, _, cx| {
                    if this.sift.1 != n as f32 {
                        this.sift.1 = n as f32;
                        cx.notify();
                    }
                }))
                .on_mouse_down(
                    MouseButton::Left,
                    Self::touch(cx, move |this, _, _, _| {
                        this.lull();
                        this.wear(i, true);
                    }),
                )
        });
        let room = self.prefs.window.1 - 62.;
        let shelf = div().id("found").max_h(px(room)).flex().flex_col().overflow_y_scroll();
        let items = shelf.track_scroll(&self.reel).children(items);
        let list = view::card().occlude().w(px(299.)).p(px(6.)).flex().flex_col().text_color(rgb(TEXT));
        let list = list.debug_selector(|| "controls".into()).child(find).child(items);
        anchored()
            .anchor(Corner::BottomRight)
            .snap_to_window_with_margin(px(8.))
            .child(self.unroll(list, "control"))
    }

    pub fn hiding(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let row = ROWS.get(self.about).filter(|_| self.menu == "control-menu")?;
        let hide = self.tool(format!("Hide {}", row.name), cx, |this, _, _| this.wear(this.about, false));
        let back = self.tool("Restore defaults", cx, |this, _, _| this.prefer(BTreeMap::clear));
        let items = vec![
            hide.text_color(rgb(TEXT)).debug_selector(|| "control-hide".into()),
            div().id("rule").h(px(1.)).my_1().bg(rgb(BORDER)),
            back.text_color(rgb(TEXT)).debug_selector(|| "control-restore".into()),
        ];
        let (w, h) = (f32::from(window.viewport_size().width), f32::from(window.viewport_size().height));
        let (x, y) = (f32::from(self.pin.x).min(w - 218.), f32::from(self.pin.y).min(h - 80.));
        let list = Self::list(items).w(px(210.)).left(px(x)).top(px(y)).bottom_auto();
        Some(self.unroll(list, "control-menu"))
    }

    fn card(&self, n: usize, on: bool, cx: &Context<Self>) -> Stateful<Div> {
        let (name, a, b) = SHAPES[n];
        let (ink, k) = (if on { BLUE } else { DIM }, (56. / a.max(b) as f32).min(44. / a.min(b) as f32));
        let shape = div().w(px(a as f32 * k)).h(px(b as f32 * k)).border_1().border_color(rgb(ink));
        let pick = Self::touch(cx, move |this, _, _, _| this.reframe("shape", n));
        press(div(), SharedString::from(name))
            .debug_selector(move || format!("shape-{name}"))
            .flex_1()
            .h(px(112.))
            .pb(px(10.))
            .flex()
            .flex_col()
            .items_center()
            .justify_end()
            .gap(px(8.))
            .rounded(px(8.))
            .bg(rgb(PANEL))
            .border_1()
            .border_color(rgb(if on { BLUE } else { BORDER }))
            .cursor_pointer()
            .hover(|s| s.bg(rgb(BAR)))
            .child(shape)
            .child(div().text_color(rgb(if on { TEXT } else { MUTED })).child(name))
            .on_mouse_down(MouseButton::Left, pick)
    }

    fn picks(&self, name: &'static str, labels: Vec<String>, on: Option<usize>, real: String, cx: &Context<Self>) -> Div {
        let pick = |(n, label): (usize, String)| {
            let hit = Self::touch(cx, move |this, _, _, _| {
                this.moved = on.map(|on| (name, on, Instant::now()));
                this.reframe(name, n);
            });
            (label, None, true, Some(Box::new(hit) as _))
        };
        let (count, mut parts) = (labels.len(), labels.into_iter().enumerate().map(pick).collect::<Vec<_>>());
        if on.is_none() {
            parts.push((real, None, true, None));
        }
        let group = group(name, parts, on.or(Some(count)), self.moved);
        div()
            .flex()
            .flex_none()
            .child(group.debug_selector(move || format!("adjust-{name}")))
    }

    fn framing(&self, cx: &Context<Self>) -> Vec<Div> {
        let ((w, h), fps) = (self.tl.size, self.tl.fps);
        if w == 0 {
            return vec![];
        }
        let shape = SHAPES
            .iter()
            .position(|s| w.abs_diff(even(h as f64 * s.1 as f64 / s.2 as f64)) <= 2);
        let size = SIZES.iter().position(|s| s.1 == w.min(h)).filter(|_| shape.is_some());
        let cards = (0..SHAPES.len()).map(|n| self.card(n, shape == Some(n), cx));
        let sizes = SIZES.iter().map(|s| s.0.to_string()).collect();
        let rates = RATES.iter().map(u32::to_string).collect();
        let rate = RATES.iter().position(|r| *r == fps);
        vec![
            Self::heading("Shape").mb(px(6.)),
            div().flex().flex_none().gap(px(12.)).children(cards),
            Self::heading("Size").mb(px(6.)),
            self.picks("size", sizes, size, format!("{w} \u{d7} {h}"), cx),
            Self::heading("Frames per second").mb(px(6.)),
            self.picks("fps", rates, rate, fps.to_string(), cx),
        ]
    }

    pub fn adjuster(&self, cx: &Context<Self>) -> Option<Stateful<Div>> {
        let bare = self.tl.clips.is_empty();
        let seeking = self.seeking() || self.paint.is_some();
        let whole = (self.whole || self.unpicked || bare) && !seeking;
        let all = self.adjust.then(|| if whole { vec![] } else { self.subjects() })?;
        let side = ["Clip", "Project"].iter().enumerate().map(|(n, name)| {
            let turn = Self::touch(cx, move |this, _, _, _| {
                this.moved = Some(("side", whole as usize, Instant::now()));
                this.facing(n == 1);
            });
            let live = n == 1 || !bare;
            (name.to_string(), None, live, live.then(|| Box::new(turn) as _))
        });
        let side = group("side", side.collect(), Some(whole as usize), self.moved).debug_selector(|| "adjust-side".into());
        let secs = self.tl.duration.round() as u64;
        let (name, long) = match &all[..] {
            [] if !whole => Default::default(),
            [] => {
                let long = div().text_color(rgb(DIM)).child(format!("{}:{:02}", secs / 60, secs % 60));
                (label(&self.script).0, Some(long))
            }
            [c] => (c.name(), Some(self.span_box(c, cx))),
            all => (format!("{} clips", all.len()), None),
        };
        let head = div().h(px(42.)).mb(px(-2.)).flex().flex_none().items_center().gap_3();
        let head = head
            .border_b_1()
            .border_color(rgb(BORDER))
            .child(side)
            .child(div().flex_1().min_w_0().truncate().font_weight(FontWeight::MEDIUM).child(name))
            .children(long.map(|d| d.flex_none()));
        let body = match &all[..] {
            [] if whole => self.framing(cx),
            [] if !seeking => vec![],
            all => self.clipped(all, cx),
        };
        let pane = div().id("adjust").debug_selector(|| "adjust".into()).flex_1().min_h_0();
        let pane = pane
            .flex()
            .flex_col()
            .overflow_y_scroll()
            .bg(rgb(BG))
            .px(px(20.))
            .pt(px(6.))
            .pb(px(20.));
        Some(pane.child(head).children(body))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{film, scratch, settle, shown};
    use gpui::{Bounds, Entity, Modifiers, Pixels, Point, TestAppContext, VisualTestContext, point};
    use std::fs;

    const HEAD: &str = "settings({ size: [72, 128] })\n";

    fn open<'a>(cx: &'a mut TestAppContext, name: &str, src: &str) -> (Entity<Origami>, &'a mut VisualTestContext) {
        let dir = scratch(&format!("adjust-{name}"));
        let hum = ["-f", "lavfi", "-i", "sine=d=4", "-shortest"];
        film(&dir.join("v.mp4"), "color=0x804020:s=128x72:r=30:d=4", &hum);
        film(&dir.join("a.wav"), "sine=d=4", &[]);
        fs::write(dir.join("edit.js"), src).unwrap();
        let (view, cx) = shown(cx, true, |o, cx| o.open(dir.join("edit.js"), cx));
        view.update(cx, |o, _| (o.adjust, o.prefs.panel) = (true, true));
        rest(&view, cx);
        (view, cx)
    }

    fn rest(view: &Entity<Origami>, cx: &mut VisualTestContext) {
        for _ in 0..3 {
            settle(view, cx);
            view.update(cx, |_, cx| cx.notify());
        }
        cx.run_until_parked();
    }

    fn reset(view: &Entity<Origami>, cx: &mut VisualTestContext, src: &str, picked: &[usize]) {
        view.update(cx, |o, _| {
            (o.lines, o.past) = (src.lines().map(String::from).collect(), Default::default());
            o.store();
        });
        rest(view, cx);
        view.update(cx, |o, cx| {
            o.many = picked.iter().map(|z| o.tl.clips[*z].z).collect();
            (o.sel, o.note) = (o.many.last().copied(), String::new());
            cx.notify();
        });
        cx.run_until_parked();
    }

    fn at(cx: &mut VisualTestContext, name: &'static str) -> Bounds<Pixels> {
        cx.debug_bounds(name).unwrap_or_else(|| panic!("{name} is not on screen"))
    }

    fn click(cx: &mut VisualTestContext, at: Point<Pixels>, times: usize) {
        for click_count in 1..=times {
            let (button, position, modifiers) = (MouseButton::Left, at, Modifiers::default());
            cx.simulate_event(gpui::MouseDownEvent {
                button,
                position,
                modifiers,
                click_count,
                first_mouse: false,
            });
            cx.simulate_event(gpui::MouseUpEvent {
                button,
                position,
                modifiers,
                click_count,
            });
        }
    }

    fn drag(view: &Entity<Origami>, cx: &mut VisualTestContext, name: &'static str, parts: &[f32]) {
        let track = at(cx, name);
        cx.simulate_mouse_down(track.center(), MouseButton::Left, Modifiers::default());
        for part in parts {
            let to = track.center() + point(track.size.width * *part, px(0.));
            cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
            settle(view, cx);
        }
        cx.simulate_mouse_up(track.center(), MouseButton::Left, Modifiers::default());
        rest(view, cx);
    }

    fn said(view: &Entity<Origami>, cx: &mut VisualTestContext) -> (String, usize, String) {
        view.update(cx, |o, _| (o.lines.join("\n"), o.past.len(), o.note.clone()))
    }

    fn n(call: &str) -> usize {
        ROWS.iter().position(|r| r.key() == call).unwrap()
    }

    // a value changed while nothing is clicked leaves nothing selected once the playhead goes on, and one drag of a slider
    // changes one clip from start to end while the video plays into the next; no clip is held while dissolves being read
    // still change which one it is
    #[gpui::test]
    fn adjusting_selects_nothing_for_good(cx: &mut TestAppContext) {
        let src = "cat(\n  color(\"#111\").for(2),\n  color(\"#222\").for(2),\n)";
        let (view, cx) = open(cx, "loose", src);
        reset(&view, cx, src, &[]);
        view.update(cx, |o, _| o.dictate(None, vec![(n("opacity"), Some(0.5))]));
        rest(&view, cx);
        view.update(cx, |o, _| {
            assert_eq!(o.sel, Some(0));
            o.moved = Some(("side", 0, Instant::now()));
            assert!(o.holding().is_some());
            o.carry = Some(Default::default());
            assert!(o.holding().is_none());
            o.carry = None;
            o.seek(3.);
            assert_eq!((o.sel, o.focused().map(|c| c.z)), (None, Some(1)));
            o.seek(1.);
        });
        rest(&view, cx);
        let track = at(cx, "adjust-opacity");
        cx.simulate_mouse_down(track.center(), MouseButton::Left, Modifiers::default());
        for (part, t) in [(0.1, 1.), (0.2, 3.), (-0.3, 3.5)] {
            view.update_in(cx, |o, window, cx| {
                (o.player, o.cued) = (Some((std::time::Instant::now(), t, None)), false);
                o.tick(window, cx);
                assert!(o.t >= t);
            });
            let to = track.center() + point(track.size.width * part, px(0.));
            cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
            settle(&view, cx);
        }
        cx.simulate_mouse_up(track.center(), MouseButton::Left, Modifiers::default());
        rest(&view, cx);
        view.update(cx, |o, _| {
            o.player = None;
            assert!(o.lines[1].contains(".opacity(0.") && !o.lines[1].contains("(0.5)"), "{:?}", o.lines);
            assert_eq!(o.lines[2], "  color(\"#222\").for(2),");
            assert_eq!((o.sel, o.focused().map(|c| c.z)), (None, Some(1)));
        });
    }

    // every control reaches the value asked for in each way of laying a script out, in one undo step and without touching
    // another clip, and going back to the default brings the script back as it was
    #[gpui::test]
    fn values_land_in_any_layout(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "layouts", "color(\"#000\").for(1)");
        let layouts = [
            ("cat(\n  video(\"v.mp4\"),\n  video(\"v.mp4\").trim(0, 2),\n)", 1),
            ("cat(video(\"v.mp4\"), video(\"v.mp4\").trim(0, 2))", 1),
            ("const v = video(\"v.mp4\")\nstack(\n  v,\n  v.trim(0, 2).at(1), // two\n)", 1),
            (
                "const v = video(\"v.mp4\")\n  .trim(0, 2)\ncat(\n  v,\n  color(\"#fff\").for(1),\n)",
                0,
            ),
            (
                "cat(\n  video(\"v.mp4\"),\n  video(\"v.mp4\")\n    .trim(0, 2)\n    .fade(0.1),\n)",
                1,
            ),
            (
                "stack(\n  cat(video(\"v.mp4\"), video(\"v.mp4\").trim(1, 3)).volume(0.5),\n  text(\"a\").for(1),\n)",
                1,
            ),
            (
                "const v = video(\"v.mp4\").volume(0.5).saturation(50)\ncat(\n  v.trim(0, 1),\n  v.trim(1, 2).volume(0.5),\n)",
                1,
            ),
            (
                "cat(\n  video(\"v.mp4\").trim(0, 2),\n  dissolve(0.5),\n  video(\"v.mp4\").trim(1, 3),\n)",
                1,
            ),
            (
                "stack(\n  color(\"#fff\").for(2).matte(rect(9, 9)),\n  video(\"v.mp4\").trim(0, 1).loop(2),\n)",
                2,
            ),
        ];
        for (layout, z) in layouts {
            let src = format!("{HEAD}{layout}");
            for (call, want) in [
                ("scale", 1.),
                ("volume", 0.8),
                ("mute", 1.),
                ("speed", 1.5),
                ("reverse", 1.),
                ("exposure", 0.4),
                ("saturation", 130.),
                ("blur", 6.),
                ("highlights", -40.),
                ("x", 0.3),
                ("y", -0.2),
                ("grow", 0.5),
                ("rotate", 30.),
                ("opacity", 0.4),
            ] {
                reset(&view, cx, &src, &[z]);
                let values = |cx: &mut VisualTestContext| {
                    let spot = |c: &Clip| (fixed(&c.pos.0), fixed(&c.pos.1), still(&c.rotate), still(&c.opacity));
                    let look = |c: &Clip| {
                        (
                            (ROWS[n(call)].now)(c),
                            c.gain,
                            c.speed,
                            c.reverse,
                            c.grade.clone(),
                            grown(c),
                            spot(c),
                        )
                    };
                    view.update(cx, |o, _| (o.tl.clips.iter().map(look).collect::<Vec<_>>(), o.err.clone()))
                };
                let was = values(cx).0;
                view.update(cx, |o, _| o.dictate(o.holding(), vec![(n(call), Some(want))]));
                rest(&view, cx);
                let ((text, steps, note), (now, err)) = (said(&view, cx), values(cx));
                let told = format!("{call} in {text}: {note} {err}");
                let want = if call == "scale" { 3.17 } else { want };
                assert!((now[z].0 - want).abs() < 1e-3 && steps == 1 && err.is_empty(), "{told}");
                for (i, (a, b)) in was.iter().zip(&now).enumerate() {
                    assert!(i == z || layout.contains("loop") && i > 0 || a == b, "clip {i}, {told}");
                }
                if layout.contains("volume(0.5)") {
                    continue;
                }
                view.update(cx, |o, _| {
                    o.dictate(
                        o.holding(),
                        vec![(n(call), Some(ROWS[n(call)].rest).filter(|_| call != "x" && call != "y"))],
                    )
                });
                rest(&view, cx);
                assert_eq!(said(&view, cx).0, src, "{told}");
                view.update(cx, |o, _| o.undo());
                view.update(cx, |o, _| o.undo());
                rest(&view, cx);
                assert_eq!(said(&view, cx).0, src);
            }
        }
    }

    // a value that is a name, a sum or keys, or that a group sets from outside, is left alone, is shown greyed, and a
    // click on it says why; with two clips selected neither changes when one cannot
    #[gpui::test]
    fn other_values_are_left_alone(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "held", "color(\"#000\").for(1)");
        for (layout, call, name, says) in [
            (
                "cat(\n  video(\"v.mp4\").blur(keys([0, 1], [1, 2])),\n)",
                "blur",
                "adjust-blur-held",
                "plain number",
            ),
            (
                "cat(\n  video(\"v.mp4\").blur(2),\n).blur(3)",
                "blur",
                "adjust-blur-held",
                "somewhere else",
            ),
            (
                "const v = video(\"v.mp4\").blur(3)\ncat(\n  v.trim(0, 1),\n  v.trim(1, 2),\n)",
                "blur",
                "adjust-blur-held",
                "somewhere else",
            ),
            (
                "cat(\n  video(\"v.mp4\"),\n).highlights(20)",
                "highlights",
                "adjust-highlights-held",
                "somewhere else",
            ),
            (
                "const k = 0.5\ncat(\n  video(\"v.mp4\").volume(k),\n)",
                "volume",
                "adjust-volume-held",
                "plain number",
            ),
            (
                "cat(\n  video(\"v.mp4\").exposure(1 + 1),\n)",
                "exposure",
                "adjust-exposure-held",
                "plain number",
            ),
            (
                "cat(\n  video(\"v.mp4\").scale(keys([0, 1], [1, 2])),\n)",
                "scale",
                "adjust-scale-held",
                "plain number",
            ),
            (
                "const k = 0.5\ncat(\n  video(\"v.mp4\").pos(k, 0.2),\n)",
                "x",
                "adjust-x-held",
                "plain number",
            ),
            (
                "const t = text(\"a\").for(1)\nstack(\n  video(\"v.mp4\").pos(t.pos),\n)",
                "y",
                "adjust-y-held",
                "plain number",
            ),
            (
                "cat(\n  video(\"v.mp4\").opacity(1 - 0.5),\n)",
                "opacity",
                "adjust-opacity-held",
                "plain number",
            ),
            (
                "cat(\n  video(\"v.mp4\").rotate(10),\n).rotate(20)",
                "rotate",
                "adjust-rotate-held",
                "somewhere else",
            ),
            (
                "cat(\n  video(\"v.mp4\").scale(2),\n).scale(0)",
                "grow",
                "adjust-grow-held",
                "somewhere else",
            ),
            (
                "cat(\n  video(\"v.mp4\"),\n).tint(20)",
                "tint",
                "adjust-tint-held",
                "somewhere else",
            ),
            (
                "cat(\n  video(\"v.mp4\").tint(5),\n).tint(20)",
                "tint",
                "adjust-tint-held",
                "somewhere else",
            ),
        ] {
            let src = format!("{HEAD}{layout}");
            reset(&view, cx, &src, &[0]);
            let spot = at(cx, name).center();
            click(cx, spot, 1);
            let (text, steps, note) = said(&view, cx);
            assert!(text == src && steps == 0 && note.contains(says), "{call}: {note} {text}");
            view.update(cx, |o, _| o.dictate(o.holding(), vec![(n(call), Some(0.))]));
            assert!(said(&view, cx).0 == src && said(&view, cx).2.contains(says));
        }
        let src = format!("{HEAD}cat(\n  video(\"v.mp4\").trim(3),\n  dissolve(0.5),\n  video(\"v.mp4\"),\n)");
        reset(&view, cx, &src, &[0]);
        view.update(cx, |o, _| o.dictate(o.holding(), vec![(n("speed"), Some(4.))]));
        let (text, _, note) = said(&view, cx);
        assert!(text == src && note.contains("shorter than the dissolve"), "{note} {text}");
        let src = format!("{HEAD}const k = 0.5\ncat(\n  video(\"v.mp4\").volume(k),\n  video(\"v.mp4\"),\n)");
        reset(&view, cx, &src, &[0, 1]);
        view.update(cx, |o, _| o.dictate(o.holding(), vec![(n("volume"), Some(0.2))]));
        let (text, steps, note) = said(&view, cx);
        assert!(text == src && steps == 0 && note.ends_with("nothing changed"), "{note}");
        view.update(cx, |o, _| o.dictate(o.holding(), vec![(n("contrast"), Some(20.))]));
        let (text, steps, _) = said(&view, cx);
        assert_eq!((text.matches(".contrast(20)").count(), steps), (2, 1));
    }

    // dragging a slider writes one plain number and is one undo step, a double click puts the default back, a typed number
    // may go past the ends of the slider, and several clips with different values show a dash and then share one value
    #[gpui::test]
    fn sliders_drag_and_type(cx: &mut TestAppContext) {
        let src = format!("{HEAD}cat(\n  video(\"v.mp4\"),\n  video(\"v.mp4\")\n    .volume(0.4),\n)");
        let (view, cx) = open(cx, "sliders", &src);
        reset(&view, cx, &src, &[0]);
        drag(&view, cx, "adjust-volume", &[-0.1, -0.4, -0.25]);
        let (text, steps, note) = said(&view, cx);
        assert_eq!(
            (text.lines().nth(2).unwrap(), steps, note.as_str()),
            ("  video(\"v.mp4\").volume(0.5),", 1, "")
        );
        view.update(cx, |o, _| o.undo());
        rest(&view, cx);
        assert_eq!(said(&view, cx).0, src);
        drag(&view, cx, "adjust-rotate", &[0.1, 0.25]);
        assert_eq!(
            (said(&view, cx).0.contains("video(\"v.mp4\").rotate(90),"), said(&view, cx).1),
            (true, 1)
        );
        view.update(cx, |o, _| o.undo());
        rest(&view, cx);
        drag(&view, cx, "adjust-speed", &[0.25]);
        assert!(said(&view, cx).0.contains(".speed(2)"), "{}", said(&view, cx).0);
        let speed = at(cx, "adjust-speed").center();
        click(cx, speed, 2);
        rest(&view, cx);
        assert_eq!((said(&view, cx).0, said(&view, cx).1), (src.clone(), 2));
        let value = at(cx, "adjust-speed-value").center();
        click(cx, value, 1);
        cx.simulate_keystrokes("1 2 . 5 enter");
        rest(&view, cx);
        assert!(said(&view, cx).0.contains("video(\"v.mp4\").speed(12.5),"), "{}", said(&view, cx).0);
        reset(&view, cx, &src, &[1]);
        drag(&view, cx, "adjust-volume", &[0.1, 0.3, 0.2]);
        assert!(said(&view, cx).0.contains("\n    .volume(0.8),"), "{}", said(&view, cx).0);
        reset(&view, cx, &src, &[0, 1]);
        let value = at(cx, "adjust-volume-value").center();
        click(cx, value, 1);
        cx.simulate_keystrokes("7 0 enter");
        rest(&view, cx);
        let (text, steps, _) = said(&view, cx);
        assert_eq!((text.matches(".volume(0.7)").count(), steps), (2, 1), "{text}");
    }

    // a typed value is set only when all of it is a number, with or without the unit the field shows; words, other units
    // and a speed of nothing leave the script as it was and the status line says so
    #[gpui::test]
    fn half_numbers_are_refused(cx: &mut TestAppContext) {
        let src = format!("{HEAD}cat(\n  video(\"v.mp4\"),\n)");
        let (view, cx) = open(cx, "half-numbers", &src);
        let mut act = |field: &'static str, keys: &str| {
            reset(&view, cx, &src, &[0]);
            let value = at(cx, field).center();
            click(cx, value, 1);
            cx.simulate_keystrokes(keys);
            rest(&view, cx);
            said(&view, cx)
        };
        let (volume, speed, exposure) = ("adjust-volume-value", "adjust-speed-value", "adjust-exposure-value");
        for (field, keys, note) in [
            (volume, "- 1 2 space d B enter", "volume needs a number, so it stays 100"),
            (volume, "5 0 % % enter", "volume needs a number, so it stays 100"),
            (volume, "h a l f enter", "volume needs a number, so it stays 100"),
            (volume, "5 0 x enter", "volume needs a number, so it stays 100"),
            (speed, "1 / 2 enter", "speed needs a number, so it stays 1"),
            (speed, "0 enter", "speed has to be above 0, so it stays 1"),
            (speed, "- 2 x enter", "speed has to be above 0, so it stays 1"),
            (exposure, "n a n enter", "exposure needs a number, so it stays 0"),
        ] {
            assert_eq!(act(field, keys), (src.clone(), 0, note.into()), "{keys}");
        }
        for (field, keys, call) in [
            (volume, "5 0 % enter", "volume(0.5)"),
            (volume, "5 0 space % enter", "volume(0.5)"),
            (volume, "0 enter", "volume(0)"),
            (speed, "0 , 5 x enter", "speed(0.5)"),
            (speed, "2 space enter", "speed(2)"),
        ] {
            let (text, steps, _) = act(field, keys);
            assert_eq!(
                (text.contains(&format!("video(\"v.mp4\").{call},")), steps),
                (true, 1),
                "{keys}: {text}"
            );
        }
    }

    fn looks(view: &Entity<Origami>, cx: &mut VisualTestContext) -> Vec<(f64, String, String, String)> {
        let look = |c: &Clip| (c.size, c.color.clone(), c.background.clone(), called(&c.font, c.face));
        view.update(cx, |o, _| o.tl.clips.iter().filter(|c| c.kind == Kind::Text).map(look).collect())
    }

    // the font, size and colours of a title change where its text is written, in each way of laying a script out, in one
    // undo step and without touching another title, and going back to the default takes only that option away
    #[gpui::test]
    fn titles_change_in_any_layout(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "titles", "color(\"#000\").for(1)");
        for (src, z, kin) in [
            ("stack(\n  text(\"a\").for(1),\n  text(\"b\").for(1).at(1),\n)", 1, 1),
            ("cat(text(\"a\").for(1), text(\"b, (c)\").for(1))", 1, 1),
            (
                "const t = text(\"a\", { align: \"left\" }).for(2)\nstack(\n  color(\"#111\").for(2),\n  t.at(1),\n)",
                1,
                1,
            ),
            (
                "const t = caption(\"a\", { background: \"#0008\", size: 30 })\n  .for(2)\nstack(cat(t), text(\"b\").for(1))",
                0,
                1,
            ),
            (
                "const look = { align: \"left\" }\nstack(\n  text(\"a\", { ...look, font: \"Menlo\" }).for(1),\n)",
                0,
                1,
            ),
            ("stack(\n  ...[0, 1].map(i => text(\"n\" + i).for(1).at(i)),\n)", 0, 2),
        ] {
            for (call, want) in [
                ("size", 90.),
                ("color", 0xffcc00ff_u32 as f64),
                ("background", 0x112233cc_u32 as f64),
                ("font", 0.),
            ] {
                reset(&view, cx, src, &[z]);
                let was = looks(&view, cx);
                let set = |cx: &mut VisualTestContext, new: bool| {
                    view.update(cx, |o, _| match call {
                        "font" => o.reface(o.holding(), if new { "Georgia".into() } else { String::new() }),
                        _ => o.dictate(o.holding(), vec![(n(call), new.then_some(want))]),
                    });
                    rest(&view, cx);
                    (looks(&view, cx), said(&view, cx))
                };
                let (now, (text, steps, note)) = set(cx, true);
                let hit = |l: &(f64, String, String, String)| match call {
                    "size" => l.0 == 90.,
                    "color" => l.1 == "#ffcc00",
                    "background" => l.2 == "#112233cc",
                    _ => l.3 == "Georgia",
                };
                assert_eq!(
                    (now.iter().filter(|l| hit(l)).count(), steps, note.as_str()),
                    (kin, 1, ""),
                    "{call}: {text}"
                );
                assert_eq!(was.iter().zip(&now).filter(|(a, b)| a != b).count(), kin, "{text}");
                set(cx, true);
                assert_eq!(said(&view, cx).1, 1, "{text}");
                let (_, (back, steps, _)) = set(cx, false);
                assert!(steps == 2 && !back.contains(&format!("{call}:")), "{call}: {back}");
                view.update(cx, |o, _| (o.undo(), o.undo()));
                rest(&view, cx);
                assert_eq!(said(&view, cx).0, src);
            }
        }
    }

    // captions read from a file take their look from the one line that reads them, so a change is made there for them all
    #[gpui::test]
    fn caption_files_change_together(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "captions", "color(\"#000\").for(1)");
        let subs = view.update(cx, |o, _| o.script.with_file_name("s.srt"));
        fs::write(
            subs,
            "1\n00:00:00,000 --> 00:00:01,000\none\n\n2\n00:00:01,000 --> 00:00:02,000\ntwo\n",
        )
        .unwrap();
        reset(&view, cx, "stack(\n  captions(\"s.srt\"),\n)", &[1]);
        view.update(cx, |o, _| o.dictate(o.holding(), vec![(n("size"), Some(50.))]));
        rest(&view, cx);
        assert_eq!(
            said(&view, cx),
            ("stack(\n  captions(\"s.srt\", { size: 50 }),\n)".into(), 1, String::new())
        );
        assert_eq!(looks(&view, cx).iter().map(|l| l.0).collect::<Vec<_>>(), [50., 50.]);
    }

    // a size, colour or font that is a name or a sum in the script is shown greyed and is never written over, and with a
    // second title selected that one stays as it was too
    #[gpui::test]
    fn named_looks_are_left_alone(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "named-looks", "color(\"#000\").for(1)");
        for (code, call, held) in [
            ("text(\"a\", { size: k })", "size", "adjust-size-held"),
            ("text(\"a\", { size: 20 + 10 })", "size", "adjust-size-held"),
            ("text(\"a\", look)", "size", "adjust-size-held"),
            ("text(\"a\", { color: ink })", "color", "adjust-color-held"),
            (
                "text(\"a\", { background: \"#00\" + \"0000\" })",
                "background",
                "adjust-background-held",
            ),
            ("text(\"a\", { font: face })", "font", "adjust-font-held"),
        ] {
            let names = "const k = 40, ink = \"#ff0000\", face = \"Menlo\", look = { size: 40 }";
            let src = format!("{names}\nstack(\n  {code}.for(1),\n  text(\"b\").for(1),\n)");
            for picked in [vec![0], vec![0, 1]] {
                reset(&view, cx, &src, &picked);
                let spot = at(cx, held).center();
                click(cx, spot, 1);
                assert!(
                    said(&view, cx).2.contains("not written as a plain"),
                    "{code}: {}",
                    said(&view, cx).2
                );
                view.update(cx, |o, _| match call {
                    "font" => o.reface(o.holding(), "Georgia".into()),
                    _ => o.dictate(o.holding(), vec![(n(call), Some(255.))]),
                });
                let (text, steps, note) = said(&view, cx);
                assert!(text == src && steps == 0, "{code}: {text}");
                assert_eq!(note.ends_with("nothing changed"), picked.len() > 1, "{note}");
            }
        }
    }

    fn picker(view: &Entity<Origami>, cx: &mut VisualTestContext, src: &str, picked: &[usize], name: &'static str) {
        view.update(cx, |o, _| (o.paint, o.entry) = (None, None));
        reset(view, cx, src, picked);
        let spot = at(cx, name).origin + point(px(10.), px(12.));
        click(cx, spot, 1);
        cx.run_until_parked();
    }

    fn typed(view: &Entity<Origami>, cx: &mut VisualTestContext, field: &'static str, keys: &str) -> (String, usize, String) {
        let spot = at(cx, field).center();
        click(cx, spot, 1);
        cx.simulate_keystrokes(keys);
        rest(view, cx);
        said(view, cx)
    }

    // the length at the top of Adjust takes a typed number of seconds: the start stays, clips after it move only in a cat, a
    // video or sound stops where its file does and says so, and a wrong value, or one that makes the project longer than a day,
    // changes nothing; each is one undo step
    #[gpui::test]
    fn lengths_can_be_typed(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "length", "stack(color('#203040').for(4))");
        let mut ran = |src: &str, pick: usize, keys: &str| {
            reset(&view, cx, src, &[pick]);
            let was: Vec<(f64, f64)> = view.update(cx, |o, _| o.tl.clips.iter().map(|c| (c.start, c.end)).collect());
            let (code, steps, note) = typed(&view, cx, "adjust-length", keys);
            let now: Vec<(f64, f64)> = view.update(cx, |o, _| {
                assert_eq!((o.err.as_str(), o.entry.is_some()), ("", false), "{src} {keys}");
                assert_eq!(o.sel, Some(o.tl.clips[pick].z), "{src} {keys}");
                o.tl.clips.iter().map(|c| (c.start, c.end)).collect()
            });
            assert_eq!(steps, (code != src) as usize, "{src} {keys}");
            let near = |v: f64| (v * 100.).round() / 100.;
            let moved = was.iter().zip(&now).map(|(a, b)| (near(b.0 - a.0), near(b.1 - a.1)));
            (code, moved.collect::<Vec<_>>(), note)
        };
        let two = "stack(\n  text('a').for(3.4).at(1).fade(0.5),\n  text('b').for(2).at(6),\n)";
        for keys in ["5 enter", "5 s enter", "5 space s enter", "5 , 0 enter", "5 cmd-s", "5 tab"] {
            let (code, moved, note) = ran(two, 0, keys);
            assert_eq!((code, note.as_str()), (two.replace("3.4", "5.00"), ""), "{keys}");
            assert_eq!(moved, [(0., 1.6), (0., 0.)], "{keys}");
        }
        for (keys, want) in [
            ("escape", ""),
            ("enter", ""),
            ("5 escape", ""),
            ("3 . 4 enter", ""),
            ("0 enter", "length has to be above 0, so it stays 3.40"),
            ("- 2 enter", "length has to be above 0, so it stays 3.40"),
            ("a enter", "length needs a number, so it stays 3.40"),
            ("5 m enter", "length needs a number, so it stays 3.40"),
        ] {
            let (code, _, note) = ran(two, 0, keys);
            assert_eq!((code.as_str(), note.as_str()), (two, want), "{keys}");
        }
        let cat = "cat(\n  text('a').for(2),\n  text('b').for(1),\n)";
        let (code, moved, _) = ran(cat, 0, "3 enter");
        assert_eq!((code, moved), (cat.replace("for(2)", "for(3.00)"), vec![(0., 1.), (1., 1.)]));
        for (src, keys) in [
            (cat, "8 6 4 0 0 enter"),
            (two, "9 0 0 0 0 enter"),
            (two, "8 6 4 0 0 enter"),
            ("cat(\n  text('a').for(2).loop(3),\n)", "4 0 0 0 0 enter"),
        ] {
            let (code, _, note) = ran(src, 0, keys);
            assert_eq!(
                (code.as_str(), note.as_str()),
                (src, "a project can be up to 24 hours long, so the length stays as it was"),
                "{keys}"
            );
        }
        for (clip, keys, want, by, note) in [
            (
                "video('v.mp4').trim(1, 2)",
                "2 . 5 enter",
                "video('v.mp4').trim(1.000, 3.500)",
                1.5,
                "",
            ),
            (
                "video('v.mp4').trim(1, 2)",
                "9 enter",
                "video('v.mp4').trim(1.000, 4.000)",
                2.,
                "v stops at the end of its file, 3.00 s long",
            ),
            ("video('v.mp4').trim(1, 2)", "3 enter", "video('v.mp4').trim(1.000, 4.000)", 2., ""),
            ("sound('a.wav').trim(0, 2)", "1 enter", "sound('a.wav').trim(0.000, 1.000)", -1., ""),
            (
                "sound('a.wav').trim(0, 2)",
                "5 enter",
                "sound('a.wav').trim(0.000, 4.000)",
                2.,
                "a stops at the end of its file, 4.00 s long",
            ),
            (
                "video('v.mp4').trim(0, 2).speed(2)",
                "1 . 5 enter",
                "video('v.mp4').trim(0.000, 3.000).speed(2)",
                0.5,
                "",
            ),
            (
                "video('v.mp4').trim(0, 2).speed(2)",
                "3 enter",
                "video('v.mp4').trim(0.000, 4.000).speed(2)",
                1.,
                "v stops at the end of its file, 2.00 s long",
            ),
            (
                "video('v.mp4').trim(2, 3).reverse()",
                "2 enter",
                "video('v.mp4').trim(1.000, 3.000).reverse()",
                1.,
                "",
            ),
            (
                "video('v.mp4').trim(2, 3).reverse()",
                "5 enter",
                "video('v.mp4').trim(0.000, 3.000).reverse()",
                2.,
                "v stops at the start of its file, 3.00 s long",
            ),
        ] {
            let src = format!("stack(\n  {clip},\n  text('b').for(1).at(5),\n)");
            let (code, moved, said) = ran(&src, 0, keys);
            assert_eq!((code, said.as_str()), (src.replace(clip, want), note), "{clip} {keys}");
            assert_eq!(moved, [(0., by), (0., 0.)], "{clip} {keys}");
        }
    }

    // a typed length changes a loop, a clip beside a dissolve and a merged group as dragging the right edge does, a clip that
    // cannot be changed alone says why, and several selected clips show no length
    #[gpui::test]
    fn typed_lengths_follow_the_drag(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "length-drag", "stack(color('#203040').for(4))");
        for (src, pick, secs) in [
            ("stack(\n  text('a').for(1).loop(3),\n  text('b').for(1),\n)", 0, "2"),
            ("stack(\n  text('a').for(1).loop(3),\n  text('b').for(1),\n)", 1, "2"),
            ("cat(\n  text('a').for(2),\n  dissolve(1),\n  text('b').for(2),\n)", 0, "3"),
            ("cat(\n  text('a').for(2),\n  dissolve(1),\n  text('b').for(2),\n)", 0, "0.1"),
            (
                "cat(\n  video('v.mp4').trim(1, 2),\n  dissolve(0.5),\n  video('v.mp4').trim(1, 2),\n)",
                0,
                "9",
            ),
            (
                "stack(\n  stack(text('a').for(2), text('b').for(1)).merge(),\n  text('c').for(1),\n)",
                0,
                "1",
            ),
            (
                "stack(\n  stack(text('a').for(2), text('b').for(1)).merge(),\n  text('c').for(1),\n)",
                0,
                "3",
            ),
            ("stack([0, 1].map(k => text('a').for(2).at(k)))", 0, "1"),
            (
                "stack(\n  video('v.mp4').trim(0, 2).mute(),\n  sound('v.mp4').trim(0, 2),\n)",
                0,
                "1",
            ),
            ("stack(\n  video('v.mp4').for(6),\n  text('c').for(1),\n)", 0, "7"),
        ] {
            reset(&view, cx, src, &[pick]);
            let want = view.update(cx, |o, _| {
                let (was, c) = (o.lines.clone(), o.tl.clips[pick].clone());
                o.reshape(&Grab::Right, &c, secs.parse::<f64>().unwrap() - cut(&c).1);
                (std::mem::replace(&mut o.lines, was).join("\n"), std::mem::take(&mut o.note))
            });
            let keys: Vec<String> = secs.chars().map(String::from).chain(["enter".into()]).collect();
            let (code, steps, note) = typed(&view, cx, "adjust-length", &keys.join(" "));
            assert_eq!(code, want.0, "{src} {secs}");
            assert!(want.1.is_empty() || note == want.1, "{src} {secs}: {note}");
            assert_eq!(steps, (code != src) as usize, "{src} {secs}");
            assert!(code != src || !note.is_empty(), "{src} {secs}");
            assert!(view.update(cx, |o, _| o.err.is_empty()), "{src} {secs}");
        }
        let two = "stack(\n  text('a').for(1),\n  text('b').for(1),\n)";
        reset(&view, cx, two, &[0, 1]);
        assert_eq!(typed(&view, cx, "adjust-length", "9 enter"), (two.into(), 0, String::new()));
    }

    // cmd+s in any box of adjust saves the script first and then sets what was typed on what was saved, also when that same value
    // was typed over in the code; a value the box refuses still saves
    #[gpui::test]
    fn saving_from_a_box_saves(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "box-save", "stack(color('#203040').for(4))");
        let path = view.update(cx, |o, _| o.script.clone());
        let v = "stack(\n  video('v.mp4').volume(0.5).speed(2).exposure(1).rotate(10),\n)";
        let t = "stack(\n  text('hi', { size: 20 }).for(3),\n)";
        for (src, old, new, field, keys, want) in [
            (v, "volume(0.5)", "volume(0.8)", "adjust-volume-value", "2 5", "volume(0.25)"),
            (v, "speed(2)", "speed(3)", "adjust-speed-value", "4", "speed(4)"),
            (v, "exposure(1)", "exposure(2)", "adjust-exposure-value", "3", "exposure(3)"),
            (v, "rotate(10)", "rotate(20)", "adjust-rotate-value", "4 5", "rotate(45)"),
            (v, "rotate(10)", "rotate(20)", "adjust-volume-value", "z z", "volume(0.5)"),
            (t, "size: 20", "size: 30", "adjust-size-value", "5 0", "size: 50"),
        ] {
            view.update(cx, |o, _| o.dirty = false);
            reset(&view, cx, src, &[0]);
            view.update(cx, |o, _| {
                o.draft(|o| o.lines = src.replace(old, new).lines().map(String::from).collect())
            });
            cx.run_until_parked();
            let (now, ..) = typed(&view, cx, field, &format!("{keys} cmd-s"));
            let disk = fs::read_to_string(&path).unwrap();
            assert!(now.contains(want) && disk.trim_end() == now, "{field} {keys}: {now} {disk}");
            assert!(keys != "z z" || now.contains(new), "{now}");
            assert!(view.update(cx, |o, _| !o.dirty), "{field} {keys}");
        }
    }

    // a length typed for a clip whose code was typed over and not saved changes nothing and says to save. Typing elsewhere gives
    // what the same length gives once saved, for the clip its box was opened on whatever is clicked or saved meanwhile, and
    // nothing when the code changed or another project was opened; while closing asks to save, it waits for the answer
    #[gpui::test]
    fn typed_lengths_keep_unsaved_typing(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "length-typed", "stack(color('#203040').for(4))");
        let path = view.update(cx, |o, _| o.script.clone());
        let mut ran = |src: &str, (old, new): (&str, &str), saved: bool, way: &str| {
            let text = src.replacen(old, new, 1);
            view.update(cx, |o, _| o.dirty = false);
            reset(&view, cx, if saved { &text } else { src }, &[0]);
            view.update(cx, |o, _| {
                if !saved {
                    o.draft(|o| o.lines = text.lines().map(String::from).collect());
                }
                o.past = Default::default();
            });
            cx.run_until_parked();
            let spot = at(cx, "adjust-length").center();
            click(cx, spot, 1);
            cx.simulate_keystrokes("2");
            view.update_in(cx, |o, window, cx| {
                o.enact();
                if way == "early" {
                    (o.many, o.sel) = (vec![], Some(1));
                }
                o.resume(window, cx);
                match way {
                    "pick" => (o.many, o.sel) = (vec![], Some(1)),
                    "save" => o.store(),
                    "type" => o.draft(|o| o.lines.push("// more".into())),
                    "open" => o.open(path.with_file_name("other.js"), cx),
                    "ask" => o.leave(window, cx),
                    _ => {}
                }
            });
            rest(&view, cx);
            if way == "ask" {
                assert_eq!(said(&view, cx).0, text);
                cx.simulate_prompt_answer("Cancel");
                rest(&view, cx);
            }
            let (now, steps, note) = said(&view, cx);
            let sel = view.update(cx, |o, _| o.sel);
            (
                now,
                steps,
                note,
                fs::read_to_string(&path).unwrap().trim_end().to_string(),
                sel,
                text,
            )
        };
        let stack = "stack(\n  video('v.mp4').trim(0, 3).at(1),\n  text('b').for(1),\n)";
        let cat = "cat(\n  video('v.mp4').trim(0, 3),\n  text('b').for(1),\n)";
        for src in [stack, cat] {
            for typed in [
                ("trim(0, 3)", "trim(1, 4)"),
                ("trim(0, 3)", "trim(0, 1)"),
                ("'v.mp4')", "'v.mp4').speed(2)"),
            ] {
                let (now, steps, note, disk, _, text) = ran(src, typed, false, "");
                assert_eq!((now, steps, disk.as_str()), (text, 0, src), "{typed:?}");
                assert_eq!(note, "save the script first: this clip has unsaved changes", "{typed:?}");
            }
            let typed = ("'b'", "'typed'");
            let want = ran(src, typed, true, "");
            assert!(
                want.0.contains("trim(0.000, 2.000)") && want.0.contains("typed") && want.1 == 1,
                "{}",
                want.0
            );
            for way in ["", "early", "pick", "save", "ask"] {
                let got = ran(src, typed, false, way);
                assert_eq!((&got.0, got.1, &got.2, &got.3), (&want.0, 1, &want.2, &want.0), "{way}");
                assert_eq!(got.4, Some(["early", "pick"].contains(&way) as u32), "{way}");
            }
        }
        let meanwhile = "the script changed meanwhile, so the length stays as it was";
        let (now, _, note, _, _, text) = ran(stack, ("'b'", "'typed'"), false, "type");
        assert_eq!((now, note.as_str()), (text + "\n// more", meanwhile));
        let (now, _, note, ..) = ran(stack, ("'b')", "'b'"), false, "");
        assert!(
            now.contains("trim(0, 3)") && note.starts_with("nothing changed, the script would stop"),
            "{note}"
        );
        fs::write(path.with_file_name("other.js"), stack.replace("'b'", "'typed'")).unwrap();
        let (now, _, note, disk, ..) = ran(stack, ("'b'", "'typed'"), false, "open");
        assert_eq!(
            (now, note.as_str(), disk.as_str()),
            (stack.replace("'b'", "'typed'"), meanwhile, stack)
        );
    }

    // a colour code or an opacity typed in the picker is one undo step, enter applies it, escape and a wrong value keep the
    // old one, and no letter typed there reaches a shortcut or closes the picker
    #[gpui::test]
    fn colours_can_be_typed(cx: &mut TestAppContext) {
        let look = |c: &str| format!("stack(text(\"a\", {{\n  background: \"{c}\", // box\n  size: 40,\n}}).for(1))");
        let src = look("#9e3e3e88");
        let (view, cx) = open(cx, "colour-code", &src);
        for (field, keys, want) in [
            ("palette-code", "# f 8 0 enter", "#ff880088"),
            ("palette-code", "c c c enter", "#cccccc88"),
            ("palette-code", "# 0 0 F F c c enter", "#00ffcc88"),
            ("palette-code", "1 2 3 4 5 6 7 8 enter", "#12345678"),
            ("palette-code", "# 1 2 3 4 5 6 f f enter", "#123456"),
            ("palette-opacity", "0 enter", "#9e3e3e00"),
            ("palette-opacity", "1 0 0 % enter", "#9e3e3e"),
            ("palette-opacity", "2 5 0 enter", "#9e3e3e"),
        ] {
            picker(&view, cx, &src, &[0], "adjust-background");
            assert_eq!(typed(&view, cx, field, keys), (look(want), 1, String::new()), "{keys}");
            assert!(view.update(cx, |o, _| o.paint.is_some() && o.entry.is_none()), "{keys}");
            view.update(cx, |o, _| o.undo());
            assert_eq!(said(&view, cx).0, src);
        }
        for (field, keys, why) in [
            ("palette-code", "t r c f x s d v escape", ""),
            ("palette-code", "enter", ""),
            ("palette-opacity", "enter", ""),
            ("palette-opacity", "5 3 % enter", ""),
            ("palette-code", "t r c f x s d v enter", "stays #9e3e3e"),
            ("palette-code", "f f f f enter", "stays #9e3e3e"),
            ("palette-code", "backspace enter", "stays #9e3e3e"),
            ("palette-opacity", "h a l f enter", "stays 53%"),
        ] {
            picker(&view, cx, &src, &[0], "adjust-background");
            let (text, steps, note) = typed(&view, cx, field, keys);
            assert_eq!(
                (text.as_str(), steps, note.is_empty()),
                (src.as_str(), 0, why.is_empty()),
                "{keys}: {note}"
            );
            assert!(note.contains(why), "{keys}: {note}");
            view.update(cx, |o, _| {
                assert!(
                    o.paint.is_some() && o.entry.is_none() && o.adjust && !o.pen && !o.commenting && !o.full,
                    "{keys}"
                );
                assert!(o.oblong.is_none() && o.tl.clips.len() == 1, "{keys}");
            });
        }
    }

    // a colour typed for several clips keeps the opacity of each and an opacity keeps the colour of each, as one step
    #[gpui::test]
    fn typed_colours_keep_the_rest(cx: &mut TestAppContext) {
        let row = |a: &str, b: &str| format!("stack(\n  text(\"a\", {{ background: \"{a}\" }}).for(1),\n  text(\"b\"{b}).for(1),\n)");
        let src = row("#11223344", ", { background: \"#ff0000\" }");
        let (view, cx) = open(cx, "colour-several", &src);
        picker(&view, cx, &src, &[0, 1], "adjust-background");
        let want = row("#00ff0044", ", { background: \"#00ff00\" }");
        assert_eq!(typed(&view, cx, "palette-code", "0 f 0 enter"), (want, 1, String::new()));
        picker(&view, cx, &src, &[0, 1], "adjust-background");
        let want = row("#11223380", ", { background: \"#ff000080\" }");
        assert_eq!(typed(&view, cx, "palette-opacity", "5 0 enter"), (want, 1, String::new()));
        picker(&view, cx, &src, &[0, 1], "adjust-background");
        assert_eq!(
            typed(&view, cx, "palette-code", "x enter").2,
            "background needs a colour code, like #ff8800, so it stays \u{2013}"
        );
    }

    // an opacity typed for several texts gives no background to one without, and a text alone gets a black one
    #[gpui::test]
    fn opacity_adds_no_boxes(cx: &mut TestAppContext) {
        let src = "stack(\n  text(\"a\", { background: \"#ff0000\" }).for(1),\n  text(\"b\").for(1),\n)";
        let (view, cx) = open(cx, "colour-bare", src);
        picker(&view, cx, src, &[0, 1], "adjust-background");
        let want = src.replace("#ff0000", "#ff000080");
        assert_eq!(typed(&view, cx, "palette-opacity", "5 0 enter"), (want, 1, String::new()));
        picker(&view, cx, src, &[1], "adjust-background");
        let want = src.replace("\"b\"", "\"b\", { background: \"#00000080\" }");
        assert_eq!(typed(&view, cx, "palette-opacity", "5 0 enter"), (want, 1, String::new()));
    }

    // none takes the background out of every selected clip in one step and leaves the other options and comments, is only
    // offered for a background, and says why when the background comes from somewhere else
    #[gpui::test]
    fn none_takes_the_background_out(cx: &mut TestAppContext) {
        let src = "stack(\n  text(\"a\", { size: 40, /* big */ background: \"#0008\" }).for(1),\n  text(\"b\").for(1),\n  text(\"c\", { background: \"#ff0000\" }).for(1),\n)";
        let (view, cx) = open(cx, "colour-none", src);
        let none = |cx: &mut VisualTestContext| {
            let spot = at(cx, "palette-none").center();
            click(cx, spot, 1);
            rest(&view, cx);
            said(&view, cx)
        };
        picker(&view, cx, src, &[0], "adjust-color");
        assert!(cx.debug_bounds("palette-none").is_none());
        picker(&view, cx, src, &[0], "adjust-background");
        let one = src.replace("background: \"#0008\" }", "}");
        assert_eq!(none(cx), (one.clone(), 1, String::new()));
        assert_eq!(none(cx), (one, 1, String::new()));
        assert!(view.update(cx, |o, _| o.paint.is_some()));
        view.update(cx, |o, _| o.undo());
        assert_eq!(said(&view, cx).0, src);
        picker(&view, cx, src, &[0, 1, 2], "adjust-background");
        let all = src
            .replace("background: \"#0008\" }", "}")
            .replace(", { background: \"#ff0000\" }", "");
        assert_eq!(none(cx), (all, 1, String::new()));
        let look = "const look = { background: \"#ff0000\" }\nstack(\n  text(\"a\", { ...look }).for(1),\n  text(\"b\").for(1),\n)";
        for (picked, why) in [
            (vec![0], "the background of a is set somewhere else in the script, change it there"),
            (
                vec![1, 0],
                "the background of a is set somewhere else in the script, change it there \u{b7} nothing changed",
            ),
        ] {
            picker(&view, cx, look, &picked, "adjust-background");
            assert_eq!(none(cx), (look.into(), 0, why.into()));
        }
        let look = look.replace("{ ...look }", "look");
        reset(&view, cx, &look, &[0]);
        let spot = at(cx, "adjust-background-held").center();
        click(cx, spot, 1);
        assert!(said(&view, cx).2.contains("not written as a plain colour"));
    }

    // an outline picked in Adjust starts as solid black, its width shows with it and can be dragged and typed, none takes
    // the colour out and leaves the width, and the double-click puts the width back, in each way of laying a script out
    #[gpui::test]
    fn an_outline_is_picked_and_sized(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "outline", "color(\"#000\").for(1)");
        let wide = |cx: &mut VisualTestContext| view.update(cx, |o, _| o.seen(&o.subjects()).iter().any(|r| r.0 == n("outlineWidth")));
        for (src, made) in [
            (
                "stack(\n  text(\"a\", { size: 80 }).for(1),\n  text(\"b\").for(1),\n)",
                "{ size: 80 }",
            ),
            (
                "const t = text(\"a\", { size: 80 }).for(1)\nstack(cat(t), text(\"b\").for(1))",
                "{ size: 80 }",
            ),
            (
                "stack(\n  ...[0, 1].map(i => text(\"n\" + i, { size: 80 }).for(1)),\n)",
                "{ size: 80 }",
            ),
            ("stack(caption(\"a\", { size: 80 }).for(1))", "{ size: 80 }"),
        ] {
            let with = |more: &str| src.replace(made, &format!("{{ size: 80{more} }}"));
            picker(&view, cx, src, &[0], "adjust-outline");
            assert!(!wide(cx), "{src}");
            let black = with(", outline: \"#000000\"");
            assert_eq!(
                typed(&view, cx, "palette-opacity", "1 0 0 enter"),
                (black.clone(), 1, String::new())
            );
            view.update(cx, |o, cx| {
                o.paint = None;
                cx.notify();
            });
            cx.run_until_parked();
            assert_eq!(view.update(cx, |o, _| o.tl.clips[0].outline_width), 5.);
            drag(&view, cx, "adjust-outlineWidth", &[0.3, 0.1]);
            assert_eq!(
                (said(&view, cx).0, said(&view, cx).1),
                (with(", outline: \"#000000\", outlineWidth: 10"), 2)
            );
            let last = typed(&view, cx, "adjust-outlineWidth-value", "1 2 p x enter").0;
            assert_eq!(last, with(", outline: \"#000000\", outlineWidth: 12"));
            let note = typed(&view, cx, "adjust-outlineWidth-value", "x enter").2;
            assert_eq!(note, "outline width needs a number, so it stays 12");
            let spot = at(cx, "adjust-outline").origin + point(px(10.), px(12.));
            click(cx, spot, 1);
            let spot = at(cx, "palette-none").center();
            click(cx, spot, 1);
            rest(&view, cx);
            assert_eq!(said(&view, cx).0, with(", outlineWidth: 12"));
            assert!(!wide(cx) && view.update(cx, |o, _| o.tl.clips[0].outline.is_empty()));
            view.update(cx, |o, _| (o.paint = None, o.undo()));
            rest(&view, cx);
            let track = at(cx, "adjust-outlineWidth").center();
            click(cx, track, 2);
            rest(&view, cx);
            assert_eq!(said(&view, cx).0, black);
        }
    }

    // opening another project while a colour is typed drops what was typed
    #[gpui::test]
    fn another_project_drops_a_typed_colour(cx: &mut TestAppContext) {
        let src = "stack(\n  text(\"a\").for(1),\n)";
        let (view, cx) = open(cx, "colour-switch", src);
        let path = view.update(cx, |o, _| o.script.with_file_name("second.js"));
        fs::write(&path, src).unwrap();
        picker(&view, cx, src, &[0], "adjust-color");
        typed(&view, cx, "palette-code", "f 0 0");
        view.update(cx, |o, cx| o.open(path.clone(), cx));
        rest(&view, cx);
        assert!(view.update(cx, |o, _| o.entry.is_none() && o.paint.is_none()));
        cx.simulate_keystrokes("enter");
        rest(&view, cx);
        assert_eq!(
            (said(&view, cx).0.as_str(), fs::read_to_string(&path).unwrap().as_str()),
            (src, src)
        );
    }

    // a path has a fill and no size or corners, also an open line, whose colour it is, and beside a rectangle they share it
    #[gpui::test]
    fn paths_take_a_fill(cx: &mut TestAppContext) {
        let shape = |look: &str| {
            format!(
                "const shape = path([\n  [0.2, 0.2], [0.8, 0.2], [0.5, 0.8],\n]{look})\nstack(\n  shape.for(1),\n  rect(20, 30).for(1),\n)"
            )
        };
        let (view, cx) = open(cx, "path-fill", &shape(""));
        for (was, now) in [
            ("", ", { color: \"#ff0000\" }"),
            (", { color: \"#00ff00\" }", ", { color: \"#ff0000\" }"),
            (", { curve: true, width: 4 }", ", { curve: true, width: 4, color: \"#ff0000\" }"),
            (", { width: 4, closed: true }", ", { width: 4, closed: true, color: \"#ff0000\" }"),
        ] {
            picker(&view, cx, &shape(was), &[0], "adjust-fill");
            view.update(cx, |o, _| {
                let rows: Vec<_> = o.seen(&o.subjects()).iter().map(|r| ROWS[r.0].key()).take(2).collect();
                assert_eq!(rows, ["fill", "x"], "{was}");
            });
            assert_eq!(typed(&view, cx, "palette-code", "f 0 0 enter"), (shape(now), 1, String::new()));
        }
        picker(&view, cx, &shape(""), &[0, 1], "adjust-fill");
        let both = shape(", { color: \"#ff0000\" }").replace("rect(20, 30)", "rect(20, 30, { color: \"#ff0000\" })");
        assert_eq!(typed(&view, cx, "palette-code", "f 0 0 enter"), (both, 1, String::new()));
    }

    fn quick(cx: &mut VisualTestContext, field: &'static str, keys: &str) {
        let spot = at(cx, field).center();
        click(cx, spot, 1);
        if !keys.is_empty() {
            cx.simulate_keystrokes(keys);
        }
    }

    fn white(cx: &mut VisualTestContext) {
        let spot = at(cx, "palette").origin + point(px(54.), px(190.));
        click(cx, spot, 1);
    }

    // quick changes to a colour all land, each on what the one before made, before the script is read again
    #[gpui::test]
    fn quick_colours_all_land(cx: &mut TestAppContext) {
        let look = |c: &str| format!("stack(\n  text(\"a\"{c}).for(1),\n)");
        let ink = |c: &str| look(&format!(", {{ background: \"{c}\" }}"));
        let src = ink("#9e3e3e88");
        let (view, cx) = open(cx, "colour-quick", &src);
        let drag = |cx: &mut VisualTestContext| {
            let from = at(cx, "palette").origin + point(px(13.), px(13.));
            cx.simulate_mouse_down(from + point(px(20.), px(20.)), MouseButton::Left, Modifiers::default());
            cx.simulate_mouse_move(from + point(px(234.), px(0.)), MouseButton::Left, Modifiers::default());
            cx.simulate_mouse_up(from + point(px(234.), px(0.)), MouseButton::Left, Modifiers::default());
        };
        type Step<'a> = &'a dyn Fn(&mut VisualTestContext);
        let code = |keys: &'static str| move |cx: &mut VisualTestContext| quick(cx, "palette-code", keys);
        let strength = |keys: &'static str| move |cx: &mut VisualTestContext| quick(cx, "palette-opacity", keys);
        let none = |cx: &mut VisualTestContext| quick(cx, "palette-none", "");
        let undo = |cx: &mut VisualTestContext| view.update(cx, |o, _| o.undo());
        let brush = |cx: &mut VisualTestContext| {
            let spot = at(cx, "palette").origin + point(px(247.), px(13.));
            view.update(cx, |o, _| {
                o.dip();
                o.turning = Some(crate::knob::Turn::Shade);
                o.brush(spot);
                o.release();
            });
        };
        let redo = |cx: &mut VisualTestContext| view.update(cx, |o, _| o.redo());
        let speck = |cx: &mut VisualTestContext| view.update(cx, |o, _| o.speck(0xffffff));
        let cases: [(&str, &[Step], String, usize); 18] = [
            (
                "two codes, opacity",
                &[&code("f 0 0 enter"), &code("0 f 0 enter"), &strength("1 0 enter")],
                ink("#00ff001a"),
                3,
            ),
            ("opacity left open, swatch", &[&strength("2 0"), &white], ink("#ffffff33"), 2),
            ("opacity left open, drag", &[&strength("2 0"), &drag], ink("#ff000033"), 2),
            ("green, drag", &[&code("0 0 3 3 0 0 2 0 enter"), &drag], ink("#00ff0020"), 2),
            (
                "eight digits, old opacity",
                &[&code("1 2 3 4 5 6 7 8 enter"), &strength("5 3 enter")],
                ink("#12345687"),
                2,
            ),
            (
                "eight digits, opacity untouched",
                &[&code("1 2 3 4 5 6 7 8 enter"), &strength("enter")],
                ink("#12345678"),
                1,
            ),
            ("code left open, none", &[&code("f 0 0"), &none], look(""), 2),
            ("swatch, opacity", &[&speck, &strength("2 0 enter")], ink("#ffffff33"), 2),
            ("none, opacity", &[&none, &strength("5 0 enter")], ink("#00000080"), 2),
            ("none, code", &[&none, &code("f 0 0 enter")], ink("#ff000088"), 2),
            ("none, swatch", &[&none, &white], ink("#ffffff88"), 2),
            ("drag, opacity", &[&brush, &strength("2 0 enter")], ink("#ff000033"), 2),
            ("drag, swatch", &[&brush, &speck], ink("#ffffff88"), 2),
            (
                "two codes, redo",
                &[&code("f 0 0 enter"), &code("0 f 0 enter"), &redo],
                ink("#00ff0088"),
                2,
            ),
            ("code, undo", &[&code("f 0 0 enter"), &undo], src.clone(), 0),
            (
                "two codes, undo",
                &[&code("f 0 0 enter"), &code("0 f 0 enter"), &undo],
                ink("#ff000088"),
                1,
            ),
            (
                "opacity, undo, the same again",
                &[&strength("2 0 enter"), &undo, &strength("2 0 enter")],
                ink("#9e3e3e33"),
                1,
            ),
            (
                "two codes, escape",
                &[&code("f 0 0 enter"), &code("0 f 0 enter"), &strength("9 escape")],
                ink("#00ff0088"),
                2,
            ),
        ];
        for (name, steps, want, past) in cases {
            picker(&view, cx, &src, &[0], "adjust-background");
            for (n, step) in steps.iter().enumerate() {
                assert!(n != 1 || view.update(cx, |o, _| o.waits() || o.entry.is_some()), "{name}");
                step(cx);
            }
            rest(&view, cx);
            assert_eq!(said(&view, cx), (want, past, String::new()), "{name}");
        }
    }

    // a colour still waiting when a drag in the picker starts keeps its own undo step, with the drag as one step on top, and
    // escape goes back to that colour
    #[gpui::test]
    fn drags_leave_a_waiting_colour_alone(cx: &mut TestAppContext) {
        let ink = |c: &str| format!("stack(\n  text(\"a\", {{ background: \"{c}\" }}).for(1),\n)");
        let (src, red, blue) = (ink("#9e3e3e88"), ink("#ff000088"), ink("#30609088"));
        let (view, cx) = open(cx, "colour-drag", &src);
        for (moves, escape) in [(true, false), (true, true), (false, true)] {
            picker(&view, cx, &src, &[0], "adjust-background");
            quick(cx, "palette-code", "f 0 0 enter");
            quick(cx, "palette-code", "3 0 6 0 9 0 enter");
            let from = at(cx, "palette").origin + point(px(33.), px(33.));
            view.update(cx, |o, _| assert_eq!((o.later.len(), o.lines.join("\n")), (1, red.clone())));
            cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
            for by in [10., 20., 30.].into_iter().filter(|_| moves) {
                rest(&view, cx);
                cx.simulate_mouse_move(from + point(px(by), px(0.)), MouseButton::Left, Modifiers::default());
            }
            assert!(!moves || ![&red, &blue].contains(&&said(&view, cx).0));
            if escape {
                cx.simulate_keystrokes("escape");
            }
            cx.simulate_mouse_up(from, MouseButton::Left, Modifiers::default());
            rest(&view, cx);
            let (text, steps, _) = said(&view, cx);
            assert_eq!((text == blue, steps), (escape, 3 - escape as usize), "{moves} {text}");
            for want in [&blue, &red, &src].into_iter().skip(escape as usize) {
                view.update(cx, |o, _| o.undo());
                rest(&view, cx);
                assert_eq!(said(&view, cx).0, *want, "{moves} {escape}");
            }
        }
    }

    // a colour refused because the script has an error does not stay on screen, typed, dragged or taken out
    #[gpui::test]
    fn refused_colours_are_not_shown(cx: &mut TestAppContext) {
        let src = "stack(\n  text(\"a\", { background: \"#9e3e3e88\" }).for(1),\n)";
        let (view, cx) = open(cx, "colour-refused", src);
        picker(&view, cx, src, &[0], "adjust-background");
        view.update(cx, |o, _| {
            o.lines.push("nothing(".into());
            o.store();
        });
        rest(&view, cx);
        let broken = said(&view, cx).0;
        let shown = |cx: &mut VisualTestContext| {
            cx.run_until_parked();
            view.update(cx, |o, _| {
                o.seen(&o.subjects());
                assert!(!o.err.is_empty() && o.note == o.err, "{} / {}", o.note, o.err);
                o.inks(o.paint.as_ref().unwrap())
            })
        };
        let real = vec![0x9e3e3e88_u32 as f64];
        quick(cx, "palette-code", "f 0 0 enter");
        assert_eq!(shown(cx), real, "typed");
        quick(cx, "palette-none", "");
        assert_eq!(shown(cx), real, "none");
        let from = at(cx, "palette").origin + point(px(33.), px(33.));
        cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_move(from + point(px(60.), px(0.)), MouseButton::Left, Modifiers::default());
        assert_eq!(shown(cx), real, "dragging");
        cx.simulate_mouse_up(from, MouseButton::Left, Modifiers::default());
        assert_eq!(shown(cx), real, "dragged");
        assert_eq!(said(&view, cx).0, broken);
    }

    // a field of the picker offers what was just typed, and enter without typing does nothing, also with no background
    #[gpui::test]
    fn picker_fields_are_current(cx: &mut TestAppContext) {
        let src = "stack(\n  text(\"a\").for(1),\n)";
        let (view, cx) = open(cx, "colour-current", src);
        picker(&view, cx, src, &[0], "adjust-background");
        for field in ["palette-code", "palette-opacity"] {
            quick(cx, field, "enter");
            rest(&view, cx);
            assert_eq!(said(&view, cx), (src.into(), 0, String::new()), "{field}");
        }
        let offered = |cx: &mut VisualTestContext, field: &'static str| {
            quick(cx, field, "");
            view.update(cx, |o, _| {
                assert!(o.waits());
                o.entry.take().map(|e| (e.text, e.was)).unwrap()
            })
        };
        for checks in [0, 1] {
            picker(&view, cx, src, &[0], "adjust-background");
            view.update(cx, |o, _| o.checks = checks);
            quick(cx, "palette-code", "1 2 3 4 5 6 7 8 enter");
            assert_eq!(offered(cx, "palette-opacity"), ("47".into(), "47%".into()), "{checks}");
            view.update(cx, |o, _| o.checks = 0);
            rest(&view, cx);
        }
        quick(cx, "palette-none", "");
        assert_eq!(offered(cx, "palette-code"), (String::new(), "none".into()));
    }

    // a swatch and a drag on several clips keep the opacity of each, as a typed code does
    #[gpui::test]
    fn picked_colours_keep_each_opacity(cx: &mut TestAppContext) {
        let row = |a: &str, b: &str| {
            format!("stack(\n  text(\"a\", {{ background: \"{a}\" }}).for(1),\n  text(\"b\", {{ background: \"{b}\" }}).for(1),\n)")
        };
        let src = row("#11223344", "#33221180");
        let (view, cx) = open(cx, "colour-each", &src);
        picker(&view, cx, &src, &[0, 1], "adjust-background");
        white(cx);
        rest(&view, cx);
        assert_eq!(said(&view, cx), (row("#ffffff44", "#ffffff80"), 1, String::new()));
        picker(&view, cx, &src, &[0, 1], "adjust-background");
        let from = at(cx, "palette").origin + point(px(13.), px(13.));
        cx.simulate_mouse_down(from + point(px(20.), px(20.)), MouseButton::Left, Modifiers::default());
        for to in [point(px(90.), px(60.)), point(px(0.), px(132.))] {
            cx.simulate_mouse_move(from + to, MouseButton::Left, Modifiers::default());
            settle(&view, cx);
        }
        cx.simulate_mouse_up(from + point(px(0.), px(132.)), MouseButton::Left, Modifiers::default());
        rest(&view, cx);
        assert_eq!(said(&view, cx), (row("#00000044", "#00000080"), 1, String::new()));
    }

    // a swatch clicked right after a split colours the half that ends up selected, and one after a copy was added its clip
    #[gpui::test]
    fn swatches_follow_a_new_clip(cx: &mut TestAppContext) {
        let src = "stack(\n  text(\"a\").for(2),\n  text(\"b\").for(2),\n)";
        let (view, cx) = open(cx, "colour-follow", src);
        for split in [true, false] {
            picker(&view, cx, src, &[0], "adjust-background");
            view.update(cx, |o, _| {
                o.seek(1.);
                if split { o.split() } else { o.twin() }
            });
            white(cx);
            rest(&view, cx);
            let (text, _, note) = said(&view, cx);
            assert_eq!((text.matches("#ffffff88").count(), note.as_str()), (1, ""), "{split}: {text}");
            view.update(cx, |o, _| {
                assert_eq!(o.focused().unwrap().background, "#ffffff88", "{split}: {text}")
            });
        }
    }

    // the swatch opens the colour picker under it, a drag in the picker and a click on a saved colour are one undo step
    // each and colour every selected title, opening it changes nothing, and Escape closes it before the tab
    #[gpui::test]
    fn swatches_open_the_picker(cx: &mut TestAppContext) {
        let src = "stack(\n  text(\"a\").for(1),\n  text(\"b\", { color: \"#00ff00\" }).for(1),\n)";
        let (view, cx) = open(cx, "picker", src);
        reset(&view, cx, src, &[0, 1]);
        let spot = at(cx, "adjust-color").origin + point(px(10.), px(12.));
        click(cx, spot, 1);
        cx.run_until_parked();
        let board = at(cx, "palette");
        assert!(board.top() > spot.y && (f32::from(board.left()) - f32::from(spot.x) + 10.).abs() < 1.);
        assert_eq!((said(&view, cx).0, said(&view, cx).1), (src.into(), 0));
        let from = board.origin + point(px(13.), px(13.));
        let inks = |cx: &mut VisualTestContext| looks(&view, cx).into_iter().map(|l| l.1).collect::<Vec<_>>();
        let pull = |cx: &mut VisualTestContext| {
            cx.simulate_mouse_down(from + point(px(20.), px(20.)), MouseButton::Left, Modifiers::default());
            for to in [point(px(90.), px(60.)), point(px(234.), px(0.))] {
                cx.simulate_mouse_move(from + to, MouseButton::Left, Modifiers::default());
                settle(&view, cx);
            }
            assert_eq!(said(&view, cx).0.matches("#00ff00").count(), 2);
            cx.simulate_mouse_up(from + point(px(234.), px(0.)), MouseButton::Left, Modifiers::default());
            rest(&view, cx);
        };
        pull(cx);
        assert_eq!((inks(cx), said(&view, cx).1), (vec!["#00ff00".into(); 2], 1));
        view.update(cx, |o, _| o.seek(0.9));
        let black = point(px(41.), px(177.));
        click(cx, from + black, 1);
        rest(&view, cx);
        assert_eq!((inks(cx), said(&view, cx).1), (vec!["#000000".into(); 2], 2));
        cx.simulate_mouse_down(from + point(px(234.), px(0.)), MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_up(from + point(px(234.), px(0.)), MouseButton::Left, Modifiers::default());
        click(cx, from + black, 1);
        rest(&view, cx);
        assert_eq!(inks(cx), vec!["#000000"; 2]);
        cx.simulate_keystrokes("escape");
        assert!(view.update(cx, |o, _| o.paint.is_none() && o.adjust));
        view.update(cx, |o, _| (0..4).for_each(|_| o.undo()));
        rest(&view, cx);
        assert_eq!(said(&view, cx).0, src);
        reset(&view, cx, src, &[0]);
        let spot = at(cx, "adjust-background").origin + point(px(10.), px(12.));
        click(cx, spot, 1);
        cx.run_until_parked();
        let white = at(cx, "palette").origin + point(px(54.), px(190.));
        click(cx, white, 1);
        rest(&view, cx);
        assert!(
            said(&view, cx).0.contains("text(\"a\", { background: \"#ffffff88\" })"),
            "{}",
            said(&view, cx).0
        );
    }

    // the font list opens on the font in use, narrows as a name is typed, and a click or Enter sets the font of every
    // selected title in one undo step
    #[gpui::test]
    fn fonts_are_picked_from_a_list(cx: &mut TestAppContext) {
        let src = "stack(\n  text(\"a\", { font: \"Menlo\" }).for(1),\n  text(\"b\").for(1),\n)";
        let (view, cx) = open(cx, "font-list", src);
        reset(&view, cx, src, &[0]);
        let fonts = |cx: &mut VisualTestContext| looks(&view, cx).into_iter().map(|l| l.3).collect::<Vec<_>>();
        let press = |cx: &mut VisualTestContext, name: &'static str| {
            let spot = at(cx, name).center();
            click(cx, spot, 1);
            cx.run_until_parked();
        };
        press(cx, "adjust-font");
        let on = view.update(cx, |o, _| o.shelf()[o.sift.1 as usize].clone());
        assert_eq!(
            (on.as_str(), at(cx, "faces").size.width),
            ("Menlo", at(cx, "adjust-font").size.width)
        );
        cx.simulate_keystrokes("m e n l o");
        cx.run_until_parked();
        assert_eq!(at(cx, "face-0").size.width, at(cx, "faces").size.width - px(14.));
        view.update(cx, |o, _| o.reface(o.holding(), "My \"best\" font".into()));
        assert!(said(&view, cx).0 == src && said(&view, cx).2.contains("quote mark"));
        cx.simulate_keystrokes("escape");
        assert!(view.update(cx, |o, _| o.menu.is_empty() && o.adjust));
        reset(&view, cx, src, &[0, 1]);
        press(cx, "adjust-font");
        cx.simulate_keystrokes("g e o r g i a enter");
        rest(&view, cx);
        assert_eq!(
            (fonts(cx), said(&view, cx).1),
            (vec!["Georgia".into(); 2], 1),
            "{}",
            said(&view, cx).2
        );
        press(cx, "adjust-font");
        cx.simulate_keystrokes("m e n l o");
        cx.run_until_parked();
        let first = at(cx, "faces").origin + point(px(60.), px(59.));
        click(cx, first, 1);
        rest(&view, cx);
        assert_eq!((fonts(cx), said(&view, cx).1), (vec!["Menlo".into(); 2], 2));
        assert!(view.update(cx, |o, _| o.menu.is_empty()));
    }

    // the fill, width, height and corners of a rectangle change where it is written, in each way of laying a script out,
    // and what is not a plain number there is left alone
    #[gpui::test]
    fn rectangles_change_shape(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "shape", "color(\"#000\").for(1)");
        let head = "settings({ size: [1920, 1080] })\nconst w = 50, width = 50, height = 50\n";
        for (code, z, key, want, new) in [
            (
                "stack(rect(9, 8).for(1), rect(40, 30).for(1))",
                1,
                "width",
                50.,
                "stack(rect(9, 8).for(1), rect(50, 30).for(1))",
            ),
            (
                "stack(\n  rect(9, 8).for(1),\n)",
                0,
                "height",
                50.,
                "stack(\n  rect(9, 50).for(1),\n)",
            ),
            (
                "stack(\n  rect(9, 8).for(1),\n)",
                0,
                "radius",
                3.,
                "stack(\n  rect(9, 8, { radius: 3 }).for(1),\n)",
            ),
            (
                "const r = rect(9, 8, { radius: 2 })\nstack(cat(r.for(1)))",
                0,
                "fill",
                0xffcc00ff_u32 as f64,
                "const r = rect(9, 8, { radius: 2, color: \"#ffcc00\" })\nstack(cat(r.for(1)))",
            ),
            ("stack(rect(w, 8).for(1))", 0, "height", 20., "stack(rect(w, 20).for(1))"),
            ("stack(rect(w, 8).for(1))", 0, "width", 20., ""),
            ("stack(rect(9, 8, { radius: w / 2 }).for(1))", 0, "radius", 20., ""),
        ] {
            let src = format!("{head}{code}");
            reset(&view, cx, &src, &[z]);
            view.update(cx, |o, _| {
                let rows: Vec<_> = o.seen(&o.subjects()).iter().map(|r| ROWS[r.0].key()).take(5).collect();
                assert_eq!(rows, ["fill", "width", "height", "radius", "x"]);
                o.dictate(o.holding(), vec![(n(key), Some(want))]);
            });
            rest(&view, cx);
            let (text, steps, note) = said(&view, cx);
            match new {
                "" => assert!(text == src && steps == 0 && note.contains("plain number"), "{note}"),
                new => assert_eq!((text, steps, note), (format!("{head}{new}"), 1, String::new())),
            }
            let text = said(&view, cx).0;
            for key in ["width", "height"] {
                view.update(cx, |o, _| o.dictate(o.holding(), vec![(n(key), None)]));
                assert_eq!(said(&view, cx).0, text);
            }
        }
        let src = format!("{head}stack(\n  rect(400, 120).for(1),\n)");
        for (track, part, new) in [
            ("adjust-width", 0.25, "rect(880, 120)"),
            ("adjust-height", 0.25, "rect(400, 390)"),
            ("adjust-radius", 0.25, "rect(400, 120, { radius: 15 })"),
        ] {
            reset(&view, cx, &src, &[0]);
            drag(&view, cx, track, &[0.1, part]);
            assert_eq!(
                (said(&view, cx).0.contains(new), said(&view, cx).1),
                (true, 1),
                "{}",
                said(&view, cx).0
            );
        }
    }

    // a comment in the options of a clip, or in the call that places it, stays as it is when a value beside it changes, and a
    // variable after it is still shown greyed
    #[gpui::test]
    fn comments_stay(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "comments", "color(\"#000\").for(1)");
        let red = Some(0xff0000ff_u32 as f64);
        for (src, key, want, new) in [
            (
                "stack(text(\"a\", {\n  size: 40, // big\n}).for(2))",
                "color",
                red,
                "stack(text(\"a\", {\n  size: 40, color: \"#ff0000\" // big\n}).for(2))",
            ),
            (
                "stack(rect(20, 30, { color: \"#fff\", // white, plain,\n  radius: 4 }).for(1))",
                "radius",
                None,
                "stack(rect(20, 30, { color: \"#fff\", // white, plain,\n  }).for(1))",
            ),
            (
                "stack(rect(20, 30).for(1).pos(0.1, 0.2 // why\n))",
                "x",
                Some(0.5),
                "stack(rect(20, 30).for(1).pos(0.5, 0.2 // why\n))",
            ),
            (
                "stack(rect(20, 30).for(1).pos(0.1, // left\n  0.2 // top\n))",
                "y",
                None,
                "stack(rect(20, 30).for(1).pos(0.1, // left\n  null // top\n))",
            ),
            (
                "stack(rect(20, 30).for(1).pos(0.1 // left\n))",
                "y",
                Some(0.5),
                "stack(rect(20, 30).for(1).pos(0.1, 0.5 // left\n))",
            ),
            (
                "stack(rect(20, 30).for(1).rotate(10 // turn\n))",
                "rotate",
                Some(20.),
                "stack(rect(20, 30).for(1).rotate(20 // turn\n))",
            ),
        ] {
            reset(&view, cx, src, &[0]);
            view.update(cx, |o, _| o.dictate(o.holding(), vec![(n(key), want)]));
            rest(&view, cx);
            assert_eq!(said(&view, cx), (new.into(), 1, String::new()));
            assert!(view.update(cx, |o, _| o.err.is_empty() && o.tl.clips.len() == 1), "{new}");
        }
        let src = "const BRAND = \"#ff0000\"\nstack(text(\"a\", {\n  size: 40, // big\n  color: BRAND,\n}).for(2))";
        reset(&view, cx, src, &[0]);
        assert!(cx.debug_bounds("adjust-color-held").is_some());
        view.update(cx, |o, _| o.dictate(o.holding(), vec![(n("color"), Some(255.))]));
        assert_eq!((said(&view, cx).0.as_str(), said(&view, cx).1), (src, 0));
    }

    // an option that a later part of the options sets again is greyed with the reason, and one above unsaved lines says so
    #[gpui::test]
    fn overruled_options_are_greyed(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "overruled", "color(\"#000\").for(1)");
        let look = "const st = { size: 60, color: \"#ff0000\", font: \"Georgia\" }\n";
        let own = "size: 40, color: \"#00ff00\", font: \"Menlo\"";
        let reasons = |cx: &mut VisualTestContext| {
            view.update(cx, |o, _| {
                let rows = o.seen(&o.subjects());
                ["size", "color", "font"].map(|k| rows.iter().find(|r| r.0 == n(k)).unwrap().1[0].clone().err().unwrap_or_default())
            })
        };
        reset(&view, cx, &format!("{look}stack(text(\"a\", {{ ...st, {own} }}).for(1))"), &[0]);
        assert_eq!(reasons(cx), [""; 3]);
        let src = format!("{look}stack(text(\"a\", {{ {own}, ...st }}).for(1))");
        reset(&view, cx, &src, &[0]);
        assert!(
            reasons(cx).iter().all(|why| why.contains("set somewhere else")),
            "{:?}",
            reasons(cx)
        );
        view.update(cx, |o, _| o.dictate(o.holding(), vec![(n("size"), Some(50.))]));
        assert_eq!((said(&view, cx).0, said(&view, cx).1), (src, 0));
        reset(&view, cx, "stack(\n  text(\"a\").for(1),\n)", &[0]);
        view.update(cx, |o, _| {
            o.lines.insert(0, "// new".into());
            o.dirty = true;
        });
        assert!(reasons(cx).iter().all(|why| why.contains("unsaved")), "{:?}", reasons(cx));
    }

    // opening another project closes the font list and the colour picker, so what is typed next is not written into it
    #[gpui::test]
    fn another_project_closes_the_lists(cx: &mut TestAppContext) {
        let src = "stack(\n  text(\"a\").for(1),\n)";
        let (view, cx) = open(cx, "first", src);
        let path = view.update(cx, |o, _| o.script.with_file_name("second.js"));
        fs::write(&path, src).unwrap();
        for name in ["adjust-font", "adjust-color"] {
            reset(&view, cx, src, &[0]);
            let spot = at(cx, name).origin + point(px(10.), px(12.));
            click(cx, spot, 1);
            assert!(view.update(cx, |o, _| o.menu == "face" || o.paint.is_some()));
            view.update(cx, |o, cx| o.open(path.clone(), cx));
            rest(&view, cx);
            assert!(view.update(cx, |o, _| o.menu.is_empty() && o.paint.is_none() && o.wiped.is_none()));
            view.update(cx, |o, cx| {
                o.open(o.script.with_file_name("edit.js"), cx);
                o.adjust = true;
            });
            rest(&view, cx);
        }
        assert_eq!(fs::read_to_string(&path).unwrap(), src);
    }

    // escape while a colour is dragged takes the drag back and leaves the picker open, and it closes the picker before it
    // puts down the rectangle tool
    #[gpui::test]
    fn escape_takes_a_colour_back(cx: &mut TestAppContext) {
        let src = "stack(\n  text(\"a\").for(1),\n)";
        let (view, cx) = open(cx, "colour-back", src);
        reset(&view, cx, src, &[0]);
        let spot = at(cx, "adjust-color").origin + point(px(10.), px(12.));
        click(cx, spot, 1);
        cx.run_until_parked();
        let from = at(cx, "palette").origin + point(px(43.), px(43.));
        cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_move(from + point(px(90.), px(60.)), MouseButton::Left, Modifiers::default());
        assert_ne!(said(&view, cx).0, src);
        cx.simulate_keystrokes("escape");
        assert_eq!((said(&view, cx).0.as_str(), said(&view, cx).1), (src, 0));
        cx.simulate_mouse_move(from + point(px(20.), px(20.)), MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_up(from, MouseButton::Left, Modifiers::default());
        rest(&view, cx);
        assert_eq!((said(&view, cx).0.as_str(), said(&view, cx).1), (src, 0));
        view.update(cx, |o, _| {
            assert!(o.paint.is_some());
            o.oblong();
        });
        cx.simulate_keystrokes("escape");
        assert!(view.update(cx, |o, _| o.paint.is_none() && o.oblong.is_some() && o.adjust));
        cx.simulate_keystrokes("escape");
        assert!(view.update(cx, |o, _| o.oblong.is_none() && o.adjust));
    }

    // a position is the top left corner as a share of the frame, also where the script has none, and moving a clip one way
    // keeps the other way as it was, whether that is written at the clip, where it is made or nowhere
    #[gpui::test]
    fn positions_keep_the_other_way(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "positions", "color(\"#000\").for(1)");
        let frame = "settings({ size: [128, 72] })\n";
        for (code, z, shows, call, want, new) in [
            (
                "stack(video(\"v.mp4\"))",
                0,
                [0., 0.],
                "x",
                0.25,
                "stack(video(\"v.mp4\").pos(0.25))",
            ),
            (
                "stack(video(\"v.mp4\"))",
                0,
                [0., 0.],
                "y",
                0.25,
                "stack(video(\"v.mp4\").pos(null, 0.25))",
            ),
            (
                "stack(rect(64, 18).for(1).pos(0.1, 0.2))",
                0,
                [0.1, 0.2],
                "x",
                0.5,
                "stack(rect(64, 18).for(1).pos(0.5, 0.2))",
            ),
            (
                "stack(rect(64, 18).for(1).pos(0.1))",
                0,
                [0.1, 0.375],
                "y",
                0.5,
                "stack(rect(64, 18).for(1).pos(0.1, 0.5))",
            ),
            (
                "stack(rect(64, 18).for(1).pos(0.1, keys([0, 0], [1, 1])))",
                0,
                [0.1, -1.],
                "x",
                0.5,
                "stack(rect(64, 18).for(1).pos(0.5, keys([0, 0], [1, 1])))",
            ),
            (
                "stack(caption(\"a\").for(1))",
                0,
                [-1., 0.84],
                "x",
                0.5,
                "stack(caption(\"a\").for(1).pos(0.5, 0.84))",
            ),
            (
                "const r = rect(64, 18).for(1).pos(0.1, 0.2)\nstack(\n  r,\n  r.at(1),\n)",
                1,
                [0.1, 0.2],
                "y",
                0.5,
                "const r = rect(64, 18).for(1).pos(0.1, 0.2)\nstack(\n  r,\n  r.at(1).pos(0.1, 0.5),\n)",
            ),
        ] {
            let src = format!("{frame}{code}");
            reset(&view, cx, &src, &[z]);
            let seen = |cx: &mut VisualTestContext| {
                view.update(cx, |o, _| {
                    let rows = o.seen(&o.subjects());
                    ["x", "y"].map(|k| rows.iter().find(|r| r.0 == n(k)).unwrap().1[0].clone().unwrap_or(-1.))
                })
            };
            let now = seen(cx);
            assert!(shows.iter().zip(now).all(|(a, b)| *a == -1. || *a == b), "{code}: {now:?}");
            view.update(cx, |o, _| o.dictate(o.holding(), vec![(n(call), Some(want))]));
            rest(&view, cx);
            assert_eq!(said(&view, cx), (format!("{frame}{new}"), 1, String::new()));
            assert_eq!(seen(cx)[(call == "y") as usize], want, "{code}");
        }
        for (code, key, new) in [
            ("caption(\"a\").for(1).pos(0.3, 0.5)", "y", "caption(\"a\").for(1).pos(0.3, 0.84)"),
            ("caption(\"a\").for(1).pos(null, 0.5)", "y", "caption(\"a\").for(1)"),
            ("caption(\"a\").for(1).pos(0.3, 0.84)", "x", "caption(\"a\").for(1)"),
            ("text(\"a\").for(1).pos(0.3, 0.5)", "y", "text(\"a\").for(1).pos(0.3)"),
        ] {
            reset(&view, cx, &format!("stack({code})"), &[0]);
            view.update(cx, |o, _| o.dictate(o.holding(), vec![(n(key), None)]));
            rest(&view, cx);
            assert_eq!(said(&view, cx), (format!("stack({new})"), 1, String::new()));
        }
    }

    // a value with keys shows how many it has and a button that opens the clip in Motion, and Adjust never writes over it,
    // also when only one of several selected clips has keys
    #[gpui::test]
    fn keys_are_left_to_motion(cx: &mut TestAppContext) {
        let src = "settings({ size: [128, 72] })\nconst v = video(\"v.mp4\").scale(keys([0, 1], [2, 1.2]))\nstack(\n  v,\n  text(\"a\").for(1),\n)";
        let (view, cx) = open(cx, "with-keys", src);
        reset(&view, cx, src, &[0]);
        let keys = |cx: &mut VisualTestContext| {
            view.update(cx, |o, _| {
                let rows = o.seen(&o.subjects());
                rows.iter().filter(|r| r.2 > 0).map(|r| (ROWS[r.0].key(), r.2)).collect::<Vec<_>>()
            })
        };
        assert_eq!(keys(cx), [("grow", 2)]);
        assert!(cx.debug_bounds("adjust-grow-held").is_none() && cx.debug_bounds("adjust-grow").is_none());
        for picked in [vec![0], vec![0, 1]] {
            reset(&view, cx, src, &picked);
            view.update(cx, |o, _| o.dictate(o.holding(), vec![(n("grow"), Some(2.))]));
            let (text, steps, note) = said(&view, cx);
            assert!(text == src && steps == 0 && note.contains("plain number"), "{note}");
        }
        assert!(keys(cx).is_empty());
        reset(&view, cx, src, &[0]);
        let spot = at(cx, "adjust-motion").center();
        click(cx, spot, 1);
        rest(&view, cx);
        assert_eq!(
            view.update(cx, |o, _| (o.motion, o.sel, o.adjust, o.open.contains(&0))),
            (true, Some(0), true, true)
        );
        assert_eq!((said(&view, cx).0.as_str(), said(&view, cx).1), (src, 0));
    }

    // opacity is typed in percent, and a group that is half seen through lets the clips in it show no more than half
    #[gpui::test]
    fn opacity_counts_in_percent(cx: &mut TestAppContext) {
        let src = "settings({ size: [128, 72] })\nstack(\n  video(\"v.mp4\"),\n).opacity(0.5)";
        let (view, cx) = open(cx, "opacity", src);
        let mut act = |keys: &str| {
            reset(&view, cx, src, &[0]);
            let value = at(cx, "adjust-opacity-value").center();
            click(cx, value, 1);
            cx.simulate_keystrokes(keys);
            rest(&view, cx);
            said(&view, cx)
        };
        assert!(act("2 5 % enter").0.contains("video(\"v.mp4\").opacity(0.5),"));
        let (text, steps, note) = act("8 0 enter");
        assert!(text == src && steps == 0 && note.contains("more than 50%"), "{note}");
    }

    // a press made before the script is read again waits and is not lost when another press follows it
    #[gpui::test]
    fn quick_presses_wait(cx: &mut TestAppContext) {
        let src = format!("{HEAD}cat(\n  video(\"v.mp4\"),\n)");
        let (view, cx) = open(cx, "quick", &src);
        reset(&view, cx, &src, &[0]);
        let on = |b: Bounds<Pixels>| point(b.left() + px(75.), b.center().y);
        for name in ["adjust-mute", "adjust-reverse"] {
            let spot = on(at(cx, name));
            click(cx, spot, 1);
        }
        let speed = at(cx, "adjust-tint").center();
        click(cx, speed, 1);
        rest(&view, cx);
        let (text, steps, note) = said(&view, cx);
        assert_eq!(
            (text.lines().nth(2).unwrap(), steps),
            ("  video(\"v.mp4\").mute().reverse(),", 2),
            "{note}"
        );
    }

    // a muted sound stays on the timeline and selected, so it can be heard again; a sound shows no colour or size, and a
    // title no sound or speed
    #[gpui::test]
    fn rows_fit_the_clip(cx: &mut TestAppContext) {
        let src = "stack(\n  text(\"a\").for(2),\n  sound(\"a.wav\"),\n)";
        let (view, cx) = open(cx, "fits", src);
        let rows =
            |cx: &mut VisualTestContext| view.update(cx, |o, _| o.seen(&o.subjects()).iter().map(|r| ROWS[r.0].key()).collect::<Vec<_>>());
        reset(&view, cx, src, &[0]);
        let picture = [
            "x",
            "y",
            "grow",
            "rotate",
            "opacity",
            "exposure",
            "contrast",
            "saturation",
            "temperature",
            "tint",
        ];
        assert_eq!(
            rows(cx),
            [&["font", "size", "color", "background", "outline"][..], &picture].concat()
        );
        reset(&view, cx, src, &[1]);
        assert_eq!(rows(cx), ["volume", "mute", "speed", "reverse"]);
        view.update(cx, |o, _| o.dictate(o.holding(), vec![(n("mute"), Some(1.))]));
        rest(&view, cx);
        assert!(said(&view, cx).0.contains("sound(\"a.wav\").mute(),"));
        view.update(cx, |o, _| {
            assert_eq!(o.opened().map(|c| (c.kind, c.gain)), Some((Kind::Sound, 0.)));
            o.dictate(o.holding(), vec![(n("mute"), Some(0.))]);
        });
        rest(&view, cx);
        assert_eq!(said(&view, cx).0, src);
    }

    // muting music that goes on after the picture leaves the timeline as long as it was, and playback, the end key and the
    // clock go there too
    #[gpui::test]
    fn muting_keeps_the_length(cx: &mut TestAppContext) {
        let src = "stack(\n  color(\"#111\").for(1),\n  sound(\"a.wav\"),\n)";
        let (view, cx) = open(cx, "mute-length", src);
        reset(&view, cx, src, &[1]);
        let seen = |cx: &mut VisualTestContext| {
            cx.simulate_keystrokes("end");
            view.update(cx, |o, _| (o.span(), o.end(), o.t, o.tail()))
        };
        let was = seen(cx);
        assert_eq!((was.0, was.3), (4., 4.));
        view.update(cx, |o, _| o.dictate(o.holding(), vec![(n("mute"), Some(1.))]));
        rest(&view, cx);
        assert_eq!((seen(cx), said(&view, cx).0.contains(".mute()")), (was, true));
        view.update_in(cx, |o, window, cx| {
            o.t = 2.;
            o.play();
            o.tick(window, cx);
            assert!(o.player.is_some() && o.t >= 2.);
            o.player = None;
        });
    }

    // words typed into a caption in the code and not saved yet leave it selected when a control changes it in the same read,
    // whatever the words hold and however the script is laid out
    #[gpui::test]
    fn typed_words_keep_the_selection(cx: &mut TestAppContext) {
        let one = "caption(\"caption\").for(3)";
        let src = format!("stack(\n  color(\"#111\").for(4),\n  {one},\n)");
        let (view, cx) = open(cx, "typed-words", &src);
        for src in [
            src.clone(),
            format!("stack(color(\"#111\").for(4), {one})"),
            format!("stack(\n  color(\"#111\").for(4),\n  stack(\n    {one},\n  ),\n)"),
            format!("cat(\n  color(\"#111\").for(4),\n  {one},\n)"),
        ] {
            for words in ["wait for it", "wait (for) it, and/or [not]", "it's"] {
                for slid in [false, true] {
                    reset(&view, cx, &src, &[1]);
                    view.update(cx, |o, _| {
                        o.draft(|o| {
                            let row = o.lines.iter().position(|l| l.contains("caption(")).unwrap();
                            o.lines[row] = o.lines[row].replace("(\"caption\")", &format!("(\"{words}\")"));
                        });
                        (!slid).then(|| o.store());
                    });
                    if slid {
                        drag(&view, cx, "adjust-size", &[0.1, 0.2]);
                    }
                    rest(&view, cx);
                    let now = view.update(cx, |o, _| (o.opened().map(|c| c.src.clone()), o.unpicked));
                    assert_eq!(now, (Some(words.into()), false), "{src} {slid} {}", said(&view, cx).0);
                    assert_eq!(said(&view, cx).0.contains("size: "), slid);
                }
            }
        }
    }

    // while the button is held the picture has no colour changes and the script, undo and the file stay as they are;
    // reset takes away the colour calls that have a control and nothing else, in one step
    #[gpui::test]
    fn colour_before_and_reset(cx: &mut TestAppContext) {
        let src = "cat(\n  video(\"v.mp4\").exposure(2).tint(40).tintBalance(9).vibrance(9).sharpen(4).blur(2).saturation(0),\n)";
        let (view, cx) = open(cx, "before", src);
        reset(&view, cx, src, &[0]);
        let ink = |cx: &mut VisualTestContext| {
            for _ in 0..4 {
                view.update_in(cx, |o, window, cx| o.tick(window, cx));
                cx.run_until_parked();
                std::thread::sleep(std::time::Duration::from_millis(80));
            }
            view.update(cx, |o, _| o.image.as_ref().unwrap().as_bytes(0).unwrap()[..3].to_vec())
        };
        let graded = ink(cx);
        let spot = at(cx, "adjust-before").center();
        cx.simulate_mouse_down(spot, MouseButton::Left, Modifiers::default());
        let bare = ink(cx);
        assert!(bare != graded && bare.iter().any(|v| *v != bare[0]), "{bare:?} {graded:?}");
        let disk = |cx: &mut VisualTestContext| view.update(cx, |o, _| fs::read_to_string(&o.script).unwrap());
        assert_eq!((said(&view, cx).0, said(&view, cx).1, disk(cx).trim_end()), (src.into(), 0, src));
        cx.simulate_mouse_up(spot, MouseButton::Left, Modifiers::default());
        assert_eq!(ink(cx), graded);
        let spot = at(cx, "adjust-reset").center();
        click(cx, spot, 1);
        rest(&view, cx);
        let (text, steps, _) = said(&view, cx);
        assert_eq!(
            (text.as_str(), steps),
            ("cat(\n  video(\"v.mp4\").tintBalance(9).sharpen(4).blur(2),\n)", 1)
        );
    }

    // the tab shows the outlined clip, and with none outlined it sets the project's shape, size and speed in settings, each in one undo step, and says
    // the real size when it is none of the choices; a size picked in an empty project is kept by the first video
    #[gpui::test]
    fn projects_take_a_shape(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "project", "stack(\n)");
        for name in ["shape-9:16", "shape-4:5"] {
            let spot = at(cx, name).center();
            click(cx, spot, 1);
            rest(&view, cx);
        }
        assert_eq!(said(&view, cx).0, "settings({ size: [1080, 1350] })\nstack(\n)");
        for (what, i) in [("size", 0), ("fps", 1)] {
            view.update(cx, |o, _| o.reframe(what, i));
            rest(&view, cx);
        }
        let set = "settings({ size: [720, 900], fps: 25 })\nstack(\n)";
        assert_eq!((said(&view, cx).0.as_str(), said(&view, cx).1), (set, 4));
        let film = view.update(cx, |o, _| o.script.with_file_name("v.mp4"));
        view.update(cx, |o, cx| o.insert(&[film], None, cx));
        rest(&view, cx);
        view.update(cx, |o, _| {
            assert!(o.tl.size == (720, 900) && o.tl.fps == 25 && !o.tl.clips.is_empty())
        });
        view.update(cx, |o, _| o.reframe("size", 1));
        rest(&view, cx);
        assert_eq!(view.update(cx, |o, _| o.tl.size), (1080, 1350));
        view.update(cx, |o, _| o.reframe("size", 0));
        rest(&view, cx);
        view.update(cx, |o, _| o.reframe("fps", 2));
        rest(&view, cx);
        assert!(said(&view, cx).0.contains("settings({ size: [720, 900] })\n"));
        view.update(cx, |o, _| {
            (o.t, o.sel, o.many, o.unpicked) = (0., None, vec![], false);
            assert_eq!(o.subjects().len(), 1);
            o.unpicked = true;
            assert!(o.subjects().is_empty());
        });
        for (src, want) in [
            (
                "const w = 90\nsettings({ size: [w, 160] })\nstack(\n)",
                "not written as plain numbers",
            ),
            ("settings({ size: [100, 90] })\nstack(\n)", ""),
        ] {
            reset(&view, cx, src, &[]);
            view.update(cx, |o, _| o.reframe("size", 1));
            rest(&view, cx);
            let (text, _, note) = said(&view, cx);
            assert!(
                note.contains(want) && (want.is_empty() == text.contains("[1200, 1080]")),
                "{text} {note}"
            );
        }
    }

    // the switch opens on the clip when one is outlined, stays on Project while the playhead moves and until a clip is
    // clicked, boxed or adjusted from its menu, and an empty project has no Clip side
    #[gpui::test]
    fn the_switch_stays(cx: &mut TestAppContext) {
        let src = "stack(\n  color(\"#111\").for(2),\n  color(\"#222\").for(2).at(4),\n)";
        let (view, cx) = open(cx, "switch", src);
        reset(&view, cx, src, &[]);
        view.update(cx, |o, cx| {
            (o.adjust, o.unpicked) = (false, false);
            o.seek(1.);
            o.adjusting(cx);
            assert!(!o.whole);
        });
        cx.run_until_parked();
        let side = |cx: &mut VisualTestContext, n: f32| {
            let b = at(cx, "adjust-side");
            let spot = point(b.left() + b.size.width * (0.25 + n * 0.5), b.center().y);
            click(cx, spot, 1);
            cx.run_until_parked();
        };
        side(cx, 1.);
        for t in [0.5, 3., 5.] {
            view.update(cx, |o, cx| {
                o.seek(t);
                cx.notify();
            });
            cx.run_until_parked();
            assert!(view.update(cx, |o, _| o.whole), "{t}");
        }
        side(cx, 0.);
        assert!(view.update(cx, |o, _| !o.whole && o.focused().is_some_and(|c| c.start == 4.)));
        side(cx, 1.);
        let first = at(cx, "clip-0").center();
        click(cx, first, 1);
        cx.run_until_parked();
        assert_eq!(view.update(cx, |o, _| (o.whole, o.sel)), (false, Some(0)));
        view.update(cx, |o, cx| {
            (o.sel, o.unpicked) = (None, true);
            cx.notify();
        });
        cx.run_until_parked();
        view.update(cx, |o, _| o.seek(1.));
        cx.run_until_parked();
        assert!(view.update(cx, |o, _| o.whole && o.focused().is_some()));
        view.update(cx, |o, _| {
            o.seek(3.);
            o.facing(false);
            assert_eq!((o.whole, o.sel), (false, Some(0)));
            o.whole = true;
            o.prime(1);
            assert!(!o.whole);
        });
        view.update(cx, |o, _| o.whole = true);
        reset(&view, cx, "stack(\n)", &[]);
        side(cx, 0.);
        view.update(cx, |o, cx| {
            assert!(o.whole && o.tl.clips.is_empty());
            cx.notify();
        });
        at(cx, "shape-9:16");
    }

    // after a click on an empty part of the timeline a click on a clip there, in the picture or in the Motion tab, a drag,
    // a right-click and j or k in the keyboard mode all bring Adjust back to the clip, and a click on the ruler then keeps it
    #[gpui::test]
    fn picks_show_the_clip(cx: &mut TestAppContext) {
        let src = "stack(\n  rect(400, 300).for(2),\n  text(\"b\").for(2).at(4),\n)";
        let (view, cx) = open(cx, "picked", src);
        for way in 0..6 {
            reset(&view, cx, src, &[]);
            view.update_in(cx, |o, window, cx| {
                window.focus(&o.focus);
                (o.mouse, o.motion, o.t, o.adjust) = (true, false, 1., true);
                cx.notify();
            });
            cx.run_until_parked();
            let clip = at(cx, "clip-0");
            click(cx, point(clip.center().x, clip.top() - px(30.)), 1);
            cx.run_until_parked();
            view.update(cx, |o, _| (o.sel, o.unpicked, o.whole) = (None, true, true));
            let on = clip.center();
            match way {
                0 => click(cx, on, 1),
                1 => {
                    cx.simulate_mouse_down(on, MouseButton::Left, Modifiers::default());
                    cx.simulate_mouse_move(on + point(px(40.), px(0.)), MouseButton::Left, Modifiers::default());
                    cx.simulate_mouse_up(on + point(px(40.), px(0.)), MouseButton::Left, Modifiers::default());
                    settle(&view, cx);
                }
                2 => {
                    cx.simulate_mouse_down(on, MouseButton::Right, Modifiers::default());
                    cx.simulate_mouse_up(on, MouseButton::Right, Modifiers::default());
                }
                3 => {
                    let mid = view.update(cx, |o, _| {
                        let (sheet, (x, y)) = (o.sheet(), o.quad(&o.tl.clips[0]).0);
                        let (w, h) = (o.tl.size.0 as f32, o.tl.size.1 as f32);
                        sheet.origin + point(sheet.size.width * (x as f32 / w), sheet.size.height * (y as f32 / h))
                    });
                    click(cx, mid, 1);
                }
                4 => {
                    view.update(cx, |o, _| o.mouse = false);
                    cx.simulate_keystrokes("k");
                }
                _ => view.update(cx, |o, _| o.pick(0)),
            }
            cx.run_until_parked();
            view.update(cx, |o, _| {
                assert!(!o.whole && !o.unpicked, "{way}");
                assert_eq!(o.focused().map(|c| c.z), Some(0), "{way}");
                o.seek(o.tl.clips[0].start + 1.);
                assert!(!o.whole && o.focused().is_some_and(|c| c.z == 0), "{way}");
            });
        }
    }

    // the volume slider and the line on the clip write the same value in the same place: either one shows what the other
    // set, also while the line is held, on a muted clip and with several clips selected, each in one undo step
    #[gpui::test]
    fn the_volume_line_agrees(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "agree", "color(\"#000\").for(1)");
        cx.simulate_resize(gpui::size(px(1512.), px(900.)));
        let shows = |cx: &mut VisualTestContext| {
            view.update(cx, |o, _| {
                let all = o.subjects();
                let rows = o.seen(&all);
                let row = rows.iter().find(|r| ROWS[r.0].call == "volume").unwrap();
                let slider: Vec<f64> = row.1.iter().map(|v| *v.as_ref().unwrap()).collect();
                assert_eq!(slider, all.iter().map(|c| c.gain).collect::<Vec<_>>(), "{:?}", o.lines);
                (slider, o.past.len())
            })
        };
        let line = |cx: &mut VisualTestContext, name: &'static str, by: f32| {
            let spot = at(cx, name).center();
            let to = spot + point(px(0.), px(by));
            cx.simulate_mouse_down(spot, MouseButton::Left, Modifiers::default());
            cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
            cx.run_until_parked();
            let held = view.update(cx, |o, _| o.pulled(n("volume"), &o.subjects()).unwrap());
            assert!(held[0].as_ref().is_ok_and(|v| *v > 1.), "{held:?}");
            cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
            rest(&view, cx);
        };
        let a = "sound(\"a.wav\")";
        for (src, picked) in [
            (format!("stack(\n  {a},\n)"), vec![0]),
            (format!("stack(\n  {a}.volume(0.5).mute(),\n)"), vec![0]),
            (format!("const s = {a}.volume(0.5)\nstack(\n  s,\n)"), vec![0]),
            (format!("const s = {a}.volume(0.5)\nstack(\n  s,\n  s.at(5),\n)"), vec![0, 1]),
            (format!("stack(\n  {a}.volume(0.8),\n  {a}.volume(0.4).at(5),\n)"), vec![0, 1]),
        ] {
            reset(&view, cx, &src, &picked);
            shows(cx);
            line(cx, "volume-0", -90.);
            let (up, steps) = shows(cx);
            assert!(up[0] > 1. && steps == 1, "{up:?} {src}");
            view.update(cx, |o, _| o.undo());
            rest(&view, cx);
            assert_eq!(said(&view, cx).0, src);
            view.update(cx, |o, _| o.dictate(o.holding(), vec![(n("volume"), Some(0.7))]));
            rest(&view, cx);
            assert_eq!(shows(cx), (vec![0.7; picked.len()], 1), "{src}");
            view.update(cx, |o, _| o.undo());
            rest(&view, cx);
            assert_eq!(said(&view, cx).0, src);
        }
    }

    fn two(cx: &mut VisualTestContext, view: &Entity<Origami>) -> String {
        let file = view.update(cx, |o, _| o.script.with_file_name("w.mp4"));
        fs::copy(file.with_file_name("v.mp4"), file).unwrap();
        "cat(\n  video(\"v.mp4\").trim(0, 2),\n  video(\"w.mp4\").trim(0, 2),\n)".into()
    }

    fn play(view: &Entity<Origami>, cx: &mut VisualTestContext, t: f64) {
        view.update(cx, |o, cx| {
            o.seek(t);
            cx.notify();
        });
        cx.run_until_parked();
    }

    // a value being typed, a slider being held and a colour reset go on the clips they were begun on when the playhead
    // moves on to another clip, also when a clip was added before them in the meantime
    #[gpui::test]
    fn a_change_keeps_its_clip(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "keeps", "color(\"#000\").for(1)");
        let src = two(cx, &view);
        let begin = |cx: &mut VisualTestContext, src: &str| {
            reset(&view, cx, src, &[]);
            view.update(cx, |o, _| (o.sel, o.unpicked, o.whole) = (None, false, false));
            play(&view, cx, 1.5);
        };
        begin(cx, &src);
        let value = at(cx, "adjust-volume-value").center();
        click(cx, value, 1);
        cx.simulate_keystrokes("5");
        play(&view, cx, 2.5);
        cx.simulate_keystrokes("0 enter");
        rest(&view, cx);
        let first = |call: &str| src.replacen("trim(0, 2)", &format!("trim(0, 2){call}"), 1);
        assert_eq!((said(&view, cx).0, said(&view, cx).1), (first(".volume(0.5)"), 1));

        begin(cx, &src);
        click(cx, value, 1);
        let more = src.replacen("cat(\n", "cat(\n  color(\"#111\").for(1),\n", 1);
        view.update(cx, |o, _| {
            o.lines = more.lines().map(String::from).collect();
            o.store();
        });
        rest(&view, cx);
        cx.simulate_keystrokes("5 0 enter");
        rest(&view, cx);
        assert_eq!(said(&view, cx).0, more.replacen("trim(0, 2)", "trim(0, 2).volume(0.5)", 1));

        begin(cx, &src);
        let track = at(cx, "adjust-volume");
        cx.simulate_mouse_down(track.center(), MouseButton::Left, Modifiers::default());
        play(&view, cx, 2.5);
        let to = track.center() - point(track.size.width * 0.25, px(0.));
        cx.simulate_mouse_move(to, MouseButton::Left, Modifiers::default());
        rest(&view, cx);
        cx.simulate_mouse_up(to, MouseButton::Left, Modifiers::default());
        rest(&view, cx);
        assert_eq!((said(&view, cx).0, said(&view, cx).1), (first(".volume(0.5)"), 1));

        let tinted = src.replace("trim(0, 2)", "trim(0, 2).tint(20)");
        begin(cx, &tinted);
        let reset = at(cx, "adjust-reset").center();
        view.update(cx, |o, _| o.seek(2.5));
        click(cx, reset, 1);
        rest(&view, cx);
        assert_eq!(said(&view, cx).0, tinted.replacen(".tint(20)", "", 1));

        begin(cx, &tinted);
        let hold = at(cx, "adjust-before").center();
        view.update(cx, |o, _| o.seek(2.5));
        cx.simulate_mouse_down(hold, MouseButton::Left, Modifiers::default());
        let bare = view.update(cx, |o, _| {
            o.before
                .as_ref()
                .unwrap()
                .clips
                .iter()
                .map(|c| c.grade.is_none())
                .collect::<Vec<_>>()
        });
        assert_eq!(bare, [true, false]);
        cx.simulate_mouse_up(hold, MouseButton::Left, Modifiers::default());
    }

    // a press made before the script is read again is done on the clip it was meant for: after a duplicate, on the copy
    // that is then selected, after a split on the selected half, and after another clip is picked on that one; when the
    // clip can no longer be told apart the status bar says so
    #[gpui::test]
    fn early_presses_are_kept(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "early", "color(\"#000\").for(1)");
        let src = two(cx, &view);
        let mute = |cx: &mut VisualTestContext, drawn: Hold| {
            view.update(cx, |o, _| {
                assert!(o.waits());
                o.dictate(drawn.or(o.holding()), vec![(n("mute"), Some(1.))]);
            });
            rest(&view, cx);
            said(&view, cx)
        };
        reset(&view, cx, &src, &[0]);
        view.update(cx, |o, _| o.t = 0.5);
        let drawn = view.update(cx, |o, _| o.holding());
        cx.simulate_keystrokes("cmd-d");
        let (text, _, note) = mute(cx, drawn);
        let rows: Vec<&str> = text.lines().collect();
        assert!(
            rows.len() == 5 && !rows[1].contains("mute") && rows[2].contains("mute"),
            "{note} {text}"
        );
        reset(&view, cx, &src, &[0]);
        view.update(cx, |o, _| o.t = 0.5);
        cx.simulate_keystrokes("s");
        let (text, _, note) = mute(cx, None);
        let rows: Vec<&str> = text.lines().collect();
        assert!(
            rows.len() == 5 && text.matches("mute").count() == 1 && !rows[3].contains("mute"),
            "{note} {text}"
        );
        reset(&view, cx, &src, &[0]);
        cx.simulate_keystrokes("cmd-d");
        view.update(cx, |o, _| o.prime(1));
        let (text, _, note) = mute(cx, None);
        let rows: Vec<&str> = text.lines().collect();
        assert!(
            text.matches("mute").count() == 1 && rows[3].contains("w.mp4\").trim(0, 2).mute()"),
            "{note} {text}"
        );
        reset(&view, cx, &src, &[0]);
        view.update(cx, |o, _| {
            o.lines.remove(1);
            o.store();
        });
        let (text, _, note) = mute(cx, None);
        assert!(!text.contains("mute") && note.contains("nothing was adjusted"), "{note} {text}");
    }

    // a key pressed while a slider is held ends the drag first, so the drag and what the key does are both kept
    #[gpui::test]
    fn keys_end_a_slider_drag(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "keyed", "color(\"#000\").for(1)");
        let src = two(cx, &view);
        for (key, moved) in [("backspace", true), ("cmd-t", true), ("escape", true), ("backspace", false)] {
            reset(&view, cx, &src, &[0]);
            view.update(cx, |o, _| o.t = 1.9);
            let track = at(cx, "adjust-volume");
            let to = |part: f32| track.center() + point(track.size.width * part, px(0.));
            cx.simulate_mouse_down(to(0.), MouseButton::Left, Modifiers::default());
            if moved {
                cx.simulate_mouse_move(to(-0.25), MouseButton::Left, Modifiers::default());
                assert!(said(&view, cx).0.contains(".volume(0.5)"));
            }
            cx.simulate_keystrokes(key);
            cx.simulate_mouse_move(to(-0.3), MouseButton::Left, Modifiers::default());
            rest(&view, cx);
            cx.simulate_mouse_move(to(-0.35), MouseButton::Left, Modifiers::default());
            cx.simulate_mouse_up(to(-0.35), MouseButton::Left, Modifiers::default());
            rest(&view, cx);
            let (text, steps, note) = said(&view, cx);
            match key {
                "escape" => assert_eq!((text.as_str(), steps), (src.as_str(), 0)),
                "cmd-t" => assert!(
                    text.contains("dissolve(") && text.contains(".volume(0.5)") && steps == 2,
                    "{note} {text}"
                ),
                _ => assert!(!text.contains("v.mp4") && steps == 1 + moved as usize, "{note} {text}"),
            }
        }
    }

    // a sound that stays silent after its volume or mute was changed, because something around it is silent, gets a note
    #[gpui::test]
    fn silence_from_elsewhere_is_told(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "silence", "color(\"#000\").for(1)");
        let sound = "sound(\"a.wav\")";
        for (own, group) in [
            ("", ".volume(0)"),
            ("", ".mute()"),
            (".mute()", ".volume(0)"),
            (".volume(0)", ".mute()"),
        ] {
            let src = format!("stack(\n  {sound}{own},\n){group}");
            for (call, want) in [("volume", 0.7), ("mute", 0.)] {
                if call == "mute" && own != ".mute()" {
                    continue;
                }
                reset(&view, cx, &src, &[0]);
                view.update(cx, |o, _| o.dictate(o.holding(), vec![(n(call), Some(want))]));
                rest(&view, cx);
                let note = said(&view, cx).2;
                assert!(note.contains("somewhere else in the script"), "{call} {src}: {note}");
            }
        }
        let src = format!("stack(\n  {sound}.volume(0),\n)");
        reset(&view, cx, &src, &[0]);
        view.update(cx, |o, _| o.dictate(o.holding(), vec![(n("mute"), Some(0.))]));
        let (text, steps, note) = said(&view, cx);
        assert!(text == src && steps == 0 && note.contains("volume of 0"), "{note}");
        reset(&view, cx, &format!("stack(\n  {sound}.mute(),\n)"), &[0]);
        view.update(cx, |o, _| o.dictate(o.holding(), vec![(n("volume"), Some(0.7))]));
        rest(&view, cx);
        assert_eq!(said(&view, cx).2, "");
    }

    // choosing Adjust in a clip's right-click menu opens the tab, also when the code panel is hidden, and Escape or the
    // script's tab goes back to the code
    #[gpui::test]
    fn the_menu_opens_the_tab(cx: &mut TestAppContext) {
        let src = "cat(\n  video(\"v.mp4\"),\n)";
        let (view, cx) = open(cx, "menu", src);
        view.update(cx, |o, cx| {
            o.adjust = false;
            o.tuck(cx);
            cx.notify();
        });
        cx.run_until_parked();
        let clip = at(cx, "clip-0").center();
        cx.simulate_mouse_down(clip, MouseButton::Right, Modifiers::default());
        cx.run_until_parked();
        let spot = at(cx, "menu-adjust").center();
        click(cx, spot, 1);
        cx.run_until_parked();
        assert!(view.update(cx, |o, _| o.prefs.panel && o.adjust && o.sel == Some(0)));
        at(cx, "adjust-volume");
        cx.simulate_keystrokes("escape");
        assert!(view.update(cx, |o, _| !o.adjust));
    }

    fn calls(view: &Entity<Origami>, cx: &mut VisualTestContext) -> Vec<&'static str> {
        view.update(cx, |o, _| o.seen(&o.subjects()).iter().map(|r| ROWS[r.0].key()).collect())
    }

    const FIRST: [&str; 14] = [
        "x",
        "y",
        "grow",
        "rotate",
        "opacity",
        "volume",
        "mute",
        "speed",
        "reverse",
        "exposure",
        "contrast",
        "saturation",
        "temperature",
        "tint",
    ];

    // a control picked from the list with the keys or the mouse stays in the tab and works like the others, a hidden one
    // goes to the list, the script never changes from it, and Restore defaults brings the first set back
    #[gpui::test]
    fn the_tab_is_yours(cx: &mut TestAppContext) {
        let src = "settings({ size: [128, 72] })\ncat(\n  video(\"v.mp4\"),\n  video(\"v.mp4\"),\n)";
        let (view, cx) = open(cx, "yours", src);
        reset(&view, cx, src, &[0]);
        let offers = |cx: &mut VisualTestContext| {
            let named = |i: usize| (ROWS[i].name, ROWS[i].kind());
            view.update(cx, |o, _| {
                o.addable(&o.subjects(), &o.sift.0).into_iter().map(named).collect::<Vec<_>>()
            })
        };
        let press = |cx: &mut VisualTestContext, name: &'static str| {
            let spot = at(cx, name).center();
            click(cx, spot, 1);
            rest(&view, cx);
        };
        let menu = |cx: &mut VisualTestContext| view.update(cx, |o, _| o.menu);
        press(cx, "adjust-add");
        let drawn = [
            ("Blur", "Effect"),
            ("Vibrance", "Colour"),
            ("Highlights", "Colour"),
            ("Shadows", "Colour"),
            ("Whites", "Colour"),
            ("Blacks", "Colour"),
            ("Faded film", "Colour"),
        ];
        assert_eq!((offers(cx), menu(cx)), (drawn.to_vec(), "control"));
        let list = at(cx, "controls");
        assert!(list.top() > px(0.) && list.left() > px(0.), "{list:?}");
        press(cx, "adjust-add");
        assert_eq!(menu(cx), "");
        press(cx, "adjust-add");
        cx.simulate_keystrokes("s h a escape");
        assert_eq!((menu(cx), calls(&view, cx)), ("", FIRST.to_vec()));
        press(cx, "adjust-add");
        cx.simulate_keystrokes("h");
        assert_eq!(offers(cx), [("Highlights", "Colour"), ("Shadows", "Colour"), ("Whites", "Colour")]);
        cx.simulate_keystrokes("down down down up enter");
        rest(&view, cx);
        assert_eq!((menu(cx), calls(&view, cx)[FIRST.len()..].to_vec()), ("", vec!["shadows"]));
        press(cx, "adjust-add");
        assert_eq!(offers(cx).len(), 6);
        press(cx, "add-blur");
        assert_eq!((menu(cx), calls(&view, cx)[FIRST.len()..].to_vec()), ("", vec!["blur", "shadows"]));
        assert_eq!((said(&view, cx).0, said(&view, cx).1), (src.into(), 0));
        reset(&view, cx, src, &[0, 1]);
        press(cx, "adjust-blur-value");
        cx.simulate_keystrokes("4 0 enter");
        rest(&view, cx);
        let (text, steps, note) = said(&view, cx);
        assert_eq!((text.matches(".blur(40)").count(), steps), (2, 1), "{note}");
        reset(&view, cx, src, &[0]);
        drag(&view, cx, "adjust-shadows", &[0.1, 0.25]);
        assert!(said(&view, cx).0.contains(".shadows(50)") && said(&view, cx).1 == 1);
        let ask = |cx: &mut VisualTestContext, name: &'static str| {
            let spot = at(cx, name).center();
            cx.simulate_mouse_down(spot, MouseButton::Right, Modifiers::default());
            cx.simulate_mouse_up(spot, MouseButton::Right, Modifiers::default());
            cx.run_until_parked();
        };
        ask(cx, "adjust-shadows-row");
        press(cx, "control-hide");
        let note = said(&view, cx).2;
        assert!(
            calls(&view, cx).contains(&"shadows") && note.starts_with("Shadows still shows"),
            "{note}"
        );
        reset(&view, cx, src, &[0]);
        assert_eq!(calls(&view, cx)[FIRST.len()..], ["blur"]);
        ask(cx, "adjust-mute-row");
        press(cx, "control-hide");
        assert!(!calls(&view, cx).contains(&"mute") && said(&view, cx).0 == src);
        press(cx, "adjust-add");
        assert_eq!(offers(cx).last(), Some(&("Mute", "Sound")));
        press(cx, "add-mute");
        assert!(calls(&view, cx).contains(&"mute"));
        ask(cx, "adjust-tint-row");
        press(cx, "control-restore");
        assert_eq!((menu(cx), calls(&view, cx)), ("", FIRST.to_vec()));
    }

    // a control that is hidden or was never added shows for a clip whose script uses it, on the clip or on a group around
    // it, and hidden sound controls are not offered for a clip without sound
    #[gpui::test]
    fn used_controls_show(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "used", "color(\"#000\").for(1)");
        view.update(cx, |o, _| {
            let shown = ["contrast", "saturation", "temperature"];
            for row in ROWS.iter().filter(|r| r.section != ADDED && !shown.contains(&r.key())) {
                o.prefs.controls.insert(row.key().into(), false);
            }
        });
        let shows = |cx: &mut VisualTestContext, item: &str, want: &[&str]| {
            let src = format!("settings({{ size: [128, 72] }})\n{item}");
            reset(&view, cx, &src, &[0]);
            assert_eq!(calls(&view, cx), want, "{item}");
        };
        let rest = ["contrast", "saturation", "temperature"];
        for (item, more) in [
            ("cat(video(\"v.mp4\"))", ""),
            ("cat(video(\"v.mp4\").volume(0.5))", "volume"),
            ("cat(video(\"v.mp4\").volume(0))", "volume"),
            ("cat(video(\"v.mp4\").mute())", "mute"),
            ("cat(video(\"v.mp4\")).mute()", "mute"),
            ("cat(video(\"v.mp4\").speed(2))", "speed"),
            ("cat(video(\"v.mp4\").reverse())", "reverse"),
            ("cat(video(\"v.mp4\")).exposure(1)", "exposure"),
            ("cat(video(\"v.mp4\").pos(0.2))", "x y"),
            ("cat(video(\"v.mp4\")).scale(0.5)", "grow"),
            ("cat(video(\"v.mp4\").rotate(keys([0, 0], [1, 9])))", "rotate"),
            ("cat(video(\"v.mp4\").opacity(0))", "opacity"),
            ("text(\"a\", { size: 40, color: \"#fff\" }).for(1)", "size color"),
        ] {
            let want: Vec<&str> = more.split_whitespace().chain(rest).collect();
            shows(cx, item, &want);
        }
        for (item, more) in [
            ("cat(video(\"v.mp4\").highlights(0))", "highlights"),
            ("cat(video(\"v.mp4\").blur(2))", "blur"),
            ("cat(video(\"v.mp4\")).fadedFilm(20)", "fadedFilm"),
        ] {
            shows(cx, item, &[&rest[..], &[more]].concat());
        }
        shows(cx, "text(\"a\").for(1)", &rest);
        view.update(cx, |o, _| {
            let offers: Vec<_> = o.addable(&o.subjects(), "").into_iter().map(|i| ROWS[i].key()).collect();
            assert!(offers.contains(&"tint") && !offers.contains(&"volume") && !offers.contains(&"speed"));
        });
    }

    // a choice goes into the settings file without touching what another window wrote there, and a file that cannot be
    // read does not cost the other settings
    #[gpui::test]
    fn windows_share_the_choice(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "shared", "color(\"#000\").for(1)");
        let mut other = Prefs::default();
        (other.tab, other.controls) = (6, [("whites".to_string(), true)].into());
        other.save();
        view.update(cx, |o, _| o.wear(n("blur"), true));
        let kept = Prefs::load();
        assert_eq!((kept.tab, kept.controls.len()), (6, 2));
        view.update(cx, |o, cx| {
            assert_eq!(o.prefs.controls, kept.controls);
            other.controls.insert("mute".into(), false);
            other.save();
            o.woke(cx);
            assert!(!o.worn(&ROWS[n("mute")]) && o.prefs.tab == 6);
            fs::write(crate::prefs::file(), "{ \"tab\": ").unwrap();
            o.wear(n("tint"), false);
        });
        let kept = Prefs::load();
        assert_eq!((kept.tab, kept.controls["tint"], kept.controls["mute"]), (6, false, false));
        fs::remove_file(crate::prefs::file()).unwrap();
    }

    // while the list has the keys no shortcut edits the project: cmd+A and cmd+V act on the search, the others do nothing,
    // and saving still works
    #[gpui::test]
    fn the_search_keeps_the_shortcuts(cx: &mut TestAppContext) {
        let src = "settings({ size: [128, 72] })\ncat(\n  video(\"v.mp4\").trim(0, 1),\n  video(\"v.mp4\").trim(1, 2),\n)";
        let (view, cx) = open(cx, "shortcuts", src);
        reset(&view, cx, src, &[0]);
        view.update(cx, |o, _| o.dictate(o.holding(), vec![(n("tint"), Some(5.))]));
        rest(&view, cx);
        let was = said(&view, cx);
        let find = |cx: &mut VisualTestContext| view.update(cx, |o, _| (o.menu, o.sift.0.clone(), o.sift.2));
        let spot = at(cx, "adjust-add").center();
        click(cx, spot, 1);
        cx.simulate_keystrokes("s h a cmd-a");
        assert_eq!(find(cx), ("control", "sha".into(), true));
        cx.simulate_keystrokes("cmd-x cmd-c cmd-t cmd-d cmd-z shift-cmd-z");
        assert_eq!((find(cx).0, said(&view, cx)), ("control", was.clone()));
        cx.write_to_clipboard(gpui::ClipboardItem::new_string("bl".into()));
        cx.simulate_keystrokes("cmd-v u");
        assert_eq!(find(cx), ("control", "blu".into(), false));
        cx.simulate_keystrokes("cmd-a backspace");
        assert_eq!(find(cx), ("control", String::new(), false));
        assert_eq!(said(&view, cx).0, was.0);
        cx.simulate_keystrokes("cmd-f");
        assert_eq!((find(cx).0, view.update(cx, |o, _| o.finding.is_some())), ("", true));
    }

    // the list and its keys stay when the playhead moves off the clip or the clip goes away
    #[gpui::test]
    fn the_list_outlives_its_clip(cx: &mut TestAppContext) {
        let src = "settings({ size: [128, 72] })\nstack(\n  video(\"v.mp4\").trim(0, 1),\n  video(\"v.mp4\").trim(0, 1).at(2),\n)";
        let (view, cx) = open(cx, "gap", src);
        reset(&view, cx, src, &[]);
        let spot = at(cx, "adjust-add").center();
        click(cx, spot, 1);
        view.update(cx, |o, cx| {
            o.seek(1.5);
            cx.notify();
        });
        cx.run_until_parked();
        assert_eq!(view.update(cx, |o, _| o.subjects().len()), 1);
        view.update(cx, |o, cx| {
            (o.unpicked, o.tl) = (true, Default::default());
            cx.notify();
        });
        cx.run_until_parked();
        cx.simulate_keystrokes("s h backspace backspace b l");
        let state = |cx: &mut VisualTestContext| view.update(cx, |o, _| (o.menu, o.sift.0.clone(), o.lines.join("\n"), o.past.len()));
        assert_eq!(state(cx), ("control", "bl".into(), src.into(), 0));
        let spot = at(cx, "add-blur").center();
        click(cx, spot, 1);
        assert_eq!(state(cx).0, "");
        assert!(view.update(cx, |o, _| o.worn(&ROWS[n("blur")])));
    }

    // in a low window the list scrolls to the row the arrows are on
    #[gpui::test]
    fn a_long_list_scrolls(cx: &mut TestAppContext) {
        let src = "settings({ size: [128, 72] })\ncat(\n  video(\"v.mp4\"),\n)";
        let (view, cx) = open(cx, "low", src);
        reset(&view, cx, src, &[0]);
        view.update(cx, |o, _| {
            o.prefs.controls = FIRST[..FIRST.len() - 1].iter().map(|call| (call.to_string(), false)).collect();
        });
        cx.simulate_resize(gpui::size(px(1200.), px(330.)));
        rest(&view, cx);
        view.update(cx, |o, cx| {
            o.menu = "control";
            cx.notify();
        });
        cx.run_until_parked();
        let list = at(cx, "controls");
        assert!(list.top() >= px(8.) && list.bottom() <= px(322.), "{list:?}");
        for _ in 0..20 {
            cx.simulate_keystrokes("down");
        }
        cx.run_until_parked();
        let last = at(cx, "add-temperature");
        assert!(
            last.top() > list.top() + px(38.) && last.bottom() <= list.bottom(),
            "{last:?} {list:?}"
        );
        let spot = last.center();
        click(cx, spot, 1);
        assert!(view.update(cx, |o, _| o.worn(&ROWS[n("temperature")])));
    }

    // Reset colour says why when the only colour is set on a group around the clip
    #[gpui::test]
    fn reset_names_a_group(cx: &mut TestAppContext) {
        let src = "cat(\n  video(\"v.mp4\"),\n).tint(20)";
        let (view, cx) = open(cx, "grouped", src);
        reset(&view, cx, src, &[0]);
        let spot = at(cx, "adjust-reset").center();
        click(cx, spot, 1);
        rest(&view, cx);
        let (text, steps, note) = said(&view, cx);
        assert!(
            text == src && steps == 0 && note.contains("tint( )") && note.contains("somewhere else"),
            "{note}"
        );
        reset(&view, cx, "video(\"v.mp4\")", &[0]);
        click(cx, spot, 1);
        rest(&view, cx);
        assert_eq!(said(&view, cx).2, "");
    }
}
