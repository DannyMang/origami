use crate::{
    model::metre,
    place::{grown, held, nth, place, seat, sees},
};
use origami_lang::{Clip, Dissolve, Joint, Kind, Timeline, Val};

pub type Mat = [[f64; 4]; 3];
pub type Flat = [[f64; 3]; 3];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Look {
    Free(f64, f64),
    Top,
    Front,
    Side,
}

#[derive(Clone, Copy, PartialEq)]
pub struct Eye {
    pub view: Mat,
    pub zoom: f64,
    pub focus: f64,
    pub iris: f64,
    pub lens: f64,
}

impl Eye {
    pub fn near(&self) -> f64 {
        self.zoom / 64.
    }

    pub fn soft(&self, z: f64) -> f64 {
        let reach = (self.focus - self.lens).max(self.lens);
        2. * self.iris * self.lens * (z - self.focus).abs() / (z * reach)
    }
}

pub fn mul(a: &Mat, b: &Mat) -> Mat {
    let mut m = [[0.; 4]; 3];
    for (to, from) in m.iter_mut().zip(a) {
        for (c, v) in to.iter_mut().enumerate() {
            *v = from[0] * b[0][c] + from[1] * b[1][c] + from[2] * b[2][c] + if c == 3 { from[3] } else { 0. };
        }
    }
    m
}

fn shift(x: f64, y: f64, z: f64) -> Mat {
    [[1., 0., 0., x], [0., 1., 0., y], [0., 0., 1., z]]
}

fn turn(pitch: f64, yaw: f64, roll: f64, k: f64) -> Mat {
    let [(sx, cx), (sy, cy), (sz, cz)] = [pitch, yaw, roll].map(|d| d.to_radians().sin_cos());
    let about_x = [[1., 0., 0., 0.], [0., cx, -sx, 0.], [0., sx, cx, 0.]];
    let about_y = [[cy, 0., sy, 0.], [0., 1., 0., 0.], [-sy, 0., cy, 0.]];
    let about_z = [[cz * k, -sz * k, 0., 0.], [sz * k, cz * k, 0., 0.], [0., 0., k, 0.]];
    mul(&mul(&about_x, &about_y), &about_z)
}

pub fn flip(m: &Flat) -> Option<Flat> {
    let co = |r: usize, c: usize| {
        m[(r + 1) % 3][(c + 1) % 3] * m[(r + 2) % 3][(c + 2) % 3] - m[(r + 1) % 3][(c + 2) % 3] * m[(r + 2) % 3][(c + 1) % 3]
    };
    let det: f64 = (0..3).map(|c| m[0][c] * co(0, c)).sum();
    (det != 0. && det.is_finite()).then(|| [0, 1, 2].map(|r| [0, 1, 2].map(|c| co(c, r) / det)))
}

pub fn inverse(m: &Mat) -> Mat {
    let Some(r) = flip(&[0, 1, 2].map(|i| [m[i][0], m[i][1], m[i][2]])) else {
        return shift(0., 0., 0.);
    };
    [0, 1, 2].map(|i| {
        let back: f64 = (0..3).map(|k| r[i][k] * m[k][3]).sum();
        [r[i][0], r[i][1], r[i][2], -back]
    })
}

fn link(j: &Joint, f: f64, (w, h): (f64, f64)) -> Mat {
    let at = |v: &Val| v.mid(f);
    let held = mul(
        &shift(at(&j.x) * w, at(&j.y) * h, at(&j.z) * w),
        &turn(at(&j.pitch), at(&j.yaw), at(&j.rotate), j.scale.kept(f)),
    );
    mul(&held, &shift(-j.at[0] * w, -j.at[1] * h, -j.at[2] * w))
}

pub fn pose(c: &Clip, f: f64, (w, h): (f64, f64), (tw, th): (f64, f64), baked: bool) -> Mat {
    let at = |v: &Val| v.mid(f);
    let (mid, z) = (seat(c, (w, h), (tw, th), f), c.depth.as_ref().map_or(0., at) * w);
    let own = match baked {
        true => mul(&turn(at(&c.pitch), at(&c.yaw), 0., 1.), &shift(-mid.0, -mid.1, 0.)),
        false => mul(
            &turn(at(&c.pitch), at(&c.yaw), at(&c.rotate), grown(c, f)),
            &shift(-tw / 2., -th / 2., 0.),
        ),
    };
    let rigged = |m: Mat| c.rig.iter().fold(m, |m, j| mul(&link(j, f, (w, h)), &m));
    let Some(a) = &c.aim else {
        return rigged(mul(&shift(mid.0, mid.1, z), &own));
    };
    let p = rigged(shift(mid.0, mid.1, z)).map(|r| r[3]);
    let d = [at(&a[0]) * w - p[0], at(&a[1]) * h - p[1], at(&a[2]) * w - p[2]];
    let (yaw, pitch) = (d[0].atan2(d[2]), -d[1].atan2(d[0].hypot(d[2])));
    let toward = mul(&turn(0., yaw.to_degrees(), 0., 1.), &turn(pitch.to_degrees(), 0., 0., 1.));
    mul(&shift(p[0], p[1], p[2]), &mul(&toward, &own))
}

