use crate::{
    lut::spread,
    pixels::{shown, shows},
    shade::{Lamp, Sheds, near, onto, seen},
    space::{Eye, Flat},
};
use std::sync::{
    Arc, OnceLock,
    atomic::{AtomicBool, Ordering},
};

const STEP: usize = 16;
const FEW: usize = 4;

type Level = (Arc<Vec<u8>>, Vec<Option<bool>>, (usize, usize), [usize; 4], [usize; 4]);

pub struct Mips(Vec<Level>, bool);

const CLEAR: [u8; 4] = [0; 4];
pub const HOLE: usize = 32;

fn slip(x: i64, from: usize, gone: usize) -> i64 {
    (x - gone as i64).max(x.min(from as i64))
}

fn past(u: f64, from: usize, gone: usize) -> usize {
    let x = u.floor() as i64;
    (x - slip(x, from, gone)) as usize
}

fn spot(l: &Level, x: usize, y: usize) -> Option<usize> {
    let ([x0, y0, w, h], [p, q, r, s]) = (l.3, l.4);
    let (x, y) = (slip(x as i64, p, r) as usize, slip(y as i64, q, s) as usize);
    let (dx, dy) = (x.wrapping_sub(x0), y.wrapping_sub(y0));
    (dx < w && dy < h).then_some(dy.wrapping_mul(w).wrapping_add(dx))
}

fn texel(l: &Level, x: usize, y: usize) -> &[u8] {
    spot(l, x, y).map_or(&CLEAR, |i| &l.0[i * 4..][..4])
}

fn flag(l: &Level, x: usize, y: usize) -> Option<bool> {
    spot(l, x, y).map_or(Some(false), |i| l.1[i])
}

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

