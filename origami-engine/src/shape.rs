use crate::{
    cast::HOLE,
    lut::spread,
    text::{self, rgba},
};
use origami_lang::{Clip, Kind, Val};

const FLAT: f64 = 0.25;

fn mix([a, b, d, e]: [f64; 4], t: f64) -> f64 {
    0.5 * (2. * b + (d - a) * t + (2. * a - 5. * b + 4. * d - e) * t * t + (3. * b - a - 3. * d + e) * t * t * t)
}

fn spans(c: &Clip, i: usize) -> impl Iterator<Item = [[f64; 4]; 2]> {
    let p: Vec<(f64, f64)> = c.points.iter().map(|(x, y)| (x.at(i), y.at(i))).collect();
    let (n, open) = (p.len() as i64, c.size > 0. && !c.closed);
    let pick = move |j: i64| p[if open { j.clamp(0, n - 1) } else { j.rem_euclid(n) } as usize];
    (0..if open { n - 1 } else { n }).map(move |k| {
        let q = [-1, 0, 1, 2].map(|o| pick(k + o));
        [q.map(|q| q.0), q.map(|q| q.1)]
    })
}

fn outline(c: &Clip, i: usize, (sx, sy): (f64, f64)) -> Vec<(f64, f64)> {
    let at = |(x, y): &(Val, Val)| (x.at(i), y.at(i));
    if !c.curve {
        return c.points.iter().map(at).collect();
    }
    let bend = |[a, b, d, e]: [f64; 4], s: f64| {
        let (one, two) = (b + (d - a) / 6., d - (e - b) / 6.);
        ((b - 2. * one + two) * s, (one - 2. * two + d) * s)
    };
    let mut out = vec![];
    for [x, y] in spans(c, i) {
        let ((x0, x1), (y0, y1)) = (bend(x, sx), bend(y, sy));
        let n = (0.75 * x0.hypot(y0).max(x1.hypot(y1)) / FLAT).sqrt().ceil().max(1.).min(1024.) as usize;
        out.extend((0..n).map(|j| j as f64 / n as f64).map(|t| (mix(x, t), mix(y, t))));
    }
    out.extend(c.points.last().filter(|_| c.size > 0. && !c.closed).map(at));
    out
}

fn fill(near: &[(&(f64, f64), &(f64, f64))], (ox, oy): (usize, usize), line: &mut [f32], xs: &mut Vec<f64>) -> (usize, usize) {
    let (cw, mut seen) = (line.len(), (line.len(), 0));
    for row in oy * 4..oy * 4 + 4 {
        let y = (row as f64 + 0.5) / 4.;
        let sides = near.iter().filter(|(a, b)| (a.1 <= y) != (b.1 <= y));
        xs.clear();
        xs.extend(sides.map(|(a, b)| a.0 + (y - a.1) / (b.1 - a.1) * (b.0 - a.0)));
        xs.sort_by(f64::total_cmp);
        for span in xs.chunks_exact(2) {
            let (from, to) = (span[0].max(ox as f64) as usize, span[1].ceil().min((ox + cw) as f64) as usize);
            if from < to {
                seen = (seen.0.min(from - ox), seen.1.max(to - ox));
            }
            for x in from..to {
                let part = (span[1].min(x as f64 + 1.) - span[0].max(x as f64)).clamp(0., 1.);
                line[x - ox] += part as f32 / 4.;
            }
        }
    }
    (seen.0.min(seen.1), seen.1)
}

