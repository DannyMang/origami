use crate::{
    fx,
    lut::{bands, spread},
};
use std::{array, iter::once, sync::Arc};

pub fn spin((x, y): (f64, f64), k: f64, deg: f64) -> (f64, f64) {
    let (s, c) = deg.to_radians().sin_cos();
    (k * (x * c - y * s), k * (x * s + y * c))
}

fn lit(row: &[u8]) -> Option<(usize, usize)> {
    let any = |b: &[u8]| b.chunks_exact(4).fold(0, |m, p| m | pixel(p)) >> 24 > 0;
    let (a, z) = (row.chunks(64).position(any)?, row.chunks(64).rposition(any)?);
    let at = |n: usize| row[n * 64..].chunks_exact(4).take(16);
    Some((a * 16 + at(a).position(|p| p[3] > 0)?, z * 16 + at(z).rposition(|p| p[3] > 0)?))
}

const ODD: u32 = 0x00ff00ff;
const WIDE: u64 = 0x00ff00ff_00ff00ff;
const HALF: u64 = 0x00800080_00800080;
const SOLID: u64 = 0xff000000_ff000000;

pub const KEPT: usize = 3;

#[cfg(test)]
thread_local!(pub static READ: std::cell::Cell<usize> = const { std::cell::Cell::new(0) });

pub type Level = (Vec<u8>, usize, usize);

fn pixel(p: &[u8]) -> u32 {
    u32::from_le_bytes(*p.first_chunk().unwrap())
}

fn wide(p: &[u8]) -> u64 {
    u64::from_le_bytes(*p.first_chunk().unwrap())
}

fn soak(p: u32) -> u32 {
    let part = |v: u32| {
        let v = (v & ODD) * (p >> 24) + 0x00800080;
        v + (v >> 8 & ODD)
    };
    part(p) >> 8 & ODD | part(p >> 8 | 0xff << 16) & !ODD
}

fn split(p: u32) -> u64 {
    (p & ODD) as u64 | ((p >> 8 & ODD) as u64) << 32
}

fn packed(v: u64) -> u32 {
    v as u32 | ((v >> 32) as u32) << 8
}

fn fade(v: u64, m: u32) -> u64 {
    let v = v * m as u64 + HALF;
    (v + (v >> 8 & WIDE)) >> 8 & WIDE
}

fn mix(a: u64, b: u64, m: u64) -> u64 {
    (a * (256 - m) + b * m + HALF) >> 8 & WIDE
}

struct Step<'a> {
    px: &'a [u8],
    w: usize,
    h: usize,
    by: f64,
    straight: bool,
}

impl Step<'_> {
    fn to(&self, v: f64) -> f64 {
        (v + 0.5) * self.by - 0.5
    }

    #[inline(always)]
    fn tap(&self, u: i64, v: i64) -> u64 {
        let ((x, y), [fx, fy]) = (((u >> 32) as usize, (v >> 32) as usize), [u, v].map(|v| (v >> 24 & 255) as u64));
        let (mut a, mut b) = if x < self.w - 1 && y < self.h - 1 {
            let at = (y * self.w + x) * 4;
            (wide(&self.px[at..at + 8]), wide(&self.px[at + self.w * 4..][..8]))
        } else {
            self.rim(x, y)
        };
        if self.straight && a & b & SOLID != SOLID {
            let both = |v: u64| soak(v as u32) as u64 | (soak((v >> 32) as u32) as u64) << 32;
            (a, b) = (both(a), both(b));
        }
        if a | b == 0 {
            return 0;
        }
        let (even, odd) = (mix(a & WIDE, b & WIDE, fy), mix(a >> 8 & WIDE, b >> 8 & WIDE, fy));
        mix(even as u32 as u64 | odd << 32, even >> 32 | odd >> 32 << 32, fx)
    }

    #[inline(never)]
    fn rim(&self, x: usize, y: usize) -> (u64, u64) {
        let at = |x: usize, y: usize| match x < self.w && y < self.h {
            true => pixel(&self.px[(y * self.w + x) * 4..]) as u64,
            false => 0,
        };
        let (r, low) = (x.wrapping_add(1), y.wrapping_add(1));
        (at(x, y) | at(r, y) << 32, at(x, low) | at(r, low) << 32)
    }
}

pub struct Small<'a> {
    first: Step<'a>,
    last: Step<'a>,
    mix: u64,
}

pub fn halvings(k: f64) -> (usize, u64) {
    let n = (-(k * 1.25).log2()).floor().clamp(0., 16.) as usize;
    match ((0.6 - k * (1 << n) as f64) * 1280.).round().clamp(0., 256.) as u64 {
        256 => (n + 1, 0),
        mix => (n, mix),
    }
}

impl<'a> Small<'a> {
    pub fn new(px: &'a [u8], (w, h): (usize, usize), levels: &'a mut Vec<Level>, k: f64) -> Option<Self> {
        let (n, mix) = halvings(k);
        let last = n + (mix > 0) as usize;
        if last == 0 || px.is_empty() {
            return None;
        }
        levels.resize(levels.len().max(last), Level::default());
        for i in once(n.clamp(1, KEPT)).chain(n.max(1)..=last) {
            if levels[i - 1].0.is_empty() {
                levels[i - 1] = match (1..i).rev().find(|&i| !levels[i - 1].0.is_empty()) {
                    Some(from) => halve(&levels[from - 1].0, (levels[from - 1].1, levels[from - 1].2), i - from, false),
                    None => halve(px, (w, h), i, true),
                };
            }
        }
        let step = |n: usize| {
            let (px, w, h) = match n {
                0 => (px, w, h),
                _ => (&levels[n - 1].0[..], levels[n - 1].1, levels[n - 1].2),
            };
            Step {
                px,
                w,
                h,
                by: 1. / (1 << n) as f64,
                straight: n == 0,
            }
        };
        Some(Self {
            first: step(n),
            last: step(last),
            mix: if mix > 0 { mix } else { 256 },
        })
    }

