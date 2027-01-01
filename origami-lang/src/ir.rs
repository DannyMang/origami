use crate::{Grade, KEPT, LINE};
use serde::{
    Deserialize, Deserializer, Serialize,
    de::{self, DeserializeSeed, Error as _, SeqAccess, Visitor},
};
use std::{fmt, mem, path::PathBuf, sync::OnceLock};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Video,
    Sound,
    Image,
    Text,
    Color,
    Rect,
    Line,
    Path,
    Star,
    Group,
    Camera,
    Model,
    Light,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(untagged)]
pub enum Val {
    Fixed(f64),
    Frames(u32, Vec<f32>, #[serde(skip_serializing_if = "Vec::is_empty")] Vec<f64>),
}

struct Shape;

impl<'a> Visitor<'a> for Shape {
    type Value = Val;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("a number or per-frame numbers")
    }

    fn visit_u64<E: de::Error>(self, v: u64) -> Result<Val, E> {
        Ok(Val::Fixed(v as f64))
    }

    fn visit_i64<E: de::Error>(self, v: i64) -> Result<Val, E> {
        Ok(Val::Fixed(v as f64))
    }

    fn visit_f64<E: de::Error>(self, v: f64) -> Result<Val, E> {
        Ok(Val::Fixed(v))
    }

    fn visit_seq<A: SeqAccess<'a>>(self, mut s: A) -> Result<Val, A::Error> {
        match (s.next_element()?, s.next_element_seed(Run)?, s.next_element()?) {
            (Some(line), Some(run), jumps) if !run.is_empty() => Ok(Val::Frames(line, run, jumps.unwrap_or_default())),
            _ => Err(A::Error::custom("no such run")),
        }
    }
}

impl<'a> Deserialize<'a> for Val {
    fn deserialize<D: Deserializer<'a>>(d: D) -> Result<Val, D::Error> {
        d.deserialize_any(Shape)
    }
}

struct Run;

impl<'a> Visitor<'a> for Run {
    type Value = Vec<f32>;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("per-frame numbers")
    }

    fn visit_u64<E: de::Error>(self, i: u64) -> Result<Vec<f32>, E> {
        Ok(KEPT.with_borrow_mut(|k| k.get_mut(i as usize).map(mem::take)).unwrap_or_default())
    }

    fn visit_seq<A: SeqAccess<'a>>(self, mut s: A) -> Result<Vec<f32>, A::Error> {
        let mut out = vec![];
        while let Some(v) = s.next_element::<f64>()? {
            out.push(v as f32);
        }
        Ok(out)
    }
}

impl<'a> DeserializeSeed<'a> for Run {
    type Value = Vec<f32>;

    fn deserialize<D: Deserializer<'a>>(self, d: D) -> Result<Vec<f32>, D::Error> {
        d.deserialize_any(self)
    }
}

impl Val {
    pub fn at(&self, i: usize) -> f64 {
        match self {
            Self::Fixed(v) => *v,
            Self::Frames(_, s, _) => s[i.min(s.len() - 1)] as f64,
        }
    }

    pub fn mid(&self, f: f64) -> f64 {
        let Self::Frames(_, s, j) = self else {
            return self.at(0);
        };
        let last = s.len() - 1;
        let g = f.clamp(0., last as f64);
        let (lo, hi) = (g as usize, g.ceil() as usize);
        let (a, b) = (self.at(lo), self.at(hi));
        let jump = |i: usize| j.get(j.partition_point(|x| *x <= i as f64)).filter(|x| **x <= (i + 1) as f64);
        let gain = |i: usize| if jump(i).is_none() { self.at(i + 1) - self.at(i) } else { 0. };
        let held = match jump(lo).filter(|_| lo < hi) {
            Some(x) if g < *x => a + lo.checked_sub(1).map_or(0., gain) * g.fract(),
            Some(_) => b - gain(hi) * (hi as f64 - g),
            None => a + (b - a) * g.fract(),
        };
        let (end, next) = if f < 0. { (0, last.min(1)) } else { (last, last.saturating_sub(1)) };
        let stays = if f < 0. {
            j.first().is_some_and(|x| *x < 0.)
        } else {
            j.last().is_some_and(|x| *x > last as f64 + 1.)
        };
        match jump(end.min(next)) {
            None if !stays => held + (self.at(end) - self.at(next)) * (f - g).abs().min(1.),
            _ => held,
        }
    }

    pub fn kept(&self, f: f64) -> f64 {
        match self {
            Self::Frames(_, s, _) if f < 0. || f > (s.len() - 1) as f64 => {
                let (low, top) = s.iter().fold((f32::MAX, f32::MIN), |r, v| (r.0.min(*v), r.1.max(*v)));
                self.mid(f).max(low as f64).min(top as f64)
            }
            _ => self.mid(f),
        }
    }