fn alike<'a>(
    at: impl Fn(usize, usize) -> &'a [u8] + Sync,
    was: impl Fn(usize, usize) -> bool + Sync,
    (w, h): (usize, usize),
    to: [usize; 4],
) -> Vec<Option<bool>> {
    let (nw, mut out) = (to[2], vec![None; to[2] * to[3]]);
    let fill = |from: usize, rows: &mut [Option<bool>]| {
        for (y, row) in (to[1] + from / nw.max(1)..).zip(rows.chunks_exact_mut(nw.max(1))) {
            for (x, f) in (to[0]..).zip(row.iter_mut()) {
                let (one, kids) = (
                    at(x * 2, y * 2),
                    [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(ox, oy)| (x * 2 + ox, y * 2 + oy)),
                );
                let mut kids = kids.iter().filter(|k| k.0 < w && k.1 < h);
                let same = kids.all(|&(kx, ky)| {
                    let s = at(kx, ky);
                    was(kx, ky) && s[3] == one[3] && (s[3] == 0 || s == one)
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

fn shrink(px: &[u8], [x0, y0, w, h]: [usize; 4]) -> (Vec<u8>, [usize; 4]) {
    let to = [x0 / 2, y0 / 2, (x0 + w).div_ceil(2) - x0 / 2, (y0 + h).div_ceil(2) - y0 / 2];
    let nw = to[2];
    let mut out = vec![0; nw * to[3] * 4];
    let fill = |from: usize, rows: &mut [u8]| {
        for (y, row) in (to[1] + from / (nw * 4).max(1)..).zip(rows.chunks_exact_mut((nw * 4).max(1))) {
            for (x, d) in (to[0]..).zip(row.chunks_exact_mut(4)) {
                let mut sum = [0u32; 4];
                for (sx, sy) in [(0, 0), (1, 0), (0, 1), (1, 1)].map(|(ox, oy)| (x * 2 + ox, y * 2 + oy)) {
                    let (dx, dy) = (sx.wrapping_sub(x0), sy.wrapping_sub(y0));
                    if dx < w && dy < h {
                        let s = &px[(dy * w + dx) * 4..][..4];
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
    match out.len() < 1 << 16 {
        true => fill(0, &mut out),
        false => spread(&mut out, nw * 4, fill),
    }
    (out, to)
}

pub(crate) fn halve(px: &[u8], (w, h): (usize, usize)) -> Vec<u8> {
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
    out
}

#[inline(always)]
fn fetch(px: &[u8], (w, h): (usize, usize), (u, v): (f64, f64), (x0, y0): (usize, usize), m: f64) -> [f64; 4] {
    let (ux, vy) = (u.floor(), v.floor());
    let ((fx, fy), (x, y)) = ((u - ux, v - vy), (ux as i64 - x0 as i64, vy as i64 - y0 as i64));
    if x < -1 || y < -1 || x >= w as i64 || y >= h as i64 {
        return [0.; 4];
    }
    let ink = |s: &[u8], part: f64| {
        if s[3] == 0 && part.is_finite() {
            return [0.; 4];
        }
        let part = part * m * s[3] as f64;
        [s[0] as f64 * part, s[1] as f64 * part, s[2] as f64 * part, part]
    };
    let at = |sx: i64, sy: i64, part: f64| match sx < 0 || sy < 0 || sx >= w as i64 || sy >= h as i64 {
        true => [0.; 4],
        false => ink(&px[(sy as usize * w + sx as usize) * 4..][..4], part),
    };
    let parts = [(1. - fx) * (1. - fy), fx * (1. - fy), (1. - fx) * fy, fx * fy];
    let [a, b, c, d] = match x >= 0 && y >= 0 && x + 1 < w as i64 && y + 1 < h as i64 {
        true => {
            let (top, low) = (
                &px[(y as usize * w + x as usize) * 4..][..8],
                &px[((y as usize + 1) * w + x as usize) * 4..][..8],
            );
            [
                ink(&top[..4], parts[0]),
                ink(&top[4..], parts[1]),
                ink(&low[..4], parts[2]),
                ink(&low[4..], parts[3]),
            ]
        }
        false => [
            at(x, y, parts[0]),
            at(x + 1, y, parts[1]),
            at(x, y + 1, parts[2]),
            at(x + 1, y + 1, parts[3]),
        ],
    };
    [0, 1, 2, 3].map(|i| a[i] + b[i] + (c[i] + d[i]))
}

fn tuck(low: Vec<Level>, (w, h): (usize, usize), hole: [usize; 4]) -> Vec<Level> {
    let steps = HOLE.trailing_zeros() as usize;
    let at = |(l, (px, same, _, at, _)): (usize, Level)| (px, same, (w.div_ceil(1 << l), h.div_ceil(1 << l)), at, hole.map(|v| v >> l));
    let mut all: Vec<Level> = low.into_iter().take(steps + 1).enumerate().map(at).collect();
    if let Some(top) = all.pop() {
        let (w, h) = top.2;
        let (px, same) = (0..w * h)
            .map(|i| (texel(&top, i % w, i / w).as_chunks::<4>().0[0], flag(&top, i % w, i / w)))
            .unzip::<_, _, Vec<_>, Vec<_>>();
        all.push((Arc::new(px.into_flattened()), same, (w, h), [0, 0, w, h], [0; 4]));
    }
    all
}

impl Mips {
    pub fn new(px: Arc<Vec<u8>>, (w, h): (usize, usize), [x, y, cw, ch]: [usize; 4], hole: [usize; 4], deep: bool) -> Self {
        let whole = [x, y, cw, ch] == [0, 0, w, h];
        let mut all = match hole == [0; 4] {
            true => vec![(px.clone(), vec![], (w, h), [x, y, cw, ch], hole)],
            false => tuck(Self::new(px.clone(), (cw, ch), [0, 0, cw, ch], [0; 4], true).0, (w, h), hole),
        };
        while let Some((low, was, (lw, lh), at, _)) = all.last()
            && deep
            && (*lw).max(*lh) > 1
            && (*lw).min(*lh) > 0
        {
            let (l, size, half) = (all.len() - 1, (*lw, *lh), (lw.div_ceil(2), lh.div_ceil(2)));
            let ((small, to), same) = match whole {
                true => ((halve(low, size), [0, 0, half.0, half.1]), even(&px, w, l, was, size)),
                false => {
                    let (small, to) = shrink(low, *at);
                    let same = alike(
                        |a, b| texel(&all[0], a << l, b << l),
                        |a, b| l == 0 || flag(&all[l], a, b).is_some(),
                        size,
                        to,
                    );
                    ((small, to), same)
                }
            };
            all.push((Arc::new(small), same, half, to, [0; 4]));
        }
        Self(all, whole)
    }

    pub fn size(&self) -> (f64, f64) {
        let (w, h) = self.0[0].2;
        (w as f64, h as f64)
    }

    pub(crate) fn ink(&self) -> [f64; 4] {
        let ([x, y, w, h], [_, _, r, s]) = (self.0[0].3, self.0[0].4);
        [x, y, x + w + r, y + h + s].map(|v| v as f64)
    }

    pub fn cut(&self, [left, top, w, h]: [usize; 4], key: impl Fn(f64, f64) -> f64 + Sync) -> Self {
        let mut own = vec![0; w * h * 4];
        spread(&mut own, w * 4, |from, rows| {
            for (i, d) in (from / 4..).zip(rows.chunks_exact_mut(4)) {
                let (x, y) = (left + i % w, top + i / w);
                d.copy_from_slice(texel(&self.0[0], x, y));
                d[3] = (d[3] as f64 * key(x as f64 + 0.5, y as f64 + 0.5)).round() as u8;
            }
        });
        Self::new(Arc::new(own), self.0[0].2, [left, top, w, h], [0; 4], true)
    }

    fn blank(&self, [[u0, u1], [v0, v1]]: [[f64; 2]; 2]) -> (usize, usize) {
        let ((w, h), top) = (self.size(), self.0.len() - 1);
        if u1 < 0. || v1 < 0. || u0 >= w || v0 >= h {
            return (1, 1);
        }
        let l = ((u1 - u0).min(v1 - v0) / 2.).log2().ceil().min(top as f64) as usize;
        let (level, (lw, lh)) = (&self.0[l], self.0[l].2);
        let cell = |a: f64, n: usize| ((a.max(0.) as usize) >> l).min(n.saturating_sub(1));
        let ((x0, x1), (y0, y1)) = ((cell(u0, lw), cell(u1, lw)), (cell(v0, lh), cell(v1, lh)));
        let cells = (y0..y1 + 1).flat_map(|y| (x0..x1 + 1).map(move |x| (x, y)));
        (
            cells.filter(|&(x, y)| l > 0 && flag(level, x, y) == Some(false)).count(),
            (x1 - x0 + 1) * (y1 - y0 + 1),
        )
    }

    fn dot(&self, x: usize, y: usize) -> [f64; 4] {
        let (px, _, (w, _), ..) = &self.0[0];
        let s = if self.1 {
            &px[(y * w + x) * 4..][..4]
        } else {
            texel(&self.0[0], x, y)
        };
        let a = s[3] as f64 / 255.;
        [s[0] as f64 * a, s[1] as f64 * a, s[2] as f64 * a, a]
    }

    pub fn cover(&self, (u, v): (f64, f64), lod: f64) -> f64 {
        let lod = lod.min(self.0.len() as f64 - 1.);
        let ((w, h), k) = (self.0[lod as usize].2, 1. / (1u64 << lod as usize) as f64);
        if u * k < -2. || v * k < -2. || u * k > w as f64 + 2. || v * k > h as f64 + 2. {
            return 0.;
        }
        self.tap((u, v), ((0., 0.), 1., lod))[3] / 255.
    }

    fn flat(&self, at: (f64, f64), reach: (f64, f64)) -> Option<&[u8]> {
        match (self.1, self.0[0].4[2]) {
            (true, _) => self.flat_in::<false>(at, reach),
            (false, 0) => self.flat_in::<true>(at, reach),
            _ => self.flat_by(at, reach),
        }
    }

    #[inline(always)]
    fn flat_in<const CUT: bool>(&self, (u, v): (f64, f64), (ru, rv): (f64, f64)) -> Option<&[u8]> {
        let l = ((ru.max(rv) * 2.).ceil() as usize).next_power_of_two().trailing_zeros() as usize;
        let ((px, same, (w, h), [ox, oy, cw, ch], _), l, (sw, sh)) =
            (&self.0[l.min(self.0.len() - 1)], l.min(self.0.len() - 1), self.size());
        let edge = |a: f64, n: usize| ((a.max(0.) as usize) >> l).min(n.saturating_sub(1));
        let ((x0, x1), (y0, y1)) = ((edge(u - ru, *w), edge(u + ru, *w)), (edge(v - rv, *h), edge(v + rv, *h)));
        if CUT && l > 0 && (x1 < *ox || y1 < *oy || x0 >= ox + cw || y0 >= oy + ch) {
            return Some(&CLEAR);
        }
        if CUT && (x0 < *ox || y0 < *oy || x1 >= ox + cw || y1 >= oy + ch) {
            return self.flat_by((u, v), (ru, rv));
        }
        let (wide, (ox, oy)) = if CUT { (cw, (*ox, *oy)) } else { (w, (0, 0)) };
        let spot = |x: usize, y: usize| (y - oy) * wide + x - ox;
        let (at, inked) = (|x: usize, y: usize| &px[spot(x, y) * 4..][..4], (*same.get(spot(x0, y0))?)?);
        let whole = u >= ru && v >= rv && u + ru <= sw && v + rv <= sh && ((x1 + 1) << l) as f64 <= sw && ((y1 + 1) << l) as f64 <= sh;
        let one = self.0.last().is_some_and(|top| top.1.first().is_some_and(Option::is_some));
        let mut all = true;
        'scan: for y in if one { y0..y0 } else { y0..y1 + 1 } {
            for x in x0..x1 + 1 {
                if same[spot(x, y)] != Some(inked) || (inked && at(x, y) != at(x0, y0)) {
                    all = false;
                    break 'scan;
                }
            }
        }
        (all && (!inked || whole)).then(|| at(x0, y0))
    }

    #[inline(never)]
    fn flat_by(&self, (u, v): (f64, f64), (ru, rv): (f64, f64)) -> Option<&[u8]> {
        let l = ((ru.max(rv) * 2.).ceil() as usize).next_power_of_two().trailing_zeros() as usize;
        let (l, (sw, sh), top) = (l.min(self.0.len() - 1), self.size(), self.0.len() - 1);
        let (level, (w, h)) = (&self.0[l], self.0[l].2);
        let edge = |a: f64, n: usize| ((a.max(0.) as usize) >> l).min(n.saturating_sub(1));
        let ((x0, x1), (y0, y1)) = ((edge(u - ru, w), edge(u + ru, w)), (edge(v - rv, h), edge(v + rv, h)));
        let [p, q, r, s] = self.0[0].4;
        if l > 0 && p <= x0 << l && (x1 + 1) << l <= p + r && q <= y0 << l && (y1 + 1) << l <= q + s {
            return Some(texel(level, x0, y0));
        }
        let inked = (l > 0).then(|| flag(level, x0, y0)).flatten()?;
        let whole = u >= ru && v >= rv && u + ru <= sw && v + rv <= sh && ((x1 + 1) << l) as f64 <= sw && ((y1 + 1) << l) as f64 <= sh;
        let one = top > 0 && flag(&self.0[top], 0, 0).is_some();
        let first = texel(level, x0, y0);
        let same = |x: usize, y: usize| flag(level, x, y) == Some(inked) && (!inked || texel(level, x, y) == first);
        let all = one || (y0..y1 + 1).all(|y| (x0..x1 + 1).all(|x| same(x, y)));
        (all && (!inked || whole)).then_some(first)
    }

    fn reach(&self, ax: (f64, f64), ay: (f64, f64), most: f64) -> ((f64, f64), f64, f64) {
        let (la, lb) = ((ax.0 * ax.0 + ax.1 * ax.1).sqrt(), (ay.0 * ay.0 + ay.1 * ay.1).sqrt());
        let (long, major, minor) = if la > lb { (ax, la, lb) } else { (ay, lb, la) };
        let n = (major / minor.max(1e-9)).ceil().clamp(1., most);
        let lod = (major / n).max(minor).max(1.).log2().min(self.0.len() as f64 - 1.);
        (long, n, if most > 2. { lod } else { lod.round() })
    }

    fn tap(&self, at: (f64, f64), reach: ((f64, f64), f64, f64)) -> [f64; 4] {
        match (self.1, self.0[0].4[2]) {
            (true, _) => self.taps::<false, false>(at, reach),
            (false, 0) => self.taps::<true, false>(at, reach),
            _ => self.taps::<true, true>(at, reach),
        }
    }

    #[inline(never)]
    fn taps<const CUT: bool, const HOLED: bool>(&self, (u, v): (f64, f64), (long, n, lod): ((f64, f64), f64, f64)) -> [f64; 4] {
        let mut sum = [0.; 4];
        for j in 0..n as usize {
            let s = (j as f64 + 0.5) / n - 0.5;
            let (pu, pv) = (u + long.0 * s, v + long.1 * s);
            for (l, m) in [(lod as usize, 1. - lod.fract()), (lod as usize + 1, lod.fract())] {
                if m > 0. {
                    let ((px, _, _, [x0, y0, w, h], hole), k) = (&self.0[l], 1. / (1u64 << l) as f64);
                    let at = (pu * k - 0.5, pv * k - 0.5);
                    let from = match (CUT, HOLED) {
                        (false, _) => (0, 0),
                        (true, false) => (*x0, *y0),
                        (true, true) => (past(at.0, hole[0], hole[2]), past(at.1, hole[1], hole[3])),
                    };
                    let t = fetch(px, (*w, *h), at, from, m);
                    sum = [0, 1, 2, 3].map(|i| sum[i] + t[i]);
                }
            }
        }
        sum
    }
}

pub struct Depth {
    own: Arc<Vec<u8>>,
    size: (usize, usize),
    up: Vec<(Vec<u16>, usize, usize)>,
    zoom: f64,
    spread: f64,
    back: OnceLock<u16>,
}

fn nearest<T: Copy>(px: &[T], (w, h): (usize, usize), read: impl Fn(T) -> u16) -> (Vec<u16>, usize, usize) {
    let (nw, nh) = (w.div_ceil(2), h.div_ceil(2));
    let mut out = vec![0; nw * nh];
    for (y, row) in out.chunks_exact_mut(nw).enumerate() {
        let (a, b) = (&px[y * 2 * w..][..w], &px[(y * 2 + 1).min(h - 1) * w..][..w]);
        for (d, (a, b)) in row.iter_mut().zip(a.chunks_exact(2).zip(b.chunks_exact(2))) {
            *d = read(a[0]).max(read(a[1])).max(read(b[0])).max(read(b[1]));
        }
        if w % 2 == 1 {
            row[nw - 1] = read(a[w - 1]).max(read(b[w - 1]));
        }
    }
    (out, nw, nh)
}

impl Depth {
    pub fn new(own: Arc<Vec<u8>>, (w, h): (usize, usize), zoom: f64, spread: f64) -> Self {
        let mut up = vec![nearest(own.as_chunks().0, (w, h), u16::from_le_bytes)];
        while let Some((px, w, h)) = up.last()
            && (*w).max(*h) > 1
        {
            up.push(nearest(px, (*w, *h), |v| v));
        }
        Self {
            own,
            size: (w, h),
            up,
            zoom,
            spread,
            back: OnceLock::new(),
        }
    }

    pub fn range(&self) -> [f64; 2] {
        let back = self.back.get_or_init(|| {
            let all = self.own.as_chunks().0.iter().map(|b| u16::from_le_bytes(*b));
            all.filter(|v| *v > 0).min().unwrap_or(0)
        });
        [self.far(self.up[self.up.len() - 1].0[0]), self.far(*back)]
    }

    fn far(&self, v: u16) -> f64 {
        self.zoom * (65535. / v as f64 - 1.)
    }

    pub fn blur(&self, e: &Eye) -> f64 {
        let near = self.far(self.up[self.up.len() - 1].0[0]).max(e.near());
        e.soft(near).max(e.soft(1e12))
    }

    pub fn span(&self, e: &Eye) -> Option<[usize; 4]> {
        let l = self.up.iter().position(|a| a.1 * a.2 <= 4096)?;
        let ((px, w, _), (pw, ph), pad) = (&self.up[l], self.size, (self.blur(e) + self.spread) as usize + 2);
        let full = px.iter().enumerate().filter(|c| *c.1 > 0).map(|c| (c.0 % w, c.0 / w));
        let b = full.fold([usize::MAX, 0, usize::MAX, 0], |b, (x, y)| {
            [b[0].min(x), b[1].max(x + 1), b[2].min(y), b[3].max(y + 1)]
        });
        let low = |c: usize| (c << (l + 1)).saturating_sub(pad);
        let top = |c: usize, n: usize| ((c << (l + 1)) + pad).min(n);
        (b[0] < b[1]).then(|| [low(b[0]), top(b[1], pw), low(b[2]), top(b[3], ph)])
    }

    fn around(&self, l: usize, x: usize, y: usize) -> u16 {
        let ((px, w, h), half) = (&self.up[l - 1], (1 << l) / 2);
        let (cx, cy) = (((x + half) >> l) as i64 - 1, ((y + half) >> l) as i64 - 1);
        let at = |x: i64, y: i64| match x >= 0 && y >= 0 && x < *w as i64 && y < *h as i64 {
            true => px[y as usize * w + x as usize],
            false => 0,
        };
        at(cx, cy).max(at(cx + 1, cy)).max(at(cx, cy + 1)).max(at(cx + 1, cy + 1))
    }

    #[inline]
    pub fn facing(&self, p: [f64; 3], way: [f64; 3], e: &Eye, mid: (f64, f64)) -> f64 {
        let (x, y) = (e.zoom * p[0] / p[2] + mid.0, e.zoom * p[1] / p[2] + mid.1);
        let at = |x: f64, y: f64| {
            let (ix, iy) = (x as usize, y as usize);
            let v = (x >= 0. && y >= 0. && ix < self.size.0 && iy < self.size.1).then(|| self.own(ix, iy))?;
            let z = (v > 0).then(|| self.far(v))?;
            Some([(ix as f64 + 0.5 - mid.0) * z / e.zoom, (iy as f64 + 0.5 - mid.1) * z / e.zoom, z])
        };
        let (Some(l), Some(r), Some(u), Some(d)) = (at(x - 2., y), at(x + 2., y), at(x, y - 2.), at(x, y + 2.)) else {
            return 1.;
        };
        let (a, b) = ([0, 1, 2].map(|i| r[i] - l[i]), [0, 1, 2].map(|i| d[i] - u[i]));
        let n = [a[2] * b[1] - a[1] * b[2], a[0] * b[2] - a[2] * b[0], a[1] * b[0] - a[0] * b[1]];
        let long = |v: [f64; 3]| v.iter().map(|x| x * x).sum::<f64>().sqrt().max(1e-12);
        let lit = (0..3).map(|i| n[i] * way[i]).sum::<f64>() / long(n) / long(way);
        let edge = [l, r, u, d].iter().any(|q| (q[2] - p[2]).abs() > p[2] * 0.01);
        if edge { 1. } else { lit.max(0.) }
    }

    fn own(&self, x: usize, y: usize) -> u16 {
        u16::from_le_bytes([self.own[(y * self.size.0 + x) * 2], self.own[(y * self.size.0 + x) * 2 + 1]])
    }
}

pub struct Sheet<'a> {
    pub mips: &'a Mips,
    pub depth: Option<&'a Depth>,
    pub casts: bool,
    pub takes: u8,
    pub back: Flat,
    pub span: [usize; 4],
    pub alpha: f64,
    pub mul: bool,
    pub cut: Option<(&'a [u8], [usize; 4], (bool, bool))>,
    pub nth: usize,
    pub part: Option<(usize, usize, [f64; 3])>,
}

impl Sheet<'_> {
    fn key(&self, x: usize, y: usize) -> f64 {
        match self.cut {
            None => 1.,
            Some((px, [x0, y0, x1, y1], how)) => match (x0..x1).contains(&x) && (y0..y1).contains(&y) {
                true => shown(px, (y - y0) * (x1 - x0) + x - x0, how),
                false => shows(&[0; 4], how),
            },
        }
    }
}

fn film(
    s: &Sheet,
    d: &Depth,
    e: &Eye,
    (x, y): (usize, usize),
    top: usize,
    iris: &[(f64, f64)],
    grain: f64,
    lean: bool,
) -> Option<(f64, [f64; 4])> {
    let (own, near, (w, h)) = (d.own(x, y), e.near(), d.size);
    let mine = (own > 0).then(|| d.far(own));
    if mine.is_some_and(|z| z < near) || own == 0 && d.around(top, x, y) == 0 {
        return None;
    }
    let soft = mine.map_or(0., |z| e.soft(z));
    let (mut wide, mut z) = (soft, mine);
    if own == 0 || d.blur(e) > 1. {
        for l in 1..=top {
            let v = d.around(l, x, y);
            let far = d.far(v);
            if v > 0 && far >= near && mine.is_none_or(|m| far < m) {
                if z.is_none() || e.soft(far) >= ((1 << l) as f64 / 2.).max(wide * 1.25 + 1.) {
                    wide = e.soft(far);
                }
                z = z.or(Some(far));
            }
        }
    }
    let (z, dot) = (z?, s.mips.dot(x, y));
    if wide <= 1. {
        return (dot[3] > 0.).then_some((z, dot));
    }
    let gather = |r: f64| {
        let (foot, far) = ((r * grain).max(1.), r / 2.);
        let reach = s.mips.reach((foot, 0.), (0., foot), if lean { 1. } else { 2. });
        let (mut front, mut hid, mut back, mut kept) = ([0.; 4], 0., [0.; 4], 0.);
        for (ox, oy) in iris {
            let (tx, ty) = (x as f64 + 0.5 + ox * far, y as f64 + 0.5 + oy * far);
            let t = s.mips.tap((tx, ty), reach).map(|v| v / (255. * reach.1));
            let v = match tx >= 0. && ty >= 0. && tx < w as f64 && ty < h as f64 {
                true => match (reach.2.round() as usize).min(d.up.len()) {
                    0 => d.own(tx as usize, ty as usize),
                    l => d.around(l, tx as usize, ty as usize),
                },
                false => 0,
            };
            let (tz, off) = (d.far(v), (ox * far).abs().max((oy * far).abs()) - foot / 2.);
            let blur = e.soft(tz);
            if v > 0 && mine.is_none_or(|m| tz < m && (blur - soft).abs() > soft / 4. + 1.) {
                if tz >= near && off <= blur / 2. {
                    let part = (r / blur.max(1.)).powi(2).min(4.);
                    front = [0, 1, 2, 3].map(|i| front[i] + t[i] * part);
                    hid += part;
                }
            } else if off <= soft / 2. {
                back = [0, 1, 2, 3].map(|i| back[i] + t[i]);
                kept += 1.;
            }
        }
        (front, hid, back, kept)
    };
    let (n, (front, hid, back, kept)) = (iris.len() as f64, gather(wide));
    let (back, kept) = match (wide > soft, soft > 1.) {
        (false, _) => (back, kept),
        (true, true) => {
            let own = gather(soft);
            (own.2, own.3)
        }
        (true, false) => (dot, 1.),
    };
    let (back, kept) = if kept > 0. { (back, kept) } else { (dot, 1.) };
    let (lit, clear) = (1. / hid.max(n), if mine.is_some() { (1. - hid / n).max(0.) / kept } else { 0. });
    Some((z, [0, 1, 2, 3].map(|i| front[i] * lit + back[i] * clear)))
}

fn bokeh(soft: f64, grain: f64) -> (f64, f64) {
    let narrow = (soft * grain).max(1.);
    let wide = (soft * grain * 2.).max(1.).min(soft + 4. - narrow).max(narrow);
    (wide, (soft - wide + narrow) / 2.)
}

fn may(s: &Sheet, e: &Eye, y: f64, (t0, t1): (f64, f64), grain: f64) -> bool {
    let (b, (w, h)) = (&s.back, s.mips.size());
    let (g, o) = ([0, 1, 2].map(|r| b[r][0]), [0, 1, 2].map(|r| b[r][1] * y + b[r][2]));
    let q = |t: f64| g[2] * t + o[2];
    let lens = |t: f64| {
        let (wide, far) = bokeh(e.soft(1. / q(t).max(1e-300)).abs(), grain);
        wide + far
    };
    let r = lens(t0).max(lens(t1)) * (1. + 1e-6);
    let pad = |i: usize| {
        let m = |t: f64| ((b[i][1] * g[2] - b[2][1] * g[i]) * t + b[i][1] * o[2] - b[2][1] * o[i]).abs();
        ((b[i][0] * o[2] - b[2][0] * o[i]).abs() + m(t0).max(m(t1))) * r * (1. + 1e-6)
    };
    let out = |(k, c): (f64, f64), p: f64| {
        let f = |t: f64| (k * t + c) * q(t);
        let most = f(t0).max(f(t1)).max(f((-(k * o[2] + c * g[2]) / (2. * k * g[2])).clamp(t0, t1)));
        let size = (k * t0 + c).abs().max((k * t1 + c).abs()) * q(t0).abs().max(q(t1).abs()) + p;
        most + p + 1e-6 * size < 0.
    };
    let edges = |[x0, y0, x1, y1]: [f64; 4], (pu, pv): (f64, f64)| {
        out((g[0] - x0 * g[2], o[0] - x0 * o[2]), pu)
            || out((x1 * g[2] - g[0], x1 * o[2] - o[0]), pu)
            || out((g[1] - y0 * g[2], o[1] - y0 * o[2]), pv)
            || out((y1 * g[2] - g[1], y1 * o[2] - o[1]), pv)
    };
    let (pu, pv) = (pad(0), pad(1));
    if s.mips.1 {
        return !(out((g[0] + g[2], o[0] + o[2]), pu)
            || out(((w + 1.) * g[2] - g[0], (w + 1.) * o[2] - o[0]), pu)
            || out((g[1] + g[2], o[1] + o[2]), pv)
            || out(((h + 1.) * g[2] - g[1], (h + 1.) * o[2] - o[1]), pv));
    }
    let ([x0, y0, x1, y1], far) = (s.mips.ink(), pu.max(pv) * 16.);
    !(edges([-1., -1., w + 1., h + 1.], (pu, pv)) || edges([x0 - 8., y0 - 8., x1 + 8., y1 + 8.], (far, far)))
}

fn trim(s: &Sheet, e: &Eye, y: usize, (mut lo, mut hi): (usize, usize), grain: f64) -> (usize, usize) {
    if s.mips.0[0].0.is_empty() {
        return (lo, lo);
    }
    let open = |a: usize, b: usize| may(s, e, y as f64 + 0.5, (a as f64 + 0.5, b as f64 - 0.5), grain);
    let mut k = 8;
    while lo < hi {
        match open(lo, (lo + k).min(hi)) {
            true if k == 8 => break,
            true => k /= 2,
            false => (lo, k) = ((lo + k).min(hi), k * 2),
        }
    }
    let mut k = 8;
    while lo < hi {
        match open(hi.saturating_sub(k).max(lo), hi) {
            true if k == 8 => break,
            true => k /= 2,
            false => (hi, k) = (hi.saturating_sub(k).max(lo), k * 2),
        }
    }
    (lo, hi)
}

fn blank(s: &Sheet, e: &Eye, y: f64, (t0, t1): (f64, f64), grain: f64) -> (usize, usize) {
    let b = &s.back;
    let (g, o) = ([0, 1, 2].map(|r| b[r][0]), [0, 1, 2].map(|r| b[r][1] * y + b[r][2]));
    let q = |t: f64| g[2] * t + o[2];
    let low = q(t0).min(q(t1));
    if low <= 0. {
        return (0, 1);
    }
    let r = [t0, t1]
        .map(|t| bokeh(e.soft(1. / q(t)).abs(), grain))
        .map(|(wide, far)| wide + far);
    let pad = |i: usize| {
        let m = |t: f64| ((b[i][1] * g[2] - b[2][1] * g[i]) * t + b[i][1] * o[2] - b[2][1] * o[i]).abs();
        ((b[i][0] * o[2] - b[2][0] * o[i]).abs() + m(t0).max(m(t1))) * r[0].max(r[1]) / (low * low)
    };
    let far = 4. * (pad(0) + pad(1)) + 4.;
    let ends = [0, 1].map(|i| [t0, t1].map(|t| (g[i] * t + o[i]) / q(t)));
    s.mips.blank(ends.map(|[a, b]| [a.min(b) - far, a.max(b) + far]))
}

fn runs(s: &Sheet, e: &Eye, y: usize, (lo, hi): (usize, usize), grain: f64, keep: &mut impl FnMut(usize, usize)) {
    if lo >= hi {
        return;
    }
    match blank(s, e, y as f64 + 0.5, (lo as f64 + 0.5, hi as f64 - 0.5), grain) {
        (empty, all) if empty == all => {}
        (empty, all) if empty * 2 >= all && hi - lo > 32 => {
            runs(s, e, y, (lo, (lo + hi) / 2), grain, keep);
            runs(s, e, y, ((lo + hi) / 2, hi), grain, keep);
        }
        _ => keep(lo, hi),
    }
}

pub fn unread(b: &Flat, [x0, x1, y0, y1]: [usize; 4], (w, h): (f64, f64)) -> bool {
    let col = |c: usize| [0, 1, 2].map(|r| b[r][c]);
    let vol = |a: [f64; 3], b: [f64; 3], c: [f64; 3]| {
        let parts = [0, 1, 2].map(|i| (a[i] * b[(i + 1) % 3] * c[(i + 2) % 3], a[i] * b[(i + 2) % 3] * c[(i + 1) % 3]));
        parts
            .iter()
            .fold((0., 0.), |(sum, size), (p, n)| (sum + p - n, size + p.abs() + n.abs()))
    };
    let top = (w.max(h) as usize).next_power_of_two() as f64;
    let ends = [-top / 2. - 1., top * 1.5 + 1.];
    let clear = |way: usize, lo: f64, hi: f64| {
        let side = |sign: f64| {
            let past = |u: f64, v: f64, at: f64| {
                let ((turn, wide), (rest, more)) = (vol(col(way), col(1 - way), [u, v, 1.]), vol(col(2), col(1 - way), [u, v, 1.]));
                (at * turn + rest) * sign > 1e-9 * (at.abs() * wide + more)
            };
            ends.iter().all(|&u| ends.iter().all(|&v| past(u, v, lo) && past(u, v, hi)))
        };
        side(1.) || side(-1.)
    };
    let bend = |r: usize| {
        let (p, n) = (b[r][0] * b[2][1], b[2][0] * b[r][1]);
        (p - n).abs() + 1e-9 * (p.abs() + n.abs())
    };
    let ((det, size), bend) = (vol(col(0), col(1), col(2)), bend(0).powi(2) + bend(1).powi(2));
    let lean = |near: f64, far: f64| near == 0. || (far.abs() - near.abs() * (1. + 1e-9)) * (det.abs() - 1e-9 * size).max(0.) > bend;
    let (wide, high) = (clear(0, x0 as f64 - 1., x1 as f64 + 1.), clear(1, y0 as f64 - 1., y1 as f64 + 1.));
    wide && (high || lean(b[2][0], b[2][1])) || high && lean(b[2][1], b[2][0])
}

fn after(hits: &[Hit], z: f64) -> usize {
    hits.iter().rposition(|h| h.0 >= z * (1. - 1e-7)).map_or(0, |i| i + 1)
}

fn covers(ink: &[f64; 4], s: &Sheet) -> bool {
    ink[3] * s.alpha == 1. && !s.mul && s.takes != 2
}

type Hit<'a> = (f64, [f64; 4], &'a Sheet<'a>);

pub type Shot<'a> = (&'a [Sheet<'a>], &'a [Lamp], &'a [Sheds], &'a Eye);

#[inline(always)]
fn ink(
    s: &Sheet,
    e: &Eye,
    (x, y): (usize, usize),
    top: usize,
    iris: &[(f64, f64)],
    (grain, lean): (f64, bool),
    hid: f64,
) -> Result<Option<(f64, [f64; 4])>, ()> {
    let cut = s.key(x, y);
    if cut == 0. {
        return Ok(None);
    }
    if let Some(d) = s.depth {
        let film = film(s, d, e, (x, y), top, iris, grain, lean).filter(|f| f.1[3] > 0.);
        return Ok(film.map(|(z, ink)| (z, ink.map(|v| v * cut))));
    }
    let (b, (sx, sy)) = (&s.back, (x as f64 + 0.5, y as f64 + 0.5));
    let at = |r: usize| b[r][0] * sx + b[r][1] * sy + b[r][2];
    let q = [at(0), at(1), at(2)];
    if q[2] <= 0. || q[2] * e.near() > 1. {
        return Ok(None);
    }
    if q[2] <= hid {
        return Err(());
    }
    let (z, (w, h)) = (1. / q[2], s.mips.size());
    let ((u, v), soft) = ((q[0] * z, q[1] * z), e.soft(z));
    let ax = ((b[0][0] - u * b[2][0]) * z, (b[1][0] - v * b[2][0]) * z);
    let ay = ((b[0][1] - u * b[2][1]) * z, (b[1][1] - v * b[2][1]) * z);
    let ((wide, far), (du, dv)) = (bokeh(soft, grain), (ax.0.abs() + ay.0.abs(), ax.1.abs() + ay.1.abs()));
    let (ru, rv) = (du * (wide + far) + 1., dv * (wide + far) + 1.);
    if u < -ru || v < -rv || u > w + ru || v > h + rv {
        return Ok(None);
    }
    let texel = ((ax.0.abs() + ax.1.abs()).max(ay.0.abs() + ay.1.abs()) * wide).max(1.).ceil() as usize;
    let (pad, lee) = (1.5 * texel.next_power_of_two() as f64, far + wide / 2.);
    let ink = match s.mips.flat((u, v), (du * lee + pad, dv * lee + pad)) {
        Some(c) if c[3] == 0 => return Ok(None),
        Some(c) => {
            let a = c[3] as f64 / 255.;
            [c[0] as f64 * a, c[1] as f64 * a, c[2] as f64 * a, a]
        }
        None => {
            let (ax, ay, mut ink) = ((ax.0 * wide, ax.1 * wide), (ay.0 * wide, ay.1 * wide), [0.; 4]);
            let lens = if soft > 1. { iris } else { &[(0., 0.)] };
            let most = match (lean, soft > 1.) {
                (true, _) => 1.,
                (false, true) => 2.,
                (false, false) => 8.,
            };
            let (reach, ring) = (s.mips.reach(ax, ay, most), far / wide);
            for (ox, oy) in lens {
                let (ox, oy) = (ox * ring, oy * ring);
                let t = s.mips.tap((u + ax.0 * ox + ay.0 * oy, v + ax.1 * ox + ay.1 * oy), reach);
                (0..4).for_each(|i| ink[i] += t[i]);
            }
            ink.map(|v| v / (255. * reach.1 * lens.len() as f64))
        }
    };
    Ok((ink[3] > 0.).then_some((z, ink.map(|v| v * cut))))
}

type Live<'a> = (usize, &'a Sheet<'a>, usize);

type Rank<'a> = (f64, Live<'a>, bool);

fn flick<'a>(live: &mut Vec<Live<'a>>, (sheets, tops): (&'a [Sheet<'a>], &[usize]), i: usize, starts: bool) {
    let at = live.partition_point(|j| j.0 < i);
    match starts {
        true => live.insert(at, (i, &sheets[i], tops[i])),
        false => drop(live.remove(at)),
    }
}

fn rank<'a, const S: bool>(order: &mut Vec<Rank<'a>>, fixed: &[Live<'a>], moved: &[Live<'a>], (x, y): (usize, usize)) {
    let q = |s: &Sheet| match s.depth {
        Some(_) => f64::INFINITY,
        None => s.back[2][0] * (x as f64 + 0.5) + s.back[2][1] * (y as f64 + 0.5) + s.back[2][2],
    };
    order.clear();
    order.extend(fixed.iter().map(|l| (q(l.1), *l, true)));
    order.extend(moved.iter().map(|l| (q(l.1), *l, false)));
    if order.iter().any(|o| covers(&[1.; 4], o.1.1)) {
        order.sort_unstable_by(|a, b| b.0.total_cmp(&a.0));
    }
    if S {
        order.sort_by_key(|o| o.1.1.part.is_none());
    }
}

#[inline(always)]
fn hit<'a, const S: bool>(hits: &mut Vec<Hit<'a>>, hid: &mut f64, (z, ink): (f64, [f64; 4]), s: &'a Sheet<'a>) {
    if (!S || s.part.is_none()) && covers(&ink, s) {
        *hid = hid.max(1. / (z * (1. + 1e-3)));
    }
    hits.push((z, ink, s));
}

#[inline(always)]
fn stack(hits: &mut [Hit]) {
    hits.sort_unstable_by_key(|h| h.2.nth);
    for i in 1..hits.len() {
        let at = after(&hits[..i], hits[i].0);
        hits[at..=i].rotate_right(1);
    }
}

type Near = (
    Vec<(usize, f64, f64)>,
    Vec<Option<(Vec<(usize, f64, f64)>, usize, Vec<(usize, f64, f64)>)>>,
);

#[inline(never)]
fn glow(p: [f64; 3], (own, x, y): (usize, usize, usize), (sheets, lamps, sheds, e): &Shot, near: &mut [Near], mid: (f64, f64)) -> [f64; 3] {
    let at = seen(p, e, mid);
    lamps
        .iter()
        .zip(*sheds)
        .zip(near)
        .fold([1.; 3], |lit, ((l, (lod, _, falls, ends)), (near, mine))| {
            let (row, from, some) = mine[own].get_or_insert_with(|| {
                let mut row = onto(near, falls[own].as_deref(), y);
                row.retain(|n| falls[own].is_some() || !l.behind(&sheets[own], &ends[n.0], e, mid));
                (row, usize::MAX, vec![])
            });
            if row.len() > FEW && *from != x / STEP {
                *from = x / STEP;
                let (a, b) = ((*from * STEP) as f64, ((*from + 1) * STEP) as f64);
                some.clear();
                some.extend(row.iter().filter(|n| n.1 <= b && n.2 >= a));
            }
            let some = if row.len() > FEW { some } else { row };
            if !l.meets(p, (own, &sheets[own]), some, at) {
                return lit;
            }
            let left = l.left(p, sheets, own, (*lod, some, ends), e, mid);
            [0, 1, 2].map(|i| lit[i] * left[i])
        })
}

#[inline(always)]
fn lit((z, ink): (f64, [f64; 4]), s: &Sheet, (x, y): (usize, usize), shot: &Shot, near: &mut [Near], mid: (f64, f64)) -> [f64; 4] {
    let (sheets, lamps, _, e) = shot;
    let Some(own) = (!lamps.is_empty() && s.takes > 0).then(|| sheets.element_offset(s)).flatten() else {
        return ink;
    };
    let p = [(x as f64 + 0.5 - mid.0) * z / e.zoom, (y as f64 + 0.5 - mid.1) * z / e.zoom, z];
    let lit = glow(p, (own, x, y), shot, near, mid);
    match s.takes {
        2 => [0., 0., 0., ink[3] * (1. - lit[1])],
        _ => [ink[0] * lit[0], ink[1] * lit[1], ink[2] * lit[2], ink[3]],
    }
}

#[inline(always)]
fn paint(d: &mut [u8], ink: [f64; 4], s: &Sheet) {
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

#[inline(always)]
fn lay(d: &mut [u8], hits: &[Hit], (x, y): (usize, usize), shot: &Shot, near: &mut [Near], mid: (f64, f64)) {
    let under = hits.iter().rposition(|(_, ink, s)| covers(ink, s)).unwrap_or(0);
    for (z, ink, s) in &hits[under..] {
        paint(d, lit((*z, *ink), s, (x, y), shot, near, mid), s);
    }
}

#[inline(never)]
fn each(d: &mut [u8], hits: &mut [Hit], (x, y): (usize, usize), shot: &Shot, near: &mut [Near], mid: (f64, f64)) {
    let Some(n) = hits.iter().find_map(|h| Some(h.2.part?.1)) else {
        stack(hits);
        return lay(d, hits, (x, y), shot, near, mid);
    };
    for h in hits.iter_mut() {
        if let Some((_, _, level)) = h.2.part {
            h.0 = 1. / (level[0] * (x as f64 + 0.5) + level[1] * (y as f64 + 0.5) + level[2]);
        }
    }
    stack(hits);
    for h in hits.iter_mut() {
        h.1 = lit((h.0, h.1), h.2, (x, y), shot, near, mid);
    }
    let (base, mut sum) = ([d[0], d[1], d[2], d[3]], [0; 4]);
    for i in 0..n {
        d.copy_from_slice(&base);
        let now = || hits.iter().filter(|h| h.2.part.is_none_or(|p| p.0 == i));
        let under = now().enumerate().filter(|(_, h)| covers(&h.1, h.2)).last().map_or(0, |h| h.0);
        now().skip(under).for_each(|h| paint(d, h.1, h.2));
        (0..4).for_each(|c| sum[c] += d[c] as usize);
    }
    (0..4).for_each(|c| d[c] = ((sum[c] + n / 2) / n) as u8);
}

#[inline(never)]
fn pass<'a, const S: bool>(
    out: &mut [u8],
    y: usize,
    edges: &[(usize, usize, usize, bool)],
    (live, order, hits): (&mut Vec<Live<'a>>, &mut Vec<Rank<'a>>, &mut Vec<Hit<'a>>),
    shot: &Shot<'a>,
    (tops, iris): (&[usize], &[(f64, f64)]),
    near: &mut [Near],
    fine: (f64, bool),
    mid: (f64, f64),
) {
    let mut on = edges.iter().peekable();
    while let Some(&(from, _, i, starts)) = on.next() {
        flick(live, (shot.0, tops), i, starts);
        let across = from..on.peek().map_or(from, |e| e.0);
        if across.is_empty() {
            continue;
        }
        rank::<S>(order, &[], live, (from, y));
        for x in across {
            hits.clear();
            let mut hid = 0.;
            for &(_, (_, s, top), _) in order.iter() {
                if let Ok(Some(got)) = ink(s, shot.3, (x, y), top, iris, fine, hid) {
                    hit::<S>(hits, &mut hid, got, s);
                }
            }
            if S {
                each(&mut out[x * 4..][..4], hits, (x, y), shot, near, mid);
            } else {
                stack(hits);
                lay(&mut out[x * 4..][..4], hits, (x, y), shot, near, mid);
            }
        }
    }
}

type Memo = (usize, Option<(f64, [f64; 4])>);

#[inline(never)]
fn sweep<'a, const S: bool>(
    row: &mut [u8],
    (y, pw, across): (usize, usize, std::ops::Range<usize>),
    (orders, turns): (&[Vec<Rank<'a>>], &[(usize, u32)]),
    (still, shots, irises): (&Shot<'a>, &[Shot<'a>], &[Vec<(f64, f64)>]),
    (memo, hits): (&mut [Memo], &mut Vec<Hit<'a>>),
    near: &mut [Vec<Near>],
    fine: (f64, bool),
    mid: (f64, f64),
) {
    let n = shots.len();
    for x in across {
        let d = &mut row[x * 4..][..4];
        let (base, mut sum) = ([d[0], d[1], d[2], d[3]], [0u32; 2]);
        for &(k, times) in turns {
            let (shot, iris, mut hid) = (&shots[k], &irises[k], 0.);
            d.copy_from_slice(&base);
            hits.clear();
            for &(_, (i, s, top), fixed) in &orders[k] {
                let got = match fixed {
                    true if memo[i].0 == y * pw + x => Ok(memo[i].1),
                    true => {
                        let got = ink(s, still.3, (x, y), top, iris, fine, hid)
                            .map(|got| got.map(|got| (got.0, lit(got, s, (x, y), still, &mut near[n], mid))));
                        if let Ok(got) = got {
                            memo[i] = (y * pw + x, got);
                        }
                        got
                    }
                    false => ink(s, shot.3, (x, y), top, iris, fine, hid),
                };
                if let Ok(Some(got)) = got {
                    hit::<S>(hits, &mut hid, got, s);
                }
            }
            if S {
                each(d, hits, (x, y), shot, &mut near[k], mid);
            } else {
                stack(hits);
                lay(d, hits, (x, y), shot, &mut near[k], mid);
            }
            let v = u32::from_le_bytes([d[0], d[1], d[2], d[3]]);
            sum = [sum[0] + (v & 0xff00ff) * times, sum[1] + (v >> 8 & 0xff00ff) * times];
        }
        let mean = |v: u32| ((v as usize & 0xffff) + n / 2) / n;
        d.copy_from_slice(&[mean(sum[0]), mean(sum[1]), mean(sum[0] >> 16), mean(sum[1] >> 16)].map(|v| v as u8));
    }
}

pub fn cast<const S: bool>(
    rows: &mut [u8],
    (top, pw): (usize, usize),
    still: &Shot,
    shots: &[Shot],
    mid: (f64, f64),
    (taps, lean): (usize, bool),
    halt: &AtomicBool,
) {
    let (n, all) = (shots.len(), taps * shots.len());
    let mut points: Vec<[f64; 3]> = (0..all)
        .map(|i| match (i as f64 + 0.5, n) {
            (i, 1) => [(i * 0.7548776662).fract(), (i * 0.569840291).fract(), 0.],
            (i, _) => [0.8191725134, 0.6710436067, 0.5497004779].map(|a| (i * a).fract()),
        })
        .collect();
    points.sort_by(|a, b| a[2].total_cmp(&b[2]));
    let (irises, grain): (Vec<Vec<(f64, f64)>>, _) = (
        points
            .chunks_exact(taps)
            .map(|c| c.iter().map(|p| (2. * p[0] - 1., 2. * p[1] - 1.)).collect())
            .collect(),
        1. / (all as f64).sqrt(),
    );
    let cap = |d: &Depth, e: &Eye| ((d.blur(e) * (0.5 + grain) + d.spread + 2.).log2().ceil() as usize + 1).min(d.up.len());
    let lists: Vec<(&[Sheet], &Eye)> = [(still.0, still.3)].into_iter().chain(shots.iter().map(|s| (s.0, s.3))).collect();
    let tops: Vec<Vec<usize>> = lists
        .iter()
        .map(|(sheets, e)| sheets.iter().map(|s| s.depth.map_or(0, |d| cap(d, e))).collect())
        .collect();
    let (mut memo, mut live): (Vec<Memo>, _) = (vec![(usize::MAX, None); still.0.len()], vec![vec![]; n + 1]);
    let (mut once, mut sums) = (vec![0u8; pw * 4], vec![0u16; pw * 4]);
    let (mut marks, mut orders): (Vec<usize>, Vec<Vec<Rank>>) = (vec![], vec![vec![]; n]);
    let (mut hits, mut edges, mut turns): (Vec<Hit>, Vec<(usize, usize, usize, bool)>, Vec<(usize, u32)>) = (vec![], vec![], vec![]);
    for (y, row) in (top..)
        .zip(rows.chunks_exact_mut(pw * 4))
        .take_while(|_| !halt.load(Ordering::Relaxed))
    {
        let mut near: Vec<Vec<Near>> = shots
            .iter()
            .chain([still])
            .map(|(sheets, _, sheds, _)| sheds.iter().map(|s| (near(&s.1, y), vec![None; sheets.len()])).collect())
            .collect();
        edges.clear();
        marks.clear();
        for (l, (sheets, e)) in lists.iter().enumerate() {
            for (i, s) in sheets.iter().enumerate().filter(|s| (s.1.span[2]..s.1.span[3]).contains(&y)) {
                let (b, lim) = (&s.back[2], 1. / e.near());
                let q = b[1] * (y as f64 + 0.5) + b[2];
                let (a, z) = match (s.depth.is_some(), b[0] == 0.) {
                    (true, _) => (0., f64::MAX),
                    (false, true) => (0., if q > 0. && q * e.near() <= 1. { f64::MAX } else { 0. }),
                    (false, false) => (
                        (-q / b[0]).min((lim - q) / b[0]).floor() - 1.,
                        (-q / b[0]).max((lim - q) / b[0]).ceil() + 1.,
                    ),
                };
                let ends = (s.span[0].max(a.max(0.) as usize), s.span[1].min(z.max(0.) as usize));
                let mut keep = |lo: usize, hi: usize| match edges.last_mut() {
                    Some(last) if *last == (lo, l, i, false) => last.0 = hi,
                    _ => edges.extend([(lo, l, i, true), (hi, l, i, false)]),
                };
                match s.depth {
                    Some(_) if ends.0 < ends.1 => keep(ends.0, ends.1),
                    Some(_) => {}
                    None => runs(s, e, y, trim(s, e, y, ends, grain), grain, &mut keep),
                }
            }
            marks.push(edges.len());
        }
        let (fine, mixed) = ((grain, lean), marks[0] > 0 && marks[0] < edges.len());
        let own = |l: usize| l.checked_sub(1).map_or(0, |l| marks[l])..marks[l];
        match mixed {
            true => edges.sort_unstable_by_key(|e| e.0),
            false => (0..=n).for_each(|l| edges[own(l)].sort_unstable_by_key(|e| e.0)),
        }
        if !mixed && (marks[0] > 0 || n == 1) {
            let l = (marks[0] == 0) as usize;
            pass::<S>(
                row,
                y,
                &edges,
                (&mut live[l], &mut orders[0], &mut hits),
                if l == 0 { still } else { &shots[0] },
                (&tops[l], &irises[0]),
                &mut near[n * (1 - l)],
                fine,
                mid,
            );
            continue;
        }
        if !mixed {
            let ends = edges.iter().fold((pw, 0), |r, e| (r.0.min(e.0), r.1.max(e.0)));
            let (lo, hi) = (ends.0.min(ends.1) * 4, ends.1 * 4);
            sums[lo..hi].fill(0);
            for (k, (shot, iris)) in shots.iter().zip(&irises).enumerate() {
                once[lo..hi].copy_from_slice(&row[lo..hi]);
                pass::<S>(
                    &mut once,
                    y,
                    &edges[own(k + 1)],
                    (&mut live[k + 1], &mut orders[k], &mut hits),
                    shot,
                    (&tops[k + 1], iris),
                    &mut near[k],
                    fine,
                    mid,
                );
                sums[lo..hi].iter_mut().zip(&once[lo..hi]).for_each(|(a, v)| *a += *v as u16);
            }
            let mean = |(d, a): (&mut u8, &u16)| *d = ((*a as usize + n / 2) / n) as u8;
            row[lo..hi].iter_mut().zip(&sums[lo..hi]).for_each(mean);
            continue;
        }
        orders.iter_mut().for_each(Vec::clear);
        let (mut runs, mut loose) = (edges.chunk_by(|a, b| a.0 == b.0).peekable(), 0);
        while let Some(run) = runs.next() {
            for &(_, l, i, starts) in run {
                flick(&mut live[l], (lists[l].0, &tops[l]), i, starts);
                if l > 0 {
                    loose = if starts { loose + 1 } else { loose - 1 };
                }
            }
            for (k, order) in orders
                .iter_mut()
                .enumerate()
                .filter(|(k, _)| run.iter().any(|r| r.1 == 0 || r.1 == k + 1))
            {
                rank::<S>(order, &live[0], &live[k + 1], (run[0].0, y));
            }
            let ends = runs.peek().map_or(run[0].0, |next| next[0].0);
            if loose == 0 && live[0].is_empty() {
                continue;
            }
            turns.clear();
            turns.extend((0..n).filter(|k| !live[k + 1].is_empty()).map(|k| (k, 1)));
            if turns.len() < n {
                let rest = (0..n).find(|k| live[k + 1].is_empty()).unwrap_or(0);
                turns.push((rest, (n - turns.len()) as u32));
            }
            sweep::<S>(
                row,
                (y, pw, run[0].0..ends),
                (&orders, &turns),
                (still, shots, &irises),
                (&mut memo, &mut hits),
                &mut near,
                fine,
                mid,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        space::mul,
        tests::{eye, sheet},
    };

    // in 3d, areas of a picture that are one flat colour or fully see-through are recognised so they draw quickly
    #[test]
    fn flat_regions_are_known() {
        let px: Vec<u8> = (0..64 * 64)
            .flat_map(|i| if i % 64 < 32 { [9, 8, 7, 255] } else { [0; 4] })
            .collect();
        let mips = Mips::new(Arc::new(px), (64, 64), [0, 0, 64, 64], [0; 4], true);
        assert_eq!(mips.flat((16., 32.), (4., 4.)), Some(&[9, 8, 7, 255][..]));
        assert_eq!(mips.flat((48., 32.), (4., 4.)).map(|c| c[3]), Some(0));
        assert_eq!(mips.flat((62., 32.), (4., 4.)).map(|c| c[3]), Some(0));
        assert_eq!(mips.flat((32., 32.), (4., 4.)), None);
        assert_eq!(mips.flat((2., 32.), (4., 4.)), None);
        let one = Mips::new(Arc::new([9, 8, 7, 255].repeat(37 * 23)), (37, 23), [0, 0, 37, 23], [0; 4], true);
        assert_eq!(one.flat((18., 11.), (4., 4.)), Some(&[9, 8, 7, 255][..]));
        assert_eq!(one.flat((35., 11.), (4., 4.)), None);
    }

    // the ends of a row that cannot touch a turned picture are skipped, and no pixel that can touch it is
    #[test]
    fn rows_skip_only_empty_space() {
        let (mips, mut kept, mut skipped) = (
            Mips::new(Arc::new(vec![255; 40 * 30 * 4]), (40, 30), [0, 0, 40, 30], [0; 4], true),
            0,
            0,
        );
        for (iris, grain) in [(0., 1.), (60., 0.5), (300., 0.25)] {
            let e = eye(iris);
            for (deg, at) in [
                (0., [60., 40., 0.]),
                (50., [200., 90., -60.]),
                (-70., [120., 20., 150.]),
                (89., [250., 60., 30.]),
                (85., [100., 90., -395.]),
            ] {
                let (s, c) = f64::to_radians(deg).sin_cos();
                let world = [[c * 8., 0., s, at[0]], [0., 8., 0., at[1]], [-s * 8., 0., c, at[2]]];
                let (back, span) = crate::space::plane(&world, &e, (320, 180), (40., 30.)).unwrap();
                let (sheet, b) = (sheet(&mips, back, span), &back);
                for y in 0..180 {
                    let pass = |x: &usize| {
                        let q = [0, 1, 2].map(|r| b[r][0] * (*x as f64 + 0.5) + b[r][1] * (y as f64 + 0.5) + b[r][2]);
                        let (z, (wide, far)) = (1. / q[2], bokeh(e.soft(1. / q[2]), grain));
                        let (u, v, r) = (q[0] * z, q[1] * z, wide + far);
                        let (ax, ay) = (
                            ((b[0][0] - u * b[2][0]) * z, (b[1][0] - v * b[2][0]) * z),
                            ((b[0][1] - u * b[2][1]) * z, (b[1][1] - v * b[2][1]) * z),
                        );
                        let (ru, rv) = ((ax.0.abs() + ay.0.abs()) * r + 1., (ax.1.abs() + ay.1.abs()) * r + 1.);
                        q[2] > 0. && q[2] * e.near() <= 1. && u >= -ru && v >= -rv && u <= 40. + ru && v <= 30. + rv
                    };
                    let (lo, hi) = trim(&sheet, &e, y, (0, 320), grain);
                    assert!((0..320).filter(pass).all(|x| (lo..hi).contains(&x)), "{iris} {deg} {y} {lo} {hi}");
                    (kept, skipped) = (kept + hi.max(lo) - lo, skipped + 320 - (hi.max(lo) - lo));
                }
            }
        }
        assert!(skipped * 2 > kept, "{kept} {skipped}");
    }

    // a picture with no pixels of its own leaves nothing of a row to gather, also where its corner is in the frame
    #[test]
    fn rows_of_an_empty_picture_are_skipped() {
        let (mips, e) = (Mips::new(Arc::new(vec![]), (40, 30), [0; 4], [0; 4], true), eye(0.));
        for (deg, at) in [(0., [60., 40., 0.]), (50., [200., 90., -60.]), (85., [100., 90., -395.])] {
            let (s, c) = f64::to_radians(deg).sin_cos();
            let world = [[c * 8., 0., s, at[0]], [0., 8., 0., at[1]], [-s * 8., 0., c, at[2]]];
            let (back, span) = crate::space::plane(&world, &e, (320, 180), (40., 30.)).unwrap();
            let sheet = sheet(&mips, back, span);
            let kept = (0..180)
                .map(|y| trim(&sheet, &e, y, (0, 320), 1.))
                .filter(|(lo, hi)| lo < hi)
                .count();
            assert_eq!(kept, 0, "{deg}");
        }
    }

    // a pixel left out of a row's runs is one the full gather leaves as it was, and in focus the inside of a hollow frame is left out
    #[test]
    fn runs_leave_out_only_empty_space() {
        let px: Vec<u8> = (0..256 * 192)
            .flat_map(|i| match (i % 256, i / 256) {
                (3..253, 3..189) if !(180..190).contains(&(i % 256)) || !(120..130).contains(&(i / 256)) => [0; 4],
                _ => [200, 120, 40, 255],
            })
            .collect();
        let mips = Mips::new(Arc::new(px), (256, 192), [0, 0, 256, 192], [0; 4], true);
        let full = Mips(
            mips.0
                .iter()
                .map(|(p, f, size, at, hole)| (p.clone(), vec![None; f.len()], *size, *at, *hole))
                .collect(),
            true,
        );
        let (mut seen, mut skipped) = (0, 0);
        for (iris, grain) in [(0., 1.), (60., 0.5), (300., 0.25)] {
            let e = eye(iris);
            for (deg, at) in [
                (0., [30., -6., 0.]),
                (50., [200., 90., -60.]),
                (-70., [120., 20., 150.]),
                (85., [100., 90., -395.]),
            ] {
                let (s, c) = f64::to_radians(deg).sin_cos();
                let world = [[c, 0., s, at[0]], [0., 1., 0., at[1]], [-s, 0., c, at[2]]];
                let (back, span) = crate::space::plane(&world, &e, (320, 180), (256., 192.)).unwrap();
                let sheet = |mips| sheet(mips, back, span);
                let ground: Vec<u8> = (0..320 * 180 * 4).map(|i| (i % 251) as u8).collect();
                let mut rows = ground.clone();
                cast::<false>(
                    &mut rows,
                    (0, 320),
                    &(&[], &[], &[], &e),
                    &[(&[sheet(&full)], &[], &[], &e)],
                    (160., 90.),
                    (12, false),
                    &AtomicBool::new(false),
                );
                for y in 0..180 {
                    let (one, mut on) = (sheet(&mips), vec![false; 320]);
                    let (lo, hi) = trim(&one, &e, y, (0, 320), grain);
                    runs(&one, &e, y, (lo, hi), grain, &mut |lo, hi| on[lo..hi].fill(true));
                    for x in (0..320).filter(|x| !on[*x]) {
                        assert_eq!(
                            rows[(y * 320 + x) * 4..][..4],
                            ground[(y * 320 + x) * 4..][..4],
                            "{iris} {deg} {x} {y}"
                        );
                    }
                    let kept = on.iter().filter(|o| **o).count();
                    if iris == 0. {
                        (seen, skipped) = (seen + hi.max(lo) - lo, skipped + hi.max(lo) - lo - kept);
                    }
                }
            }
        }
        assert!(skipped * 5 > seen, "{seen} {skipped}");
    }

    // a picture the rule calls unread gives no pixel of its span any ink, wherever it stands: beside the view, under the
    // camera or behind it, square on or turned so that its vanishing line crosses the frame
    #[test]
    fn unread_pictures_ink_nothing() {
        let px: Vec<u8> = (0..40 * 30)
            .flat_map(|i| if (i % 40 + i / 40) % 3 == 0 { [0; 4] } else { [200, 120, 40, 255] })
            .collect();
        let (mips, e) = (Mips::new(Arc::new(px), (40, 30), [0, 0, 40, 30], [0; 4], true), eye(0.));
        let (mut seed, mut dark, mut lit) = (7u64, 0, 0);
        let mut next = |span: f64| {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            ((seed >> 33) as f64 / (1u64 << 31) as f64 - 0.5) * span
        };
        for n in 0..6000 {
            let [(sx, cx), (sy, cy), (sz, cz)] = [180., 180., if n % 2 == 0 { 0. } else { 90. }].map(|d| next(d).to_radians().sin_cos());
            let (k, at) = (4. + next(6.), [160. + next(1600.), 90. + next(900.), -400. + next(1400.)]);
            let turn = mul(
                &mul(
                    &[[1., 0., 0., 0.], [0., cx, -sx, 0.], [0., sx, cx, 0.]],
                    &[[cy, 0., sy, 0.], [0., 1., 0., 0.], [-sy, 0., cy, 0.]],
                ),
                &[[cz * k, -sz * k, 0., 0.], [sz * k, cz * k, 0., 0.], [0., 0., k, 0.]],
            );
            let world = [0, 1, 2].map(|r| [turn[r][0], turn[r][1], turn[r][2], at[r]]);
            let Some((back, span)) = crate::space::plane(&world, &e, (320, 180), (40., 30.)) else {
                continue;
            };
            let (sheet, spots) = (
                sheet(&mips, back, span),
                (span[2]..span[3]).flat_map(|y| (span[0]..span[1]).map(move |x| (x, y))),
            );
            let inked = |at: (usize, usize)| ink(&sheet, &e, at, 0, &[(0., 0.)], (1., false), 0.) != Ok(None);
            match unread(&back, span, (40., 30.)) {
                true => {
                    assert!(!{ spots }.any(inked), "{world:?}");
                    dark += 1;
                }
                false => lit += 1,
            }
        }
        assert!(dark > 1000 && lit > 1000, "{dark} {lit}");
    }

    // a picture kept only where it drew has the same levels and draws in 3d exactly like the whole picture with
    // clear pixels around it, and so does a rect kept without most of its even middle, sharp or blurred, near or
    // far, square on or turned away
    #[test]
    fn drawn_parts_draw_like_the_whole() {
        let (w, h, [x0, y0, cw, ch]) = (61, 37, [13, 7, 21, 17]);
        let ink = |x: usize, y: usize| match (x0..x0 + cw).contains(&x) && (y0..y0 + ch).contains(&y) {
            true => [(x * 7) as u8, (y * 11) as u8, 90, if (x + y) % 5 == 0 { 0 } else { 255 - x as u8 }],
            false => [0; 4],
        };
        let all = (0..h).flat_map(|y| (0..w).flat_map(move |x| ink(x, y))).collect();
        let part = (y0..y0 + ch).flat_map(|y| (x0..x0 + cw).flat_map(move |x| ink(x, y))).collect();
        let some = (
            Mips::new(Arc::new(all), (w, h), [0, 0, w, h], [0; 4], true),
            Mips::new(Arc::new(part), (w, h), [x0, y0, cw, ch], [0; 4], true),
        );
        let plate = |radius: f64| {
            let c = origami_lang::Clip {
                w: 241,
                h: 170,
                radius,
                ..crate::tests::clip("rect", "")
            };
            let (size, ink) = ((640., 360.), [255, 136, 0, 204]);
            let (w, h) = crate::shape::extent(&c, size, 1.3);
            let hole = crate::shape::hole(&c, (w, h), 1.3).unwrap();
            let (all, rim) = (
                crate::shape::cut(&c, size, 1.3, 0, [0, 0, w, h], ink),
                crate::shape::rim(&c, size, 1.3, hole, ink),
            );
            assert!(rim.len() * 4 < all.len());
            (
                Mips::new(Arc::new(all), (w, h), [0, 0, w, h], [0; 4], true),
                Mips::new(Arc::new(rim), (w, h), [0, 0, w - hole[2], h - hole[3]], hole, true),
            )
        };
        let pairs = [some, plate(0.), plate(9.5)];
        for (whole, kept) in &pairs {
            assert_eq!(whole.0.len(), kept.0.len());
            for (l, (a, b)) in whole.0.iter().zip(&kept.0).enumerate() {
                let at = (0..a.2.1).flat_map(|y| (0..a.2.0).map(move |x| (x, y)));
                assert!(a.2 == b.2 && at.clone().all(|(x, y)| texel(a, x, y) == texel(b, x, y)), "{l}");
                assert!(l == 0 || at.clone().all(|(x, y)| flag(a, x, y) == flag(b, x, y)), "{l}");
            }
        }
        for (iris, (whole, kept)) in [0., 60., 300.].into_iter().flat_map(|iris| pairs.iter().map(move |p| (iris, p))) {
            let e = eye(iris);
            for (deg, at, size) in [
                (0., [60., 40., 0.], 4.),
                (50., [200., 90., -60.], 4.),
                (-70., [120., 20., 150.], 2.),
                (85., [100., 90., -300.], 4.),
                (20., [150., 70., 600.], 0.5),
            ] {
                let ((s, c), (w, h)) = (f64::to_radians(deg).sin_cos(), whole.size());
                let size = size * 61. / w;
                let world = [[c * size, 0., s, at[0]], [0., size, 0., at[1]], [-s * size, 0., c, at[2]]];
                let (back, span) = crate::space::plane(&world, &e, (320, 180), (w, h)).unwrap();
                let draw = |mips: &Mips| {
                    let mut rows: Vec<u8> = (0..320 * 180 * 4).map(|i| (i % 251) as u8).collect();
                    let sheet = sheet(mips, back, span);
                    cast::<false>(
                        &mut rows,
                        (0, 320),
                        &(&[], &[], &[], &e),
                        &[(&[sheet], &[], &[], &e)],
                        (160., 90.),
                        (12, false),
                        &AtomicBool::new(false),
                    );
                    rows
                };
                assert!(draw(whole) == draw(kept), "{iris} {deg}");
            }
        }
    }

    // when a 3d model is looked at coarsely, each area counts as being as close as its closest point
    #[test]
    fn pyramids_keep_the_nearest() {
        let far: Vec<u16> = (0..7 * 5).map(|i| (i * 7919 % 251) as u16 * 200).collect();
        let d = Depth::new(Arc::new(far.iter().flat_map(|v| v.to_le_bytes()).collect()), (7, 5), 1., 0.);
        let most = |l: usize, x: usize, y: usize| (0..7 * 5).filter(|i| i % 7 >> l == x && i / 7 >> l == y).map(|i| far[i]).max();
        for (l, (px, w, h)) in d.up.iter().enumerate() {
            assert_eq!((*w, *h), (7usize.div_ceil(2 << l), 5usize.div_ceil(2 << l)));
            assert!((0..w * h).all(|i| Some(px[i]) == most(l + 1, i % w, i / w)));
        }
        assert_eq!(d.up.len(), 3);
    }

    // a clip casts no shadow beyond its own edges, and its shadow matches how see-through it is at each spot
    #[test]
    fn shadows_end_at_the_picture() {
        let px: Vec<u8> = (0..48 * 32).flat_map(|i| [9, 8, 7, (i * 5 % 256) as u8]).collect();
        let mips = Mips::new(Arc::new(px), (48, 32), [0, 0, 48, 32], [0; 4], true);
        for (i, lod) in (0..90 * 70 * 4).zip([0., 1., 3., 8.].into_iter().cycle()) {
            let at = ((i % 90) as f64 * 1.3 - 40., (i / 90 % 70) as f64 * 1.3 - 40.);
            let level = f64::min(lod, mips.0.len() as f64 - 1.);
            assert_eq!(mips.cover(at, lod), mips.tap(at, ((0., 0.), 1., level))[3] / 255.);
        }
        assert!(mips.cover((-200., 5.), 1.) == 0. && mips.cover((20., 12.), 1.) > 0.);
    }

    // a blurred 3d model keeps its soft rim past its outline instead of being cut off there in steps
    #[test]
    fn blurred_models_keep_their_rim() {
        let out = |i: usize| ((i % 64) as f64 - 31.5).hypot((i / 64) as f64 - 31.5) - 8.;
        let px: Vec<u8> = (0..64 * 64)
            .flat_map(|i| [200, 100, 50, (255. * (1. - out(i).max(0.) / 8.)).max(0.) as u8])
            .collect();
        let far: Vec<u8> = (0..64 * 64)
            .flat_map(|i| if out(i) > 0. { 0u16 } else { 30000 }.to_le_bytes())
            .collect();
        let (inked, mips) = (
            px.chunks(4).filter(|p| p[3] > 0).count(),
            Mips::new(Arc::new(px), (64, 64), [0, 0, 64, 64], [0; 4], false),
        );
        let e = Eye {
            view: [[1., 0., 0., 0.], [0., 1., 0., 0.], [0., 0., 1., 0.]],
            zoom: 400.,
            focus: 400.,
            iris: 0.,
            lens: 50.,
        };
        let rim = |spread: f64| {
            let (d, mut px) = (Depth::new(Arc::new(far.clone()), (64, 64), 400., spread), vec![0; 64 * 64 * 4]);
            let sheet = Sheet {
                depth: Some(&d),
                ..sheet(&mips, [[0.; 3]; 3], d.span(&e).unwrap())
            };
            cast::<false>(
                &mut px,
                (0, 64),
                &(&[], &[], &[], &e),
                &[(&[sheet], &[], &[], &e)],
                (32., 32.),
                (12, false),
                &AtomicBool::new(false),
            );
            px.chunks(4).filter(|p| p[3] > 0).count()
        };
        assert!(rim(0.) < inked);
        assert_eq!(rim(40.), inked);
    }

    // under motion blur, a clip that holds still between two moving ones is drawn once and gives the same picture as drawing it again for every
    // moment, whether the front ones hide what is behind them or not
    #[test]
    fn still_clips_blur_like_moving_ones() {
        let e = eye(0.);
        let inks = [[250, 40, 30, 255], [20, 200, 90, 255], [30, 60, 240, 255]]
            .map(|c| Mips::new(Arc::new(c.repeat(40 * 30)), (40, 30), [0, 0, 40, 30], [0; 4], true));
        let sheet = |nth: usize, deg: f64, at: [f64; 3], alpha: f64| {
            let (s, c) = deg.to_radians().sin_cos();
            let world = [[c * 4., 0., s, at[0]], [0., 4., 0., at[1]], [-s * 4., 0., c, at[2]]];
            let (back, span) = crate::space::plane(&world, &e, (320, 180), (40., 30.)).unwrap();
            Sheet {
                alpha,
                nth,
                part: None,
                ..sheet(&inks[nth], back, span)
            }
        };
        let pose = |k: f64, a: f64| {
            [
                sheet(0, 10. * k, [60. + 12. * k, 30., 40.], 0.8),
                sheet(1, 20., [90., 10., 0.], a),
                sheet(2, -15. * k, [150. - 9. * k, 50., -40.], a),
            ]
        };
        let draw = |still: &[Sheet], lists: &[Vec<Sheet>]| {
            let (mut px, halt) = ([7, 9, 11, 255].repeat(320 * 180), AtomicBool::new(false));
            let shots: Vec<Shot> = lists.iter().map(|l| (&l[..], &[][..], &[][..], &e)).collect();
            cast::<false>(&mut px, (0, 320), &(still, &[], &[], &e), &shots, (160., 90.), (4, false), &halt);
            px
        };
        for a in [0.8, 1.] {
            let apart = |k: f64| {
                let [left, _, right] = pose(k, a);
                vec![left, right]
            };
            let ([_, held, _], moments) = (pose(0., a), [0., 1., 2., 3.]);
            let (once, again) = (draw(&[held], &moments.map(apart)), draw(&[], &moments.map(|k| pose(k, a).into())));
            assert!(once == again && once.chunks(4).any(|p| p != [7, 9, 11, 255]));
        }
    }

    // a text(' ') rotated in 3d, or matted under an aperture, draws nothing instead of crashing
    #[test]
    fn empty_pictures_turn_in_3d() {
        let dir = crate::tests::scratch("empty-3d");
        for clip in [
            "text(' ').rotateY(20)",
            "text(' ').depth(0.5).matte(rect(20, 20).depth(0.5)), camera({ aperture: 300, focus: 0.2 })",
        ] {
            let src = format!("settings({{ size: [64, 36] }})\nstack(color('#203040'), {clip}).for(1)");
            let px = crate::Preview::default().frame(&crate::tests::script(&dir, &src), 0., (64, 36));
            assert_eq!(px[..4], [0x40, 0x30, 0x20, 255]);
        }
    }

    // pages that meet a pixel within a hair of each other in depth keep their stack order, whatever order the walk reads them in
    #[test]
    fn near_ties_keep_the_stack_order() {
        let e = Eye {
            view: [[1., 0., 0., 0.], [0., 1., 0., 0.], [0., 0., 1., 0.]],
            zoom: 400.,
            focus: 400.,
            iris: 0.,
            lens: 50.,
        };
        let s = 1. / 400.;
        let pages = [[255, 0, 0, 255], [0, 255, 0, 255], [0, 0, 255, 255]]
            .map(|c: [u8; 4]| Mips::new(Arc::new(c.repeat(64 * 36)), (64, 36), [0, 0, 64, 36], [0; 4], true));
        let sheets: Vec<_> = (pages.iter().zip([1.6e-4, 0.8e-4, 0.]))
            .enumerate()
            .map(|(nth, (mips, a))| Sheet {
                nth,
                part: None,
                ..sheet(mips, [[s, 0., 0.], [0., s, 0.], [s * a, 0., s * (1. - a * 40.499)]], [0, 64, 0, 36])
            })
            .collect();
        let mut rows = vec![0; 64 * 36 * 4];
        cast::<false>(
            &mut rows,
            (0, 64),
            &(&[], &[], &[], &e),
            &[(&sheets, &[], &[], &e)],
            (32., 18.),
            (12, false),
            &AtomicBool::new(false),
        );
        assert_eq!(rows[(18 * 64 + 40) * 4..][..4], [0, 0, 255, 255]);
    }
}
