use crate::{
    cast::{Depth, Sheet},
    space::{Eye, Mat, flip},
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
    pub span: [usize; 4],
}

pub struct Lamp {
    pub at: Option<[f64; 3]>,
    pub way: [f64; 3],
    pub dark: f64,
    pub glow: [f64; 3],
    pub soft: f64,
    pub maps: Vec<Map>,
}

pub type Shed = (usize, Vec<[f64; 2]>);

pub fn near(sheds: &[Shed], y: usize) -> Vec<(usize, f64, f64)> {
    let (top, low) = (y as f64 - 2., y as f64 + 3.);
    let span = |(i, all): &Shed| {
        let (mut x0, mut x1) = if all.is_empty() {
            (f64::MIN, f64::MAX)
        } else {
            (f64::MAX, f64::MIN)
        };
        for (j, a) in all.iter().enumerate() {
            if a[1] >= top && a[1] <= low {
                (x0, x1) = (x0.min(a[0]), x1.max(a[0]));
            }
            for (b, line) in all[j + 1..].iter().flat_map(|b| [(b, top), (b, low)]) {
                if (a[1] - line) * (b[1] - line) < 0. {
                    let x = a[0] + (b[0] - a[0]) * (line - a[1]) / (b[1] - a[1]);
                    (x0, x1) = (x0.min(x), x1.max(x));
                }
            }
        }
        (x0 <= x1).then_some((*i, x0 - 2., x1 + 2.))
    };
    sheds.iter().filter_map(span).collect()
}

pub fn inked(px: &[u8], n: usize) -> [usize; 4] {
    let rows = px.chunks_exact(n * 2).enumerate().filter(|r| r.1.iter().any(|b| *b > 0));
    rows.fold([usize::MAX, 0, usize::MAX, 0], |b, (y, row)| {
        let ink = |c: &[u8]| c[0] | c[1] > 0;
        let (left, right) = (row.chunks_exact(2).position(ink), row.chunks_exact(2).rposition(ink));
        [
            b[0].min(left.unwrap_or(n)),
            b[1].max(right.map_or(0, |x| x + 1)),
            b[2].min(y),
            y + 1,
        ]
    })
}

