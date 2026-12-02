use crate::{
    lut::spread,
    space::{Eye, Flat},
};
use std::sync::Arc;

pub struct Mips(Vec<(Arc<Vec<u8>>, Vec<Option<bool>>, usize, usize)>);

fn even(base: &[u8], wide: usize, l: usize, was: &[Option<bool>], (w, h): (usize, usize)) -> Vec<Option<bool>> {
    let nw = w.div_ceil(2);
    let (mut out, at) = (vec![None; nw * h.div_ceil(2)], |x: usize, y: usize| {
        &base[((y << l) * wide + (x << l)) * 4..][..4]
    });
    let fill = |from: usize, rows: &mut [Option<bool>]| {
        for (y, row) in (from / nw..).zip(rows.chunks_exact_mut(nw)) {
            for (x, f) in row.iter_mut().enumerate() {
                let (one, kids) = (
                    at(x * 2, y * 2),
                    [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(ox, oy)| (x * 2 + ox, y * 2 + oy)),
                );
                let mut kids = kids.iter().filter(|k| k.0 < w && k.1 < h);
                let same = kids.all(|&(kx, ky)| {
                    let s = at(kx, ky);
                    (was.is_empty() || was[ky * w + kx].is_some()) && s[3] == one[3] && (s[3] == 0 || s == one)
                });
                *f = same.then_some(one[3] > 0);
            }
        }
    };
    match out.len() < 1 << 14 {
        true => fill(0, &mut out),
        false => spread(&mut out, nw, fill),
    }
    out
}

fn halve(px: &[u8], (w, h): (usize, usize)) -> (Vec<u8>, usize, usize) {
    let (nw, nh) = (w.div_ceil(2), h.div_ceil(2));
    let mut out = vec![0; nw * nh * 4];
    let fill = |from: usize, rows: &mut [u8]| {
        for (y, row) in (from / (nw * 4)..).zip(rows.chunks_exact_mut(nw * 4)) {
            for (x, d) in row.chunks_exact_mut(4).enumerate() {
                let mut sum = [0u32; 4];
                for (sx, sy) in [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(ox, oy)| (x * 2 + ox, y * 2 + oy)) {
                    if sx < w && sy < h {
                        let s = &px[(sy * w + sx) * 4..][..4];
                        for i in 0..3 {
                            sum[i] += s[i] as u32 * s[3] as u32;
                        }
                        sum[3] += s[3] as u32;
                    }
                }
                if sum[3] > 0 {
                    d.copy_from_slice(&[0, 1, 2, 3].map(|i| if i < 3 { sum[i] / sum[3] } else { (sum[3] + 2) / 4 } as u8));
                }
            }
        }
    };
    match nw * nh < 1 << 14 {
        true => fill(0, &mut out),
        false => spread(&mut out, nw * 4, fill),
    }
    (out, nw, nh)
}

fn fetch(px: &[u8], (w, h): (usize, usize), (u, v): (f64, f64), m: f64) -> [f64; 4] {
    let (ux, vy) = (u.floor(), v.floor());
    let ((fx, fy), (x, y)) = ((u - ux, v - vy), (ux as i64, vy as i64));
    let at = |sx: i64, sy: i64, part: f64| {
        if sx < 0 || sy < 0 || sx >= w as i64 || sy >= h as i64 {
            return [0.; 4];
        }
        let s = &px[(sy as usize * w + sx as usize) * 4..][..4];
        let part = part * m * s[3] as f64;
        [s[0] as f64 * part, s[1] as f64 * part, s[2] as f64 * part, part]
    };
    let (a, b) = (at(x, y, (1. - fx) * (1. - fy)), at(x + 1, y, fx * (1. - fy)));
    let (c, d) = (at(x, y + 1, (1. - fx) * fy), at(x + 1, y + 1, fx * fy));
    [0, 1, 2, 3].map(|i| a[i] + b[i] + (c[i] + d[i]))
}

impl Mips {
    pub fn new(px: Arc<Vec<u8>>, (w, h): (usize, usize)) -> Self {
        let mut all = vec![(px.clone(), vec![], w, h)];
        while let Some((low, was, lw, lh)) = all.last()
            && (*lw).max(*lh) > 1
        {
            let (same, (small, nw, nh)) = (even(&px, w, all.len() - 1, was, (*lw, *lh)), halve(low, (*lw, *lh)));
            all.push((Arc::new(small), same, nw, nh));
        }
        Self(all)
    }

    pub fn size(&self) -> (f64, f64) {
        (self.0[0].2 as f64, self.0[0].3 as f64)
    }