pub fn pasted(c: &Clip, f: f64, size: (f64, f64), (tw, th, over): (f64, f64, f64), baked: bool) -> Mat {
    let own = pose(c, f, size, (tw - 2. * over, th - 2. * over), baked);
    if over > 0. { mul(&own, &shift(-over, -over, 0.)) } else { own }
}

fn fit(tl: &Timeline, (w, h): (f64, f64), spin: &Mat) -> ([f64; 3], f64, f64) {
    let (lens, deep) = (w * 50. / 36., |c: &&Clip| {
        c.kind != Kind::Light && (c.depth.is_some() || matches!(c.kind, Kind::Camera | Kind::Model))
    });
    let shot = |zoom: f64| {
        [
            (0., 0., 0.),
            (-w / 2., -h / 2., zoom),
            (w / 2., -h / 2., zoom),
            (w / 2., h / 2., zoom),
            (-w / 2., h / 2., zoom),
        ]
    };
    let mut shots: Vec<_> = tl.clips.iter().filter(|c| c.kind == Kind::Camera).collect();
    shots.sort_by(|a, b| a.start.total_cmp(&b.start));
    let held = shots
        .iter()
        .fold(0., |at: f64, c| if c.start <= at + 1e-6 { at.max(c.end) } else { at });
    let mut dots = vec![];
    if held + 1e-6 < tl.duration {
        dots.extend(shot(lens).map(|(x, y, z)| [x + w / 2., y + h / 2., z - lens]));
    }
    for c in tl.clips.iter().filter(deep) {
        let (tw, th) = match c.kind {
            Kind::Text | Kind::Camera | Kind::Model => (0., 0.),
            _ => {
                let (tw, th, ..) = place(c, (w, h), w / tl.size.0 as f64);
                (tw, th)
            }
        };
        let (last, own) = (
            ((c.end - c.start) * tl.fps as f64).round().max(1.) - 1.,
            match c.kind {
                Kind::Camera => {
                    let zoom = w * c.size / 36.;
                    let near = (1. - lens / zoom).max(0.);
                    shot(zoom)[1..]
                        .iter()
                        .flat_map(|&(x, y, z)| [(x, y, z), (x * near, y * near, z * near)])
                        .collect()
                }
                Kind::Model => {
                    let m = metre(c, w) / 2.;
                    vec![(-m, -m, 0.), (m, -m, 0.), (m, m, 0.), (-m, m, 0.)]
                }
                _ => vec![(0., 0., 0.), (tw, 0., 0.), (tw, th, 0.), (0., th, 0.)],
            },
        );
        for f in [0., (last / 2.).round(), last] {
            let m = pose(c, f, (w, h), (tw, th), false);
            dots.extend(
                own.iter()
                    .map(|(x, y, z)| [0, 1, 2].map(|r| m[r][0] * x + m[r][1] * y + m[r][2] * z + m[r][3])),
            );
        }
    }
    let along = |i: usize| dots.iter().map(move |p| (0..3).map(|r| spin[r][i] * p[r]).sum::<f64>());
    let [x, y, z] = [0, 1, 2].map(|i| (along(i).fold(f64::MAX, f64::min), along(i).fold(f64::MIN, f64::max)));
    let mid = [x, y, z].map(|(lo, hi)| (lo + hi) / 2.);
    (
        [0, 1, 2].map(|r| (0..3).map(|i| spin[r][i] * mid[i]).sum()),
        0.9 * (w / (x.1 - x.0).max(1.)).min(h / (y.1 - y.0).max(1.)),
        z.1 - z.0,
    )
}

pub fn eye(tl: &Timeline, by: &[Dissolve], t: f64, ahead: f64, (w, h): (f64, f64), look: Option<Look>) -> Eye {
    if let Some(look) = look {
        let spin = match look {
            Look::Free(yaw, pitch) => turn(pitch, yaw, 0., 1.),
            Look::Top => turn(-90., 0., 0., 1.),
            Look::Front => turn(0., 0., 0., 1.),
            Look::Side => turn(0., -90., 0., 1.),
        };
        let (mid, far, zoom) = match look {
            Look::Free(..) => ([w / 2., h / 2., -w * 0.2], w * 4., w * 50. / 36.),
            _ => {
                let (mid, k, deep) = fit(tl, (w, h), &spin);
                let far = (w * 200.).max(deep * 10.);
                (mid, far, far * k)
            }
        };
        let at = mul(&mul(&shift(mid[0], mid[1], mid[2]), &spin), &shift(0., 0., -far));
        return Eye {
            view: inverse(&at),
            zoom,
            focus: zoom,
            iris: 0.,
            lens: 0.,
        };
    }
    let cam = tl.clips.iter().rev().find(|c| c.kind == Kind::Camera && sees(c, by, t));
    let (lens, to) = (cam.map_or(50., |c| c.size), w / 1920.);
    let zoom = w * lens / 36.;
    let Some(c) = cam else {
        return Eye {
            view: shift(-w / 2., -h / 2., zoom),
            zoom,
            focus: zoom,
            iris: 0.,
            lens: 0.,
        };
    };
    let f = nth(c, t, tl.fps as f64) + ahead;
    Eye {
        view: inverse(&pose(c, f, (w, h), (0., 0.), false)),
        zoom,
        focus: c.focus.as_ref().map_or(zoom, |v| v.kept(f) * w),
        iris: c.aperture * to,
        lens: lens / 25.4 * 72. * to,
    }
}