pub fn stroke(
    pts: &[(f64, f64)],
    half: f64,
    shown: f64,
    dash: Option<[f64; 3]>,
    closed: bool,
) -> impl Fn([usize; 4], &mut dyn FnMut(usize, f32)) + Sync {
    let mut far = vec![0.];
    for (a, b) in pts.iter().zip(&pts[1..]) {
        far.push(far[far.len() - 1] + (b.0 - a.0).hypot(b.1 - a.1));
    }
    let (end, ring) = (
        far[far.len() - 1] * shown.clamp(0., 1.),
        dash.is_none() && shown >= 1. && pts.first() == pts.last(),
    );
    let joined = ring && closed;
    let runs: Vec<(f64, f64)> = match dash {
        Some([on, off, slid]) => {
            let (step, first) = (on + off, ((slid - on) / (on + off)).floor() as i64);
            let run = |n: i64| (n as f64 * step - slid, n as f64 * step - slid + on);
            (first..i64::MAX).map(run).take_while(|r| r.0 < end).collect()
        }
        None => vec![(0., end)],
    };
    let boxes: Vec<(f64, f64)> = (0..pts.len() - 1)
        .step_by(32)
        .map(|j| {
            pts[j..pts.len().min(j + 33)]
                .iter()
                .fold((f64::MAX, f64::MIN), |(lo, hi), p| (lo.min(p.1), hi.max(p.1)))
        })
        .collect();
    move |[ox, top, cw, ch]: [usize; 4], put: &mut dyn FnMut(usize, f32)| {
        let (low, wide) = (top + ch, ox + cw);
        let edge = |v: f64, n: usize| v.clamp(0., n as f64) as usize;
        let near = boxes
            .iter()
            .enumerate()
            .filter(|(_, (lo, hi))| edge(lo - half - 1., low) < low && edge(hi + half + 2., low) > top);
        for j in near.flat_map(|(g, _)| g * 32..(g * 32 + 32).min(pts.len() - 1)) {
            let (a, b) = (&pts[j], &pts[j + 1]);
            if edge(a.1.min(b.1) - half - 1., low) >= low || edge(a.1.max(b.1) + half + 2., low) <= top {
                continue;
            }
            let hits = runs[runs.partition_point(|r| r.1 <= far[j])..]
                .iter()
                .take_while(|r| r.0 < far[j + 1]);
            for (from, to) in hits.map(|r| (r.0.max(0.), r.1.min(end))) {
                if from >= to || far[j] >= to || far[j + 1] <= from {
                    continue;
                }
                let at = |s: f64| {
                    let t = ((s - far[j]) / (far[j + 1] - far[j])).clamp(0., 1.);
                    (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t)
                };
                let ((ax, ay), (bx, by)) = (at(from), at(to));
                let (ex, ey) = (bx - ax, by - ay);
                let (long, (first, last)) = (ex.hypot(ey).max(1e-9), (!joined && from >= far[j], !joined && to <= far[j + 1]));
                let (reach, tail, head) = (half + 0.5, if first { -0.5 } else { 0. }, long + if last { 0.5 } else { 0. });
                let cut = |on: bool, v: f64| if on { 0.5 + v } else { 1. };
                let most = if ring { 1. } else { to - from };
                let whole = most.min(1.);
                let within = |e: f64, lo: f64, hi: f64| match e {
                    e if e > 0. => (lo / e, hi / e),
                    e if e < 0. => (hi / e, lo / e),
                    _ if lo < 0. && hi > 0. => (f64::MIN, f64::MAX),
                    _ => (1., 0.),
                };
                for y in edge(ay.min(by) - half - 1., low).max(top)..edge(ay.max(by) + half + 2., low) {
                    let py = y as f64 + 0.5 - ay;
                    let (run, side) = (
                        within(ex, tail * long - py * ey, head * long - py * ey),
                        within(ey, py * ex - reach * long, py * ex + reach * long),
                    );
                    let cap = |on: bool, (cx, cy): (f64, f64)| match (reach * reach - (py - cy) * (py - cy)).sqrt() {
                        w if on && w > 0. => (cx - w, cx + w),
                        _ => (f64::MAX, f64::MIN),
                    };
                    let (left, right) = [(run.0.max(side.0), run.1.min(side.1)), cap(!first, (0., 0.)), cap(!last, (ex, ey))]
                        .into_iter()
                        .filter(|p| p.0 < p.1)
                        .fold((f64::MAX, f64::MIN), |a, p| (a.0.min(p.0), a.1.max(p.1)));
                    for x in edge((left + ax - 0.5).max(ax.min(bx) - half - 1.), wide).max(ox)
                        ..edge((right + ax + 0.5).min(ax.max(bx) + half + 2.), wide)
                    {
                        let px = x as f64 + 0.5 - ax;
                        let along = (px * ex + py * ey) / long;
                        let t = (along / long).clamp(0., 1.);
                        let ends = match first || last {
                            true => cut(first, along).min(cut(last, long - along)).min(most).clamp(0., 1.),
                            false => whole,
                        };
                        let ink = (0.5 + half - (px - t * ex).hypot(py - t * ey)).clamp(0., 1.) * ends;
                        put((y - top) * cw + x - ox, ink as f32);
                    }
                }
            }
        }
    }
}