    fn flat(&self, (u, v): (f64, f64), (ru, rv): (f64, f64)) -> Option<&[u8]> {
        let l = ((ru.max(rv) * 2.).ceil() as usize).next_power_of_two().trailing_zeros() as usize;
        let ((px, same, w, h), l, (sw, sh)) = (&self.0[l.min(self.0.len() - 1)], l.min(self.0.len() - 1), self.size());
        let edge = |a: f64, n: usize| ((a.max(0.) as usize) >> l).min(n - 1);
        let ((x0, x1), (y0, y1)) = ((edge(u - ru, *w), edge(u + ru, *w)), (edge(v - rv, *h), edge(v + rv, *h)));
        let (at, inked) = (|x: usize, y: usize| &px[(y * w + x) * 4..][..4], (*same.get(y0 * w + x0)?)?);
        let whole = u >= ru && v >= rv && u + ru <= sw && v + rv <= sh && ((x1 + 1) << l) as f64 <= sw && ((y1 + 1) << l) as f64 <= sh;
        let all = (y0..y1 + 1).all(|y| (x0..x1 + 1).all(|x| same[y * w + x] == Some(inked) && (!inked || at(x, y) == at(x0, y0))));
        (all && (!inked || whole)).then(|| at(x0, y0))
    }

    fn reach(&self, ax: (f64, f64), ay: (f64, f64), most: f64) -> ((f64, f64), f64, f64) {
        let (la, lb) = ((ax.0 * ax.0 + ax.1 * ax.1).sqrt(), (ay.0 * ay.0 + ay.1 * ay.1).sqrt());
        let (long, major, minor) = if la > lb { (ax, la, lb) } else { (ay, lb, la) };
        let n = (major / minor.max(1e-9)).ceil().clamp(1., most);
        let lod = (major / n).max(minor).max(1.).log2().min(self.0.len() as f64 - 1.);
        (long, n, if most > 2. { lod } else { lod.round() })
    }

    fn tap(&self, (u, v): (f64, f64), (long, n, lod): ((f64, f64), f64, f64)) -> [f64; 4] {
        let mut sum = [0.; 4];
        for j in 0..n as usize {
            let s = (j as f64 + 0.5) / n - 0.5;
            let (pu, pv) = (u + long.0 * s, v + long.1 * s);
            for (l, m) in [(lod as usize, 1. - lod.fract()), (lod as usize + 1, lod.fract())] {
                if m > 0. {
                    let ((px, _, w, h), k) = (&self.0[l], 1. / (1u64 << l) as f64);
                    let t = fetch(px, (*w, *h), (pu * k - 0.5, pv * k - 0.5), m);
                    sum = [0, 1, 2, 3].map(|i| sum[i] + t[i]);
                }
            }
        }
        sum
    }
}

pub struct Sheet<'a> {
    pub mips: &'a Mips,
    pub back: Flat,
    pub span: [usize; 4],
    pub alpha: f64,
    pub mul: bool,
}

