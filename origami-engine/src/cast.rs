use crate::{
    lut::spread,
    shade::{Lamp, Sheds, near, onto},
    space::{Eye, Flat},
};
use std::{
    cell::OnceCell,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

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

pub(crate) fn halve(px: &[u8], (w, h): (usize, usize)) -> (Vec<u8>, usize, usize) {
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

impl Mips {
    pub fn new(px: Arc<Vec<u8>>, (w, h): (usize, usize), deep: bool) -> Self {
        let mut all = vec![(px.clone(), vec![], w, h)];
        while let Some((low, was, lw, lh)) = all.last()
            && deep
            && (*lw).max(*lh) > 1
            && (*lw).min(*lh) > 0
        {
            let (same, (small, nw, nh)) = (even(&px, w, all.len() - 1, was, (*lw, *lh)), halve(low, (*lw, *lh)));
            all.push((Arc::new(small), same, nw, nh));
        }
        Self(all)
    }

    pub fn size(&self) -> (f64, f64) {
        (self.0[0].2 as f64, self.0[0].3 as f64)
    }

    fn dot(&self, x: usize, y: usize) -> [f64; 4] {
        let (px, _, w, _) = &self.0[0];
        let s = &px[(y * w + x) * 4..][..4];
        let a = s[3] as f64 / 255.;
        [s[0] as f64 * a, s[1] as f64 * a, s[2] as f64 * a, a]
    }

    pub fn cover(&self, (u, v): (f64, f64), lod: f64) -> f64 {
        let lod = lod.min(self.0.len() as f64 - 1.);
        let ((_, _, w, h), k) = (&self.0[lod as usize], 1. / (1u64 << lod as usize) as f64);
        if u * k < -2. || v * k < -2. || u * k > *w as f64 + 2. || v * k > *h as f64 + 2. {
            return 0.;
        }
        self.tap((u, v), ((0., 0.), 1., lod))[3] / 255.
    }

    #[inline(always)]
    fn flat(&self, (u, v): (f64, f64), (ru, rv): (f64, f64)) -> Option<&[u8]> {
        let l = ((ru.max(rv) * 2.).ceil() as usize).next_power_of_two().trailing_zeros() as usize;
        let ((px, same, w, h), l, (sw, sh)) = (&self.0[l.min(self.0.len() - 1)], l.min(self.0.len() - 1), self.size());
        let edge = |a: f64, n: usize| ((a.max(0.) as usize) >> l).min(n.saturating_sub(1));
        let ((x0, x1), (y0, y1)) = ((edge(u - ru, *w), edge(u + ru, *w)), (edge(v - rv, *h), edge(v + rv, *h)));
        let (at, inked) = (|x: usize, y: usize| &px[(y * w + x) * 4..][..4], (*same.get(y0 * w + x0)?)?);
        let whole = u >= ru && v >= rv && u + ru <= sw && v + rv <= sh && ((x1 + 1) << l) as f64 <= sw && ((y1 + 1) << l) as f64 <= sh;
        let one = self.0.last().is_some_and(|top| top.1.first().is_some_and(Option::is_some));
        let mut all = true;
        'scan: for y in if one { y0..y0 } else { y0..y1 + 1 } {
            for x in x0..x1 + 1 {
                if same[y * w + x] != Some(inked) || (inked && at(x, y) != at(x0, y0)) {
                    all = false;
                    break 'scan;
                }
            }
        }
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

pub struct Depth {
    own: Arc<Vec<u8>>,
    size: (usize, usize),
    up: Vec<(Vec<u16>, usize, usize)>,
    zoom: f64,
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
    pub fn new(own: Arc<Vec<u8>>, (w, h): (usize, usize), zoom: f64) -> Self {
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
        }
    }

    fn far(&self, v: u16) -> f64 {
        self.zoom * (65535. / v as f64 - 1.)
    }

    fn blur(&self, e: &Eye) -> f64 {
        let near = self.far(self.up[self.up.len() - 1].0[0]).max(e.near());
        e.soft(near).max(e.soft(1e12))
    }

    pub fn span(&self, e: &Eye) -> Option<[usize; 4]> {
        let l = self.up.iter().position(|a| a.1 * a.2 <= 4096)?;
        let ((px, w, _), (pw, ph), pad) = (&self.up[l], self.size, self.blur(e) as usize + 2);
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
    pub nth: usize,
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
    let (pu, pv) = (pad(0), pad(1));
    !(out((g[0] + g[2], o[0] + o[2]), pu)
        || out(((w + 1.) * g[2] - g[0], (w + 1.) * o[2] - o[0]), pu)
        || out((g[1] + g[2], o[1] + o[2]), pv)
        || out(((h + 1.) * g[2] - g[1], (h + 1.) * o[2] - o[1]), pv))
}

fn trim(s: &Sheet, e: &Eye, y: usize, (mut lo, mut hi): (usize, usize), grain: f64) -> (usize, usize) {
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
    hits: &[Hit],
) -> Result<Option<(f64, [f64; 4])>, ()> {
    if let Some(d) = s.depth {
        return Ok(film(s, d, e, (x, y), top, iris, grain, lean).filter(|f| f.1[3] > 0.));
    }
    let (b, (sx, sy)) = (&s.back, (x as f64 + 0.5, y as f64 + 0.5));
    let at = |r: usize| b[r][0] * sx + b[r][1] * sy + b[r][2];
    let q = [at(0), at(1), at(2)];
    if q[2] <= 0. || q[2] * e.near() > 1. {
        return Ok(None);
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
        None if hits[after(hits, z)..].iter().any(|(_, ink, s)| covers(ink, s)) => return Err(()),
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
    Ok((ink[3] > 0.).then_some((z, ink)))
}

type Live<'a> = (usize, &'a Sheet<'a>, usize);

fn flick<'a>(live: &mut Vec<Live<'a>>, (sheets, tops): (&'a [Sheet<'a>], &[usize]), i: usize, starts: bool) {
    let at = live.partition_point(|j| j.0 < i);
    match starts {
        true => live.insert(at, (i, &sheets[i], tops[i])),
        false => drop(live.remove(at)),
    }
}

#[inline(always)]
fn plain<'a>(hits: &mut Vec<Hit<'a>>, live: &[Live<'a>], e: &Eye, at: (usize, usize), iris: &[(f64, f64)], fine: (f64, bool)) {
    for &(_, s, top) in live {
        if let Ok(Some((z, ink))) = ink(s, e, at, top, iris, fine, hits) {
            hits.insert(after(hits, z), (z, ink, s));
        }
    }
}

#[inline(never)]
fn glow(p: [f64; 3], (own, y): (usize, usize), (sheets, lamps, sheds, e): &Shot, near: &[Near], mid: (f64, f64)) -> [f64; 3] {
    lamps
        .iter()
        .zip(*sheds)
        .zip(near)
        .fold([1.; 3], |lit, ((l, (.., falls)), (lod, near, mine))| {
            let mine = mine[own].get_or_init(|| onto(near, falls[own].as_deref(), y));
            let left = l.left(p, sheets, own, (*lod, mine), e, mid);
            [0, 1, 2].map(|i| lit[i] * left[i])
        })
}

#[inline(always)]
fn lay(d: &mut [u8], hits: &[Hit], (x, y): (usize, usize), shot: &Shot, near: &[Near], mid: (f64, f64)) {
    let (sheets, lamps, _, e) = shot;
    let under = hits.iter().rposition(|(_, ink, s)| covers(ink, s)).unwrap_or(0);
    for (z, ink, s) in &hits[under..] {
        let ink = match lamps.is_empty() || s.takes == 0 {
            true => *ink,
            false => {
                let p = [(x as f64 + 0.5 - mid.0) * z / e.zoom, (y as f64 + 0.5 - mid.1) * z / e.zoom, *z];
                let own = sheets.iter().position(|o| std::ptr::eq(o, *s)).unwrap_or(0);
                let lit = glow(p, (own, y), shot, near, mid);
                match s.takes {
                    2 => [0., 0., 0., ink[3] * (1. - lit[1])],
                    _ => [ink[0] * lit[0], ink[1] * lit[1], ink[2] * lit[2], ink[3]],
                }
            }
        };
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

type Near = (f64, Vec<(usize, f64, f64)>, Vec<OnceCell<Vec<(usize, f64, f64)>>>);

#[inline(never)]
fn pass<'a>(
    out: &mut [u8],
    y: usize,
    edges: &[(usize, usize, usize, bool)],
    (live, hits): (&mut Vec<Live<'a>>, &mut Vec<Hit<'a>>),
    shot: &Shot<'a>,
    (tops, iris): (&[usize], &[(f64, f64)]),
    near: &[Near],
    fine: (f64, bool),
    mid: (f64, f64),
) {
    let mut on = edges.iter().peekable();
    while let Some(&(from, _, i, starts)) = on.next() {
        flick(live, (shot.0, tops), i, starts);
        for x in from..on.peek().map_or(from, |e| e.0) {
            hits.clear();
            plain(hits, live, shot.3, (x, y), iris, fine);
            lay(&mut out[x * 4..][..4], hits, (x, y), shot, near, mid);
        }
    }
}

type Memo = (usize, Option<(f64, [f64; 4])>);

#[inline(never)]
fn sweep<'a>(
    row: &mut [u8],
    (y, pw, across): (usize, usize, std::ops::Range<usize>),
    (live, turns): (&[Vec<Live<'a>>], &[(usize, u32)]),
    (shots, irises): (&[Shot<'a>], &[Vec<(f64, f64)>]),
    (memo, hits): (&mut [Memo], &mut Vec<Hit<'a>>),
    near: &[Vec<Near>],
    fine: (f64, bool),
    mid: (f64, f64),
) {
    let (fixed, n) = (&live[0], shots.len());
    for x in across {
        let d = &mut row[x * 4..][..4];
        let (base, mut sum) = ([d[0], d[1], d[2], d[3]], [0u32; 2]);
        for &(k, times) in turns {
            let (shot, iris, moved, (mut a, mut b)) = (&shots[k - 1], &irises[k - 1], &live[k], (0, 0));
            d.copy_from_slice(&base);
            hits.clear();
            while a < fixed.len() || b < moved.len() {
                let first = b == moved.len() || a < fixed.len() && fixed[a].1.nth < moved[b].1.nth;
                let ((i, s, top), e) = if first { (fixed[a], shots[0].3) } else { (moved[b], shot.3) };
                (a, b) = (a + first as usize, b + !first as usize);
                let got = match first && memo[i].0 == y * pw + x {
                    true => Ok(memo[i].1),
                    false => {
                        let got = ink(s, e, (x, y), top, iris, fine, hits);
                        if let (true, Ok(got)) = (first, got) {
                            memo[i] = (y * pw + x, got);
                        }
                        got
                    }
                };
                if let Ok(Some((z, ink))) = got {
                    hits.insert(after(hits, z), (z, ink, s));
                }
            }
            lay(d, hits, (x, y), shot, &near[k - 1], mid);
            let v = u32::from_le_bytes([d[0], d[1], d[2], d[3]]);
            sum = [sum[0] + (v & 0xff00ff) * times, sum[1] + (v >> 8 & 0xff00ff) * times];
        }
        let mean = |v: u32| ((v as usize & 0xffff) + n / 2) / n;
        d.copy_from_slice(&[mean(sum[0]), mean(sum[1]), mean(sum[0] >> 16), mean(sum[1] >> 16)].map(|v| v as u8));
    }
}

pub fn cast(
    rows: &mut [u8],
    (top, pw): (usize, usize),
    still: &[Sheet],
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
    let cap = |d: &Depth, e: &Eye| ((d.blur(e) * (0.5 + grain) + 2.).log2().ceil() as usize + 1).min(d.up.len());
    let lists: Vec<(&[Sheet], &Eye)> = [(still, shots[0].3)].into_iter().chain(shots.iter().map(|s| (s.0, s.3))).collect();
    let tops: Vec<Vec<usize>> = lists
        .iter()
        .map(|(sheets, e)| sheets.iter().map(|s| s.depth.map_or(0, |d| cap(d, e))).collect())
        .collect();
    let (mut memo, mut live): (Vec<Memo>, _) = (vec![(usize::MAX, None); still.len()], vec![vec![]; n + 1]);
    let (mut once, mut sums) = (vec![0u8; pw * 4], vec![0u16; pw * 4]);
    let mut marks: Vec<usize> = vec![];
    let (mut hits, mut edges, mut turns): (Vec<Hit>, Vec<(usize, usize, usize, bool)>, Vec<(usize, u32)>) = (vec![], vec![], vec![]);
    for (y, row) in (top..)
        .zip(rows.chunks_exact_mut(pw * 4))
        .take_while(|_| !halt.load(Ordering::Relaxed))
    {
        let near: Vec<Vec<_>> = shots
            .iter()
            .map(|(sheets, _, sheds, _)| {
                let cut = |(lod, all, _): &Sheds| (*lod, near(all, y), vec![OnceCell::new(); sheets.len()]);
                sheds.iter().map(cut).collect()
            })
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
                let (lo, hi) = match s.depth {
                    Some(_) => ends,
                    None => trim(s, e, y, ends, grain),
                };
                if lo < hi {
                    edges.extend([(lo, l, i, true), (hi, l, i, false)]);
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
            let (l, calm) = ((marks[0] == 0) as usize, (still, shots[0].1, shots[0].2, shots[0].3));
            pass(
                row,
                y,
                &edges,
                (&mut live[l], &mut hits),
                if l == 0 { &calm } else { &shots[0] },
                (&tops[l], &irises[0]),
                &near[0],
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
                pass(
                    &mut once,
                    y,
                    &edges[own(k + 1)],
                    (&mut live[k + 1], &mut hits),
                    shot,
                    (&tops[k + 1], iris),
                    &near[k],
                    fine,
                    mid,
                );
                sums[lo..hi].iter_mut().zip(&once[lo..hi]).for_each(|(a, v)| *a += *v as u16);
            }
            let mean = |(d, a): (&mut u8, &u16)| *d = ((*a as usize + n / 2) / n) as u8;
            row[lo..hi].iter_mut().zip(&sums[lo..hi]).for_each(mean);
            continue;
        }
        let (mut runs, mut loose) = (edges.chunk_by(|a, b| a.0 == b.0).peekable(), 0);
        while let Some(run) = runs.next() {
            for &(_, l, i, starts) in run {
                flick(&mut live[l], (lists[l].0, &tops[l]), i, starts);
                if l > 0 {
                    loose = if starts { loose + 1 } else { loose - 1 };
                }
            }
            let ends = runs.peek().map_or(run[0].0, |next| next[0].0);
            if loose == 0 && live[0].is_empty() {
                continue;
            }
            turns.clear();
            turns.extend((1..=n).filter(|k| !live[*k].is_empty()).map(|k| (k, 1)));
            if turns.len() < n {
                let rest = (1..=n).find(|k| live[*k].is_empty()).unwrap_or(1);
                turns.push((rest, (n - turns.len()) as u32));
            }
            sweep(
                row,
                (y, pw, run[0].0..ends),
                (&live, &turns),
                (shots, &irises),
                (&mut memo, &mut hits),
                &near,
                fine,
                mid,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // in 3d, areas of a picture that are one flat colour or fully see-through are recognised so they draw quickly
    #[test]
    fn flat_regions_are_known() {
        let px: Vec<u8> = (0..64 * 64)
            .flat_map(|i| if i % 64 < 32 { [9, 8, 7, 255] } else { [0; 4] })
            .collect();
        let mips = Mips::new(Arc::new(px), (64, 64), true);
        assert_eq!(mips.flat((16., 32.), (4., 4.)), Some(&[9, 8, 7, 255][..]));
        assert_eq!(mips.flat((48., 32.), (4., 4.)).map(|c| c[3]), Some(0));
        assert_eq!(mips.flat((62., 32.), (4., 4.)).map(|c| c[3]), Some(0));
        assert_eq!(mips.flat((32., 32.), (4., 4.)), None);
        assert_eq!(mips.flat((2., 32.), (4., 4.)), None);
        let one = Mips::new(Arc::new([9, 8, 7, 255].repeat(37 * 23)), (37, 23), true);
        assert_eq!(one.flat((18., 11.), (4., 4.)), Some(&[9, 8, 7, 255][..]));
        assert_eq!(one.flat((35., 11.), (4., 4.)), None);
    }

    // the ends of a row that cannot touch a turned picture are skipped, and no pixel that can touch it is
    #[test]
    fn rows_skip_only_empty_space() {
        let (mips, mut kept, mut skipped) = (Mips::new(Arc::new(vec![255; 40 * 30 * 4]), (40, 30), true), 0, 0);
        for (iris, grain) in [(0., 1.), (60., 0.5), (300., 0.25)] {
            let e = Eye {
                view: [[1., 0., 0., -160.], [0., 1., 0., -90.], [0., 0., 1., 400.]],
                zoom: 400.,
                focus: 400.,
                iris,
                lens: 50.,
            };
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
                let (sheet, b) = (
                    Sheet {
                        mips: &mips,
                        depth: None,
                        casts: false,
                        takes: 0,
                        back,
                        span,
                        alpha: 1.,
                        mul: false,
                        nth: 0,
                    },
                    &back,
                );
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

    // when a 3d model is looked at coarsely, each area counts as being as close as its closest point
    #[test]
    fn pyramids_keep_the_nearest() {
        let far: Vec<u16> = (0..7 * 5).map(|i| (i * 7919 % 251) as u16 * 200).collect();
        let d = Depth::new(Arc::new(far.iter().flat_map(|v| v.to_le_bytes()).collect()), (7, 5), 1.);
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
        let mips = Mips::new(Arc::new(px), (48, 32), true);
        for (i, lod) in (0..90 * 70 * 4).zip([0., 1., 3., 8.].into_iter().cycle()) {
            let at = ((i % 90) as f64 * 1.3 - 40., (i / 90 % 70) as f64 * 1.3 - 40.);
            let level = f64::min(lod, mips.0.len() as f64 - 1.);
            assert_eq!(mips.cover(at, lod), mips.tap(at, ((0., 0.), 1., level))[3] / 255.);
        }
        assert!(mips.cover((-200., 5.), 1.) == 0. && mips.cover((20., 12.), 1.) > 0.);
    }

    // under motion blur, a clip that holds still between two moving ones is drawn once and gives the same picture as drawing it again for every moment
    #[test]
    fn still_clips_blur_like_moving_ones() {
        let e = Eye {
            view: [[1., 0., 0., -160.], [0., 1., 0., -90.], [0., 0., 1., 400.]],
            zoom: 400.,
            focus: 400.,
            iris: 0.,
            lens: 50.,
        };
        let inks =
            [[250, 40, 30, 255], [20, 200, 90, 128], [30, 60, 240, 200]].map(|c| Mips::new(Arc::new(c.repeat(40 * 30)), (40, 30), true));
        let sheet = |nth: usize, deg: f64, at: [f64; 3]| {
            let (s, c) = deg.to_radians().sin_cos();
            let world = [[c * 4., 0., s, at[0]], [0., 4., 0., at[1]], [-s * 4., 0., c, at[2]]];
            let (back, span) = crate::space::plane(&world, &e, (320, 180), (40., 30.)).unwrap();
            Sheet {
                mips: &inks[nth],
                depth: None,
                casts: false,
                takes: 0,
                back,
                span,
                alpha: 0.8,
                mul: false,
                nth,
            }
        };
        let pose = |k: f64| {
            [
                sheet(0, 10. * k, [60. + 12. * k, 30., 40.]),
                sheet(1, 20., [90., 10., 0.]),
                sheet(2, -15. * k, [150. - 9. * k, 50., -40.]),
            ]
        };
        let draw = |still: &[Sheet], lists: &[Vec<Sheet>]| {
            let (mut px, halt) = ([7, 9, 11, 255].repeat(320 * 180), AtomicBool::new(false));
            let shots: Vec<Shot> = lists.iter().map(|l| (&l[..], &[][..], &[][..], &e)).collect();
            cast(&mut px, (0, 320), still, &shots, (160., 90.), (4, false), &halt);
            px
        };
        let apart = |k: f64| {
            let [a, _, b] = pose(k);
            vec![a, b]
        };
        let ([_, held, _], moments) = (pose(0.), [0., 1., 2., 3.]);
        let (once, again) = (draw(&[held], &moments.map(apart)), draw(&[], &moments.map(|k| pose(k).into())));
        assert!(once == again && once.chunks(4).any(|p| p != [7, 9, 11, 255]));
    }

    // a text(' ') rotated in 3d draws nothing instead of crashing
    #[test]
    fn empty_pictures_turn_in_3d() {
        let dir = crate::tests::scratch("empty-3d");
        let src = "settings({ size: [64, 36] })\nstack(color('#203040'), text(' ').rotateY(20)).for(1)";
        let px = crate::Preview::default().frame(&crate::tests::script(&dir, src), 0., (64, 36));
        assert_eq!(px[..4], [0x40, 0x30, 0x20, 255]);
    }
}
