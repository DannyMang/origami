use crate::{
    cast::{Depth, Sheet},
    space::{Eye, Flat, Mat, flip},
};
use std::{f64::consts::FRAC_PI_2, sync::Arc};

const FILL: f64 = 0.6;

pub enum Lens {
    Flat(f64, f64, f64),
    Cone(f64, f64),
}

pub type Up = Vec<Vec<(u32, u16, u16)>>;

pub struct Map {
    pub px: Arc<Vec<u8>>,
    pub up: Arc<Up>,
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
    pub cone: Option<(f64, f64)>,
    pub maps: Vec<Map>,
}

pub type Shed = (usize, Vec<[f64; 2]>, [f64; 4]);

pub type Ends = Vec<Option<[[f64; 3]; 4]>>;

pub type Sheds = (f64, Vec<Shed>, Vec<Option<Vec<(usize, Option<[[f64; 2]; 4]>)>>>, Ends);

fn span(all: &[[f64; 2]], y: usize) -> Option<(f64, f64)> {
    let (top, low) = (y as f64 - 2., y as f64 + 3.);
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
    (x0 <= x1).then_some((x0 - 2., x1 + 2.))
}

fn bounds(all: &[[f64; 2]]) -> [f64; 4] {
    all.iter().fold([f64::MAX, f64::MIN, f64::MAX, f64::MIN], |b, p| {
        [b[0].min(p[0]), b[1].max(p[0]), b[2].min(p[1]), b[3].max(p[1])]
    })
}

pub fn near(sheds: &[Shed], y: usize) -> Vec<(usize, f64, f64)> {
    let rows = |s: &&Shed| s.2[2] <= y as f64 + 3. && s.2[3] >= y as f64 - 2.;
    sheds
        .iter()
        .filter(rows)
        .filter_map(|(i, all, _)| span(all, y).map(|(a, b)| (*i, a, b)))
        .collect()
}