pub fn bounds(c: &Clip) -> [f64; 4] {
    *c.bounds.get_or_init(|| sweep(c))
}

fn sweep(c: &Clip) -> [f64; 4] {
    let ends = |v: &Val| match v {
        Val::Fixed(v) => (*v, *v),
        Val::Frames(_, s, _) => s
            .iter()
            .fold((f64::MAX, f64::MIN), |(lo, hi), v| (lo.min(*v as f64), hi.max(*v as f64))),
    };
    let none = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    let join = |a: [f64; 4], b: [f64; 4]| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])];
    if !c.curve {
        let all = c.points.iter().map(|(x, y)| (ends(x), ends(y)));
        return all.fold(none, |b, (x, y)| join(b, [x.0, y.0, x.1, y.1]));
    }
    let long = |v: &Val| match v {
        Val::Fixed(_) => 1,
        Val::Frames(_, s, _) => s.len(),
    };
    let frames = c.points.iter().map(|(x, y)| long(x).max(long(y))).max().unwrap_or(1);
    let same = |v: &Val, i: usize| v.at(i).to_bits() == v.at(i - 1).to_bits();
    let reach = |v: [f64; 4]| {
        let [a, b, d, e] = v;
        let (qa, qb, qc) = (3. * (3. * b - a - 3. * d + e), 2. * (2. * a - 5. * b + 4. * d - e), d - a);
        let q = -0.5 * (qb + qb.signum() * (qb * qb - 4. * qa * qc).max(0.).sqrt());
        let turns = [q / qa, qc / q].into_iter().filter(|t| *t > 0. && *t < 1.);
        turns
            .map(|t| mix(v, t))
            .fold((b.min(d), b.max(d)), |(lo, hi), x| (lo.min(x), hi.max(x)))
    };
    let mut each = vec![none; frames];
    spread(&mut each, 1, |from, part| {
        for (i, b) in (from..).zip(part) {
            if i == 0 || !c.points.iter().all(|(x, y)| same(x, i) && same(y, i)) {
                let whole = spans(c, i).filter(|[x, y]| x.iter().chain(y).all(|v| v.is_finite()));
                *b = whole.fold(none, |b, [x, y]| {
                    let ((x0, x1), (y0, y1)) = (reach(x), reach(y));
                    join(b, [x0, y0, x1, y1])
                });
            }
        }
    });
    each.into_iter().fold(none, join)
}

pub fn extent(c: &Clip, (w, h): (f64, f64), k: f64) -> (usize, usize) {
    let [x1, y1, x2, y2] = c.ends;
    let (tw, th) = match c.kind {
        Kind::Path => {
            let [x0, y0, x1, y1] = bounds(c);
            ((x1 - x0) * w + 2. + c.size * k, (y1 - y0) * h + 2. + c.size * k)
        }
        Kind::Line => ((x2 - x1).abs() * w + c.size * k, (y2 - y1).abs() * h + c.size * k),
        Kind::Color => (w, h),
        _ => (c.w as f64 * k, c.h as f64 * k),
    };
    let side = |v: f64| (v * c.scale.max()).ceil().max(1.) as usize;
    (side(tw), side(th))
}

pub fn image(c: &Clip, size: (f64, f64), k: f64, i: usize) -> (Vec<u8>, usize, usize) {
    match c.kind {
        Kind::Text => text::raster(c, k),
        Kind::Color => {
            let (tw, th) = extent(c, size, k);
            (text::flat(&c.src, tw * th), tw, th)
        }
        _ => {
            let (tw, th) = extent(c, size, k);
            (cut(c, size, k, i, [0, 0, tw, th], rgba(&c.color)), tw, th)
        }
    }
}