    fn row(&self, (u, v): (f64, f64), (du, dv): (f64, f64), skip: usize, a: f64, mul: bool, row: &mut [u8]) {
        let fixed = |v: f64| (v * (1u64 << 32) as f64) as i64;
        let from = |s: &Step| {
            let [u, v, du, dv] = [s.to(u), s.to(v), du * s.by, dv * s.by].map(fixed);
            [u + du * skip as i64, v + dv * skip as i64, du, dv]
        };
        let ([mut u, mut v, du, dv], [mut x, mut y, dx, dy]) = (from(&self.first), from(&self.last));
        let a = (a * 256.).round() as u64;
        for d in row.chunks_exact_mut(4) {
            let mut ink = self.last.tap(x, y);
            if self.mix < 256 && ink > 0 {
                ink = mix(self.first.tap(u, v), ink, self.mix);
            }
            (u, v, x, y) = (u + du, v + dv, x + dx, y + dy);
            if ink == 0 {
                continue;
            }
            ink = mix(0, ink, a);
            let under = split(pixel(d));
            if mul {
                let clear = 255 - (under >> 48);
                let part = |by: u32| (ink >> by & 255) * ((under >> by & 255) + clear) / 255 << by;
                ink = part(0) | part(16) | part(32) | ink >> 48 << 48;
            }
            d.copy_from_slice(&packed(ink + fade(under, 255 - (ink >> 48) as u32)).to_le_bytes());
        }
    }
}

fn halve(px: &[u8], (w, h): (usize, usize), times: usize, straight: bool) -> Level {
    let (nw, nh) = (w.div_ceil(1 << times), h.div_ceil(1 << times));
    let mut out = vec![0; nw * nh * 4];
    let fill = |from: usize, rows: &mut [u8]| {
        let pair = |n: usize| [(); 2].map(|_| vec![0; (w.div_ceil(1 << n) * 8).next_multiple_of(64)]);
        let (mut pairs, mut line): (Vec<_>, _) = ((1..=times).map(pair).collect(), pair(times)[0].clone());
        for (y, row) in (from / (nw * 4)..).zip(rows.chunks_exact_mut(nw * 4)) {
            halved(px, w, straight, y, &mut pairs, &mut line);
            row.copy_from_slice(&line[..nw * 4]);
        }
    };
    match w * h < 1 << 19 {
        true => fill(0, &mut out),
        false => spread(&mut out, nw * 4, fill),
    }
    (out, nw, nh)
}

fn halved(px: &[u8], w: usize, straight: bool, y: usize, pairs: &mut [[Vec<u8>; 2]], row: &mut [u8]) {
    if (y << pairs.len()) * w * 4 >= px.len() {
        return row.fill(0);
    }
    let Some((pair, pairs)) = pairs.split_last_mut() else {
        #[cfg(test)]
        READ.set(READ.get() + w);
        let row = &mut row[..w * 4];
        row.copy_from_slice(&px[y * w * 4..][..w * 4]);
        for part in row.as_chunks_mut().0.chunks_mut(16).filter(|_| straight) {
            if part.iter().fold(!0, |a, p| a & pixel(p)) >> 24 < 255 {
                part.iter_mut().for_each(|p| *p = soak(pixel(p)).to_le_bytes());
            }
        }
        return;
    };
    for (y, row) in (y * 2..).zip(&mut *pair) {
        halved(px, w, straight, y, pairs, row);
    }
    let [a, b] = pair.each_ref().map(|line| line.as_chunks::<64>().0);
    for ((d, a), b) in row.as_chunks_mut::<32>().0.iter_mut().zip(a).zip(b) {
        let sum: [u16; 64] = array::from_fn(|i| a[i] as u16 + b[i] as u16);
        *d = array::from_fn(|i| ((sum[i / 4 * 4 + i] + sum[i / 4 * 4 + i + 4] + 2) >> 2) as u8);
    }
}

#[inline(always)]
fn lay(d: &mut [u8], sum: [f64; 4], a: f64, mul: bool) {
    let (under, back) = (1. - sum[3] * a, 255. - d[3] as f64);
    for i in 0..3 {
        let was = d[i] as f64;
        let ink = if mul { sum[i] * (was + 255. - d[3] as f64) / 255. } else { sum[i] };
        d[i] = (ink * a + was * under) as u8;
    }
    d[3] = (d[3] as f64 + back * sum[3] * a) as u8;
}

pub fn wider(top: &mut Vec<(usize, usize)>, more: &[(usize, usize)]) {
    if top.is_empty() {
        return *top = more.to_vec();
    }
    for (a, &b) in top.iter_mut().zip(more) {
        *a = match (a.1 > a.0, b.1 > b.0) {
            (false, _) => b,
            (_, false) => *a,
            _ if b.0 <= a.1 && a.0 <= b.1 => (a.0.min(b.0), a.1.max(b.1)),
            _ if b.1 - b.0 > a.1 - a.0 => b,
            _ => *a,
        };
    }
}