pub fn onto(near: &[(usize, f64, f64)], falls: Option<&[(usize, Option<[[f64; 2]; 4]>)]>, y: usize) -> Vec<(usize, f64, f64)> {
    let Some(falls) = falls else {
        return near.to_vec();
    };
    let cut = |(i, fall): &(usize, Option<[[f64; 2]; 4]>)| {
        let (i, a, b) = near[near.binary_search_by_key(i, |n| n.0).ok()?];
        match fall {
            Some(fall) => span(fall, y).map(|(c, d)| (i, a.max(c), b.min(d))),
            None => Some((i, a, b)),
        }
    };
    falls.iter().filter_map(cut).collect()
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

pub fn up(px: &[u8], n: usize) -> Up {
    let mut all: Up = vec![];
    for l in 1..=n.trailing_zeros() {
        let w = n >> l;
        let low = |x: usize, y: usize| match all.last() {
            Some(up) => up[y * w * 2 + x],
            None => match u16::from_le_bytes([px[(y * n + x) * 2], px[(y * n + x) * 2 + 1]]) {
                0 => (0, u16::MAX, 0),
                v => (1, v, v),
            },
        };
        let block = |i: usize| {
            let (x, y) = (i % w * 2, i / w * 2);
            let kids = [(x, y), (x + 1, y), (x, y + 1), (x + 1, y + 1)].map(|(x, y)| low(x, y));
            kids.iter().fold((0, u16::MAX, 0), |a, b| (a.0 + b.0, a.1.min(b.1), a.2.max(b.2)))
        };
        let next = (0..w * w).map(block).collect();
        all.push(next);
    }
    all
}

impl Map {
    #[inline]
    fn spot(&self, p: [f64; 3], soft: f64) -> Option<([f64; 2], [f64; 3])> {
        let (q, n) = (self.to.map(|r| r[0] * p[0] + r[1] * p[1] + r[2] * p[2] + r[3]), self.n as f64);
        let (u, v, grain) = match self.lens {
            Lens::Flat(span, ..) => (q[0] / span * n + n / 2., q[1] / span * n + n / 2., span / n),
            Lens::Cone(zoom, _) if q[2] > 0. => (zoom * q[0] / q[2] + n / 2., zoom * q[1] / q[2] + n / 2., q[2] / zoom),
            Lens::Cone(..) => return None,
        };
        let (wide, [x0, x1, y0, y1]) = (soft / grain / 2., self.span.map(|c| c as f64));
        let reach = if wide < 0.5 { 2.5 } else { 6. * wide + 2.5 };
        let off = u + reach < x0 || u - reach > x1 || v + reach < y0 || v - reach > y1;
        (!off).then_some(([u, v], [q[2], grain, wide]))
    }

    #[inline]
    fn hid(&self, p: [f64; 3], soft: f64, slack: f64) -> f64 {
        let Some(([u, v], [z, grain, wide])) = self.spot(p, soft) else {
            return 0.;
        };
        let far = |v: f64| match self.lens {
            Lens::Flat(_, near, far) => near + v / 65535. * (far - near),
            Lens::Cone(zoom, k) => zoom * (65535. / v - 1.) * k,
        };
        let part = |l: usize, x: i64, y: i64| {
            let w = (self.n >> l) as i64;
            if x < 0 || y < 0 || x >= w || y >= w {
                return 0.;
            }
            let i = (y * w + x) as usize;
            let (n, lo, hi) = match l {
                0 => match u16::from_le_bytes([self.px[i * 2], self.px[i * 2 + 1]]) {
                    0 => return 0.,
                    v => (1, v, v),
                },
                _ => self.up[l - 1][i],
            };
            if n == 0 {
                return 0.;
            }
            let ((a, b), bias) = ((far(lo as f64), far(hi as f64)), slack * grain);
            let (near, back) = (a.min(b), a.max(b));
            let behind = match (back + bias < z, near + bias < z) {
                (true, _) => 1.,
                (false, false) => 0.,
                (false, true) => (z - bias - near) / (back - near),
            };
            behind * n as f64 / (1u64 << (2 * l)) as f64
        };
        let tap = |l: usize, (u, v): (f64, f64)| {
            let (a, b) = (u / (1u64 << l) as f64 - 0.5, v / (1u64 << l) as f64 - 0.5);
            let ((x, y), (fx, fy)) = ((a.floor() as i64, b.floor() as i64), (a.rem_euclid(1.), b.rem_euclid(1.)));
            let part = |ox: i64, oy: i64, w: f64| part(l, x + ox, y + oy) * w;
            part(0, 0, (1. - fx) * (1. - fy)) + part(1, 0, fx * (1. - fy)) + part(0, 1, (1. - fx) * fy) + part(1, 1, fx * fy)
        };
        if wide < 0.5 {
            return tap(0, (u, v));
        }
        let (l, top, w) = ((2. * wide).log2(), self.up.len(), [1., 2., 1.]);
        let tent = |l: usize| {
            let k = l.min(top).saturating_sub(1);
            let at = |i: usize| (i as f64 - 1.) * (1u64 << k) as f64 * (2. * wide - 1.).min(1.);
            (0..9)
                .map(|i| w[i % 3] * w[i / 3] * tap(k, (u + at(i % 3), v + at(i / 3))))
                .sum::<f64>()
                / 16.
        };
        tent(l as usize) * (1. - l.fract()) + tent(l as usize + 1) * l.fract()
    }
}

fn fine(s: &Sheet, c: &[[f64; 3]; 4]) -> f64 {
    s.mips.size().0 / (0..3).map(|i| (c[1][i] - c[0][i]).powi(2)).sum::<f64>().sqrt().max(1e-9)
}

#[inline]
pub fn seen(p: [f64; 3], e: &Eye, mid: (f64, f64)) -> (f64, f64) {
    let blur = if e.iris > 0. { e.soft(p[2]) * p[2] / e.zoom } else { 0. };
    (e.zoom * p[0] / p[2] + mid.0, blur)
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

    fn fall(&self, onto: &Sheet, from: &Sheet, pad: f64, e: &Eye, mid: (f64, f64)) -> Option<[[f64; 2]; 4]> {
        let (r, c, (w, h)) = (&onto.back[2], &from.back, from.mips.size());
        let n = [c[2][0] * e.zoom, c[2][1] * e.zoom, c[2][0] * mid.0 + c[2][1] * mid.1 + c[2][2]];
        let to = self.at.unwrap_or(self.way);
        let k = (0..3).map(|i| n[i] * to[i]).sum::<f64>() - self.at.map_or(0., |_| 1.);
        if k.abs() <= 1e-6 {
            return None;
        }
        let times = |a: &Flat, b: &Flat| [0, 1, 2].map(|i| [0, 1, 2].map(|j| (0..3).map(|m| a[i][m] * b[m][j]).sum::<f64>()));
        let lamp = [0, 1, 2].map(|i| [0, 1, 2].map(|j| if i == j { k } else { 0. } - to[i] * n[j]));
        let seen = [[1. / e.zoom, 0., -mid.0 / e.zoom], [0., 1. / e.zoom, -mid.1 / e.zoom], [0., 0., 1.]];
        let lit = times(&lamp, &seen);
        let lit = [0, 1, 2].map(|i| [0, 1, 2].map(|j| lit[i][j] + to[i] * r[j]));
        let back = flip(&times(c, &times(&[[e.zoom, 0., mid.0], [0., e.zoom, mid.1], [0., 0., 1.]], &lit)))?;
        let ends =
            [(-pad, -pad), (w + pad, -pad), (-pad, h + pad), (w + pad, h + pad)].map(|(u, v)| back.map(|b| b[0] * u + b[1] * v + b[2]));
        let (ahead, all) = (ends[0][2] > 0., ends.map(|g| [g[0] / g[2], g[1] / g[2]]));
        let kept = ends.iter().all(|g| g[2] != 0. && (g[2] > 0.) == ahead);
        (kept && all.iter().flatten().all(|v| v.abs() < 1e9)).then_some(all)
    }

    pub fn behind(&self, own: &Sheet, from: &Option<[[f64; 3]; 4]>, e: &Eye, mid: (f64, f64)) -> bool {
        let (Some(from), b, None) = (from, &own.back[2], own.depth) else {
            return false;
        };
        let me = [b[0] * e.zoom, b[1] * e.zoom, b[0] * mid.0 + b[1] * mid.1 + b[2]];
        let dot = |v: &[f64; 3]| (0..3).map(|i| me[i] * v[i]).sum::<f64>();
        let (lit, edge) = (self.at.map_or(dot(&self.way), |a| dot(&a) - 1.), 0.5 * dot(&me).sqrt());
        lit != 0. && from.iter().all(|c| (dot(c) - 1.) * lit.signum() <= edge)
    }

    pub fn sheds(&self, sheets: &[Sheet], e: &Eye, mid: (f64, f64)) -> Sheds {
        let (lod, casts) = (self.soft.max(1.).log2().round(), |s: &(usize, &Sheet)| {
            s.1.casts && s.1.depth.is_none()
        });
        let ends: Ends = sheets
            .iter()
            .map(|s| {
                let (fore, (w, h)) = (flip(&s.back)?, s.mips.size());
                Some([(0., 0.), (w, 0.), (0., h), (w, h)].map(|(u, v)| {
                    let q = fore.map(|r| r[0] * u + r[1] * v + r[2]);
                    [(q[0] - mid.0 * q[2]) / e.zoom, (q[1] - mid.1 * q[2]) / e.zoom, q[2]]
                }))
            })
            .collect();
        let blur = |z: f64| e.soft(z.max(e.near())) * z.max(e.near()) / e.zoom;
        let reach: Vec<f64> = sheets
            .iter()
            .zip(&ends)
            .map(|(s, c)| {
                if e.iris == 0. || s.takes == 0 {
                    return 0.;
                }
                let [a, b] = match (s.depth, c) {
                    (Some(d), _) => d.range(),
                    (None, Some(c)) => c.iter().fold([f64::MAX, f64::MIN], |r, c| [r[0].min(c[2]), r[1].max(c[2])]),
                    (None, None) => return 0.,
                };
                blur(a).max(blur(b))
            })
            .collect();
        let most = reach.iter().copied().fold(0., f64::max);
        let pad = |i: usize, b: f64| 3. * (lod.exp2() + ends[i].as_ref().filter(|_| b > 0.).map_or(0., |c| b * fine(&sheets[i], c))) + 1.;
        let lit = |i: usize| {
            let (Some((edge, _)), Some(at), Some(c)) = (self.cone, self.at, &ends[i]) else {
                return true;
            };
            let dot = |a: [f64; 3], b: [f64; 3]| (0..3).map(|k| a[k] * b[k]).sum::<f64>();
            let unit = |d: [f64; 3]| d.map(|v| v / dot(d, d).sqrt().max(1e-12));
            let turn = |a: [f64; 3], b: [f64; 3]| dot(a, b).clamp(-1., 1.).acos();
            let ((u, v), (w, h)) = (
                ([0, 1, 2].map(|k| c[1][k] - c[0][k]), [0, 1, 2].map(|k| c[2][k] - c[0][k])),
                sheets[i].mips.size(),
            );
            let n = unit([u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]]);
            let (to, gap) = (
                |p: &[f64; 3]| unit([0, 1, 2].map(|k| p[k] - at[k])),
                dot(n, [0, 1, 2].map(|k| at[k] - c[0][k])).abs(),
            );
            let (mid, spread) = (
                unit([0, 1, 2].map(|k| c.iter().map(|c| c[k] - at[k]).sum::<f64>())),
                pad(i, most) * (dot(u, u).sqrt() / w).max(dot(v, v).sqrt() / h),
            );
            let wide = c.iter().map(|p| turn(mid, to(p))).fold(0., f64::max) + (spread / gap).min(1.).asin();
            wide >= FRAC_PI_2 || turn(mid, self.way.map(|v| -v)) <= wide + edge.acos()
        };
        let shed = |(i, s): (usize, &Sheet)| {
            let all = self.shed(s, pad(i, most), e, mid).unwrap_or_default();
            let whole = [f64::MIN, f64::MAX, f64::MIN, f64::MAX];
            let around = if all.is_empty() { whole } else { bounds(&all) };
            (i, all, around)
        };
        let sheds: Vec<Shed> = sheets.iter().enumerate().filter(|s| casts(s) && lit(s.0)).map(shed).collect();
        let mut hull = vec![None; sheets.len()];
        for (i, _, around) in &sheds {
            hull[*i] = Some(*around);
        }
        let meets = |b: [f64; 4], s: [usize; 4]| {
            b[1] + 3. >= s[0] as f64 && b[0] - 3. <= s[1] as f64 && b[3] + 4. >= s[2] as f64 && b[2] - 4. <= s[3] as f64
        };
        let mut room = 32 * sheets.len();
        let onto = |(o, r): (usize, &Sheet)| {
            let kept: Vec<_> = match r.takes > 0 {
                true => sheets
                    .iter()
                    .enumerate()
                    .filter(|c| c.0 != o && hull[c.0].is_some_and(|b| meets(b, r.span)) && !self.behind(r, &ends[c.0], e, mid))
                    .map(|(i, c)| (i, r.depth.is_none().then(|| self.fall(r, c, pad(i, reach[o]), e, mid)).flatten()))
                    .filter(|(_, f)| f.as_ref().is_none_or(|f| meets(bounds(f), r.span)))
                    .collect(),
                false => vec![],
            };
            room = room.checked_sub(kept.len())?;
            Some(kept)
        };
        let falls = sheets.iter().enumerate().map(onto).collect();
        (lod, sheds, falls, ends)
    }

    #[inline]
    pub fn meets(&self, p: [f64; 3], (own, s): (usize, &Sheet), near: &[(usize, f64, f64)], (x, blur): (f64, f64)) -> bool {
        let other = |m: &Map| s.depth.is_none_or(|d| !std::ptr::eq(d, m.of as *const Depth));
        near.iter().any(|n| n.0 != own && !(x < n.1 || x > n.2))
            || self.maps.iter().any(|m| other(m) && m.spot(p, self.soft + blur).is_some())
            || self.glow.iter().any(|g| *g < 0.)
    }

    #[inline(never)]
    pub fn left(
        &self,
        p: [f64; 3],
        sheets: &[Sheet],
        own: usize,
        (lod, near, ends): (f64, &[(usize, f64, f64)], &Ends),
        e: &Eye,
        mid: (f64, f64),
    ) -> [f64; 3] {
        let (x, blur) = seen(p, e, mid);
        let other = |m: &&Map| sheets[own].depth.is_none_or(|d| !std::ptr::eq(d, m.of as *const Depth));
        let way = self.at.map_or(self.way, |a| [0, 1, 2].map(|i| a[i] - p[i]));
        let facing = sheets[own].depth.map_or(1., |d| d.facing(p, way, e, mid));
        if facing <= 0. {
            return [1.; 3];
        }
        let slack = 2. + 6. * (1. - facing / (0.3 + facing));
        let mut clear: f64 = self
            .maps
            .iter()
            .filter(other)
            .map(|m| 1. - m.hid(p, self.soft + blur, slack))
            .product();
        for &(i, ..) in near.iter().filter(|n| n.0 != own && !(x < n.1 || x > n.2)) {
            let s = &sheets[i];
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
                let wide = match &ends[i] {
                    Some(c) if blur > 0. => ((1u64 << lod as usize) as f64 + blur * fine(s, c)).log2(),
                    _ => lod,
                };
                clear *= 1. - s.mips.cover((t[0] / t[2], t[1] / t[2]), wide) * s.alpha;
                if clear == 0. {
                    break;
                }
            }
        }
        let fade = self.cone.map_or(1., |(a, b)| {
            let x = (0..3).map(|i| way[i] * self.way[i]).sum::<f64>() / (0..3).map(|i| way[i] * way[i]).sum::<f64>().sqrt();
            let t = ((x - a) / (b - a)).clamp(0., 1.);
            t * t * (3. - 2. * t)
        });
        let (hid, fill) = (self.dark * (1. - clear), |glow: f64| {
            (FILL / (FILL + facing * fade * glow)).powf(1. / 2.2)
        });
        if fade == 0. || hid == 0. && self.glow.iter().all(|g| *g >= 0.) {
            return [1.; 3];
        }
        self.glow
            .map(|g| 1. - hid * if sheets[own].depth.is_some() { 1. - fill(g) } else { fade })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{cast::Mips, space::plane};

    fn map(px: Vec<u8>, lens: Lens, span: [usize; 4]) -> Map {
        let n = (px.len() / 2).isqrt();
        Map {
            up: Arc::new(up(&px, n)),
            px: Arc::new(px),
            n,
            to: [[1., 0., 0., 0.], [0., 1., 0., 0.], [0., 0., 1., 0.]],
            lens,
            of: 0,
            span,
        }
    }

    // skipping clips whose shadow cannot reach a spot or cannot land on the lit clip gives exactly the same lighting as checking every clip
    #[test]
    fn shadows_fall_where_they_can() {
        let (mid, mips) = (
            (160., 90.),
            Mips::new(Arc::new(vec![255; 40 * 30 * 4]), (40, 30), [0, 0, 40, 30], [0; 4], true),
        );
        let e = Eye {
            view: [[1., 0., 0., -160.], [0., 1., 0., -90.], [0., 0., 1., 400.]],
            zoom: 400.,
            focus: 400.,
            iris: 0.,
            lens: 0.,
        };
        let sheet = |world: Mat, casts: bool| {
            let (back, span) = plane(&world, &e, (320, 180), (40., 30.)).unwrap();
            Sheet {
                mips: &mips,
                depth: None,
                casts,
                takes: 1,
                back,
                span,
                alpha: 1.,
                mul: false,
                cut: None,
                nth: 0,
            }
        };
        let turned = |deg: f64, at: [f64; 3]| {
            let (s, c) = deg.to_radians().sin_cos();
            sheet([[c, 0., s, at[0]], [0., 1., 0., at[1]], [-s, 0., c, at[2]]], true)
        };
        let (s, c) = (-80f64).to_radians().sin_cos();
        let sheets = [
            turned(0., [60., 40., 0.]),
            turned(50., [200., 90., -60.]),
            turned(-70., [120., 20., 150.]),
            turned(89., [250., 60., 30.]),
            sheet([[10., 0., 0., -40.], [0., 10. * c, 0., 120.], [0., 10. * s, 1., 300.]], false),
            sheet([[12., 0., 0., -80.], [0., 12., 0., -100.], [0., 0., 1., 400.]], false),
        ];
        let spots = [[-100., -150., 250.], [-80., -40., 399.9], [0., 0., 800.], [-90., -45., 400.]];
        let suns = [[0.3, -0.8, -0.5], [0., 0., -1.], [0.7, 0., 0.7], [1., 0., 0.]];
        let (mut dark, mut near, mut lit, mut few, mut many, mut cut) = (0, 0, 0, 0, 0, 0);
        let blurry = Eye { iris: 40., lens: 50., ..e };
        let aim = |a: [f64; 3]| {
            let d = [a[0] - 20., a[1], a[2] - 400.];
            d.map(|v| v / (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt())
        };
        let cone = |deg: f64| Some(((deg / 2.).to_radians().cos(), (deg * 0.4).to_radians().cos()));
        let spots = spots
            .into_iter()
            .flat_map(|a| [(Some(a), [0.; 3], None), (Some(a), aim(a), cone(30.)), (Some(a), aim(a), cone(90.))]);
        let lights = spots.chain(suns.map(|s| (None, s, None)));
        for ((at, way, cone), (e, sharp)) in lights.flat_map(|l| [(l, (&e, true)), (l, (&blurry, false))]) {
            for soft in [0., 6.] {
                let lamp = Lamp {
                    at,
                    way,
                    dark: 1.,
                    glow: [1.; 3],
                    soft,
                    cone,
                    maps: vec![],
                };
                let (lod, sheds, mine, ends) = lamp.sheds(&sheets, e, mid);
                cut += (sheds.len() < 4) as usize;
                let every = [0, 1, 2, 3].map(|i| (i, f64::MIN, f64::MAX));
                for i in (0..107 * 60 * 5).filter(|_| sharp) {
                    let ((x, y), z) = ((i % 107 * 3, i / 107 % 60 * 3), [150., 380., 420., 700., 3000.][i / 6420]);
                    let p = [(x as f64 + 0.5 - mid.0) * z / e.zoom, (y as f64 + 0.5 - mid.1) * z / e.zoom, z];
                    let some = super::near(&sheds, y);
                    let left = lamp.left(p, &sheets, i % 4, (lod, &some, &ends), e, mid);
                    assert_eq!(left, lamp.left(p, &sheets, i % 4, (lod, &every, &ends), e, mid));
                    (dark, near) = (dark + (left[0] < 1.) as usize, near + some.len());
                }
                for (own, i) in (0..6).flat_map(|o| (0..160 * 90).map(move |i| (o, i))) {
                    let (x, y) = (i % 160 * 2, i / 160 * 2);
                    let q = sheets[own].back.map(|b| b[0] * (x as f64 + 0.5) + b[1] * (y as f64 + 0.5) + b[2]);
                    let on = sheets[own].span;
                    if q[2] <= 0. || q[2] * e.near() > 1. || !(on[0]..on[1]).contains(&x) || !(on[2]..on[3]).contains(&y) {
                        continue;
                    }
                    let z = 1. / q[2];
                    let p = [(x as f64 + 0.5 - mid.0) * z / e.zoom, (y as f64 + 0.5 - mid.1) * z / e.zoom, z];
                    let ahead = |n: &(usize, f64, f64)| !lamp.behind(&sheets[own], &ends[n.0], e, mid);
                    let wide = super::near(&sheds, y);
                    let some = onto(&wide, mine[own].as_deref(), y);
                    let mut all = every.to_vec();
                    all.retain(ahead);
                    assert_eq!(onto(&wide, None, y), wide);
                    let left = lamp.left(p, &sheets, own, (lod, &some, &ends), e, mid);
                    assert_eq!(left, lamp.left(p, &sheets, own, (lod, &all, &ends), e, mid));
                    assert!(left == [1.; 3] || lamp.meets(p, (own, &sheets[own]), &some, seen(p, e, mid)));
                    (lit, few, many) = (lit + (left[0] < 1.) as usize, few + some.len(), many + wide.len());
                }
            }
        }
        assert!(dark > 1000 && near < 32 * 107 * 60 * 5 * 4 * 9 / 10, "{dark} {near}");
        assert!(lit > 1000 && few * 3 < many * 2 && cut > 0, "{lit} {few} {many} {cut}");
    }

    // a spot shadows only inside its cone, fading across the cone's soft edge like the light it gives a model, and leaves out the clips
    // whose shadow cannot fall inside it
    #[test]
    fn spots_shadow_inside_their_cone() {
        let (mid, mips) = (
            (160., 90.),
            Mips::new(Arc::new(vec![255; 40 * 30 * 4]), (40, 30), [0, 0, 40, 30], [0; 4], true),
        );
        let e = Eye {
            view: [[1., 0., 0., -160.], [0., 1., 0., -90.], [0., 0., 1., 400.]],
            zoom: 400.,
            focus: 400.,
            iris: 0.,
            lens: 0.,
        };
        let sheet = |world: Mat, casts: bool| Sheet {
            mips: &mips,
            depth: None,
            casts,
            takes: 1,
            back: plane(&world, &e, (320, 180), (40., 30.)).unwrap().0,
            span: [0, 320, 0, 180],
            alpha: 1.,
            mul: false,
            cut: None,
            nth: 0,
        };
        let sheets = [
            sheet([[1., 0., 0., 60.], [0., 1., 0., 40.], [0., 0., 1., 0.]], true),
            sheet([[12., 0., 0., -80.], [0., 12., 0., -100.], [0., 0., 1., 400.]], false),
        ];
        let (s, c) = 40f64.to_radians().sin_cos();
        let shadow = |deg: f64| {
            let lamp = Lamp {
                at: Some([-80., -35., 100.]),
                way: [-s, 0., -c],
                dark: 1.,
                glow: [1.; 3],
                soft: 0.,
                cone: Some(((deg / 2.).to_radians().cos(), (deg * 0.4).to_radians().cos())),
                maps: vec![],
            };
            let (lod, sheds, mine, ends) = lamp.sheds(&sheets, &e, mid);
            let left = lamp.left([-80., -35., 800.], &sheets, 1, (lod, &[(0, f64::MIN, f64::MAX)], &ends), &e, mid);
            (left[0], sheds.len() + mine[1].as_ref().map_or(0, Vec::len))
        };
        assert_eq!(shadow(10.), (1., 0));
        assert_eq!(shadow(120.), (0., 2));
        assert!(shadow(90.).0 > 0.2 && shadow(90.).0 < 0.6, "{:?}", shadow(90.));
    }

    // a clip that lies wholly behind another, as seen from the light, casts nothing on it, so a lit wall stays clean where the roof meets it
    #[test]
    fn faces_behind_cast_nothing() {
        let (mid, mips) = (
            (160., 90.),
            Mips::new(Arc::new(vec![255; 40 * 30 * 4]), (40, 30), [0, 0, 40, 30], [0; 4], true),
        );
        let e = Eye {
            view: [[1., 0., 0., -160.], [0., 1., 0., -90.], [0., 0., 1., 400.]],
            zoom: 400.,
            focus: 400.,
            iris: 0.,
            lens: 0.,
        };
        let sheet = |world: Mat| Sheet {
            mips: &mips,
            depth: None,
            casts: true,
            takes: 1,
            back: plane(&world, &e, (320, 180), (40., 30.)).unwrap().0,
            span: [0, 320, 0, 180],
            alpha: 1.,
            mul: false,
            cut: None,
            nth: 0,
        };
        let sheets = [
            sheet([[1., 0., 0., 140.], [0., 1., 0., 120.], [0., 0., 1., 0.]]),
            sheet([[1., 0., 0., 140.], [0., 0., 1., 120.], [0., 1., 0., 0.]]),
        ];
        let wall = |way: [f64; 3], soft: f64| {
            let lamp = Lamp {
                at: None,
                way,
                dark: 1.,
                glow: [1.; 3],
                soft,
                cone: None,
                maps: vec![],
            };
            let (lod, _, _, ends) = lamp.sheds(&sheets, &e, mid);
            let mut near = vec![(1, f64::MIN, f64::MAX)];
            near.retain(|n| !lamp.behind(&sheets[0], &ends[n.0], &e, mid));
            (1..40)
                .map(|d| lamp.left([0., 30. + d as f64 / 4., 400.], &sheets, 0, (lod, &near, &ends), &e, mid)[0])
                .fold(1., f64::min)
        };
        for soft in [0., 3., 6., 12.] {
            assert_eq!(wall([0.3, -0.8, -0.52], soft), 1.);
            assert!(wall([0.3, -0.8, 0.52], soft) < 0.5);
        }
    }

    // a shadow on a clip out of focus is as soft as the clip, and stays sharp on one in focus
    #[test]
    fn shadows_blur_with_what_they_fall_on() {
        let (mid, mips) = (
            (160., 90.),
            Mips::new(Arc::new(vec![255; 40 * 30 * 4]), (40, 30), [0, 0, 40, 30], [0; 4], true),
        );
        let sharp = Eye {
            view: [[1., 0., 0., -160.], [0., 1., 0., -90.], [0., 0., 1., 400.]],
            zoom: 400.,
            focus: 400.,
            iris: 0.,
            lens: 50.,
        };
        let sheet = |world: Mat, casts: bool| Sheet {
            mips: &mips,
            depth: None,
            casts,
            takes: 1,
            back: plane(&world, &sharp, (320, 180), (40., 30.)).unwrap().0,
            span: [0, 320, 0, 180],
            alpha: 1.,
            mul: false,
            cut: None,
            nth: 0,
        };
        let sheets = [
            sheet([[1., 0., 0., 60.], [0., 1., 0., 40.], [0., 0., 1., 0.]], true),
            sheet([[12., 0., 0., -80.], [0., 12., 0., -100.], [0., 0., 1., 400.]], false),
        ];
        let lamp = Lamp {
            at: None,
            way: [0., 0., -1.],
            dark: 1.,
            glow: [1.; 3],
            soft: 0.,
            cone: None,
            maps: vec![],
        };
        let edge = |e: &Eye| {
            let (lod, _, _, ends) = lamp.sheds(&sheets, e, mid);
            let left = |x: f64| lamp.left([x - 160., -35., 800.], &sheets, 1, (lod, &[(0, f64::MIN, f64::MAX)], &ends), e, mid)[0];
            (0..160)
                .map(|x| left(80. + x as f64 / 4.))
                .filter(|l| *l > 0.05 && *l < 0.95)
                .count()
        };
        let blurry = Eye { iris: 40., ..sharp };
        assert!(edge(&sharp) >= 1 && edge(&blurry) > 4 * edge(&sharp));
    }

    // a 3d model's soft shadow fades evenly across its edge instead of in rings, and is even along a slanted edge instead of streaked
    #[test]
    fn soft_shadows_of_models_fade_evenly() {
        let px: Vec<u8> = (0..64 * 64)
            .flat_map(|i| if i % 64 < 32 { 1000u16 } else { 0 }.to_le_bytes())
            .collect();
        let m = map(px.clone(), Lens::Flat(64., 0., 100.), inked(&px, 64));
        let fade: Vec<f64> = (0..129).map(|x| m.hid([x as f64 / 4. - 16., 0.3, 90.], 10., 2.)).collect();
        assert!(fade[0] > 0.99 && fade[128] < 0.01);
        assert!(fade.windows(2).all(|w| w[1] < w[0] || w[0] > 0.99 || w[1] < 0.01), "{fade:?}");
        let near = |soft: f64| m.hid([0.3, 0.3, 90.], soft, 2.);
        assert!((near(0.999) - near(1.001)).abs() < 0.01, "{} {}", near(0.999), near(1.001));
        let (a, b) = (25f64.to_radians().cos(), 25f64.to_radians().sin());
        let px: Vec<u8> = (0..256 * 256)
            .flat_map(|i| {
                let (x, y) = ((i % 256) as f64 - 127.5, (i / 256) as f64 - 127.5);
                if x * a + y * b < 0. { 1000u16 } else { 0 }.to_le_bytes()
            })
            .collect();
        let m = map(px.clone(), Lens::Flat(256., 0., 100.), inked(&px, 256));
        for d in [-5., -2.5, 0., 2.5, 5.] {
            let along = (0..241).map(|t| m.hid([d * a - (t as f64 / 2. - 60.) * b, d * b + (t as f64 / 2. - 60.) * a, 90.], 10., 2.));
            let (lo, hi) = along.fold((1f64, 0f64), |r, h| (r.0.min(h), r.1.max(h)));
            assert!(hi - lo < 0.05, "{d} {lo} {hi}");
        }
    }

    // checking only the drawn part of a 3d model's shadow gives exactly the same shadow as checking all of it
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
