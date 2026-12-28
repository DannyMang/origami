use crate::place::live;
use origami_lang::Clip;
use std::{borrow::Cow, f64::consts::TAU};

pub fn us(s: f64) -> f64 {
    let us = (s * 1e6).round();
    us - (us / 1e6 > s) as u8 as f64
}

fn ticks(s: f64, tb: f64) -> f64 {
    (us(s) * tb / 1e6).round()
}

fn onset(start: f64, fps: f64) -> f64 {
    ((start - 1e-6) * fps).ceil() / fps
}

pub fn own(gap: f64) -> bool {
    (gap - 1.).abs() <= 0.01
}

pub fn paced(stamps: &[(f64, bool)], fit: Option<(f64, f64)>, frame: f64) -> Option<(f64, f64)> {
    fit.filter(|(len, _)| !own(len / frame) && !own((stamps[stamps.len() - 1].0 - stamps[0].0) / (stamps.len() - 1) as f64 / frame))
}

fn coarse(speed: f64, fps: f64, (n, d, tb): (f64, f64, f64)) -> bool {
    tb * d / n < 2. && own(fps * d / n / speed)
}

pub fn fine(speed: f64, fps: f64, (n, d, tb): (f64, f64, f64)) -> f64 {
    match coarse(speed, fps, (n, d, tb)) {
        true => n * (1e4 / n).log2().ceil().max(0.).exp2(),
        false => tb,
    }
}

pub fn nearest(start: f64, speed: f64, fps: f64, (n, d, tb): (f64, f64, f64), fit: Option<(f64, f64)>) -> (f64, f64) {
    match fit {
        Some(_) => ((start * fps + 1e-6).round() / fps, 0.),
        None => (start, (tb / fps * (1. - fps * d / n / speed).max(0.) / 2.).floor()),
    }
}

fn land(past: f64, speed: f64, fps: f64, tb: f64, (start, shift): (f64, f64)) -> i64 {
    (((past / speed + start / (1. / tb) + 1e-6).floor() - shift) * fps / tb).round() as i64
}

pub fn lattice(stamps: &[(f64, bool)], tb: f64) -> Option<(f64, f64)> {
    let [first, .., last] = stamps else {
        return None;
    };
    let (first, count, span) = (first.0, stamps.len() as f64, last.0 - first.0);
    let mut gaps: Vec<f64> = stamps.windows(2).map(|w| w[1].0 - w[0].0).collect();
    let mid = gaps.len() / 2;
    let median = *gaps.select_nth_unstable_by(mid, f64::total_cmp).1;
    let whole: f64 = gaps.iter().map(|gap| (gap / median).round()).sum();
    let walk = |unit: f64, _| {
        let (mut grid, mut at, [mut i, mut p, mut ii, mut ip]) = (0., 0., [0.; 4]);
        for past in stamps[1..].iter().map(|p| p.0 - first) {
            let step = ((past - grid) / unit).round();
            (grid, at) = (grid + step * unit, at + step);
            grid += (past - grid) / 4.;
            (i, p, ii, ip) = (i + at, p + past, ii + at * at, ip + at * past);
        }
        (count * ip - i * p) / (count * ii - i * i)
    };
    let fit = |unit: f64| {
        let unit = (0..3).fold(unit, walk);
        let round = [1., 1.001].map(|ntsc| tb * ntsc / (tb * ntsc / unit).round());
        let len = round
            .into_iter()
            .find(|len| (len - unit).abs() * span * 4. <= unit * unit)
            .unwrap_or(unit);
        let turn = |p: &(f64, bool)| (TAU * (p.0 - first) / len).sin_cos();
        let (sin, cos) = stamps.iter().map(turn).fold((0., 0.), |(sin, cos), a| (sin + a.0, cos + a.1));
        let origin = first + sin.atan2(cos) / TAU * len;
        let place = |p: &(f64, bool)| (p.0 - origin) / len;
        let off = |w: &&[(f64, bool)]| {
            let [a, b] = [place(&w[0]), place(&w[1])];
            a.round() == b.round() || (b - b.round()).abs() * 3. > 1.
        };
        (len > 0. && stamps.windows(2).filter(off).count() * 4 <= stamps.len()).then_some((len, origin))
    };
    [span / (count - 1.), span / whole].into_iter().find_map(fit)
}