pub fn reach((pw, ph): (usize, usize), (sw, sh): (f64, f64), k: f64, deg: f64, (cx, cy): (f64, f64), part: [usize; 4]) -> [usize; 4] {
    let ((sin, cos), [left, top, w, h]) = (deg.to_radians().sin_cos(), part.map(|v| v as f64));
    let (rx, ry) = (
        k * ((w / 2. + 0.5) * cos.abs() + (h / 2. + 0.5) * sin.abs()) + 1.,
        k * ((w / 2. + 0.5) * sin.abs() + (h / 2. + 0.5) * cos.abs()) + 1.,
    );
    let (mx, my) = spin((left + w / 2. - sw / 2., top + h / 2. - sh / 2.), k, deg);
    let span = |c: f64, r: f64, n: usize| ((c - r).clamp(0., n as f64) as usize, (c + r).ceil().clamp(0., n as f64) as usize);
    let ((x0, x1), (y0, y1)) = (span(cx + mx, rx, pw), span(cy + my, ry, ph));
    [x0, y0, x1, y1]
}

pub fn solid(
    src: &[u8],
    (sw, sh): (usize, usize),
    (cx, cy): (f64, f64),
    part: [usize; 4],
    (pw, ph): (usize, usize),
) -> Vec<(usize, usize)> {
    let (hw, hh) = (sw as f64 / 2., sh as f64 / 2.);
    let [x0, y0, x1, y1] = reach((pw, ph), (sw as f64, sh as f64), 1., 0., (cx, cy), part);
    if x0 == x1 || y0 == y1 {
        return vec![];
    }
    let cols: Vec<f64> = (x0..x1).map(|x| x as f64 + 0.5 - cx + hw - 0.5).collect();
    let row = |y: usize| y as f64 + 0.5 - cy + hh - 0.5;
    let seen = |from: f64, to: f64, at: usize, n: usize| {
        let cell = |v: f64| (v.floor() as i64 - at as i64).clamp(0, n as i64) as usize;
        (cell(from), cell(to + 2.))
    };
    let (left, right) = seen(cols[0], cols[cols.len() - 1], part[0], part[2]);
    let (top, low) = seen(row(y0), row(y1 - 1), part[1], part[3]);
    let shown = &src[top * part[2] * 4..low * part[2] * 4];
    let Some(ink) = shown.chunks_exact(4).find(|p| p[3] == 255) else {
        return vec![];
    };
    let mut parts: Vec<f64> = cols.iter().map(|u| u - u.floor()).collect();
    parts.sort_by(f64::total_cmp);
    parts.dedup();
    let run = |row: &[u8]| {
        let (mut best, mut from) = ((left, left), left);
        for (i, p) in (left..).zip(row[left * 4..right * 4].chunks_exact(4)) {
            if p != ink {
                from = i + 1;
            } else if i + 1 - from > best.1 - best.0 {
                best = (from, i + 1);
            }
        }
        best
    };
    let mut runs = vec![(0, 0); low - top];
    spread(&mut runs, 1, |from, rows| {
        for (r, to) in (from..).zip(rows) {
            *to = run(&shown[r * part[2] * 4..][..part[2] * 4]);
        }
    });
    let safe = |fx: f64, fy: f64| {
        let (sum, mut ends) = (fx::taps(&ink.repeat(4), [0, 0, 2, 2], fx, fy), [[0; 4], [255; 4]]);
        ends.iter_mut().for_each(|d| lay(d, sum, 1., false));
        ends[0] == ends[1]
    };
    let mut rows = vec![(0, 0); ph];
    for (y, to) in rows.iter_mut().enumerate().take(y1).skip(y0) {
        let v = row(y);
        let r = v.floor() as i64 - (part[1] + top) as i64;
        if parts.len() > 8 || r < 0 || r + 1 >= runs.len() as i64 || !parts.iter().all(|u| safe(*u, v - v.floor())) {
            continue;
        }
        let (a, b) = (runs[r as usize], runs[r as usize + 1]);
        let (s0, s1) = (a.0.max(b.0), a.1.min(b.1));
        if s1 > s0 + 1 {
            let at = |u: usize| x0 + cols.partition_point(|c| *c < (part[0] + u) as f64);
            *to = (at(s0), at(s1 - 1));
        }
    }
    rows
}

pub fn blit(
    out: &mut [u8],
    size: (usize, usize),
    src: &[u8],
    from: (usize, usize),
    k: f64,
    deg: f64,
    at: (f64, f64),
    a: f64,
    mul: bool,
    part: [usize; 4],
) -> [usize; 4] {
    under(out, size, src, from, k, deg, at, a, mul, part, &[], &[], None)
}