impl Map {
    fn hid(&self, p: [f64; 3], soft: f64, slack: f64) -> f64 {
        let (q, n) = (self.to.map(|r| r[0] * p[0] + r[1] * p[1] + r[2] * p[2] + r[3]), self.n as f64);
        let (u, v, grain) = match self.lens {
            Lens::Flat(span, ..) => (q[0] / span * n + n / 2., q[1] / span * n + n / 2., span / n),
            Lens::Cone(zoom, _) if q[2] > 0. => (zoom * q[0] / q[2] + n / 2., zoom * q[1] / q[2] + n / 2., q[2] / zoom),
            Lens::Cone(..) => return 0.,
        };
        let (wide, [x0, x1, y0, y1]) = (soft / grain / 2., self.span.map(|c| c as f64));
        let reach = if wide < 0.5 { 2.5 } else { 0.7 * wide + 2.5 };
        if u + reach < x0 || u - reach > x1 || v + reach < y0 || v - reach > y1 {
            return 0.;
        }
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
    fn shed(&self, s: &Sheet, pad: f64, e: &Eye, mid: (f64, f64)) -> Option<Vec<[f64; 2]>> {
        let (fore, b, (w, h)) = (flip(&s.back)?, &s.back[2], s.mips.size());
        let n = [b[0] * e.zoom, b[1] * e.zoom, b[0] * mid.0 + b[1] * mid.1 + b[2]];
        let off = self.at.map_or(1., |a| (0..3).map(|i| n[i] * a[i]).sum::<f64>() - 1.);
        let ends = [(-pad, -pad), (w + pad, -pad), (-pad, h + pad), (w + pad, h + pad)].map(|(u, v)| {
            let q = fore.map(|r| r[0] * u + r[1] * v + r[2]);
            let c = [(q[0] - mid.0 * q[2]) / e.zoom, (q[1] - mid.1 * q[2]) / e.zoom, q[2]];
            let d = self.at.map_or(self.way.map(|v| -v), |a| [0, 1, 2].map(|i| c[i] - a[i]));
            let seen = q[2] > 0. && d[2] > 0. && off.abs() > 1e-6;
            seen.then(|| {
                [
                    [q[0] / q[2], q[1] / q[2]],
                    [e.zoom * d[0] / d[2] + mid.0, e.zoom * d[1] / d[2] + mid.1],
                ]
            })
        });
        let all: Vec<[f64; 2]> = ends.into_iter().collect::<Option<Vec<_>>>()?.concat();
        all.iter().flatten().all(|v| v.is_finite()).then_some(all)
    }

    pub fn sheds(&self, sheets: &[Sheet], e: &Eye, mid: (f64, f64)) -> (f64, Vec<Shed>) {
        let (lod, casts) = (self.soft.max(1.).log2().round(), |s: &(usize, &Sheet)| {
            s.1.casts && s.1.depth.is_none()
        });
        let shed = |(i, s): (usize, &Sheet)| (i, self.shed(s, 3. * lod.exp2() + 1., e, mid).unwrap_or_default());
        (lod, sheets.iter().enumerate().filter(casts).map(shed).collect())
    }

    pub fn left(
        &self,
        p: [f64; 3],
        sheets: &[Sheet],
        own: usize,
        (lod, near): (f64, &[(usize, f64, f64)]),
        e: &Eye,
        mid: (f64, f64),
    ) -> [f64; 3] {
        let way = self.at.map_or(self.way, |a| [0, 1, 2].map(|i| a[i] - p[i]));
        let facing = sheets[own].depth.map_or(1., |d| d.facing(p, way, e, mid));
        if facing <= 0. {
            return [1.; 3];
        }
        let slack = 2. + 6. * (1. - facing / (0.3 + facing));
        let other = |m: &&Map| sheets[own].depth.is_none_or(|d| !std::ptr::eq(d, m.of as *const Depth));
        let mut clear: f64 = self.maps.iter().filter(other).map(|m| 1. - m.hid(p, self.soft, slack)).product();
        let x = e.zoom * p[0] / p[2] + mid.0;
        for s in near.iter().filter(|n| n.0 != own && !(x < n.1 || x > n.2)).map(|n| &sheets[n.0]) {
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
                clear *= 1. - s.mips.cover((t[0] / t[2], t[1] / t[2]), lod) * s.alpha;
            }
        }
        let (hid, fill) = (self.dark * (1. - clear), |glow: f64| (FILL / (FILL + facing * glow)).powf(1. / 2.2));
        if hid == 0. && self.glow.iter().all(|g| *g >= 0.) {
            return [1.; 3];
        }
        self.glow
            .map(|g| 1. - hid * if sheets[own].depth.is_some() { 1. - fill(g) } else { 1. })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{cast::Mips, space::plane};

    fn map(px: Vec<u8>, lens: Lens, span: [usize; 4]) -> Map {
        Map {
            px: Arc::new(px),
            n: 64,
            to: [[1., 0., 0., 0.], [0., 1., 0., 0.], [0., 0., 1., 0.]],
            lens,
            of: 0,
            span,
        }
    }

    // A flat caster is asked for its shadow only where on screen that shadow can fall, which leaves every point lit exactly as
    // asking every caster does, whether the lamp is near, far, level with a caster or behind it.
    #[test]
    fn shadows_fall_where_they_can() {
        let (mid, mips) = ((160., 90.), Mips::new(Arc::new(vec![255; 40 * 30 * 4]), (40, 30), true));
        let e = Eye {
            view: [[1., 0., 0., -160.], [0., 1., 0., -90.], [0., 0., 1., 400.]],
            zoom: 400.,
            focus: 400.,
            iris: 0.,
            lens: 0.,
        };
        let sheet = |deg: f64, at: [f64; 3]| {
            let (s, c) = deg.to_radians().sin_cos();
            let world = [[c, 0., s, at[0]], [0., 1., 0., at[1]], [-s, 0., c, at[2]]];
            let (back, span) = plane(&world, &e, (320, 180), (40., 30.)).unwrap();
            Sheet {
                mips: &mips,
                depth: None,
                casts: true,
                takes: 1,
                back,
                span,
                alpha: 1.,
                mul: false,
            }
        };
        let sheets = [
            sheet(0., [60., 40., 0.]),
            sheet(50., [200., 90., -60.]),
            sheet(-70., [120., 20., 150.]),
            sheet(89., [250., 60., 30.]),
        ];
        let spots = [[-100., -150., 250.], [-80., -40., 399.9], [0., 0., 800.], [-90., -45., 400.]].map(Some);
        let suns = [[0.3, -0.8, -0.5], [0., 0., -1.], [0.7, 0., 0.7], [1., 0., 0.]];
        let (mut dark, mut near) = (0, 0);
        for (at, way) in spots.into_iter().zip([[0.; 3]; 4]).chain([None; 4].into_iter().zip(suns)) {
            for soft in [0., 6.] {
                let lamp = Lamp {
                    at,
                    way,
                    dark: 1.,
                    glow: [1.; 3],
                    soft,
                    maps: vec![],
                };
                let (lod, sheds) = lamp.sheds(&sheets, &e, mid);
                let every = [0, 1, 2, 3].map(|i| (i, f64::MIN, f64::MAX));
                for i in 0..107 * 60 * 5 {
                    let ((x, y), z) = ((i % 107 * 3, i / 107 % 60 * 3), [150., 380., 420., 700., 3000.][i / 6420]);
                    let p = [(x as f64 + 0.5 - mid.0) * z / e.zoom, (y as f64 + 0.5 - mid.1) * z / e.zoom, z];
                    let some = super::near(&sheds, y);
                    let left = lamp.left(p, &sheets, i % 4, (lod, &some), &e, mid);
                    assert_eq!(left, lamp.left(p, &sheets, i % 4, (lod, &every), &e, mid));
                    (dark, near) = (dark + (left[0] < 1.) as usize, near + some.len());
                }
            }
        }
        assert!(dark > 1000 && near < 16 * 107 * 60 * 5 * 4 * 9 / 10);
    }

    // A shadow map is only looked at around the part of it something was drawn in, so one with nothing in it is never read.
    #[test]
    fn blank_maps_are_not_read() {
        assert_eq!(inked(&[0; 64 * 64 * 2], 64), [usize::MAX, 0, usize::MAX, 0]);
        let blank = map(vec![], Lens::Flat(64., 0., 100.), inked(&[0; 64 * 64 * 2], 64));
        assert_eq!(blank.hid([3., -7., 50.], 9., 2.), 0.);
    }

    // Looking only around the drawn part of a shadow map hides every point exactly as much as looking at all of it.
    #[test]
    fn drawn_parts_hide_the_same() {
        let dot = |i: usize| (20..29).contains(&(i % 64)) && (30..41).contains(&(i / 64));
        let px: Vec<u8> = (0..64 * 64)
            .flat_map(|i| if dot(i) { [0, 90 + (i % 7) as u8] } else { [0; 2] })
            .collect();
        assert_eq!(inked(&px, 64), [20, 29, 30, 41]);
        let lenses: [fn() -> Lens; 2] = [|| Lens::Flat(64., 0., 100.), || Lens::Cone(40., 1.)];
        for lens in lenses {
            let (near, whole) = (map(px.clone(), lens(), inked(&px, 64)), map(px.clone(), lens(), [0, 64, 0, 64]));
            for (i, soft) in (0..40 * 40 * 3).zip([0., 3., 40.].iter().cycle()) {
                let p = [
                    (i % 40) as f64 * 2.1 - 42.,
                    (i / 40 % 40) as f64 * 2.3 - 46.,
                    30. + (i % 9) as f64 * 9.,
                ];
                assert_eq!(near.hid(p, *soft, 2.), whole.hid(p, *soft, 2.));
            }
            assert!((0..64).any(|x| near.hid([x as f64 - 32., 3., 90.], 0., 2.) > 0.));
        }
    }
}