fn spot(e: &Eye, world: &Mat, (u, v): (f64, f64), (w, h): (f64, f64)) -> Option<(f64, f64)> {
    let m = mul(&e.view, world);
    let p = [0, 1, 2].map(|r| m[r][0] * u + m[r][1] * v + m[r][3]);
    (p[2] > e.near()).then(|| (e.zoom * p[0] / p[2] + w / 2., e.zoom * p[1] / p[2] + h / 2.))
}

pub fn corners(tl: &Timeline, c: &Clip, t: f64, size: (f64, f64), k: f64, look: Option<Look>) -> Option<[(f64, f64); 4]> {
    framed(&eye(tl, &c.dissolves, t, 0., size, look), tl, c, t, size, k)
}

pub fn framed(e: &Eye, tl: &Timeline, c: &Clip, t: f64, size: (f64, f64), k: f64) -> Option<[(f64, f64); 4]> {
    let (tw, th, ..) = place(c, size, k);
    let world = pose(c, nth(c, held(c, t), tl.fps as f64), size, (tw, th), false);
    let [a, b, d, f] = [(0., 0.), (tw, 0.), (tw, th), (0., th)].map(|p| spot(e, &world, p, size));
    Some([a?, b?, d?, f?])
}

pub fn frustum(tl: &Timeline, t: f64, (w, h): (f64, f64), e: &Eye) -> Vec<[(f64, f64); 2]> {
    let cam = eye(tl, &[], t, 0., (w, h), None);
    let world = inverse(&cam.view);
    let seen = |(x, y, z): (f64, f64, f64)| spot(e, &mul(&world, &shift(x, y, z)), (0., 0.), (w, h));
    let frame = [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)].map(|(x, y)| (x * w / 2., y * h / 2., cam.zoom));
    let sides = (0..4).flat_map(|i| [((0., 0., 0.), frame[i]), (frame[i], frame[(i + 1) % 4])]);
    sides.filter_map(|(a, b)| Some([seen(a)?, seen(b)?])).collect()
}

pub fn sharp(seen: &[(Mat, &Eye)], (tw, th): (f64, f64), (up, down, cap): (bool, bool, bool)) -> f64 {
    let grow = |(world, e): &(Mat, &Eye), (u, v): (f64, f64)| {
        let at = |u: f64, v: f64| spot(e, world, (u, v), (0., 0.));
        let (o, a, b) = (at(u, v)?, at(u + 1., v)?, at(u, v + 1.)?);
        Some((a.0 - o.0).hypot(a.1 - o.1).max((b.0 - o.0).hypot(b.1 - o.1)))
    };
    let (step, mid) = (|g: f64| 2f64.powf(g.log2().ceil()), (tw / 2., th / 2.));
    let near = match grow(&seen[0], mid) {
        Some(g) if up => step(g).clamp(1., (8192. / tw.max(th)).max(1.).min(4.)),
        _ => 1.,
    };
    let ends = [(0., 0.), (tw, 0.), (0., th), (tw, th), mid];
    let most = seen
        .iter()
        .flat_map(|s| ends.map(|p| grow(s, p)))
        .try_fold(0., |m, g| Some(f64::max(m, g?)));
    let fine = match most {
        Some(g) if down && g < 1. => step(g).max((64. / tw.min(th)).min(1.)),
        _ => near,
    };
    match cap && fine <= 1. {
        true => fine.min(16384. / tw.max(th)).min((64e6 / (tw * th)).sqrt()),
        false => fine,
    }
}