pub fn under(
    out: &mut [u8],
    (pw, ph): (usize, usize),
    src: &[u8],
    (sw, sh): (usize, usize),
    k: f64,
    deg: f64,
    (cx, cy): (f64, f64),
    a: f64,
    mul: bool,
    part: [usize; 4],
    skip: &[(usize, usize)],
    own: &[(usize, usize)],
    small: Option<Small>,
) -> [usize; 4] {
    if !(k > 0. && a > 0.) || out.is_empty() {
        return [0; 4];
    }
    let ((sin, cos), (hw, hh)) = (deg.to_radians().sin_cos(), (sw as f64 / 2., sh as f64 / 2.));
    let [x0, y0, x1, y1] = reach((pw, ph), (sw as f64, sh as f64), k, deg, (cx, cy), part);
    let uv = |dx: f64, dy: f64| ((dx * cos + dy * sin) / k + hw - 0.5, (dy * cos - dx * sin) / k + hh - 0.5);
    let cols: Vec<f64> = match sin == 0. && cos > 0. {
        true => (x0..x1).map(|x| uv(x as f64 + 0.5 - cx, 0.).0).collect(),
        false => vec![],
    };
    let inked = |v: f64| {
        let ((px, w, h), by, row) = match &small {
            Some(s) => (
                (s.last.px, s.last.w, s.last.h),
                s.last.by,
                s.last.to(v - part[1] as f64).floor() as i64,
            ),
            None => ((src, part[2], part[3]), 1., v.floor() as i64 - part[1] as i64),
        };
        let rows = [row, row + 1].into_iter().filter(|r| (0..h as i64).contains(r));
        let rows = rows.filter_map(|r| lit(&px[r as usize * w * 4..][..w * 4]));
        let (first, last) = rows.reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))?;
        let at = |u: usize| x0 + cols.partition_point(|c| *c < part[0] as f64 + (u as f64 - 0.5) / by - 0.5);
        Some((at(first), at(last + 2)))
    };
    let edge = |c: f64, b: f64, from: usize, n: usize| match b.abs() > 1e-9 {
        true => {
            let (p, q) = ((from as f64 - 1. - c) / b, ((from + n) as f64 - c) / b);
            (p.min(q), p.max(q))
        }
        false => (f64::NEG_INFINITY, f64::INFINITY),
    };
    let inside = |dy: f64| {
        let (u0, u1) = edge(dy * sin / k + hw - 0.5, cos / k, part[0], part[2]);
        let (v0, v1) = edge(dy * cos / k + hh - 0.5, -sin / k, part[1], part[3]);
        let at = |d: f64| (d + cx - 0.5).floor().max(x0 as f64).min(x1 as f64) as usize;
        (at(u0.max(v0) - 1.), at(u1.min(v1) + 2.))
    };
    let clear = |x: usize, u: f64, v: f64| {
        let (s, r) = (u.floor() as i64 - part[0] as i64, v.floor() as i64 - part[1] as i64);
        if cols.is_empty() || s < 0 || s >= part[2] as i64 {
            return 0;
        }
        let row = |r: i64| {
            let held = (0..part[3] as i64).contains(&r);
            held.then(|| &src[(r as usize * part[2] + s as usize) * 4..(r as usize + 1) * part[2] * 4])
        };
        let (top, low) = (row(r), row(r + 1).filter(|_| v.fract() != 0.));
        let ink = |w: Option<&[u8]>, i: usize| w.is_some_and(|w| w[i * 4 + 3] > 0);
        let mut run = 0..256.min(part[2] - s as usize);
        let n = run.position(|i| ink(top, i) || ink(low, i)).unwrap_or(256);
        let end = (x - x0 + (n as f64 * k).ceil() as usize + 2).min(cols.len());
        cols[x - x0..end].partition_point(|c| *c < (part[0] + s as usize + n) as f64 - 1.)
    };
    let first = cols.first().filter(|_| k == 1. && cols.iter().all(|u| u.fract() == 0.));
    let lay = |d: &mut [u8], sum: [f64; 4]| lay(d, sum, a, mul);
    let dots = |row: &mut [u8], lo: usize, hi: usize, dy: f64, flat: f64| {
        let (mut x, mut gap) = (lo, 0);
        while x < hi {
            let (u, v) = match cols.get(x - x0) {
                Some(&u) => (u, flat),
                None => uv(x as f64 + 0.5 - cx, dy),
            };
            let (sum, d) = (fx::taps(src, part, u, v), &mut row[x * 4..x * 4 + 4]);
            x += 1;
            if sum[3] == 0. {
                gap += 1;
                if gap > 3 {
                    x += clear(x, u, v);
                }
                continue;
            }
            gap = 0;
            match a == 1. && !mul && sum[3] == 1. {
                true => d.copy_from_slice(&[sum[0] as u8, sum[1] as u8, sum[2] as u8, 255]),
                false => lay(d, sum),
            }
        }
    };
    let paint = |from: usize, rows: &mut [u8]| {
        for (y, row) in (y0 + from / (pw * 4)..).zip(rows.chunks_exact_mut(pw * 4)) {
            let dy = y as f64 + 0.5 - cy;
            let flat = uv(0., dy).1;
            let (lo, hi) = if cols.is_empty() {
                inside(dy)
            } else {
                inked(flat).unwrap_or((x0, x0))
            };
            let ((s0, s1), left) = (skip.get(y).copied().unwrap_or_default(), lo);
            let (o0, o1) = own.get(y).copied().filter(|_| !cols.is_empty()).unwrap_or_default();
            for (lo, hi) in [(lo, hi.min(s0)), (lo.max(s1), hi)] {
                if let Some(s) = &small {
                    let v = uv(left as f64 + 0.5 - cx, dy);
                    let at = (v.0 - part[0] as f64, v.1 - part[1] as f64);
                    s.row(at, (cos / k, -sin / k), lo - left, a, mul, &mut row[lo * 4..hi.max(lo) * 4]);
                    continue;
                }
                if let Some(&u) = first
                    && flat.fract() == 0.
                {
                    let (left, sy) = (x0 as i64 + part[0] as i64 - u as i64, flat as i64 - part[1] as i64);
                    let (lo, hi) = (left.max(lo as i64), (left + part[2] as i64).min(hi as i64));
                    if lo < hi && (0..part[3] as i64).contains(&sy) {
                        let s = &src[(sy as usize * part[2] + (lo - left) as usize) * 4..];
                        let d = &mut row[lo as usize * 4..hi as usize * 4];
                        for (d, s) in d.chunks_exact_mut(4).zip(s.chunks_exact(4)) {
                            match s[3] {
                                0 => {}
                                255 if a == 1. && !mul => d.copy_from_slice(s),
                                _ => {
                                    let m = s[3] as f64 / 255.;
                                    lay(d, [s[0] as f64 * m, s[1] as f64 * m, s[2] as f64 * m, m]);
                                }
                            }
                        }
                    }
                    continue;
                }
                let from = lo.max(o0).min(hi);
                let (mut x, to) = (from, hi.min(o1).max(from));
                dots(row, lo, from, dy, flat);
                while x < to {
                    dots(row, x, x + 1, dy, flat);
                    let (ink, f) = (*row[x * 4..].first_chunk::<4>().unwrap(), cols[x - x0] - cols[x - x0].floor());
                    let n = cols[x + 1 - x0..to - x0].iter().take_while(|c| **c - c.floor() == f).count();
                    row[x * 4 + 4..(x + 1 + n) * 4].as_chunks_mut().0.fill(ink);
                    x += n + 1;
                }
                dots(row, to, hi, dy, flat);
            }
        }
    };
    let rows = &mut out[y0 * pw * 4..y1 * pw * 4];
    match ((x1 - x0) * (y1 - y0)) >> 13 {
        0 | 1 => paint(0, rows),
        n => bands(rows, pw * 4, n, paint),
    }
    [x0, y0, x1, y1]
}