pub fn cast<'a>(
    rows: &mut [u8],
    (top, pw): (usize, usize),
    sheets: &'a [Sheet],
    e: &Eye,
    (shot, shots, taps): (usize, usize, usize),
    lean: bool,
) {
    let all = taps * shots;
    let spot = |j: usize| {
        let i = (j * shots + shot) as f64 + 0.5;
        (2. * (i * 0.7548776662).fract() - 1., 2. * (i * 0.569840291).fract() - 1.)
    };
    let (iris, grain): (Vec<(f64, f64)>, _) = ((0..taps).map(spot).collect(), 1. / (all as f64).sqrt());
    let mut hits: Vec<(f64, [f64; 4], &Sheet)> = vec![];
    for (y, row) in (top..).zip(rows.chunks_exact_mut(pw * 4)) {
        let seen = |s: &'a Sheet| {
            let (b, lim) = (&s.back[2], 1. / e.near());
            let q = b[1] * (y as f64 + 0.5) + b[2];
            let (a, z) = match b[0] == 0. {
                true => (0., if q > 0. && q * e.near() <= 1. { f64::MAX } else { 0. }),
                false => (
                    (-q / b[0]).min((lim - q) / b[0]).floor() - 1.,
                    (-q / b[0]).max((lim - q) / b[0]).ceil() + 1.,
                ),
            };
            (s, s.span[0].max(a.max(0.) as usize), s.span[1].min(z.max(0.) as usize))
        };
        let on: Vec<_> = sheets.iter().filter(|s| (s.span[2]..s.span[3]).contains(&y)).map(seen).collect();
        let (x0, x1) = on.iter().fold((usize::MAX, 0), |(a, b), s| (a.min(s.1), b.max(s.2)));
        for x in x0..x1.max(x0) {
            hits.clear();
            for (s, ..) in on.iter().filter(|s| (s.1..s.2).contains(&x)) {
                let (b, (sx, sy)) = (&s.back, (x as f64 + 0.5, y as f64 + 0.5));
                let q = [0, 1, 2].map(|r| b[r][0] * sx + b[r][1] * sy + b[r][2]);
                if q[2] <= 0. || q[2] * e.near() > 1. {
                    continue;
                }
                let (z, (w, h)) = (1. / q[2], s.mips.size());
                let ((u, v), soft) = ((q[0] * z, q[1] * z), e.soft(z));
                let ax = ((b[0][0] - u * b[2][0]) * z, (b[1][0] - v * b[2][0]) * z);
                let ay = ((b[0][1] - u * b[2][1]) * z, (b[1][1] - v * b[2][1]) * z);
                let ((wide, far), (du, dv)) = (
                    ((soft * grain).max(1.), soft / 2.),
                    (ax.0.abs() + ay.0.abs(), ax.1.abs() + ay.1.abs()),
                );
                let (ru, rv) = (du * (wide + far) + 1., dv * (wide + far) + 1.);
                if u < -ru || v < -rv || u > w + ru || v > h + rv {
                    continue;
                }
                let texel = ((ax.0.abs() + ax.1.abs()).max(ay.0.abs() + ay.1.abs()) * wide).max(1.).ceil() as usize;
                let (pad, lee) = (1.5 * texel.next_power_of_two() as f64, far + wide / 2.);
                let ink = match s.mips.flat((u, v), (du * lee + pad, dv * lee + pad)) {
                    Some(c) if c[3] == 0 => continue,
                    Some(c) => {
                        let a = c[3] as f64 / 255.;
                        [c[0] as f64 * a, c[1] as f64 * a, c[2] as f64 * a, a]
                    }
                    None => {
                        let (ax, ay, mut ink) = ((ax.0 * wide, ax.1 * wide), (ay.0 * wide, ay.1 * wide), [0.; 4]);
                        let lens = if soft > 1. { &iris[..] } else { &[(0., 0.)] };
                        let most = match (lean, soft > 1.) {
                            (true, _) => 1.,
                            (false, true) => 2.,
                            (false, false) => 8.,
                        };
                        let (reach, ring) = (s.mips.reach(ax, ay, most), far / wide);
                        for (ox, oy) in lens {
                            let (ox, oy) = (ox * ring, oy * ring);
                            let t = s.mips.tap((u + ax.0 * ox + ay.0 * oy, v + ax.1 * ox + ay.1 * oy), reach);
                            ink = [0, 1, 2, 3].map(|i| ink[i] + t[i]);
                        }
                        ink.map(|v| v / (255. * reach.1 * lens.len() as f64))
                    }
                };
                if ink[3] > 0. {
                    let at = hits.iter().rposition(|h| h.0 >= z * (1. - 1e-7)).map_or(0, |i| i + 1);
                    hits.insert(at, (z, ink, s));
                }
            }
            let d = &mut row[x * 4..][..4];
            for (_, ink, s) in &hits {
                for i in 0..3 {
                    let tone = if s.mul {
                        ink[i] * (d[i] as f64 + 255. - d[3] as f64) / 255.
                    } else {
                        ink[i]
                    };
                    d[i] = (tone * s.alpha + d[i] as f64 * (1. - ink[3] * s.alpha)).round() as u8;
                }
                d[3] = (d[3] as f64 + (255. - d[3] as f64) * ink[3] * s.alpha).round() as u8;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // A footprint that lies wholly on one colour, or wholly on clear pixels, is known without sampling.
    // One that crosses the edge of the colour, or hangs over the edge of the picture, is not.
    #[test]
    fn flat_regions_are_known() {
        let px: Vec<u8> = (0..64 * 64)
            .flat_map(|i| if i % 64 < 32 { [9, 8, 7, 255] } else { [0; 4] })
            .collect();
        let mips = Mips::new(Arc::new(px), (64, 64));
        assert_eq!(mips.flat((16., 32.), (4., 4.)), Some(&[9, 8, 7, 255][..]));
        assert_eq!(mips.flat((48., 32.), (4., 4.)).map(|c| c[3]), Some(0));
        assert_eq!(mips.flat((62., 32.), (4., 4.)).map(|c| c[3]), Some(0));
        assert_eq!(mips.flat((32., 32.), (4., 4.)), None);
        assert_eq!(mips.flat((2., 32.), (4., 4.)), None);
    }
}
