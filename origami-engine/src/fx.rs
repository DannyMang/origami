use crate::lut::spread;
use origami_lang::{Fx, Val};
use std::{f64::consts::FRAC_PI_2, sync::Arc, thread};

fn hash(x: i64, y: i64, seed: i64) -> f64 {
    let mut n = (x as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15)
        ^ (y as u64).wrapping_mul(0xc2b2_ae3d_27d4_eb4f)
        ^ (seed as u64).wrapping_mul(0x1656_67b1_9e37_79f9);
    n = (n ^ (n >> 31)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    n = (n ^ (n >> 29)).wrapping_mul(0x94d0_49bb_1331_11eb);
    ((n ^ (n >> 32)) & 0xff_ffff) as f64 / 0xff_ffff as f64
}

type Corners = Option<([i64; 3], [f64; 4])>;

fn field(x: f64, y: f64, seed: i64, memo: &mut Corners) -> f64 {
    let ((ix, iy), ease) = ((x.floor(), y.floor()), |f: f64| f * f * (3. - 2. * f));
    let (fx, fy, key) = (ease(x - ix), ease(y - iy), [ix as i64, iy as i64, seed]);
    let at = |(ox, oy)| hash(key[0] + ox, key[1] + oy, seed);
    let [a, b, c, d] = match *memo {
        Some((k, v)) if k == key => v,
        _ => memo.insert((key, [(0, 0), (1, 0), (0, 1), (1, 1)].map(at))).1,
    };
    let (top, low) = (a + (b - a) * fx, c + (d - c) * fx);
    top + (low - top) * fy
}

fn fractal(x: f64, y: f64, seed: i64, gain: f64, ratio: f64, memo: &mut [Corners]) -> f64 {
    let (mut sum, mut a, mut g) = (0., 1., 1.);
    for (k, memo) in (0..).zip(memo) {
        sum += a * (field(x * g, y * g, seed * 31 + k, memo) - 0.5);
        (a, g) = (a * gain, g * ratio);
    }
    sum
}

#[inline(always)]
pub fn taps(px: &[u8], [left, top, w, h]: [usize; 4], u: f64, v: f64) -> [f64; 4] {
    let ((ux, vy), mut sum) = ((u.floor(), v.floor()), [0.; 4]);
    let (fx, fy) = (u - ux, v - vy);
    let (x, y) = (ux as i64 - left as i64, vy as i64 - top as i64);
    let mut tap = |s: &[u8], m: f64| {
        let m = m * s[3] as f64 / 255.;
        let ink = [s[0] as f64, s[1] as f64, s[2] as f64, 1.];
        for i in 0..4 {
            sum[i] += ink[i] * m;
        }
    };
    let one = fx == 0. && fy == 0.;
    if !one && x >= 0 && y >= 0 && x < w as i64 - 1 && y < h as i64 - 1 {
        let i = (y as usize * w + x as usize) * 4;
        let (up, low) = (&px[i..][..8], &px[i + w * 4..][..8]);
        tap(&up[..4], (1. - fx) * (1. - fy));
        tap(&up[4..], fx * (1. - fy));
        tap(&low[..4], (1. - fx) * fy);
        tap(&low[4..], fx * fy);
        return sum;
    }
    let ways = [
        (0, 0, (1. - fx) * (1. - fy)),
        (1, 0, fx * (1. - fy)),
        (0, 1, (1. - fx) * fy),
        (1, 1, fx * fy),
    ];
    for &(ox, oy, m) in &ways[..if one { 1 } else { 4 }] {
        let (sx, sy) = (x.saturating_add(ox), y.saturating_add(oy));
        if sx >= 0 && sy >= 0 && sx < w as i64 && sy < h as i64 {
            tap(&px[(sy as usize * w + sx as usize) * 4..][..4], m);
        }
    }
    sum
}

fn sample(px: &[u8], size: (usize, usize), u: f64, v: f64) -> [u8; 4] {
    let sum = taps(px, [0, 0, size.0, size.1], u, v);
    match sum[3] > 0. {
        true => [sum[0] / sum[3], sum[1] / sum[3], sum[2] / sum[3], sum[3] * 255.].map(|v| v as u8),
        false => [0; 4],
    }
}

fn each<S: Default>(px: &[u8], w: usize, f: impl Fn(f64, f64, &[u8], &mut S) -> [u8; 4] + Sync) -> Vec<u8> {
    let mut out = vec![0; px.len()];
    spread(&mut out, w * 4, |from, rows| {
        let mut memo = S::default();
        for (y, row) in (from / (w * 4)..).zip(rows.chunks_exact_mut(w * 4)) {
            for (x, d) in row.chunks_exact_mut(4).enumerate() {
                d.copy_from_slice(&f(x as f64 + 0.5, y as f64 + 0.5, &px[(y * w + x) * 4..][..4], &mut memo));
            }
        }
    });
    out
}

fn lens(px: &[u8], (w, h): (usize, usize), fov: f64) -> Vec<u8> {
    let (f, (cx, cy)) = (w as f64 / 2. / (fov.abs().to_radians() / 2.).tan(), (w as f64 / 2., h as f64 / 2.));
    each(px, w, |x, y, _, _: &mut ()| {
        let (dx, dy) = (x - cx, y - cy);
        let turn = dx.hypot(dy) / f;
        if fov > 0. && turn >= FRAC_PI_2 {
            return [0; 4];
        }
        let far = if fov > 0. { turn.tan() } else { turn.atan() };
        let k = if turn > 0. { far / turn } else { 1. };
        sample(px, (w, h), cx + dx * k - 0.5, cy + dy * k - 0.5)
    })
}

fn down(mut rows: Vec<&mut [f32]>, r: usize, n: f32) {
    let (h, m) = (rows.len(), rows.first().map_or(0, |row| row.len()));
    let (mut sum, mut ring, none) = (vec![0.; m], vec![0.; (r + 1).min(h) * m], vec![0.; m]);
    let slot = |y: usize| y % (r + 1) * m..y % (r + 1) * m + m;
    for y in 0..h + r {
        let add = if y < h { &*rows[y] } else { &none };
        let old = if y > 2 * r { &ring[slot(y - 2 * r - 1)] } else { &none };
        for ((s, a), o) in sum.iter_mut().zip(add).zip(old) {
            *s += a - o;
        }
        if y >= r {
            ring[slot(y - r)].copy_from_slice(rows[y - r]);
            for (d, s) in rows[y - r].iter_mut().zip(&sum) {
                *d = s / n;
            }
        }
    }
}

fn blur(px: &[u8], w: usize, r: usize) -> Vec<u8> {
    let pre = |p: &[u8]| {
        let a = p[3] as f32;
        [p[0] as f32 * a / 255., p[1] as f32 * a / 255., p[2] as f32 * a / 255., a]
    };
    let (mut a, n, cols) = (
        vec![0.; px.len()],
        (2 * r + 1) as f32,
        (w * 4).div_ceil(thread::available_parallelism().map_or(1, usize::from)),
    );
    spread(&mut a, 4, |from, part| {
        for (d, p) in part.chunks_exact_mut(4).zip(px[from..].chunks_exact(4)) {
            d.copy_from_slice(&pre(p));
        }
    });
    for _ in 0..3 {
        spread(&mut a, w * 4, |_, rows| {
            let mut src = vec![[0.; 4]; w + 3 * r + 1];
            let step = |sum: [f32; 4], (add, old): (&[f32; 4], &[f32; 4])| [0, 1, 2, 3].map(|c| sum[c] + (add[c] - old[c]));
            for row in rows.chunks_exact_mut(w * 4) {
                let row = row.as_chunks_mut::<4>().0;
                src[2 * r + 1..][..w].copy_from_slice(row);
                let mut pairs = src[2 * r + 1..].iter().zip(&src);
                let mut sum = pairs.by_ref().take(r).fold([0.; 4], step);
                for (d, p) in row.iter_mut().zip(pairs) {
                    sum = step(sum, p);
                    *d = sum.map(|v| v / n);
                }
            }
        });
        let mut parts: Vec<Vec<&mut [f32]>> = vec![];
        for row in a.chunks_exact_mut(w * 4) {
            for (j, part) in row.chunks_mut(cols).enumerate() {
                match parts.get_mut(j) {
                    Some(rows) => rows.push(part),
                    None => parts.push(vec![part]),
                }
            }
        }
        thread::scope(|s| parts.into_iter().for_each(|rows| drop(s.spawn(move || down(rows, r, n)))));
    }
    let post = |p: &[f32]| {
        let (k, a) = if p[3] > 0. { (255., p[3]) } else { (1., 1.) };
        [p[0] * k / a, p[1] * k / a, p[2] * k / a, p[3]].map(|v| v.min(255.) as u8)
    };
    let mut out = vec![0; px.len()];
    spread(&mut out, 4, |from, part| {
        for (d, p) in part.chunks_exact_mut(4).zip(a[from..].chunks_exact(4)) {
            d.copy_from_slice(&post(p));
        }
    });
    out
}

fn depth(px: &[u8], (w, h): (usize, usize), most: f32) -> Vec<f32> {
    let mut d: Vec<f32> = px.chunks_exact(4).map(|p| if p[3] < 128 { 0. } else { most }).collect();
    let lit = |row: &[f32]| match most < 0. {
        true => Some((0, row.len())),
        false => Some((row.iter().position(|v| *v != 0.)?, row.iter().rposition(|v| *v != 0.)? + 1)),
    };
    let ys: Vec<_> = (0..h).filter_map(|y| Some((y, lit(&d[y * w..][..w])?))).collect();
    let (x0, x1) = ys.iter().fold((w, 0), |(a, b), (_, (l, r))| (a.min(*l), b.max(*r)));
    let (diag, mut pad) = (std::f32::consts::SQRT_2, vec![0f32; w + 2]);
    let mut pass = |d: &mut [f32], y: usize, back: bool| {
        let (before, rest) = d.split_at_mut(y * w);
        let (row, after) = rest.split_at_mut(w);
        let done = if back {
            after.get(..w)
        } else {
            before.get(before.len().wrapping_sub(w)..)
        };
        match done {
            Some(done) => pad[1..=w].copy_from_slice(done),
            None => pad.fill(0.),
        }
        let sides = pad[x0..x1].iter().zip(&pad[x0 + 1..]).zip(&pad[x0 + 2..]);
        for (v, ((l, m), r)) in row[x0..x1].iter_mut().zip(sides) {
            *v = v.min(m + 1.).min(l + diag).min(r + diag);
        }
        let mut near = 0.;
        let mut step = |v: &mut f32| {
            *v = v.min(near + 1.);
            near = *v;
        };
        match back {
            true => row[x0..x1].iter_mut().rev().for_each(&mut step),
            false => row[x0..x1].iter_mut().for_each(&mut step),
        }
    };
    ys.iter().for_each(|&(y, _)| pass(&mut d, y, false));
    ys.iter().rev().for_each(|&(y, _)| pass(&mut d, y, true));
    d
}

fn roughen(px: &[u8], (w, h): (usize, usize), k: f64, border: f64, scale: f64, sharp: f64, seed: i64) -> Vec<u8> {
    let (deep, soft, cell) = (depth(px, (w, h), (border * k) as f32 + 1.), (0.25 / sharp).min(1.), 0.1 * scale * k);
    each(px, w, |x, y, p, memo: &mut [Corners; 2]| {
        if p[3] == 0 {
            return [p[0], p[1], p[2], 0];
        }
        let edge = ((deep[(y as usize) * w + x as usize] as f64 - 0.5) / (border * k).max(1e-6)).clamp(0., 1.);
        let n = 0.5 + fractal(x / cell, y / cell, seed, 0.5, 2., memo) / 1.5;
        let m = ((edge - n * (1. - soft)) / soft).clamp(0., 1.);
        [p[0], p[1], p[2], (p[3] as f64 * m) as u8]
    })
}

fn displace(px: &[u8], (w, h): (usize, usize), k: f64, amount: f64, size: f64, seed: i64) -> Vec<u8> {
    each(px, w, |x, y, _, [a, b]: &mut [Corners; 2]| {
        let (u, v) = (x / (size * k), y / (size * k));
        let (dx, dy) = (field(u, v, seed * 2, a) * 2. - 1., field(u, v, seed * 2 + 1, b) * 2. - 1.);
        sample(px, (w, h), x + dx * amount * k - 0.5, y + dy * amount * k - 0.5)
    })
}

pub fn now(fx: &[Fx], i: usize) -> Vec<Fx> {
    let (at, whole) = (|v: &Val| Val::Fixed(v.at(i)), |v: &Val| Val::Fixed(v.at(i).floor()));
    let one = |f: &Fx| {
        let mut f = f.clone();
        match &mut f {
            Fx::Lens(v) | Fx::Blur(v) => *v = at(v),
            Fx::Noise(_, seed) | Fx::Fractal { seed, .. } | Fx::Roughen { seed, .. } => *seed = whole(seed),
            Fx::Displace { amount, seed, .. } => (*amount, *seed) = (at(amount), whole(seed)),
            Fx::Levels(..) => {}
        }
        f
    };
    fx.iter().map(one).collect()
}

pub fn reach(fx: &[Fx], k: f64) -> Option<f64> {
    fx.iter().try_fold(0., |m, f| match f {
        Fx::Blur(r) if r.at(0) * k >= 0.5 => Some(m + 5. * (r.at(0) * k).round()),
        Fx::Blur(_) | Fx::Levels(_, _, false) => Some(m),
        Fx::Levels(black, ..) if *black >= 0. => Some(m),
        Fx::Lens(fov) if fov.at(0) == 0. => Some(m),
        _ => None,
    })
}

pub fn paint(fx: &[Fx], mut px: Arc<Vec<u8>>, size: (usize, usize), k: f64) -> Arc<Vec<u8>> {
    let whole = |v: &Val| v.at(0) as i64;
    for f in fx.iter().filter(|_| size.0 * size.1 > 0) {
        let made = match f {
            Fx::Lens(fov) if fov.at(0) != 0. => lens(&px, size, fov.at(0)),
            Fx::Blur(r) if r.at(0) * k >= 0.5 => blur(&px, size.0, (r.at(0) * k).round().min(size.0.max(size.1) as f64) as usize),
            Fx::Lens(_) | Fx::Blur(_) => continue,
            Fx::Levels(black, white, alpha) => {
                let map: [u8; 256] =
                    std::array::from_fn(|v| ((v as f64 / 255. - black) / (white - black).max(1e-6) * 255.).clamp(0., 255.) as u8);
                each(&px, size.0, |_, _, p, _: &mut ()| match alpha {
                    true => [p[0], p[1], p[2], map[p[3] as usize]],
                    false => [map[p[0] as usize], map[p[1] as usize], map[p[2] as usize], p[3]],
                })
            }
            Fx::Noise(amount, seed) => {
                let seed = whole(seed);
                each(&px, size.0, |x, y, p, _: &mut ()| {
                    let add = (hash((x / k) as i64, (y / k) as i64, seed) - 0.5) * 510. * amount;
                    [0, 1, 2, 3].map(|c| if c < 3 { (p[c] as f64 + add).clamp(0., 255.) as u8 } else { p[3] })
                })
            }
            Fx::Fractal { scale, seed } => {
                let (cell, seed) = (scale * k * 2. / 3., whole(seed));
                each(&px, size.0, |x, y, p, memo: &mut [Corners; 6]| {
                    let v = ((0.5 + fractal(x / cell, y / cell, seed, 0.7, 1. / 0.56, memo)) * 255.).clamp(0., 255.) as u8;
                    [v, v, v, p[3]]
                })
            }
            Fx::Roughen {
                border,
                scale,
                sharp,
                seed,
            } => roughen(&px, size, k, *border, *scale, *sharp, whole(seed)),
            Fx::Displace { amount, size: cell, seed } => displace(&px, size, k, amount.at(0), *cell, whole(seed)),
        };
        px = Arc::new(made);
    }
    px
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pixels::lift;

    // .blur() gives the same picture it always has, including when the blur is wider than the picture
    #[test]
    fn blurs_rows_then_columns() {
        let alpha = |i: usize| {
            if i % 7 == 3 {
                0
            } else if i % 3 > 0 {
                255
            } else {
                i * 29 % 256
            }
        };
        let px: Vec<u8> = (0..20)
            .flat_map(|i| [i * 37 % 256, (i * 91 + 20) % 256, (i * 53 + 7) % 256, alpha(i)].map(|v| v as u8))
            .collect();
        let mark = |v: Vec<u8>| {
            (
                v.iter().map(|&b| b as usize).sum::<usize>(),
                (1..).zip(&v).map(|(i, &b)| i * b as usize).sum::<usize>(),
            )
        };
        assert_eq!(
            [1, 2, 6].map(|r| mark(blur(&px, 5, r))),
            [(9466, 388895), (8457, 340500), (7960, 318820)]
        );
    }

    // a blur worked out on what is drawn plus five radii on each side looks the same as the blur of the whole picture
    #[test]
    fn blurs_of_a_window_match_the_whole_picture() {
        let (w, h) = (120, 90);
        let mut px = vec![0; w * h * 4];
        for (x, y) in (40..61).flat_map(|x| (30..44).map(move |y| (x, y))) {
            px[(y * w + x) * 4..][..4].copy_from_slice(&[(x * 37 % 256) as u8, (y * 91 % 256) as u8, 200, (x * y % 200 + 55) as u8]);
        }
        for r in [1., 2., 3., 7., 20.] {
            let fx = [Fx::Blur(Val::Fixed(r))];
            let whole = paint(&fx, Arc::new(px.clone()), (w, h), 1.);
            let m = 5 * r as usize;
            let area = [40 - m.min(40), 30 - m.min(30), (61 + m).min(w), (44 + m).min(h)];
            let (aw, ah) = (area[2] - area[0], area[3] - area[1]);
            let part = paint(&fx, Arc::new(lift(&px, [0, 0, w, h], area)), (aw, ah), 1.);
            for (i, p) in whole.chunks_exact(4).enumerate() {
                let (x, y) = (i % w, i / w);
                let q = match (area[0]..area[2]).contains(&x) && (area[1]..area[3]).contains(&y) {
                    true => &part[((y - area[1]) * aw + x - area[0]) * 4..][..4],
                    false => &[0; 4][..],
                };
                assert!(p[3] == q[3] && (p[3] == 0 || p == q));
            }
        }
    }

    // the roughen effect knows how far each pixel is from the edge of its shape
    #[test]
    fn depth_counts_steps_to_clear_pixels() {
        let px: Vec<u8> = (0..30).flat_map(|i| [0, 0, 0, if i == 14 { 0 } else { 255 }]).collect();
        let d: Vec<i32> = depth(&px, (6, 5), 9.).iter().map(|v| (v * 100.).round() as i32).collect();
        let ring = [100, 141, 100, 141, 200, 100];
        assert_eq!(d, [[100; 6], ring, [100, 100, 0, 100, 200, 100], ring, [100; 6]].concat());
        assert_eq!(depth(&[0, 0, 0, 255].repeat(400), (20, 20), 3.)[210], 3.);
    }

    // an absurdly large or endless .blur() finishes at once instead of hanging
    #[test]
    fn huge_blurs_stop_at_the_picture_size() {
        let px = Arc::new((0..48).map(|i| (i * 37 % 256) as u8).collect::<Vec<_>>());
        let at = |r: f64| paint(&[Fx::Blur(Val::Fixed(r))], px.clone(), (4, 3), 1.);
        assert!(at(1e15) == at(4.) && at(f64::INFINITY) == at(4.) && at(4.) != at(3.));
    }

    // effects on a picture with no width or height do nothing instead of crashing
    #[test]
    fn empty_pictures_pass_through() {
        let all = r#"[{"lens":30},{"blur":4},{"levels":[0.1,0.9,false]},{"noise":[0.2,1]},{"fractal":{"scale":50,"seed":1}},
            {"roughen":{"border":4,"scale":20,"sharp":1,"seed":0}},{"displace":{"amount":10,"size":50,"seed":0}}]"#;
        let fx: Vec<Fx> = serde_json::from_str(all).unwrap();
        for size in [(0, 3), (3, 0), (0, 0)] {
            let px = Arc::new(vec![]);
            assert!(Arc::ptr_eq(&paint(&fx, px.clone(), size, 1.), &px));
        }
    }
}