pub fn join(a: [usize; 4], b: [usize; 4]) -> [usize; 4] {
    match (a[0] < a[2] && a[1] < a[3], b[0] < b[2] && b[1] < b[3]) {
        (false, _) => b,
        (_, false) => a,
        _ => [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])],
    }
}

pub fn meet(a: [usize; 4], b: [usize; 4]) -> [usize; 4] {
    let r = [a[0].max(b[0]), a[1].max(b[1]), a[2].min(b[2]), a[3].min(b[3])];
    if r[0] < r[2] && r[1] < r[3] { r } else { [0; 4] }
}

pub fn wipe(px: &mut [u8], w: usize, [x0, y0, x1, y1]: [usize; 4]) {
    for row in px[y0 * w * 4..y1 * w * 4].chunks_exact_mut(w.max(1) * 4) {
        row[x0 * 4..x1 * 4].fill(0);
    }
}

pub fn lift(px: &[u8], from: [usize; 4], to: [usize; 4]) -> Vec<u8> {
    let (fw, tw) = (from[2] - from[0], to[2] - to[0]);
    let mut out = vec![0; tw * (to[3] - to[1]) * 4];
    let [x0, y0, x1, y1] = meet(from, to);
    for y in y0..y1 {
        let row = &px[((y - from[1]) * fw + x0 - from[0]) * 4..][..(x1 - x0) * 4];
        out[((y - to[1]) * tw + x0 - to[0]) * 4..][..row.len()].copy_from_slice(row);
    }
    out
}

pub fn rolled(px: &[u8]) -> Option<Vec<u8>> {
    let (mut out, mut rest) = (vec![], px.as_chunks::<4>().0);
    while let Some(&ink) = rest.first() {
        if out.len() * 8 > px.len() {
            return None;
        }
        let n = match rest.first_chunk::<256>() {
            Some(run) if *run == [ink; 256] => 256,
            _ => rest.iter().take(256).take_while(|p| **p == ink).count(),
        };
        out.extend(ink);
        out.push((n - 1) as u8);
        rest = &rest[n..];
    }
    Some(out)
}

pub fn unrolled(runs: &[u8], mut out: Vec<u8>) -> Vec<u8> {
    let mut rest = out.as_chunks_mut::<4>().0;
    for [b, g, r, a, more] in runs.as_chunks().0 {
        let (run, left) = rest.split_at_mut(*more as usize + 1);
        run.fill([*b, *g, *r, *a]);
        rest = left;
    }
    out
}

pub fn crop(px: Arc<Vec<u8>>, (w, h): (usize, usize), step: usize) -> (Arc<Vec<u8>>, [usize; 4]) {
    let (rows, whole) = (px.chunks_exact(w.max(1) * 4), |r: Option<&[u8]>| {
        r.and_then(lit) == Some((0, w.saturating_sub(1)))
    });
    if whole(rows.clone().next()) && whole(rows.clone().last()) {
        return (px, [0, 0, w, h]);
    }
    let rows: Vec<_> = rows.map(lit).collect();
    let (top, low) = match (rows.iter().position(Option::is_some), rows.iter().rposition(Option::is_some)) {
        (Some(top), Some(low)) => (top, low + 1),
        _ => return (Arc::new(vec![]), [0; 4]),
    };
    let (left, right) = rows.iter().flatten().fold((w, 0), |b, e| (b.0.min(e.0), b.1.max(e.1 + 1)));
    let [left, top] = [left, top].map(|v| v / step * step);
    if [left, top, right, low] == [0, 0, w, h] {
        return (px, [0, 0, w, h]);
    }
    let cut = px[top * w * 4..low * w * 4]
        .chunks_exact(w * 4)
        .flat_map(|row| &row[left * 4..right * 4]);
    (Arc::new(cut.copied().collect()), [left, top, right - left, low - top])
}