pub fn lean(stamps: &[(f64, bool)], src_in: f64, tb: f64, (len, origin): (f64, f64)) -> f64 {
    let first = stamps.partition_point(|p| p.0 < ticks(src_in, tb)).min(stamps.len() - 1);
    let place = (stamps[first].0 - origin) / len;
    place - place.round()
}

fn due(past: f64, c: &Clip, fps: f64) -> i64 {
    ((past / c.speed + c.start - 1e-6) * fps).ceil() as i64
}

fn first(s: f64, (n, d, tb): (f64, f64, f64)) -> f64 {
    match tb > 0. {
        true => ((ticks(s, tb) - 0.5) * n / d / tb - 1e-9).ceil(),
        false => (s * n / d - 1e-6).ceil(),
    }
}

fn mirror(c: &Clip, fps: f64) -> (Cow<'_, Clip>, Option<f64>) {
    if !c.reverse {
        return (Cow::Borrowed(c), None);
    }
    let (open, close) = (c.start + c.handles.0, c.end - c.handles.1);
    let [from, to] = [open, close].map(|s| ((s - 1e-6) * fps).ceil());
    let flip = (from + to - 1.) / fps;
    let cut = if to / fps - close < 5.005e-4 { from / fps } else { flip - close };
    let start = cut - c.handles.1;
    let clip = Clip {
        start,
        end: start + c.end - c.start,
        handles: (c.handles.1, c.handles.0),
        reverse: false,
        ..c.clone()
    };
    (Cow::Owned(clip), Some(flip))
}

pub fn turned(c: &Clip, t: f64, fps: f64) -> (Cow<'_, Clip>, f64) {
    let (c, flip) = mirror(c, fps);
    (c, flip.map_or(t, |flip| flip - t))
}

fn clock(c: &Clip, fps: f64, (n, d, tb): (f64, f64, f64)) -> f64 {
    if tb == 0. && own(fps * d / n / c.speed) { n / d } else { tb }
}

pub fn index(c: &Clip, t: f64, fps: f64, (n, d, tb): (f64, f64, f64), dur: f64) -> i64 {
    let tb = clock(c, fps, (n, d, tb));
    let (rate, per) = (n / d, tb * d / n);
    let frames = if dur > 0. { (dur * rate + 1e-3).round().max(1.) } else { f64::MAX };
    let (step, at, first) = (
        fps / rate / c.speed,
        (t - c.start) * fps,
        first(c.src_in, (n, d, tb)).min(frames - 1.).max(0.),
    );
    let len = (c.end - c.start) * c.speed;
    let last = match tb > 0. {
        true => (((first * per).round() + ticks(len, tb) - 0.5) / per - 1e-9).ceil() - first,
        false => (len * rate - 1e-6).ceil(),
    };
    let last = last.min(frames - first) - 1.;
    let low = if c.handles.0 > 0. { -first } else { 0. };
    let tb = fine(c.speed, fps, (n, d, tb));
    let (own, per, from) = (own(step), tb * d / n, nearest(c.start, c.speed, fps, (n, d, tb), None));
    let tick = |i: f64| match own {
        true => land(((first + i) * per).round() - (first * per).round(), c.speed, fps, tb, from),
        false => due(i * (d / n), c, fps),
    };
    let (k, mut i) = ((t * fps).round() as i64, (at / step - 3.).floor().max(low));
    while tick(i + 1.) <= k {
        i += 1.;
    }
    while own && i > low && tick(i - 1.) == k {
        i -= 1.;
    }
    (first + i.min(last).max(low)) as i64
}