pub fn hole(c: &Clip, (tw, th): (usize, usize), k: f64) -> Option<[usize; 4]> {
    let round = (c.radius * c.scale.max() * k).min(tw as f64 / 2.).min(th as f64 / 2.) + 2.;
    let from = (round.ceil() as usize).next_multiple_of(HOLE);
    let gone = |n: usize| ((n as f64 - round).max(0.) as usize / HOLE * HOLE).saturating_sub(from + HOLE);
    let (wide, high) = (gone(tw), gone(th));
    (c.kind == Kind::Rect && wide > 0 && high > 0).then_some([from, from, wide, high])
}

pub fn rim(c: &Clip, size: (f64, f64), k: f64, [x, y, wide, high]: [usize; 4], ink: [u8; 4]) -> Vec<u8> {
    let (tw, th) = extent(c, size, k);
    let band = |top: usize, tall: usize| {
        let [left, right] = [[0, top, x, tall], [x + wide, top, tw - x - wide, tall]].map(|part| cut(c, size, k, 0, part, ink));
        let rows = left.chunks_exact(x * 4).zip(right.chunks_exact((tw - x - wide) * 4));
        rows.flat_map(|(l, r)| [l, r].concat()).collect::<Vec<_>>()
    };
    [band(0, y), band(y + high, th - y - high)].concat()
}