pub fn window(seen: &[(Mat, &Eye)], (tw, th): (f64, f64), (pw, ph): (f64, f64)) -> Option<[f64; 4]> {
    let mut most = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    for (world, e) in seen {
        let (m, (hx, hy)) = (mul(&e.view, world), (pw / 2. + 16., ph / 2. + 16.));
        let mut ring = vec![(0., 0.), (tw, 0.), (tw, th), (0., th)];
        for [a, b, c, d] in [
            [0., 0., 1., -e.near()],
            [1., 0., hx, 0.],
            [-1., 0., hx, 0.],
            [0., 1., hy, 0.],
            [0., -1., hy, 0.],
        ] {
            let side = |(u, v): (f64, f64)| {
                let q = [0, 1, 2].map(|r| m[r][0] * u + m[r][1] * v + m[r][3]);
                e.zoom * (a * q[0] + b * q[1]) + c * q[2] + d
            };
            ring = (0..ring.len())
                .flat_map(|j| {
                    let (from, to) = (ring[j], ring[(j + 1) % ring.len()]);
                    let (f, t) = (side(from), side(to));
                    let cross = (f >= 0.) != (t >= 0.);
                    let at = f / (f - t);
                    [
                        (f >= 0.).then_some(from),
                        cross.then(|| (from.0 + (to.0 - from.0) * at, from.1 + (to.1 - from.1) * at)),
                    ]
                })
                .flatten()
                .collect();
        }
        for (u, v) in ring {
            let q = [0, 1, 2].map(|r| m[r][0] * u + m[r][1] * v + m[r][3]);
            let rate = |k: usize, r: usize| e.zoom * (m[r][k] * q[2] - q[r] * m[2][k]) / (q[2] * q[2]);
            let ([a, b], [c, d]) = ([rate(0, 0), rate(1, 0)], [rate(0, 1), rate(1, 1)]);
            let det = (a * d - b * c).abs();
            let grow = 4. * (a.abs() + b.abs() + c.abs() + d.abs()) / det;
            most = [
                most[0].min(u - grow),
                most[1].min(v - grow),
                most[2].max(u + grow),
                most[3].max(v + grow),
            ];
        }
    }
    (most[0] <= most[2]).then_some([most[0] / tw, most[1] / th, most[2] / tw, most[3] / th].map(|f| f.clamp(0., 1.)))
}

pub fn ahead(m: &Mat, e: &Eye, (pw, ph): (f64, f64), edge: f64) -> usize {
    let col = |k: usize| [e.zoom * m[0][k] + pw / 2. * m[2][k], e.zoom * m[1][k] + ph / 2. * m[2][k], m[2][k]];
    let (a, b, o) = (col(0), col(1), col(3));
    flip(&[0, 1, 2].map(|r| [a[r], b[r], o[r]])).map_or(0, |back| {
        [(-edge, -edge), (pw + edge, -edge), (-edge, ph + edge), (pw + edge, ph + edge)]
            .iter()
            .filter(|(x, y)| back[2][0] * x + back[2][1] * y + back[2][2] >= 0.)
            .count()
    })
}

pub fn drift(path: &[Flat], (w, h): (f64, f64), clip: Option<(f64, f64)>) -> (f64, Option<f64>) {
    let at = |m: &Flat, x: f64, y: f64| {
        let q = m.map(|r| r[0] * x + r[1] * y + r[2]);
        (q[2] > 0.).then(|| (q[0] / q[2], q[1] / q[2]))
    };
    let run = |seen: &[(f64, f64)]| seen.windows(2).map(|s| (s[1].0 - s[0].0).hypot(s[1].1 - s[0].1)).sum::<f64>();
    let moved = |(x, y): (f64, f64)| {
        let (from, seen): (Vec<_>, Vec<_>) = path.iter().filter_map(|m| Some((m, at(m, x, y)?))).unzip();
        let ((u, v), right, down) = (*seen.first()?, at(from[0], x + 1., y)?, at(from[0], x, y + 1.)?);
        let grain = (right.0 - u).hypot(right.1 - v).max((down.0 - u).hypot(down.1 - v));
        Some(run(&seen) / grain.max(1e-9))
    };
    let fore: Option<Vec<Flat>> = path.iter().map(flip).collect();
    let own = |(u, v): (f64, f64)| Some(run(&fore.as_ref()?.iter().map(|m| at(m, u, v)).collect::<Option<Vec<_>>>()?));
    let spots = [(0.5, 0.5), (0.1, 0.1), (0.9, 0.1), (0.1, 0.9), (0.9, 0.9)];
    let ends = [(0.5, 0.5), (0., 0.), (1., 0.), (0., 1.), (1., 1.)];
    let across = spots.iter().filter_map(|p| moved((p.0 * w, p.1 * h))).fold(0., f64::max);
    let within = clip.and_then(|(sw, sh)| ends.iter().map(|p| own((p.0 * sw, p.1 * sh))).collect::<Option<Vec<f64>>>());
    (across, within.map(|all| all.into_iter().fold(0., f64::max)))
}

pub fn travel(path: &mut [(f64, Option<Flat>)], hops: &[f64], size: (f64, f64), clip: Option<(f64, f64)>) -> Option<(f64, Option<f64>)> {
    path.sort_by(|a, b| a.0.total_cmp(&b.0));
    path.chunk_by(|a, b| !hops.iter().any(|h| a.0 < *h && *h <= b.0))
        .map(|leg| leg.iter().filter_map(|p| p.1).collect::<Vec<Flat>>())
        .filter(|leg| leg.len() > 1)
        .map(|leg| drift(&leg, size, clip))
        .reduce(|a, b| (a.0 + b.0, a.1.zip(b.1).map(|(x, y)| x + y)))
}