pub fn seam(c: &Clip, t: f64, fps: f64, (n, d, tb): (f64, f64, f64), dur: f64, seq: bool) -> Option<(f64, f64, f64, f64)> {
    let shown = |p: &[(&Clip, (Cow<Clip>, Option<f64>))], k: i64| {
        let at = k as f64 / fps;
        let (_, (c, flip)) = p.iter().rev().find(|(c, _)| live(c, at))?;
        Some(index(c, flip.map_or(at, |flip| flip - at), fps, (n, d, tb), dur))
    };
    let (way, into) = match c.reverse {
        true => turned(c, t - 1. / fps, fps),
        false => (Cow::Borrowed(c), t),
    };
    let (a, v, i) = (c.src_in, c.speed, index(&way, into, fps, (n, d, tb), dur));
    let tb = clock(c, fps, (n, d, tb));
    let first = |s: f64| first(s, (n, d, tb)) as i64;
    let (b, cut) = (a + (c.end - c.start) * v, |f: i64| a + (f - first(a)) as f64 * d / n);
    let on = |s: f64| onset(s, fps) - s < 1e-6;
    let slip = |f: i64| match c.reverse && on(way.start) && !on(way.start + (cut(f) - a) / v) {
        true => v / fps,
        false => 0.,
    };
    let near = if c.reverse {
        c.start
    } else {
        c.start + (cut(i) - 4. * d / n - a) / v
    };
    let all = [(c, mirror(c, fps))];
    let mut was: Vec<_> = ((near * fps).floor() as i64..(c.end * fps).ceil() as i64 + 2)
        .map(|k| (k, shown(&all, k)))
        .collect();
    let ends = [c.start, t].map(|s| (s * fps).round() as i64);
    was.sort_by_key(|(k, _)| ends.map(|end| (k - end).abs()).into_iter().min());
    let read = |v: f64| serde_json::from_str(&v.to_string()).unwrap_or(v);
    let (edge, most) = match tb > 0. {
        true if coarse(v, fps, (n, d, tb)) => (0.5 / tb + 1e-6, 500),
        true => (0.6 / tb, i64::MAX),
        false => (1e-4, i64::MAX),
    };
    let reads = |from: f64, to: f64, j: i64| (j - first(from)) as f64 * d / n + edge <= to - from;
    let tail = was.iter().filter(|_| !c.reverse).max_by_key(|(k, w)| (w.is_some(), *k));
    let tail = tail.and_then(|w| w.1).filter(|j| reads(a, b, *j));
    let tiers: [&[i64]; 7] = [&[i, i + 1], &[i + 2], &[i - 1], &[i + 3], &[i - 2], &[i + 4], &[i - 3]];
    let order = tiers
        .into_iter()
        .flat_map(|near| (3..7).flat_map(move |p| [true, false].map(|whole| (near, p, whole))));
    let mut odd = 0;
    for (near, p, whole) in order {
        let k = 10f64.powi(p);
        let reach = if p == 3 {
            (d / n * k) as i64 + 3
        } else {
            ((edge * k) as i64 + 10).min(most)
        };
        let grid = |v: f64| (v * k).round() / k;
        let flat = |v: f64| (grid(v) - v).abs() < 1e-9;
        for &f in near {
            let (mid, slip) = ((cut(f) * k).round() as i64, (slip(f) * k).round() as i64);
            let fit = |mut s: i64| {
                while first(s as f64 / k) > f {
                    s -= 1;
                }
                while first(s as f64 / k) < f {
                    s += 1;
                }
                s
            };
            let mut tries: Vec<_> = (mid - reach..=mid + reach).map(|m| (m + slip, fit(m))).collect();
            tries.sort_by_key(|(m, s)| ((m - slip - s).abs(), (m - slip - mid).abs()));
            for (m, s) in tries.into_iter().map(|(m, s)| (m as f64 / k, s as f64 / k)) {
                let by = if seq { (m - a) / v } else { grid((m - a) / v) };
                let end = s + (b - a) - by * v;
                let end = if flat(end) {
                    grid(end)
                } else if (end - b).abs() < 1e-9 {
                    b
                } else {
                    continue;
                };
                let x = if seq || !flat(c.start + by) {
                    c.start + by
                } else {
                    grid(c.start + by)
                };
                let stop = read(x + (end - s) / v);
                let cuts = first(s - 5e-6) == f && tail.is_none_or(|j| reads(s, end, j));
                if m - a < 0.04 - 1e-9 || end - s < 0.04 - 1e-9 || (stop == c.end) != whole || !cuts {
                    continue;
                }
                let by = match (c.reverse, seq) {
                    (false, _) => by,
                    (true, true) => (end - s) / v,
                    (true, false) => ((c.end - c.start - by) * 1e6).round() / 1e6,
                };
                let halves = match c.reverse {
                    true => [(s, c.start, c.start + (end - s) / v), (a, c.start + by, c.start + by + (m - a) / v)],
                    false => [(a, c.start, c.start + (m - a) / v), (s, x, stop)],
                };
                let [one, two] = halves.map(|(src_in, start, end)| Clip {
                    start: read(start),
                    end: read(end),
                    src_in,
                    ..c.clone()
                });
                let k = ((one.end.min(two.start) - 1e-6) * fps).ceil() as i64 - 1;
                let last = was
                    .iter()
                    .find(|w| w.0 == k && live(&one, k as f64 / fps))
                    .and_then(|w| w.1)
                    .filter(|_| !c.reverse);
                let both = [&one, &two].map(|c| (c, mirror(c, fps)));
                let same = |(k, w): &(i64, Option<i64>)| shown(&both, *k) == *w;
                if last.is_none_or(|j| reads(a, m, j)) && same(&was[odd]) {
                    match was.iter().position(|w| !same(w)) {
                        Some(i) => odd = i,
                        None => return Some((m, s, by, end)),
                    }
                }
            }
        }
    }
    None
}

