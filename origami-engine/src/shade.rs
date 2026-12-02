use crate::{
    cast::{Depth, Sheet},
    space::{Eye, Mat},
};
use std::sync::Arc;

const FILL: f64 = 0.6;

pub enum Lens {
    Flat(f64, f64, f64),
    Cone(f64, f64),
}

pub struct Map {
    pub px: Arc<Vec<u8>>,
    pub n: usize,
    pub to: Mat,
    pub lens: Lens,
    pub of: usize,
}

pub struct Lamp {
    pub at: Option<[f64; 3]>,
    pub way: [f64; 3],
    pub dark: f64,
    pub glow: [f64; 3],
    pub soft: f64,
    pub maps: Vec<Map>,
}

impl Map {
    fn hid(&self, p: [f64; 3], soft: f64, slack: f64) -> f64 {
        let (q, n) = (self.to.map(|r| r[0] * p[0] + r[1] * p[1] + r[2] * p[2] + r[3]), self.n as f64);
        let (u, v, grain) = match self.lens {
            Lens::Flat(span, ..) => (q[0] / span * n + n / 2., q[1] / span * n + n / 2., span / n),
            Lens::Cone(zoom, _) if q[2] > 0. => (zoom * q[0] / q[2] + n / 2., zoom * q[1] / q[2] + n / 2., q[2] / zoom),
            Lens::Cone(..) => return 0.,
        };
        let near = |x: i64, y: i64| {
            if x < 0 || y < 0 || x >= self.n as i64 || y >= self.n as i64 {
                return false;
            }
            let i = (y as usize * self.n + x as usize) * 2;
            let v = u16::from_le_bytes([self.px[i], self.px[i + 1]]) as f64;
            let z = match self.lens {
                Lens::Flat(_, near, far) => near + v / 65535. * (far - near),
                Lens::Cone(zoom, k) => zoom * (65535. / v - 1.) * k,
            };
            v > 0. && z + slack * grain < q[2]
        };
        let tap = |u: f64, v: f64| {
            let ((x, y), (fx, fy)) = (
                ((u - 0.5).floor(), (v - 0.5).floor()),
                ((u - 0.5).rem_euclid(1.), (v - 0.5).rem_euclid(1.)),
            );
            let part = |ox: i64, oy: i64, w: f64| if near(x as i64 + ox, y as i64 + oy) { w } else { 0. };
            part(0, 0, (1. - fx) * (1. - fy)) + part(1, 0, fx * (1. - fy)) + part(0, 1, (1. - fx) * fy) + part(1, 1, fx * fy)
        };
        let wide = soft / grain / 2.;
        if wide < 0.5 {
            return tap(u, v);
        }
        let ring = [
            (0., 0.),
            (-0.7, -0.3),
            (0.3, -0.7),
            (0.7, 0.3),
            (-0.3, 0.7),
            (-0.35, 0.35),
            (0.35, -0.35),
            (0.35, 0.35),
            (-0.35, -0.35),
        ];
        ring.iter().map(|(a, b)| tap(u + a * wide, v + b * wide)).sum::<f64>() / ring.len() as f64
    }
}

impl Lamp {
    pub fn left(&self, p: [f64; 3], sheets: &[Sheet], own: usize, e: &Eye, mid: (f64, f64)) -> [f64; 3] {
        let way = self.at.map_or(self.way, |a| [0, 1, 2].map(|i| a[i] - p[i]));
        let facing = sheets[own].depth.map_or(1., |d| d.facing(p, way, e, mid));
        if facing <= 0. {
            return [1.; 3];
        }
        let slack = 2. + 6. * (1. - facing / (0.3 + facing));
        let other = |m: &&Map| sheets[own].depth.is_none_or(|d| !std::ptr::eq(d, m.of as *const Depth));
        let mut clear: f64 = self.maps.iter().filter(other).map(|m| 1. - m.hid(p, self.soft, slack)).product();
        for (_, s) in sheets.iter().enumerate().filter(|(i, s)| *i != own && s.casts && s.depth.is_none()) {
            let b = &s.back;
            let n = [b[2][0] * e.zoom, b[2][1] * e.zoom, b[2][0] * mid.0 + b[2][1] * mid.1 + b[2][2]];
            let (along, from) = ((0..3).map(|i| n[i] * way[i]).sum::<f64>(), (0..3).map(|i| n[i] * p[i]).sum::<f64>());
            let far = (1. - from) / along;
            if !far.is_finite() || far < if self.at.is_some() { 1e-3 } else { 0.5 } || self.at.is_some() && far > 1. {
                continue;
            }
            let q = [0, 1, 2].map(|i| p[i] + way[i] * far);
            let h = [e.zoom * q[0] + mid.0 * q[2], e.zoom * q[1] + mid.1 * q[2], q[2]];
            let t = b.map(|r| r[0] * h[0] + r[1] * h[1] + r[2] * h[2]);
            if t[2] != 0. {
                clear *= 1. - s.mips.cover((t[0] / t[2], t[1] / t[2]), self.soft) * s.alpha;
            }
        }
        let (hid, fill) = (self.dark * (1. - clear), |glow: f64| (FILL / (FILL + facing * glow)).powf(1. / 2.2));
        self.glow
            .map(|g| 1. - hid * if sheets[own].depth.is_some() { 1. - fill(g) } else { 1. })
    }
}