pub fn cut(c: &Clip, size: (f64, f64), k: f64, i: usize, part: [usize; 4], [r, g, b, a]: [u8; 4]) -> Vec<u8> {
    let ((tw, th), s, [ox, oy, cw, ch]) = (extent(c, size, k), c.scale.max() * k, part);
    let ((hw, hh), half, [x1, y1, x2, y2]) = ((tw as f64 / 2., th as f64 / 2.), c.size * s / 2., c.ends);
    let (round, (ex, ey)) = (
        (c.radius * s).min(hw).min(hh),
        ((hw - half) * (x2 - x1).signum(), (hh - half) * (y2 - y1).signum()),
    );
    let pts = match c.kind {
        Kind::Path => {
            let ([x0, y0, x1, y1], grow) = (bounds(c), c.scale.max());
            let to = |p: &(f64, f64)| {
                (
                    (p.0 - (x0 + x1) / 2.) * size.0 * grow + hw,
                    (p.1 - (y0 + y1) / 2.) * size.1 * grow + hh,
                )
            };
            let mut pts = outline(c, i, (size.0 * grow, size.1 * grow)).iter().map(to).collect::<Vec<_>>();
            pts.extend((c.size > 0. && c.closed).then(|| pts[0]));
            pts
        }
        Kind::Star => {
            let (n, turn) = (c.size as usize * 2, std::f64::consts::PI / c.size);
            let tip = |j: usize| {
                let (far, (sin, cos)) = (
                    if j % 2 == 0 { c.w as f64 * s / 2. } else { c.radius * s },
                    (j as f64 * turn).sin_cos(),
                );
                (hw + far * sin, hh - far * cos)
            };
            (0..n).map(tip).collect()
        }
        _ => vec![],
    };
    let line = (c.kind == Kind::Path && c.size > 0.).then(|| {
        let dash = (c.dash.len() == 3).then(|| [0, 1, 2].map(|n| c.dash[n].at(i) * s));
        stroke(&pts, half, c.shown.at(i), dash, c.closed)
    });
    let inked = match &line {
        Some(_) => pts
            .iter()
            .zip(&pts[1..])
            .map(|(p, q)| ((q.0 - p.0).hypot(q.1 - p.1) + 2. * half + 4.) * (2. * half + 4.))
            .sum::<f64>() as usize,
        None => usize::MAX,
    };
    let filled = matches!(c.kind, Kind::Path | Kind::Star);
    let far = |x: f64, y: f64| match c.kind {
        Kind::Line => {
            let t = ((x * ex + y * ey) / (ex * ex + ey * ey).max(1e-9)).clamp(-1., 1.);
            (x - t * ex).hypot(y - t * ey) - half
        }
        _ => {
            let (px, py) = (x.abs() - hw + round, y.abs() - hh + round);
            px.max(0.).hypot(py.max(0.)) + px.max(py).min(0.) - round
        }
    };
    let ink = |v: f64| [b, g, r, (a as f64 * v).round() as u8];
    let mut px = vec![0; cw * ch * 4];
    let paint = |from: usize, rows: &mut [u8]| {
        let (top, low) = (oy + from / (cw * 4), oy + (from + rows.len()) / (cw * 4));
        let near: Vec<_> = match &line {
            Some(_) => vec![],
            None => pts
                .iter()
                .zip(pts.iter().cycle().skip(1))
                .filter(|(a, b)| a.1.min(b.1) < low as f64 && a.1.max(b.1) > top as f64)
                .collect(),
        };
        if let Some(line) = &line {
            if inked > cw * ch {
                let mut cover = vec![0f32; rows.len() / 4];
                line([ox, top, cw, low - top], &mut |n, v| cover[n] = cover[n].max(v));
                for (p, v) in rows.chunks_exact_mut(4).zip(&cover) {
                    p.copy_from_slice(&ink(*v as f64));
                }
                return;
            }
            rows.chunks_exact_mut(4).for_each(|p| p.copy_from_slice(&[b, g, r, 0]));
            return line([ox, top, cw, low - top], &mut |n, v| {
                rows[n * 4 + 3] = rows[n * 4 + 3].max(ink(v as f64)[3])
            });
        }
        let (mut cover, mut xs) = (vec![0f32; cw], vec![]);
        for (y, row) in (top..).zip(rows.chunks_exact_mut(cw * 4)) {
            match filled {
                true => {
                    let (lo, hi) = fill(&near, (ox, y), &mut cover, &mut xs);
                    row.chunks_exact_mut(4).for_each(|p| p.copy_from_slice(&[b, g, r, 0]));
                    for (p, v) in row[lo * 4..hi * 4].chunks_exact_mut(4).zip(&mut cover[lo..hi]) {
                        p.copy_from_slice(&ink(*v as f64));
                        *v = 0.;
                    }
                }
                false => {
                    for (x, p) in (ox..).zip(row.chunks_exact_mut(4)) {
                        p.copy_from_slice(&ink((0.5 - far(x as f64 + 0.5 - hw, y as f64 + 0.5 - hh)).clamp(0., 1.)));
                    }
                }
            }
        }
    };
    match cw * ch {
        0 => {}
        n if n < 1 << 16 || inked < 1 << 16 && n < 1 << 20 => paint(0, &mut px),
        _ => spread(&mut px, cw * 4, paint),
    }
    px
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::clip;

    // a very thick dashed line thousands of pixels wide draws in moments
    #[test]
    fn wide_dashes_draw_quickly() {
        let (from, mut cover) = (std::time::Instant::now(), vec![0f32; 3000 * 3000]);
        let line = stroke(&[(0., 0.), (3000., 3000.)], 1500., 1., Some([0.5, 0.5, 0.]), false);
        spread(&mut cover, 3000, |top, rows| {
            line([0, top / 3000, 3000, rows.len() / 3000], &mut |n, v| rows[n] = rows[n].max(v))
        });
        assert!(from.elapsed().as_secs() < 5 && cover[1500 * 3000 + 1500] > 0.);
    }

    // an absurdly large dash offset draws no dashes instead of hanging
    #[test]
    fn huge_dash_offsets_end() {
        let cover = |slid: f64| {
            let mut cover = vec![0f32; 400];
            stroke(&[(0., 2.), (100., 2.)], 1., 1., Some([12., 8., slid]), false)([0, 0, 100, 4], &mut |n, v| cover[n] = cover[n].max(v));
            cover
        };
        assert!(cover(1e300).iter().all(|v| *v == 0.) && cover(30.).iter().any(|v| *v == 1.));
    }

    // a stroke shorter than a pixel inks in proportion to its length, so one of almost no length, curved or not, draws nothing, while a whole closed loop has no ends to fade
    #[test]
    fn short_strokes_ink_by_length() {
        let row = |shown: f64, dash: Option<[f64; 3]>| {
            let mut cover = vec![0f32; 800];
            stroke(&[(10.5, 4.), (90.5, 4.)], 3., shown, dash, false)([0, 0, 100, 8], &mut |n, v| cover[n] = cover[n].max(v));
            cover[400..500].to_vec()
        };
        let sum = |v: Vec<f32>| v.iter().sum::<f32>();
        assert!(sum(row(1e-8, None)) < 1e-5 && (sum(row(0.25 / 80., None)) - 0.25).abs() < 1e-6);
        assert!((sum(row(0.125, None)) - 10.).abs() < 1e-6 && (row(1., Some([0.25, 0.75, 0.]))[50] - 0.25).abs() < 1e-6);
        let dot = Clip {
            size: 60.,
            ..clip("path", r#","curve":true,"points":[[0.2,0.2],[0.2,0.2],[0.2,0.2]]"#)
        };
        assert!(image(&dot, (640., 360.), 1., 0).0.chunks_exact(4).all(|p| p[3] == 0));
        let mut ring = vec![0f32; 400];
        stroke(&[(50., 2.), (50.2, 2.), (50.1, 2.2), (50., 2.)], 3., 1., None, false)([0, 0, 100, 4], &mut |n, v| ring[n] = ring[n].max(v));
        assert_eq!(ring[250], 1.);
    }

    // drawing just the visible part of a shape looks the same as that part of the whole shape
    #[test]
    fn parts_match_the_whole() {
        let bent = clip("path", r#","points":[[0.1,0.2],[0.8,0.3],[0.4,0.9]],"dash":[9,5,2]"#);
        let shapes = [
            clip("rect", r#","radius":8"#),
            clip("line", r#","ends":[0.2,0.8,0.7,0.3]"#),
            Clip {
                h: 40,
                radius: 4.,
                ..clip("star", "")
            },
            Clip { size: 0., ..bent.clone() },
            bent,
        ];
        for c in shapes {
            let (px, w, h) = image(&c, (200., 100.), 1., 0);
            let rows = px.chunks_exact(w * 4).skip(2).take(h - 5);
            let part = rows.flat_map(|row| &row[12..(w - 4) * 4]).copied().collect::<Vec<_>>();
            assert!(px.iter().any(|v| *v > 0) && cut(&c, (200., 100.), 1., 0, [3, 2, w - 7, h - 5], rgba(&c.color)) == part);
        }
    }

    // a rect() fills its whole box, with corners cut away when it has a radius, also at the smaller preview size
    #[test]
    fn rect_covers_inside_its_corners() {
        let (px, w, h) = image(&clip("rect", r#","radius":8"#), (200., 100.), 1., 0);
        let at = |x: usize, y: usize| px[(y * w + x) * 4 + 3];
        assert_eq!((w, h, &px[..3]), (40, 20, &[0, 0, 255][..]));
        assert_eq!((at(0, 0), at(20, 0), at(0, 10), at(20, 10), at(39, 19)), (0, 128, 128, 128, 0));
        assert!((1..128).contains(&at(2, 2)) && at(3, 3) == 128);
        let sharp = image(&clip("rect", ""), (200., 100.), 0.5, 0);
        assert_eq!((sharp.1, sharp.2), (20, 10));
        assert!(sharp.0.chunks_exact(4).all(|p| p[3] == 128));
        let sum = |c: &Clip| {
            image(c, (200., 100.), 1., 0)
                .0
                .chunks_exact(4)
                .map(|p| p[3] as f64 / 128.)
                .sum::<f64>()
        };
        let cut = (4. - std::f64::consts::PI) * 64.;
        assert!((sum(&clip("rect", "")) - 800.).abs() < 1e-9 && (sum(&clip("rect", r#","radius":8"#)) - 800. + cut).abs() < 2.);
    }

    // a filled path() covers the inside of its points and nothing outside, and follows its points as they move
    #[test]
    fn path_fills_where_its_points_are() {
        let filled = |more: &str| Clip {
            size: 0.,
            ..clip("path", more)
        };
        let still = filled(r#","points":[[0.1,0.2],[0.3,0.2],[0.3,0.6],[0.1,0.6]]"#);
        let (px, w, h) = image(&still, (200., 100.), 1., 0);
        assert_eq!((w, h, px[3], px[(20 * w + 20) * 4 + 3]), (42, 42, 0, 128));
        let moving = filled(r#","points":[[[1,[0.1,0.5]],0.2],[[1,[0.3,0.7]],0.2],[[1,[0.3,0.7]],0.6],[[1,[0.1,0.5]],0.6]]"#);
        assert_eq!(bounds(&moving), [0.10000000149011612, 0.2, 0.699999988079071, 0.6]);
        let held = filled(r#","points":[[[1,[0.1,0.5,0.5,0.5]],0.2],[0.3,0.2],[0.3,[1,[0.6,0.6,0.9,0.9]]]]"#);
        assert_eq!(bounds(&held), [0.10000000149011612, 0.2, 0.5, 0.8999999761581421]);
        let at = |i: usize, x: usize| {
            let (px, w, _) = image(&moving, (200., 100.), 1., i);
            px[(20 * w + x) * 4 + 3]
        };
        assert_eq!((at(0, 20), at(0, 100), at(1, 20), at(1, 100)), (128, 0, 0, 128));
    }

    // a moving curved path() keeps one box holding its whole curve at every frame, the bulges between its points included, and a point too large to draw leaves the box alone
    #[test]
    fn curved_paths_box_every_frame() {
        let c = clip(
            "path",
            r#","curve":true,"points":[[0.1,[1,[0.2,0.6,0.6,0.6,0.1]]],[[1,[0.5,0.5,0.9]],0.8],[0.9,0.3],[0.6,[1,[0.1,0.4]]]]"#,
        );
        let all = (0..5).flat_map(|i| outline(&c, i, (1e7, 1e7)));
        let whole = all.fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, p| {
            [b[0].min(p.0), b[1].min(p.1), b[2].max(p.0), b[3].max(p.1)]
        });
        let b = bounds(&c);
        let off = [whole[0] - b[0], whole[1] - b[1], b[2] - whole[2], b[3] - whole[3]];
        assert!(whole[2] > 0.9 && whole[3] > 0.8 && off.iter().all(|d| (-1e-12..1e-6).contains(d)));
        let far = clip(
            "path",
            r#","curve":true,"closed":true,"points":[[0.2,0.2],[[1,[0.5,1e39]],0.5],[0.8,0.2]]"#,
        );
        assert!(bounds(&far).iter().all(|v| v.is_finite()) && image(&far, (640., 360.), 1., 1).1 > 0);
    }

    // a curved path() is cut into pieces small enough to stay smooth at the size it is drawn, and points close together are not cut further
    #[test]
    fn curves_split_by_their_size_on_screen() {
        let arc = clip("path", r#","curve":true,"points":[[0.05,0.85],[0.5,0.15],[0.95,0.85]]"#);
        let px = |s: f64| {
            let pts = outline(&arc, 0, (1920. * s, 1080. * s)).into_iter();
            pts.map(|p| (p.0 * 1920., p.1 * 1080.)).collect::<Vec<_>>()
        };
        let (drawn, fine) = (px(1.), px(100.));
        let gap = |q: &(f64, f64)| {
            let near = |w: &[(f64, f64)]| {
                let ((ax, ay), (ex, ey)) = (w[0], (w[1].0 - w[0].0, w[1].1 - w[0].1));
                let t = (((q.0 - ax) * ex + (q.1 - ay) * ey) / (ex * ex + ey * ey)).clamp(0., 1.);
                (q.0 - ax - t * ex).hypot(q.1 - ay - t * ey)
            };
            drawn.windows(2).map(near).fold(f64::MAX, f64::min)
        };
        assert!(drawn.len() < 300 && fine.iter().map(gap).fold(0., f64::max) < FLAT);
        let ring = (0..1000).map(|j| {
            let a = j as f64 * std::f64::consts::TAU / 1000.;
            format!("[{},{}]", 0.5 + 0.2 * a.cos(), 0.5 + 0.3 * a.sin())
        });
        let dense = clip(
            "path",
            &format!(r#","curve":true,"points":[{}]"#, ring.collect::<Vec<_>>().join(",")),
        );
        assert!(outline(&dense, 0, (1920., 1080.)).len() < 2000);
    }

    // a line() is drawn from one end to the other at the right thickness and nowhere else
    #[test]
    fn line_runs_between_its_ends() {
        let c = clip("line", r#","ends":[0.2,0.8,0.7,0.3]"#);
        let (px, w, h) = image(&c, (200., 100.), 1., 0);
        let at = |x: usize, y: usize| px[(y * w + x) * 4 + 3];
        assert_eq!((w, h), (106, 56));
        assert_eq!(
            (at(3, 52), at(102, 3), at(53, 28), at(3, 3), at(102, 52), at(0, 55)),
            (128, 128, 128, 0, 0, 0)
        );
        let flat = clip("line", r#","ends":[0.5,0.5,0.1,0.5]"#);
        let (px, w, h) = image(&flat, (200., 100.), 1., 0);
        assert_eq!((w, h, px[3], px[(3 * w + 40) * 4 + 3]), (86, 6, 0, 128));
    }

    // an outlined path() can be partly drawn or dashed, with dashes that slide, and a star() has the right shape
    #[test]
    fn strokes_follow_their_points() {
        let line = |more: &str| clip("path", &format!(r#","points":[[0.1,0.5],[0.9,0.5]]{more}"#));
        let at = |c: &Clip, x: usize| {
            let (px, w, h) = image(c, (200., 100.), 1., 0);
            (w, h, px[(h / 2 * w + x) * 4 + 3])
        };
        assert_eq!([at(&line(""), 10), at(&line(""), 160)], [(168, 8, 128); 2]);
        let half = Clip {
            shown: Val::Fixed(0.5),
            ..line("")
        };
        assert_eq!((at(&half, 60).2, at(&half, 100).2), (128, 0));
        let dashed = line(r#","dash":[20,20,0]"#);
        assert_eq!([14, 34, 54].map(|x| at(&dashed, x).2), [128, 0, 128]);
        let slid = line(r#","dash":[20,20,20]"#);
        assert_eq!([14, 34, 54].map(|x| at(&slid, x).2), [0, 128, 0]);
        let star = Clip {
            h: 40,
            radius: 4.,
            ..clip("star", "")
        };
        let (px, w, h) = image(&star, (200., 100.), 1., 0);
        let on = |x: usize, y: usize| px[(y * w + x) * 4 + 3];
        assert_eq!((w, h, on(20, 20), on(20, 10), on(27, 8), on(1, 1)), (40, 40, 128, 128, 0, 0));
    }

    // a closed path() is joined at its first point like at its other corners, so its outline is as even as its points
    #[test]
    fn closed_paths_join_at_the_start() {
        let square = |closed: &str| Clip {
            size: 40.,
            ..clip("path", &format!(r#","points":[[0.2,0.2],[0.8,0.2],[0.8,0.8],[0.2,0.8]]{closed}"#))
        };
        let (px, w, _) = image(&square(r#","closed":true"#), (640., 360.), 1., 0);
        let alpha = |x: usize, y: usize| px[(y * w + x) * 4 + 3] as i32;
        let uneven = (0..px.len() / 4)
            .map(|n| (alpha(n % w, n / w) - alpha(w - 1 - n % w, n / w)).abs())
            .max();
        assert_eq!((uneven, alpha(10, 10)), (Some(0), 128));
        let (open, w, _) = image(&square(""), (640., 360.), 1., 0);
        assert_eq!(open[(10 * w + 10) * 4 + 3], 0);
    }

    // a colour clip that is scaled and placed sits where a frame-sized rectangle would, instead of filling the frame
    #[test]
    fn colour_clips_scale_and_move() {
        let dir = crate::tests::scratch("colour-scale");
        let frame = |made: &str, then: &str| {
            let src = format!("settings({{ size: [64, 36] }})\nstack(color('#203040'), {made}{then}).for(1)");
            crate::Preview::default().frame(&crate::tests::script(&dir, &src), 0., (64, 36))
        };
        for then in [
            ".scale(0.25).pos(0.5, 0.25)",
            ".scale(0.25).pos(0.5, 0.25).blur(0)",
            ".scale(keys([0, 0.25], [1, 0.125])).pos(0.5, 0.25)",
        ] {
            let px = frame("color('#ff0000')", then);
            assert_eq!(px.chunks_exact(4).filter(|p| p[..3] == [0, 0, 255]).count(), 16 * 9, "{then}");
            assert!(px == frame("rect(64, 36, { color: '#ff0000' })", then), "{then}");
        }
    }
}