pub fn plane(world: &Mat, e: &Eye, (pw, ph): (usize, usize), (sw, sh): (f64, f64)) -> Option<(Flat, [usize; 4])> {
    let (m, (cx, cy)) = (mul(&e.view, world), (pw as f64 / 2., ph as f64 / 2.));
    let col = |k: usize| [e.zoom * m[0][k] + cx * m[2][k], e.zoom * m[1][k] + cy * m[2][k], m[2][k]];
    let (a, b, o) = (col(0), col(1), col(3));
    let fore = [0, 1, 2].map(|r| [a[r], b[r], o[r]]);
    let shown = |(u, v): (f64, f64)| {
        let p = fore.map(|r| r[0] * u + r[1] * v + r[2]);
        (p[2] > e.near()).then(|| (p[0] / p[2], p[1] / p[2], e.soft(p[2])))
    };
    let ends = [(0., 0.), (sw, 0.), (0., sh), (sw, sh)].map(shown);
    let span = match ends {
        [Some(a), Some(b), Some(c), Some(d)] => {
            let (all, pad) = ([a, b, c, d], a.2.max(b.2).max(c.2).max(d.2) + 2.);
            let low =
                |f: fn(&(f64, f64, f64)) -> f64, n: usize| (all.iter().map(f).fold(f64::MAX, f64::min) - pad).clamp(0., n as f64) as usize;
            let top = |f: fn(&(f64, f64, f64)) -> f64, n: usize| {
                (all.iter().map(f).fold(f64::MIN, f64::max) + pad).ceil().clamp(0., n as f64) as usize
            };
            [low(|p| p.0, pw), top(|p| p.0, pw), low(|p| p.1, ph), top(|p| p.1, ph)]
        }
        _ => [0, pw, 0, ph],
    };
    Some((flip(&fore)?, span))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        place::{leaps, live},
        tests::{clip, timeline},
    };

    const FRAME: (f64, f64) = (1920., 1080.);

    fn fixed(x: f64, y: f64) -> (Option<Val>, Option<Val>) {
        (Some(Val::Fixed(x)), Some(Val::Fixed(y)))
    }

    fn seen(e: &Eye, c: &Clip, (u, v): (f64, f64)) -> (f64, f64, f64) {
        let m = mul(&e.view, &pose(c, 0., FRAME, (40., 20.), false));
        let p = [0, 1, 2].map(|r| m[r][0] * u + m[r][1] * v + m[r][3]);
        (e.zoom * p[0] / p[2] + 960., e.zoom * p[1] / p[2] + 540., p[2])
    }

    fn near(a: (f64, f64, f64), b: (f64, f64, f64)) -> bool {
        (a.0 - b.0).abs() < 1e-6 && (a.1 - b.1).abs() < 1e-6 && (a.2 - b.2).abs() < 1e-6
    }

    fn rest() -> Eye {
        eye(&timeline(30, (1920, 1080), 1., vec![]), &[], 0., 0., FRAME, None)
    }

    // without a camera, a clip at depth 0 sits exactly where it would in 2d, and twice as far away it is half as big
    #[test]
    fn the_default_camera_leaves_depth_zero_alone() {
        let e = rest();
        assert!((e.zoom - 1920. / 0.72).abs() < 1e-9 && e.focus == e.zoom && e.iris == 0.);
        let flat = Clip {
            pos: fixed(0.25, 0.5),
            ..clip("rect", r#","depth":0"#)
        };
        assert!(near(seen(&e, &flat, (0., 0.)), (480., 540., e.zoom)));
        assert!(near(seen(&e, &flat, (40., 20.)), (520., 560., e.zoom)));
        let far = Clip {
            depth: Some(Val::Fixed(e.zoom / 1920.)),
            ..flat.clone()
        };
        assert!(near(seen(&e, &far, (0., 0.)), (720., 540., 2. * e.zoom)));
        assert!(near(seen(&e, &far, (40., 20.)), (740., 550., 2. * e.zoom)));
        let middle = Clip { mid: true, ..flat };
        assert!(near(seen(&e, &middle, (20., 10.)), (480., 540., e.zoom)));
        assert_eq!(crate::place::place(&middle, FRAME, 1.), (40., 20., 460., 530.));
    }

    // 3d rotations turn clips in the same directions as after effects
    #[test]
    fn rotations_turn_the_way_after_effects_does() {
        let (e, flat) = (rest(), clip("rect", r#","depth":0"#));
        let tipped = clip("rect", r#","depth":0,"pitch":30"#);
        assert!(seen(&e, &tipped, (20., 0.)).2 < e.zoom && seen(&e, &tipped, (20., 20.)).2 > e.zoom);
        let swung = clip("rect", r#","depth":0,"yaw":30"#);
        assert!(seen(&e, &swung, (40., 10.)).2 < e.zoom && seen(&e, &swung, (0., 10.)).2 > e.zoom);
        let turned = Clip {
            rotate: Val::Fixed(90.),
            ..flat
        };
        assert!(near(seen(&e, &turned, (40., 10.)), (960., 560., e.zoom)));
        let both = Clip {
            pitch: Val::Fixed(90.),
            ..turned
        };
        assert!(near(seen(&e, &both, (40., 10.)), (960., 540., e.zoom + 20.)));
    }

    // a clip attached to a parent moves, turns and scales along with its parent
    #[test]
    fn children_ride_their_parents() {
        let e = rest();
        let joint = |x: f64, scale: f64, rotate: f64| {
            format!(r#"{{"x":{x},"y":0.5,"z":0,"at":[0.5,0.5,0],"scale":{scale},"rotate":{rotate},"pitch":0,"yaw":0}}"#)
        };
        let child = |rig: String| {
            let c = Clip {
                pos: fixed(0.75, 0.5),
                ..clip("rect", &format!(r#","depth":0,"rig":[{rig}]"#))
            };
            seen(&e, &c, (0., 0.))
        };
        assert!(near(child(joint(0.5, 1., 0.)), (1440., 540., e.zoom)));
        assert!(near(child(joint(0.6, 1., 0.)), (1632., 540., e.zoom)));
        assert!(near(child(joint(0.5, 2., 0.)), (1920., 540., e.zoom)));
        assert!(near(child(joint(0.5, 1., 90.)), (960., 1020., e.zoom)));
        let two = format!("{},{}", joint(0.5, 1., 90.), joint(0.6, 1., 0.));
        assert!(near(child(two), (1152., 1020., e.zoom)));
    }

    // between two frames a turning clip keeps its size and sweeps the arc, and a clip whose keys jump
    // stays put until the jump, rather than being a blend of the two frames' poses
    #[test]
    fn poses_between_frames_follow_the_values() {
        let spin = Clip {
            pos: fixed(0.5, 0.5),
            rotate: Val::Frames(1, vec![0., 90.], vec![]),
            mid: true,
            ..clip("rect", r#","depth":0"#)
        };
        let edge = |f: f64| {
            let m = pose(&spin, f, FRAME, (40., 20.), false);
            (
                m[0][0] * 40. + m[0][1] * 10. + m[0][3] - 960.,
                m[1][0] * 40. + m[1][1] * 10. + m[1][3] - 540.,
            )
        };
        let (x, y) = edge(0.5);
        assert!((x.hypot(y) - 20.).abs() < 1e-9 && (x - y).abs() < 1e-9);
        let slide = |jumps: Vec<f64>| Clip {
            pos: (Some(Val::Frames(1, vec![0.25, 0.75], jumps)), Some(Val::Fixed(0.5))),
            ..clip("rect", r#","depth":0"#)
        };
        let x = |c: &Clip, f: f64| pose(c, f, FRAME, (40., 20.), false)[0][3];
        let (held, late, moving) = (slide(vec![1.]), slide(vec![0.6]), slide(vec![]));
        assert_eq!([x(&held, 0.), x(&held, 0.99), x(&held, 1.)], [480., 480., 1440.]);
        assert_eq!([x(&late, 0.59), x(&late, 0.6), x(&late, 1.)], [480., 1440., 1440.]);
        assert_eq!(x(&moving, 0.25), 720.);
    }

    // a clip turning within the shutter counts the whole arc it sweeps, not the gap between its two ends
    #[test]
    fn a_turn_in_the_shutter_counts_its_whole_arc() {
        let e = rest();
        let turned = |a: f64| {
            let c = Clip {
                pos: fixed(0.5, 0.5),
                rotate: Val::Fixed(a),
                mid: true,
                ..clip("rect", r#","depth":0"#)
            };
            plane(&pose(&c, 0., FRAME, (400., 40.), false), &e, (1920, 1080), (400., 40.))
                .unwrap()
                .0
        };
        let (ends, arc) = (
            drift(&[turned(0.), turned(360.)], FRAME, None).0,
            [Some((400., 40.)), None].map(|clip| drift(&[0., 90., 180., 270., 360.].map(turned), FRAME, clip)),
        );
        let wide = [768f64.hypot(432.), 200f64.hypot(20.)].map(|r| 4. * r * 2f64.sqrt());
        assert!(
            ends < 1e-6 && (arc[0].0 - wide[0]).abs() < 1e-3 && arc[0].1.is_some_and(|own| (own - wide[1]).abs() < 1e-3),
            "{ends} {arc:?}"
        );
        assert_eq!(arc[1], (arc[0].0, None));
    }

    // a clip that jumps within the shutter counts its travel up to the jump and from it on, not the jump itself,
    // also when a measured pose or the edge of the shutter sits right on the jump
    #[test]
    fn a_jump_in_the_shutter_is_not_travel() {
        let e = rest();
        let at = |s: f64, x: f64| {
            let c = Clip {
                pos: fixed(x / 1920., 0.5),
                ..clip("rect", r#","depth":0"#)
            };
            (
                s,
                plane(&pose(&c, 0., FRAME, (40., 20.), false), &e, (1920, 1080), (40., 20.)).map(|p| p.0),
            )
        };
        let path = || {
            [
                at(-0.25, 900.),
                at(-0.125, 910.),
                at(-1e-6, 920.),
                at(0., 100.),
                at(1e-6, 100.),
                at(0.125, 110.),
                at(0.25, 120.),
            ]
        };
        let (split, whole) = (
            travel(&mut path(), &[0.], FRAME, None).unwrap(),
            travel(&mut path(), &[], FRAME, None).unwrap(),
        );
        assert!((split.0 - 40.).abs() < 1e-6 && (whole.0 - 860.).abs() < 1e-6, "{split:?} {whole:?}");
        let late = Clip {
            pos: (Some(Val::Frames(1, vec![0.25, 0.5, 0.75], vec![1.25])), Some(Val::Fixed(0.5))),
            ..clip("rect", r#","depth":0"#)
        };
        assert_eq!(
            [leaps(&late, 1., 0.5), leaps(&late, 1., 0.4), leaps(&late, 2., 0.5)],
            [vec![0.25], vec![], vec![]]
        );
    }

    // a clip that turns through edge-on in the middle of the shutter still counts the travel on either side of it
    #[test]
    fn a_turn_through_edge_on_counts_its_travel() {
        let e = rest();
        let turned = |a: f64| {
            let c = Clip {
                pos: fixed(0.5, 0.5),
                yaw: Val::Fixed(a),
                mid: true,
                ..clip("rect", r#","depth":0"#)
            };
            plane(&pose(&c, 0., FRAME, (300., 200.), false), &e, (1920, 1080), (300., 200.)).map(|p| p.0)
        };
        let path: Vec<Flat> = [89.0625, 91.40625, 93.75, 96.09375, 98.4375]
            .into_iter()
            .filter_map(turned)
            .collect();
        let across = drift(&path, FRAME, None).0;
        assert!(across > 20., "{across} {}", path.len());
    }

    // a far layer scaled up to keep its framing is drawn at about the size it shows rather than its own size,
    // a small or near one keeps its own size, and a huge near one stays within the largest picture
    #[test]
    fn far_layers_are_drawn_at_the_size_they_show() {
        let e = rest();
        let fine = |(w, h): (f64, f64), z: f64, g: f64| {
            let c = Clip {
                pos: fixed(0.5, 0.5),
                mid: true,
                ..clip("rect", &format!(r#","depth":{z}"#))
            };
            sharp(
                &[(pose(&c, 0., FRAME, (w * g, h * g), false), &e)],
                (w * g, h * g),
                (true, true, true),
            )
        };
        let keep = |z: f64| (e.zoom / 1920. + z) / (e.zoom / 1920.);
        assert_eq!(fine((1600., 300.), 10., keep(10.)), 0.125);
        assert_eq!(fine((1600., 300.), 3., keep(3.)), 0.5);
        assert_eq!([fine((1600., 300.), 0., 1.), fine((10., 10.), 5., 1.)], [1., 1.]);
        assert_eq!(fine((1600., 300.), 0., 20.), 16384. / 32000.);
    }

    // the top, front and side views hold every clip with a depth and the camera's cone, however deep the scene is
    #[test]
    fn side_views_hold_the_whole_scene() {
        let deep = Clip {
            pos: fixed(0.5, 0.5),
            ..clip("rect", r#","depth":8"#)
        };
        let tl = timeline(30, (1920, 1080), 1., vec![deep]);
        let inside = |p: &(f64, f64)| (0. ..=1920.).contains(&p.0) && (0. ..=1080.).contains(&p.1);
        for look in [Look::Top, Look::Front, Look::Side] {
            let (q, cone) = (
                corners(&tl, &tl.clips[0], 0., FRAME, 1., Some(look)).unwrap(),
                frustum(&tl, 0., FRAME, &eye(&tl, &[], 0., 0., FRAME, Some(look))),
            );
            assert!(
                q.iter().all(inside) && cone.len() == 8 && cone.iter().flatten().all(inside),
                "{look:?}"
            );
        }
    }

    // a long lens far back is fitted in the views like a 50 mm lens with the same frame: only the part of its
    // cone near the frame counts, so the clips stay large
    #[test]
    fn long_lenses_keep_the_views_close() {
        let top = |lens: f64| {
            let cam = Clip {
                size: lens,
                ..clip("camera", &format!(r#","depth":{}"#, -lens / 36.))
            };
            let flat = Clip {
                pos: fixed(0.5, 0.5),
                ..clip("rect", r#","depth":0.5"#)
            };
            eye(
                &timeline(30, (1920, 1080), 1., vec![flat, cam]),
                &[],
                0.,
                0.,
                FRAME,
                Some(Look::Top),
            )
            .zoom
        };
        assert!((top(400.) / top(50.) - 1.).abs() < 1e-9, "{} {}", top(400.), top(50.));
    }

    // a camera shows the scene from where it is placed: moving it right slides the picture left,
    // a longer lens zooms in, and aiming it centres its target and keeps it upright, with or without a parent
    #[test]
    fn cameras_look_from_where_they_are() {
        let flat = Clip {
            pos: fixed(0.5, 0.5),
            ..clip("rect", r#","depth":0"#)
        };
        let shot = |cam: Clip| eye(&timeline(30, (1920, 1080), 1., vec![cam]), &[], 0., 0., FRAME, None);
        let cam = Clip {
            size: 50.,
            ..clip("camera", r#","depth":-1.3888888888888888"#)
        };
        assert!(near(seen(&shot(cam.clone()), &flat, (0., 0.)), (960., 540., 1920. / 0.72)));
        let right = Clip {
            pos: fixed(0.6, 0.5),
            ..cam.clone()
        };
        assert!(near(seen(&shot(right), &flat, (0., 0.)), (768., 540., 1920. / 0.72)));
        let long = shot(Clip { size: 100., ..cam.clone() });
        assert!(near(seen(&long, &flat, (40., 20.)), (1040., 580., 1920. / 0.72)));
        let aimed = shot(Clip {
            aim: Some([0.8, 0.3, 0.5].map(Val::Fixed)),
            ..cam.clone()
        });
        let spot = |y: f64| Clip {
            pos: fixed(0.8, y),
            ..clip("rect", r#","depth":0.5"#)
        };
        let away = 576f64.hypot(216.).hypot(960. + 1920. / 0.72);
        assert!(near(seen(&aimed, &spot(0.3), (0., 0.)), (960., 540., away)));
        let above = seen(&aimed, &spot(0.1), (0., 0.));
        assert!((above.0 - 960.).abs() < 1e-6 && above.1 < 540.);
        let carried = shot(Clip {
            aim: Some([0.8, 0.3, 0.5].map(Val::Fixed)),
            rig: vec![Joint {
                x: Val::Fixed(0.3),
                y: Val::Fixed(0.6),
                z: Val::Fixed(-0.2),
                at: [0.5, 0.5, 0.],
                scale: Val::Fixed(1.),
                rotate: Val::Fixed(20.),
                pitch: Val::Fixed(-70.),
                yaw: Val::Fixed(35.),
            }],
            ..cam.clone()
        });
        let (target, high) = (seen(&carried, &spot(0.3), (0., 0.)), seen(&carried, &spot(0.1), (0., 0.)));
        assert!((target.0 - 960.).abs() < 1e-6 && (target.1 - 540.).abs() < 1e-6);
        assert!((high.0 - 960.).abs() < 1e-6 && high.1 < 540.);
        let open = shot(Clip {
            aperture: 100.,
            focus: Some(Val::Fixed(2.)),
            ..cam
        });
        assert!(open.iris == 100. && open.focus == 3840. && open.soft(3840.) == 0.);
        assert!((open.soft(7680.) - 3.832).abs() < 1e-2);
    }

    // a clip that starts half a frame off the grid shows each of its frames once, one per frame of the timeline
    #[test]
    fn clips_half_a_frame_in_show_each_frame_once() {
        for start in [0.35, 1.45, 1.95, 2.05] {
            let c = Clip {
                start,
                end: start + 2.,
                ..clip("rect", "")
            };
            let shown: Vec<f64> = (0..200)
                .map(|f| f as f64 / 30.)
                .filter(|t| live(&c, *t))
                .map(|t| nth(&c, t, 30.))
                .collect();
            assert_eq!(shown, (0..60).map(f64::from).collect::<Vec<_>>(), "{start}");
        }
    }

    // depth of field blur is as strong as after effects makes it, and doubling the aperture doubles the blur
    #[test]
    fn blur_is_as_strong_as_after_effects() {
        let shot = |aperture: f64| Eye {
            view: shift(0., 0., 0.),
            zoom: 1920. / 0.72,
            focus: 4466.7,
            iris: aperture,
            lens: 50. / 25.4 * 72.,
        };
        let wide = |aperture: f64| shot(aperture).soft(1920. / 0.72);
        assert!((wide(530.3) - 24.).abs() < 1. && (wide(1195.3) - 52.).abs() < 2.);
        assert!((shot(200.).soft(9000.) - 2. * shot(100.).soft(9000.)).abs() < 1e-9);
        assert!(shot(530.3).soft(4466.7) == 0.);
    }
}