pub fn straight(mut px: Vec<u8>) -> Vec<u8> {
    spread(&mut px, 4, |_, part| {
        for p in part.chunks_exact_mut(4).filter(|p| p[3] > 0 && p[3] < 255) {
            for i in 0..3 {
                p[i] = (p[i] as u32 * 255 / p[3] as u32).min(255) as u8;
            }
        }
    });
    px
}

pub fn nudge(px: &[u8], w: usize, (fx, fy): (f64, f64)) -> Vec<u8> {
    let (mut out, n, cut) = (px.to_vec(), w * 4, |f: f64| (f as usize, (f.fract() * 256.) as u32));
    let ((kx, a), (ky, b), h) = (cut(fx), cut(fy), px.len() / n.max(1));
    if kx + ky == 0 && a + b == 0 {
        return out;
    }
    let mix = |t: u8, u: u8, l: u8, v: u8| {
        let (top, low) = (t as u32 * (256 - a) + u as u32 * a, l as u32 * (256 - a) + v as u32 * a);
        ((top * (256 - b) + low * b) >> 16) as u8
    };
    spread(&mut out, n, |from, rows| {
        for (y, row) in (from / n..).zip(rows.chunks_exact_mut(n)) {
            let [top, low] = [0, 1].map(|d| &px[(y + ky + d).min(h - 1) * n..][..n]);
            let m = (w - 1).saturating_sub(kx) * 4;
            let ((head, tail), (i, k)) = (row.split_at_mut(m), (n - 4 - m, n - m));
            for ((((p, t), u), l), v) in head.iter_mut().zip(&top[i..]).zip(&top[k..]).zip(&low[i..]).zip(&low[k..]) {
                *p = mix(*t, *u, *l, *v);
            }
            for (x, p) in (m / 4..).zip(tail.chunks_exact_mut(4)) {
                let (i, k) = ((x + kx).min(w - 1) * 4, (x + kx + 1).min(w - 1) * 4);
                for c in 0..4 {
                    p[c] = mix(top[i + c], top[k + c], low[i + c], low[k + c]);
                }
            }
        }
    });
    out
}

pub fn shows(m: &[u8], (luma, flip): (bool, bool)) -> f64 {
    let key = match luma {
        true => 0.0722 * m[0] as f64 + 0.7152 * m[1] as f64 + 0.2126 * m[2] as f64,
        false => m[3] as f64,
    };
    (if flip { 255. - key } else { key }) / 255.
}

pub fn keyed(px: &[u8], w: usize, area: [usize; 4], luma: bool) -> Vec<u8> {
    if luma {
        return lift(px, [0, 0, w, px.len() / 4 / w], area);
    }
    let [x0, y0, x1, y1] = area;
    let mut out = Vec::with_capacity((x1 - x0) * (y1 - y0));
    for y in y0..y1 {
        out.extend(px[(y * w + x0) * 4..(y * w + x1) * 4].as_chunks::<4>().0.iter().map(|p| p[3]));
    }
    out
}