pub fn stamp(c: &Clip, t: f64, fps: f64, rate: (f64, f64, f64), stamps: &[(f64, bool)], fit: Option<(f64, f64)>) -> i64 {
    let tb = rate.2;
    let at = |s: f64| stamps.partition_point(|p| p.0 < s);
    let first = at(ticks(c.src_in, tb)).min(stamps.len() - 1);
    let end = at(stamps[first].0 + ticks((c.end - c.start) * c.speed, tb)).max(first + 1);
    let low = if c.handles.0 > 0. { 0 } else { first };
    let (k, from, kept) = ((t * fps).round() as i64, stamps[first].0, &stamps[low..end]);
    let shown = match paced(stamps, fit, tb * c.speed / fps) {
        Some((len, origin)) => {
            let place = |p: f64| ((p - origin) / len).round();
            let tick = |p: &(f64, bool)| due((place(p.0) - place(from)) * (len / tb), c, fps);
            kept.partition_point(|p| tick(p) <= k).max(1) - 1
        }
        None => {
            let start = nearest(c.start, c.speed, fps, rate, fit);
            let tick = |p: &(f64, bool)| land(p.0 - from, c.speed, fps, tb, start);
            kept.partition_point(|p| tick(p) < k)
                .min(kept.partition_point(|p| tick(p) <= k).max(1) - 1)
        }
    };
    (low + shown) as i64
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::clip;

    // the preview shows the same frame of a video as the export does, for trimmed, sped-up and slowed clips,
    // for footage whose frame rate differs from the project's and for files timed in milliseconds, once a frame or
    // on an unknown clock, at any speed and start, and each frame is the source frame on screen at its time, counted
    // from the clip's first, or the nearest one when about one source frame passes on each frame of the video
    #[test]
    fn frames_match_export() {
        let held = |(start, end, src_in, speed): (f64, f64, f64, f64), fps: f64, rate: (f64, f64, f64), dur: f64, frames: &[i64]| {
            let c = Clip {
                start,
                end,
                src_in,
                speed,
                ..clip("video", "")
            };
            frames
                .iter()
                .map(|n| index(&c, *n as f64 / fps, fps, rate, dur))
                .collect::<Vec<_>>()
        };
        let see = |span, fps, rate, frames: &[i64]| held(span, fps, rate, 0., frames);
        let (film, thirty, day) = ((30000., 1001., 30000.), (30., 1., 15360.), (24., 1., 12288.));
        assert_eq!(see((5.975, 7.975, 0., 1.), 30., thirty, &[180, 181, 182]), [1, 2, 3]);
        assert_eq!(
            see((0., 40., 0., 1.), 30., film, &[0, 1, 499, 500, 501, 1199]),
            [0, 1, 499, 499, 500, 1198]
        );
        assert_eq!(see((2., 3.666, 4.334, 1.), 30., film, &[60, 61, 109]), [130, 131, 179]);
        assert_eq!(see((3.666, 4.166, 1.5, 2.), 30., film, &[110, 111, 124]), [45, 47, 73]);
        assert_eq!(
            see((4.166, 6.166, 3., 0.5), 30., film, &[125, 126, 127, 183, 184]),
            [90, 90, 91, 118, 119]
        );
        assert_eq!(
            see((9.426, 13.526, 7.77, 0.3), 30., film, &[400, 402, 403, 405]),
            [268, 268, 269, 269]
        );
        assert_eq!(
            see((13.526, 15.7193, 30.01, 1.5), 30., film, &[406, 407, 408, 409]),
            [900, 901, 903, 904]
        );
        assert_eq!(see((0., 3., 1., 1.), 24., film, &[0, 1, 2, 3, 70, 71]), [30, 31, 32, 33, 117, 118]);
        assert_eq!(see((0., 2., 0.5, 1.), 30., thirty, &[0, 1, 59]), [15, 16, 74]);
        assert_eq!(held((0., 1.99, 4.01, 1.), 30., thirty, 6., &[0, 58, 59]), [121, 179, 179]);
        assert_eq!(see((0., 0.99, 1.01, 1.), 30., thirty, &[0, 28, 29]), [31, 59, 60]);
        assert_eq!(
            held((0.4, 0.606, 5.8, 1.), 30., (24000., 1001., 24000.), 6.006, &[12, 15, 17]),
            [140, 142, 143]
        );
        assert_eq!(held((0., 1., 5.98, 1.), 24., day, 6., &[0, 5]), [143, 143]);
        assert_eq!(held((0., 0.1, 3.99, 1.), 30., thirty, 4., &[0, 2]), [119, 119]);
        assert_eq!(see((0.05, 3.05, 0., 1.), 60., day, &[3, 5, 60, 65]), [0, 0, 22, 24]);
        assert_eq!(see((0., 2., 0., 2.), 30., thirty, &[0, 1, 2, 30]), [0, 2, 4, 60]);
        assert_eq!(see((0., 0.3, 0.2, 4.), 30., thirty, &[0, 1, 2, 3, 8]), [6, 10, 14, 18, 38]);
        assert_eq!(see((0.05, 1., 0.2, 2.), 30., thirty, &[2, 3, 4, 5]), [7, 9, 11, 13]);
        assert_eq!(see((0., 1., 0., 1.), 30., (60., 1., 15360.), &[0, 1, 2, 29]), [0, 2, 4, 58]);
        assert_eq!(
            see((0., 0.6, 0.2, 1.5), 30., (30., 1., 1000.), &[0, 1, 2, 3, 4, 5]),
            [6, 7, 9, 10, 12, 13]
        );
        assert_eq!(
            see((0.05, 0.65, 0.2, 0.5), 30., (30., 1., 1000.), &[2, 3, 4, 5, 6, 7]),
            [6, 6, 7, 7, 8, 8]
        );
        assert_eq!(see((0.05, 3.05, 0., 1.), 60., (24., 1., 0.), &[5, 60]), [0, 22]);
        assert_eq!(
            see((0., 2., 0., 1.), 30., day, &[0, 1, 2, 3, 4, 5, 6, 7, 57, 58, 59]),
            [0, 0, 1, 2, 3, 4, 4, 5, 45, 46, 47]
        );
        assert_eq!(see((0.12, 0.42, 0., 5.), 30., (24., 1., 24.), &[4, 5, 6, 7, 8]), [1, 5, 9, 13, 17]);
        assert_eq!(see((0., 1., 0., 2.), 30., (30000., 1001., 0.), &[0, 1, 2, 3]), [0, 1, 3, 5]);
        assert_eq!(see((0., 1.2, 0., 5.), 30., (30., 1., 1000.), &[0, 1, 2, 3]), [0, 5, 10, 15]);
        assert_eq!(see((0., 2., 0., 1.), 30., (30000., 1001., 1000.), &[0, 1, 2, 3]), [0, 1, 2, 3]);
        assert_eq!(see((0.2, 0.7, 0.18018, 1.), 30., (30000., 1001., 0.), &[6, 7, 8]), [5, 6, 7]);
        assert_eq!(
            see((0.215, 3.215, 0., 1.), 30., (30000., 1001., 0.), &[7, 55, 56, 57]),
            [1, 49, 49, 50]
        );
    }

    // splitting a clip in two leaves every frame of the video looking exactly as it did before the split
    #[test]
    fn seams_keep_every_frame() {
        let rates = [
            (30000., 1001., 30000.),
            (30., 1., 15360.),
            (25., 1., 12800.),
            (24., 1., 12288.),
            (60., 1., 15360.),
            (30000., 1001., 0.),
        ];
        let read = |v: f64| serde_json::from_str::<f64>(&v.to_string()).unwrap();
        let (mut changed, mut longer, mut refused, mut early) = (vec![], vec![], vec![], vec![]);
        for (rate, fps) in rates.into_iter().flat_map(|rate| [24., 25., 30., 60.].map(|fps| (rate, fps))) {
            let shown = |clips: &[Clip], t: f64| clips.iter().rev().find(|c| live(c, t)).map(|c| (c.z, index(c, t, fps, rate, 0.)));
            let (mut bad, mut more, mut no, mut held) = (0, 0, 0, 0);
            for (seq, (speed, src_in, start, len)) in [true, false].into_iter().flat_map(|seq| {
                [
                    (0.5, 0., 0., 3.),
                    (0.5, 0.37, 0.2, 2.),
                    (1., 0., 0., 3.),
                    (1., 0.51, 0.7, 2.9),
                    (1.5, 0., 1.234, 2.),
                    (1.5, 0.2, 0., 2.5),
                    (2., 0.1, 0., 3.),
                    (2., 0., 0.5, 2.),
                    (0.5, 0.1, 0.35, 2.5),
                    (0.5, 0.021, 0.2, 2.5),
                    (1., 0.021, 0.05, 2.5),
                    (1., 0.333, 0.35, 2.5),
                    (2., 0.063, 0.15, 2.5),
                ]
                .map(|case| (seq, case))
            }) {
                let b = src_in + len * speed;
                let c = Clip {
                    start,
                    end: read(start + (b - src_in) / speed),
                    src_in,
                    speed,
                    ..clip("video", "")
                };
                let next = Clip {
                    start: c.end,
                    end: c.end + 1.,
                    z: 1,
                    ..clip("video", "")
                };
                for k in (start * fps).ceil() as usize + 1..(c.end * fps) as usize {
                    let Some((m, s, by, end)) = seam(&c, k as f64 / fps, fps, rate, 0., seq) else {
                        no += 1;
                        continue;
                    };
                    let x = if seq {
                        start + by
                    } else {
                        format!("{:.9}", start + by).parse().unwrap()
                    };
                    let one = Clip {
                        end: read(start + (m - src_in) / speed),
                        ..c.clone()
                    };
                    let two = Clip {
                        start: read(x),
                        end: read(x + (end - s) / speed),
                        src_in: s,
                        ..c.clone()
                    };
                    let after = Clip {
                        start: if seq { two.end } else { c.end },
                        end: next.end,
                        ..next.clone()
                    };
                    let (was, now) = ([next.clone(), c.clone()], [after, one, two]);
                    let same = |j: usize| shown(&now, j as f64 / fps) == shown(&was, j as f64 / fps);
                    assert!(same(k), "{rate:?} {fps} {speed} {k}");
                    bad += (0..(next.end * fps) as usize + 2).filter(|j| !same(*j)).count();
                    let alone = |j: &usize| live(&now[1], *j as f64 / fps) && !live(&now[2], *j as f64 / fps);
                    let lead = (src_in * rate.0 / rate.1 - 1e-6).ceil() as i64;
                    let cut = |j: usize| {
                        (index(&now[1], j as f64 / fps, fps, rate, 0.) - lead) as f64 * rate.1 / rate.0
                            + if rate.2 > 0. { 0.6 / rate.2 } else { 1e-4 }
                            > m - src_in
                    };
                    held += (0..(next.end * fps) as usize).filter(alone).filter(|j| cut(*j)).count();
                    let written = [m, s, end, if seq { 0. } else { by }];
                    more += written.iter().any(|v| ((v * 1e3).round() / 1e3 - v).abs() > 1e-9) as usize;
                    assert!(written.iter().all(|v| ((v * 1e6).round() / 1e6 - v).abs() < 1e-9), "{written:?}");
                }
            }
            changed.push(bad);
            longer.push(more);
            refused.push(no);
            early.push(held);
        }
        assert_eq!((changed, early), (vec![0; 24], vec![0; 24]));
        assert_eq!(
            longer,
            [11, 42, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 30, 0, 1, 0, 0, 0, 0, 11, 42, 0, 0]
        );
        assert_eq!(refused.iter().sum::<usize>(), 0);
        for (speed, src_in, start, k, at) in [(1.5, 0.2, 0., 1., 0.24), (2., 0.063, 0.15, 10., 0.103)] {
            let c = Clip {
                start,
                end: start + 2.5,
                src_in,
                speed,
                ..clip("video", "")
            };
            assert_eq!(seam(&c, k / 60., 60., (25., 1., 12800.), 0., true).unwrap().0, at);
        }
    }

    // splitting a reversed clip leaves every frame as it was: the first half takes the later part of the source.
    // the cut lands within four frames of the playhead or six of the source, for footage at the project's rate and
    // at others, at any speed, start and length, and the few places where no cut keeps every frame are refused
    #[test]
    fn reversed_seams_keep_every_frame() {
        let rates = [
            (30000., 1001., 30000.),
            (30., 1., 15360.),
            (25., 1., 12800.),
            (24., 1., 12288.),
            (60., 1., 15360.),
        ];
        let clips = [
            (1., 0., 0., 3.),
            (1., 0.5, 1., 2.),
            (2., 0.1, 0., 3.),
            (0.5, 0., 0.5, 2.),
            (1., 0.51, 0.7, 2.9),
            (1.5, 0.2, 1.234, 2.),
            (1., 0.021, 0.05, 2.517),
            (2., 0.063, 0.15, 2.5),
            (1., 0., 0., 120.),
        ];
        let (mut cut, mut refused) = (0, 0);
        for (rate, fps, seq) in rates
            .into_iter()
            .flat_map(|rate| [24., 25., 30., 60.].map(|fps| (rate, fps)))
            .flat_map(|(rate, fps)| [true, false].map(|seq| (rate, fps, seq)))
        {
            for (speed, src_in, start, len) in clips {
                let c = Clip {
                    start,
                    end: start + len,
                    src_in,
                    speed,
                    reverse: true,
                    ..clip("video", "")
                };
                let shown = |p: &[&Clip], k: usize| {
                    let at = k as f64 / fps;
                    let (c, at) = turned(p.iter().rev().find(|c| live(c, at))?, at, fps);
                    Some(index(&c, at, fps, rate, 0.))
                };
                for k in ((start * fps) as usize + 3..(c.end * fps) as usize - 2).step_by((len / 3.) as usize + 1) {
                    let Some((m, s, by, end)) = seam(&c, k as f64 / fps, fps, rate, 0., seq) else {
                        refused += 1;
                        continue;
                    };
                    let one = Clip {
                        src_in: s,
                        end: start + (end - s) / speed,
                        ..c.clone()
                    };
                    let two = Clip {
                        start: start + by,
                        end: start + by + (m - src_in) / speed,
                        ..c.clone()
                    };
                    cut += 1;
                    assert!(
                        (0..(c.end * fps) as usize + 2).all(|j| shown(&[&one, &two], j) == shown(&[&c], j)),
                        "{rate:?} {fps} {speed} {k}"
                    );
                    let off = (two.start - k as f64 / fps).abs();
                    let far = off * fps > 4. && off * speed * rate.0 / rate.1 > 6.;
                    assert!(!far, "{rate:?} {fps} {speed} {k} {off}");
                }
            }
        }
        assert!(cut > 20000 && refused <= 12, "{cut} {refused}");
    }

    // footage with an uneven frame rate shows the same frame in the preview as in the export, and when its frames
    // are about one to a project frame each is shown once, however early or late it comes
    #[test]
    fn stamps_match_export() {
        let shown = |stamps: &[(f64, bool)], (start, end, src_in, speed): (f64, f64, f64, f64), fps: f64, frames: &[i64]| {
            let c = Clip {
                start,
                end,
                src_in,
                speed,
                ..clip("video", "")
            };
            frames
                .iter()
                .map(|k| stamp(&c, *k as f64 / fps, fps, (30., 1., 15360.), stamps, lattice(stamps, 15360.)))
                .collect::<Vec<_>>()
        };
        let uneven: Vec<_> = (0..180).map(|n| ((n + n / 2) as f64 * 512., n % 24 == 0)).collect();
        let sixty: Vec<_> = (0..480).map(|n| ((n + n / 3 * 2) as f64 * 256., n % 30 == 0)).collect();
        let (uneven, sixty) = (&uneven[..], &sixty[..]);
        assert_eq!(
            shown(uneven, (0., 2.7, 0.5, 1.), 30., &[0, 1, 2, 3, 4, 5, 6, 7]),
            [10, 10, 11, 12, 12, 13, 14, 14]
        );
        assert_eq!(shown(uneven, (0., 1.334, 1., 1.5), 24., &[0, 1, 2, 3, 31]), [20, 21, 22, 23, 58]);
        assert_eq!(shown(uneven, (0., 0.466667, 8.5, 1.), 30., &[0, 1, 2, 13]), [170, 170, 171, 178]);
        assert_eq!(
            shown(sixty, (0., 3., 0., 1.), 30., &[0, 1, 2, 3, 4, 5, 6, 7]),
            [0, 2, 2, 4, 5, 6, 8, 8]
        );
        assert_eq!(shown(sixty, (0., 1.98, 1.01, 0.5), 30., &[0, 1, 2, 3, 4]), [37, 38, 38, 38, 39]);
        let late: Vec<_> = (0..90).map(|n| ((n * 512 + n % 3 * 120) as f64, n % 30 == 0)).collect();
        let late = &late[..];
        assert_eq!(shown(late, (0., 2., 0., 1.), 30., &[0, 1, 2, 3, 4, 5]), [0, 1, 2, 3, 4, 5]);
        assert_eq!(shown(late, (0.05, 2.05, 0., 1.), 30., &[2, 3, 4, 5]), [0, 1, 2, 3]);
        assert_eq!(shown(late, (0.075, 2.075, 0., 1.), 30., &[3, 4, 5]), [1, 2, 3]);
        assert_eq!(shown(late, (0., 1., 0., 2.), 30., &[0, 1, 2, 3]), [0, 2, 4, 6]);
        let rough = |step: i64, odd: i64| -> Vec<_> {
            let off = |n: i64| 15 * ((n * 7919 + odd / 2) % odd - odd / 2);
            (0..150).map(|n| ((n * step + off(n)) as f64, n % 30 == 0)).collect()
        };
        assert_eq!(shown(&rough(512, 25), (0., 2., 0., 2.), 30., &[0, 1, 2, 3, 50]), [0, 2, 4, 6, 100]);
        assert_eq!(shown(&rough(256, 7), (0., 2., 0., 1.), 30., &[0, 1, 2, 3, 50]), [0, 2, 4, 6, 100]);
        let held = |n: i64| n * 512 + (n % 3 % 2) * 120 + n / 60 * 30720;
        let paused: Vec<_> = (0..120).map(|n| (held(n) as f64, n % 30 == 0)).collect();
        assert_eq!(
            shown(&paused, (0., 6., 0., 1.), 24., &[0, 1, 2, 3, 4, 47, 95, 96]),
            [0, 1, 2, 3, 5, 58, 59, 60]
        );
        let drift = |n: i64| n * 512 + n * n / 2 + 15 * ((n * 7919 + 12) % 25 - 12);
        let drift: Vec<_> = (0..150).map(|n| (drift(n) as f64, n % 30 == 0)).collect();
        assert_eq!(lattice(&drift, 15360.), None);
        assert_eq!(
            shown(&drift, (0., 5., 0., 1.), 24., &[0, 1, 2, 3, 4, 5, 6, 7, 8]),
            [0, 1, 3, 4, 5, 6, 7, 9, 10]
        );
        assert_eq!(
            shown(&drift, (0., 2., 0., 2.), 30., &[0, 1, 2, 3, 7, 8, 9, 10, 11]),
            [0, 2, 4, 6, 14, 15, 18, 19, 22]
        );
        assert_eq!(shown(&drift, (0.7, 4., 0., 1.), 24., &[17, 18, 19, 20]), [0, 2, 3, 4]);
    }
}