    pub fn fixed(&self) -> bool {
        matches!(self, Self::Fixed(_))
    }

    pub fn max(&self) -> f64 {
        match self {
            Self::Fixed(v) => *v,
            Self::Frames(_, s, _) => s.iter().fold(f32::MIN, |a, b| a.max(*b)) as f64,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Fx {
    Lens(Val),
    Blur(Val),
    Levels(f64, f64, bool),
    Noise(f64, Val),
    Fractal { scale: f64, seed: Val },
    Roughen { border: f64, scale: f64, sharp: f64, seed: Val },
    Displace { amount: Val, size: f64, seed: Val },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Part {
    pub from: usize,
    pub to: usize,
    pub opacity: Val,
    pub x: Val,
    pub y: Val,
    pub scale: Val,
    pub rotate: Val,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Joint {
    pub x: Val,
    pub y: Val,
    pub z: Val,
    pub at: [f64; 3],
    pub scale: Val,
    pub rotate: Val,
    pub pitch: Val,
    pub yaw: Val,
}

impl Fx {
    fn vals_mut(&mut self) -> Vec<&mut Val> {
        match self {
            Self::Levels(..) => vec![],
            Self::Lens(v) | Self::Blur(v) | Self::Noise(_, v) | Self::Fractal { seed: v, .. } | Self::Roughen { seed: v, .. } => vec![v],
            Self::Displace { amount, seed, .. } => vec![amount, seed],
        }
    }
}

impl Joint {
    pub fn vals(&self) -> [&Val; 7] {
        [&self.x, &self.y, &self.z, &self.scale, &self.rotate, &self.pitch, &self.yaw]
    }
}

pub type Bend = (f64, f64, u32);
pub type Veil = (f64, f64, f64, f64, bool, Bend);
pub type Dissolve = (f64, f64, f64, f64, bool, u32);

fn even() -> Bend {
    (0.5, 0.5, 0)
}

fn straight(b: &Bend) -> bool {
    *b == even()
}

fn bare(h: &(f64, f64)) -> bool {
    *h == (0., 0.)
}

fn zero() -> Val {
    Val::Fixed(0.)
}

fn one() -> Val {
    Val::Fixed(1.)
}

fn unit() -> f64 {
    1.
}

fn yes() -> bool {
    true
}

fn first(face: &u32) -> bool {
    *face == 0
}

fn nil(v: &f64) -> bool {
    *v == 0.
}

fn flat(v: &Val) -> bool {
    *v == zero()
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Clip {
    pub kind: Kind,
    #[serde(default)]
    pub src: String,
    #[serde(default)]
    pub w: u32,
    #[serde(default)]
    pub h: u32,
    #[serde(default)]
    pub start: f64,
    pub end: f64,
    #[serde(default)]
    pub src_in: f64,
    #[serde(default = "unit")]
    pub speed: f64,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub reverse: bool,
    #[serde(default)]
    pub z: u32,
    #[serde(default = "one")]
    pub scale: Val,
    #[serde(default)]
    pub pos: (Option<Val>, Option<Val>),
    #[serde(default = "unit")]
    pub gain: f64,
    #[serde(default)]
    pub fade: (f64, f64),
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub veils: Vec<Veil>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dissolves: Vec<Dissolve>,
    #[serde(default, skip_serializing_if = "bare")]
    pub handles: (f64, f64),
    #[serde(default = "even", skip_serializing_if = "straight")]
    pub bend: Bend,
    pub label: String,
    #[serde(deserialize_with = "line")]
    pub line: u32,
    #[serde(default)]
    pub home: u32,
    #[serde(default)]
    pub col: u32,
    #[serde(default)]
    pub total: f64,
    #[serde(default = "yes")]
    pub video: bool,
    #[serde(default)]
    pub audio: bool,
    #[serde(default)]
    pub size: f64,
    #[serde(default)]
    pub color: String,
    #[serde(default)]
    pub font: String,
    #[serde(default, skip_serializing_if = "first")]
    pub face: u32,
    #[serde(default)]
    pub radius: f64,
    #[serde(default)]
    pub ends: [f64; 4],
    #[serde(default)]
    pub background: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub outline: String,
    #[serde(default, skip_serializing_if = "nil")]
    pub outline_width: f64,
    #[serde(default)]
    pub align: String,
    #[serde(default)]
    pub wrap: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grade: Option<Grade>,
    #[serde(default = "one")]
    pub opacity: Val,
    #[serde(default = "zero")]
    pub rotate: Val,
    #[serde(default = "one")]
    pub shown: Val,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<Part>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub blend: String,
    #[serde(default)]
    pub step: f64,
    #[serde(default)]
    pub id: u32,
    #[serde(default)]
    pub into: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub matte: Option<(u32, String)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fx: Vec<Fx>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub points: Vec<(Val, Val)>,
    #[serde(default)]
    pub curve: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub native: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub depth: Option<Val>,
    #[serde(default = "zero", skip_serializing_if = "flat")]
    pub pitch: Val,
    #[serde(default = "zero", skip_serializing_if = "flat")]
    pub yaw: Val,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rig: Vec<Joint>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub closed: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dash: Vec<Val>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub focus: Option<Val>,
    #[serde(default)]
    pub aperture: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aim: Option<[Val; 3]>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub mid: bool,
    #[serde(default, skip_serializing)]
    pub far: u32,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub light: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub animation: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub lamp: String,
    #[serde(default)]
    pub power: f64,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub shadow: bool,
    #[serde(default)]
    pub darkness: f64,
    #[serde(default)]
    pub diffusion: f64,
    #[serde(default)]
    pub inner: f64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub casts: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub accepts: String,
    #[serde(skip)]
    pub bounds: OnceLock<[f64; 4]>,
}

impl Clip {
    pub fn name(&self) -> String {
        let plain = |c: char| if c.is_control() { ' ' } else { c };
        self.label.chars().take(40).map(plain).collect()
    }

    pub fn unplaced(&self) -> Clip {
        let mut c = self.clone();
        (c.line, c.home, c.col, c.far, c.bend.2, c.bounds) = (0, 0, 0, 0, 0, OnceLock::new());
        c.veils.iter_mut().for_each(|v| v.5.2 = 0);
        let own = [&mut c.scale, &mut c.opacity, &mut c.rotate, &mut c.shown, &mut c.pitch, &mut c.yaw];
        let some = [&mut c.pos.0, &mut c.pos.1, &mut c.depth, &mut c.focus];
        let parts = c.parts.iter_mut();
        let rig = c.rig.iter_mut();
        let all = own
            .into_iter()
            .chain(some.into_iter().flatten())
            .chain(c.aim.iter_mut().flatten())
            .chain(c.dash.iter_mut())
            .chain(c.points.iter_mut().flat_map(|p| [&mut p.0, &mut p.1]))
            .chain(parts.flat_map(|p| [&mut p.opacity, &mut p.x, &mut p.y, &mut p.scale, &mut p.rotate]))
            .chain(rig.flat_map(|j| [&mut j.x, &mut j.y, &mut j.z, &mut j.scale, &mut j.rotate, &mut j.pitch, &mut j.yaw]))
            .chain(c.fx.iter_mut().flat_map(Fx::vals_mut));
        for v in all {
            if let Val::Frames(line, ..) = v {
                *line = 0;
            }
        }
        c
    }

    pub fn projected(&self) -> bool {
        self.casts.is_empty() && self.flat()
    }

    pub fn flat(&self) -> bool {
        self.depth.is_some()
            && matches!(
                self.kind,
                Kind::Rect | Kind::Line | Kind::Path | Kind::Star | Kind::Image | Kind::Color
            )
    }

    pub fn vals(&self) -> impl Iterator<Item = (&'static str, &Val)> {
        [
            ("scale", Some(&self.scale)),
            ("x", self.pos.0.as_ref()),
            ("y", self.pos.1.as_ref()),
            ("opacity", Some(&self.opacity)),
            ("rotate", Some(&self.rotate)),
            ("shown", Some(&self.shown)),
            ("depth", self.depth.as_ref()),
            ("rotateX", self.depth.as_ref().map(|_| &self.pitch)),
            ("rotateY", self.depth.as_ref().map(|_| &self.yaw)),
        ]
        .into_iter()
        .filter_map(|(n, v)| Some((n, v?)))
    }
}

pub type Used = (u32, PathBuf, String);

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Timeline {
    pub fps: u32,
    pub size: (u32, u32),
    pub duration: f64,
    #[serde(default)]
    pub preview: String,
    #[serde(default)]
    pub proxy: bool,
    #[serde(default)]
    pub shutter: f64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
    pub clips: Vec<Clip>,
    #[serde(skip)]
    pub files: Vec<Used>,
}

fn line<'a, D: Deserializer<'a>>(d: D) -> Result<u32, D::Error> {
    let n = u32::deserialize(d)?;
    LINE.set(n);
    Ok(n)
}