pub fn shown(px: &[u8], i: usize, how: (bool, bool)) -> f64 {
    match how.0 {
        true => shows(&px[i * 4..][..4], how),
        false => shows(&[0, 0, 0, px[i]], how),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // what lies under a solid shape is left out where that shape covers it, the shape itself is filled there
    // without being resampled, and no byte changes
    #[test]
    fn covered_pixels_are_left_out() {
        let disc = |n: usize, ink: [u8; 3]| -> Vec<u8> {
            let far = |i: usize| ((i % n) as f64 + 0.5 - n as f64 / 2.).hypot((i / n) as f64 + 0.5 - n as f64 / 2.);
            let px = |i| [ink[0], ink[1], ink[2], ((n as f64 / 2. - 1. - far(i)).clamp(0., 1.) * 255.) as u8];
            (0..n * n).flat_map(px).collect()
        };
        let (low, top) = (disc(90, [200, 40, 10]), disc(60, [13, 77, 201]));
        let cut: Vec<u8> = top.chunks_exact(240).skip(5).take(44).flat_map(|r| r[28..188].to_vec()).collect();
        let mut left = 0;
        for n in 0..300 {
            let at = |m: usize| ((n * m % 97) as f64 / 3. + 20., (n * (m + 4) % 89) as f64 / 4. + 30.);
            let (src, part) = if n % 2 == 0 {
                (&top, [0, 0, 60, 60])
            } else {
                (&cut, [7, 5, 40, 44])
            };
            let cover = solid(src, (60, 60), at(11), part, (128, 128));
            let draw = |skip: &[(usize, usize)]| {
                let (mut out, mut levels) = (vec![9; 128 * 128 * 4], vec![]);
                let k = [1., 0.2, 1.125, 0.3, 1.25, 0.45, 1.375, 0.55][n % 8];
                let (turn, a) = ((n % 3) as f64 * 20., if n % 5 == 0 { 1. } else { 0.6 });
                under(
                    &mut out,
                    (128, 128),
                    &low,
                    (90, 90),
                    k,
                    turn,
                    at(5),
                    a,
                    n % 7 == 0,
                    [0, 0, 90, 90],
                    skip,
                    &[],
                    Small::new(&low, (90, 90), &mut levels, k),
                );
                under(
                    &mut out,
                    (128, 128),
                    src,
                    (60, 60),
                    1.,
                    0.,
                    at(11),
                    1.,
                    false,
                    part,
                    &[],
                    skip,
                    None,
                );
                out
            };
            assert_eq!(draw(&cover), draw(&[]), "{n}");
            left += cover.iter().map(|s| s.1 - s.0).sum::<usize>();
        }
        assert!(left > 300 * 800, "{left}");
    }

    // a cover reaching past the frame is judged by the part the frame shows, and one outside it covers nothing
    #[test]
    fn covers_count_only_what_shows() {
        let bar: Vec<u8> = (0..200 * 8).flat_map(|i| [9, 9, 9, if i % 200 == 120 { 0 } else { 255 }]).collect();
        let cover = |at: (f64, f64)| solid(&bar, (200, 8), at, [0, 0, 200, 8], (64, 16));
        assert_eq!(cover((0., 8.))[8], (21, 64));
        assert!(
            [(-110., 8.), (180., 8.), (0., -10.), (0., 30.)]
                .iter()
                .all(|at| cover(*at).is_empty())
        );
    }

    // a picture shifted by a fraction of a pixel is blended smoothly, and one shifted by nothing is unchanged
    #[test]
    fn nudges_by_any_amount() {
        let px: Vec<u8> = (0..12).flat_map(|i| [i as u8 * 20; 4]).collect();
        let at = |out: &[u8], x: usize, y: usize| out[(y * 4 + x) * 4];
        assert_eq!(nudge(&px, 4, (0., 0.)), px);
        let two = nudge(&px, 4, (2., 0.));
        assert_eq!([0, 1, 2, 3].map(|x| at(&two, x, 0)), [40, 60, 60, 60]);
        let far = nudge(&px, 4, (1.5, 1.));
        assert_eq!([at(&far, 0, 0), at(&far, 2, 1), at(&far, 3, 2)], [110, 220, 220]);
        let tiny = nudge(&px, 4, (0.5, 0.25));
        assert_eq!([at(&tiny, 0, 0), at(&tiny, 3, 2)], [30, 220]);
    }

    // an opaque picture moved by a fraction of a pixel at full opacity gets the bytes that blending each pixel gives
    #[test]
    fn opaque_pixels_are_written_as_blended() {
        let src: Vec<u8> = (0..40 * 30).flat_map(|i| [i as u8 * 7, (i / 40) as u8 * 9, 90, 255]).collect();
        for (cx, cy) in [(32.25, 24.5), (31.7, 23.3), (32.5, 24.), (30.123, 25.877)] {
            let mut out = [50, 60, 70, 200].repeat(64 * 48);
            let mut want = out.clone();
            blit(&mut out, (64, 48), &src, (40, 30), 1., 0., (cx, cy), 1., false, [0, 0, 40, 30]);
            for (i, d) in want.chunks_exact_mut(4).enumerate() {
                let (u, v) = ((i % 64) as f64 + 0.5 - cx + 20. - 0.5, (i / 64) as f64 + 0.5 - cy + 15. - 0.5);
                lay(d, fx::taps(&src, [0, 0, 40, 30], u, v), 1., false);
            }
            assert!(out == want && out[(24 * 64 + 32) * 4 + 3] == 255, "{cx} {cy}");
        }
    }

    // a layer with see-through edges, turned or not, near or far, small or big, looks the same whether or not its empty edges are skipped
    #[test]
    fn clear_margins_change_nothing() {
        let slow = |src: &[u8], (sw, sh): (usize, usize), (pw, ph): (usize, usize), k: f64, deg: f64, (cx, cy): (f64, f64)| {
            let (sin, cos) = f64::to_radians(deg).sin_cos();
            let mut out = [50, 60, 70, 200].repeat(pw * ph);
            for (i, d) in out.chunks_exact_mut(4).enumerate() {
                let (dx, dy) = ((i % pw) as f64 + 0.5 - cx, (i / pw) as f64 + 0.5 - cy);
                let (u, v) = (
                    (dx * cos + dy * sin) / k + sw as f64 / 2. - 0.5,
                    (dy * cos - dx * sin) / k + sh as f64 / 2. - 0.5,
                );
                let sum = fx::taps(src, [0, 0, sw, sh], u, v);
                for n in 0..3 {
                    d[n] = (sum[n] * 0.8 + d[n] as f64 * (1. - sum[3] * 0.8)) as u8;
                }
                d[3] = (d[3] as f64 + (255. - d[3] as f64) * sum[3] * 0.8) as u8;
            }
            out
        };
        let mut src = vec![0; 9 * 7 * 4];
        for (x, y) in [(3, 2), (4, 2), (6, 4), (2, 5)] {
            src[(y * 9 + x) * 4..][..4].copy_from_slice(&[10, 200, 90, 250 - 40 * x as u8]);
        }
        let rows = src.chunks_exact(36).skip(2).take(4);
        let cut = rows.flat_map(|row| &row[8..28]).copied().collect::<Vec<_>>();
        let solid: Vec<u8> = (0..9 * 7).flat_map(|i| [i as u8 * 3, 255 - i as u8, 90, 255]).collect();
        let back = |n: usize| [50, 60, 70, 200].repeat(n);
        for deg in [0., 7., 30., 45., 90., 135., 180., 251., 333.] {
            for (cx, cy, k) in [(8., 8., 1.), (8.3, 7.6, 1.), (8.5, 8.25, 1.7), (7.9, 8.1, 0.6), (1., 15., 1.)] {
                for (whole, px, part) in [
                    (&src, &src, [0, 0, 9, 7]),
                    (&src, &cut, [2, 2, 5, 4]),
                    (&solid, &solid, [0, 0, 9, 7]),
                ] {
                    let mut out = back(256);
                    blit(&mut out, (16, 16), px, (9, 7), k, deg, (cx, cy), 0.8, false, part);
                    assert!(out == slow(whole, (9, 7), (16, 16), k, deg, (cx, cy)) && (cx == 1. || out != back(256)));
                }
            }
        }
        let big: Vec<u8> = (0..600 * 450).flat_map(|i| [i as u8, (i / 600) as u8, 90, 255]).collect();
        for (k, deg) in [(0.3, 0.), (0.3, 30.), (0.3, 90.), (1.6, 7.)] {
            let (mut out, at) = (back(1024 * 768), (512.3, 383.6));
            blit(&mut out, (1024, 768), &big, (600, 450), k, deg, at, 0.8, false, [0, 0, 600, 450]);
            assert!(out == slow(&big, (600, 450), (1024, 768), k, deg, at));
        }
        let band: Vec<u8> = (0..49)
            .flat_map(|i| [200, 100, 50, if (1..4).contains(&(i % 7)) { 255 } else { 0 }])
            .collect();
        let cut = band.chunks_exact(28).flat_map(|row| &row[4..16]).copied().collect::<Vec<_>>();
        let (far, mut out) = ((-f64::MAX, -2.201539143458306e292), back(12));
        blit(&mut out, (4, 3), &cut, (7, 7), f64::MAX, -180., far, 0.8, false, [1, 0, 3, 7]);
        assert!(out == slow(&band, (7, 7), (4, 3), f64::MAX, -180., far) && out != back(12));
    }

    // a layer drawn well under its size keeps its flat colours and its share of thin lines, turned or not, changes
    // little by little as it shrinks, and near its size is left to the plain way of drawing
    #[test]
    fn small_layers_average_what_they_cover() {
        let (w, h) = (301, 201);
        let lined: Vec<u8> = (0..w * h)
            .flat_map(|i| [40, 80, 120, if (i % w + i / w * 3) % 10 == 0 { 255 } else { 0 }])
            .collect();
        let drawn = |src: &[u8], k: f64, deg: f64| {
            let (mut out, mut levels) = ([200; 4].repeat(320 * 240), vec![]);
            let small = Small::new(src, (w, h), &mut levels, k);
            assert_eq!(small.is_some(), k < 0.599);
            under(
                &mut out,
                (320, 240),
                src,
                (w, h),
                k,
                deg,
                (160.3, 120.6),
                1.,
                false,
                [0, 0, w, h],
                &[],
                &[],
                small,
            );
            out
        };
        let mid = |out: &[u8]| out[(120 * 320 + 160) * 4..][..4].to_vec();
        for deg in [0., 33.] {
            assert_eq!(mid(&drawn(&[255; 4].repeat(w * h), 0.3, deg)), [255; 4]);
            for n in 26..=119 {
                let next = drawn(&lined, n as f64 / 200., deg);
                let ink: f64 = next.chunks_exact(4).map(|p| (200. - p[0] as f64) / 160.).sum();
                let whole = (w * h) as f64 / 10. * (n as f64 / 200.).powi(2);
                assert!((ink / whole - 1.).abs() < 0.08, "{n} {deg} {}", ink / whole);
            }
        }
        for k in [0.6, 0.4, 0.3, 0.2, 0.15] {
            let (a, b) = (drawn(&lined, k + 1e-6, 0.), drawn(&lined, k - 1e-6, 0.));
            assert!(a.iter().zip(&b).all(|(a, b)| a.abs_diff(*b) < 3), "{k}");
        }
    }

    // a layer placed on whole pixels keeps its exact colours, blends where it is half see-through,
    // and darkens what is under it in multiply blend mode
    #[test]
    fn whole_pixel_layers_keep_their_pixels() {
        let src = [[10, 20, 30, 255], [0, 0, 0, 0], [200, 100, 50, 128], [40, 80, 120, 255]].concat();
        let drawn = |mul: bool| {
            let mut out = [90, 90, 90, 255].repeat(16);
            blit(&mut out, (4, 4), &src, (2, 2), 1., 0., (2., 2.), 1., mul, [0, 0, 2, 2]);
            [(0, 0), (1, 1), (2, 1), (1, 2), (2, 2)].map(|(x, y)| out[(y * 4 + x) * 4..][..4].to_vec())
        };
        assert_eq!(
            drawn(false),
            [
                [90, 90, 90, 255],
                [10, 20, 30, 255],
                [90, 90, 90, 255],
                [145, 95, 69, 255],
                [40, 80, 120, 255]
            ]
        );
        assert_eq!(
            drawn(true),
            [
                [90, 90, 90, 255],
                [3, 7, 10, 255],
                [90, 90, 90, 255],
                [80, 62, 53, 255],
                [14, 28, 42, 255]
            ]
        );
    }
}
