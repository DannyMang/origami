use crate::{pixels::reach, shape, text};
use origami_lang::{Bend, Clip, Dissolve, Fx, Joint, Kind, Val};
use std::f64::consts::FRAC_PI_2;

fn spot(c: &Clip, (w, h): (f64, f64), (tw, th): (f64, f64)) -> (f64, f64, f64, f64) {
    let (at, m) = (
        |p: &Option<Val>, w, tw, m| {
            p.as_ref()
                .map_or(m * w - tw / 2., |x| x.at(0) * w - if c.mid { tw / 2. } else { 0. })
        },
        mid(c),
    );
    let (x, y) = (at(&c.pos.0, w, tw, m.0), at(&c.pos.1, h, th, m.1));
    (tw.round(), th.round(), x.round(), y.round())
}

fn mid(c: &Clip) -> (f64, f64) {
    match (c.kind, c.ends) {
        (Kind::Line, [x1, y1, x2, y2]) => ((x1 + x2) / 2., (y1 + y2) / 2.),
        (Kind::Path, _) => {
            let [x1, y1, x2, y2] = shape::bounds(c);
            ((x1 + x2) / 2., (y1 + y2) / 2.)
        }
        _ => (0.5, 0.5),
    }
}

pub fn grown(c: &Clip, f: f64) -> f64 {
    c.scale.kept(f) / if c.kind == Kind::Group { 1. } else { c.scale.max() }
}

pub fn seat(c: &Clip, (w, h): (f64, f64), (tw, th): (f64, f64), f: f64) -> (f64, f64) {
    let (q, m) = (grown(c, f), mid(c));
    let half = if c.mid { 0. } else { q / 2. };
    let at = |p: &Option<Val>, w: f64, tw: f64, m: f64| p.as_ref().map_or(m * w, |x| x.mid(f) * w + tw * half);
    (at(&c.pos.0, w, tw, m.0), at(&c.pos.1, h, th, m.1))
}

pub fn place(c: &Clip, (w, h): (f64, f64), k: f64) -> (f64, f64, f64, f64) {
    let top = c.scale.max().max(0.);
    let (bw, bh) = (w * top, h * top);
    let r = (bw / c.w as f64).min(bh / c.h as f64);
    match c.kind {
        Kind::Text => {
            let (tw, th) = text::size(c, k);
            spot(c, (w, h), (tw as f64, th as f64))
        }
        Kind::Color | Kind::Rect | Kind::Line | Kind::Path | Kind::Star => {
            let (tw, th) = shape::extent(c, (w, h), k);
            spot(c, (w, h), (tw as f64, th as f64))
        }
        _ if c.w > 0 => spot(c, (w, h), (c.w as f64 * r, c.h as f64 * r)),
        _ => (w, h, 0., 0.),
    }
}

pub fn part(c: &Clip, (tw, th, x, y): (f64, f64, f64, f64), (pw, ph): (usize, usize)) -> [usize; 4] {
    let (whole, (pad, step)) = (
        !matches!(c.kind, Kind::Rect | Kind::Line | Kind::Path | Kind::Star | Kind::Video)
            || c.depth.is_some()
            || !c.fx.is_empty()
            || c.grade.as_ref().is_some_and(|g| g.vignette.is_some())
            || c.kind == Kind::Video && c.rotate != Val::Fixed(0.)
            || ![Some(&c.scale), c.pos.0.as_ref(), c.pos.1.as_ref(), Some(&c.rotate)]
                .iter()
                .flatten()
                .all(|v| v.fixed()),
        if c.kind == Kind::Video { (16., 2) } else { (2., 1) },
    );
    let (sin, cos) = c.rotate.at(0).to_radians().sin_cos();
    let ends = [-pad, pw as f64 + pad].map(|a| [-pad, ph as f64 + pad].map(|b| (a - x - tw / 2., b - y - th / 2.)));
    let cut = |[p, q]: [f64; 2], tw: f64| {
        let turned = ends.as_flattened().iter().map(|&(dx, dy)| dx * p + dy * q + tw / 2.);
        let (lo, hi) = turned.fold((f64::MAX, f64::MIN), |r, u| (r.0.min(u), r.1.max(u)));
        let from = if whole { 0 } else { lo.max(0.).min(tw) as usize / step * step } as f64;
        let to = if whole { tw } else { hi.max(from).min(tw) };
        (from as usize, to as usize - from as usize)
    };
    let ((left, wide), (top, high)) = (cut([cos, sin], tw), cut([-sin, cos], th));
    match c.kind == Kind::Video && (wide < 2 || high < 2) {
        true => [0, 0, tw as usize, th as usize],
        false => [left, top, wide, high],
    }
}

pub fn within([x0, y0, x1, y1]: [f64; 4], (tw, th): (usize, usize)) -> [usize; 4] {
    let span = |a: f64, b: f64, n: usize| {
        let lo = ((a * n as f64).max(0.) as usize).saturating_sub(16) / 128 * 128;
        let hi = (((b * n as f64).ceil().max(0.) as usize + 16).div_ceil(128) * 128).min(n);
        (lo.min(hi), hi.saturating_sub(lo))
    };
    let ((left, wide), (top, high)) = (span(x0, x1, tw), span(y0, y1, th));
    match wide * high * 2 > tw * th {
        true => [0, 0, tw, th],
        false => [left, top, wide, high],
    }
}

pub fn footprint(all: &[Clip], size: (f64, f64)) -> Vec<(f64, f64)> {
    text::learn(all);
    let placed = all.iter().map(|c| (place(c, size, 1.), 2. * text::spill(c, 1.) as f64));
    placed.map(|((w, h, ..), over)| (w + over, h + over)).collect()
}

pub fn inky(c: &Clip) -> bool {
    matches!(c.kind, Kind::Text | Kind::Rect | Kind::Line | Kind::Path | Kind::Star)
}

pub fn unseen(c: &Clip, frame: (f64, f64), (tw, th): (f64, f64), over: f64, f: f64) -> bool {
    let (at, whole) = (
        seat(c, frame, (tw - 2. * over, th - 2. * over), f),
        [0, 0, tw as usize, th as usize],
    );
    let size = (frame.0 as usize, frame.1 as usize);
    let [x0, y0, x1, y1] = reach(size, (tw, th), grown(c, f), c.rotate.mid(f), at, whole);
    x0 == x1 || y0 == y1
}

pub fn plain(c: &Clip) -> bool {
    c.parts.is_empty() && c.shown == Val::Fixed(1.) && c.dissolves.iter().all(|v| !v.4) && steady(c)
}

fn still(c: &Clip, free: &[&str]) -> bool {
    c.veils.iter().all(|v| !v.4)
        && (c.bend.0, c.bend.1) == (0.5, 0.5)
        && c.points.iter().all(|(x, y)| x.fixed() && y.fixed())
        && c.dash.iter().all(Val::fixed)
        && c.vals().all(|(n, v)| free.contains(&n) || v.fixed())
}

pub fn steady(c: &Clip) -> bool {
    still(c, &["opacity", "shown"])
        && c.blend.is_empty()
        && c.step == 0.
        && c.into == 0
        && c.kind != Kind::Group
        && c.matte.is_none()
        && c.fx.is_empty()
        && c.rotate == Val::Fixed(0.)
        && c.depth.is_none()
}

pub fn tame(c: &Clip) -> bool {
    let kind = match c.kind {
        Kind::Text | Kind::Color | Kind::Rect | Kind::Line | Kind::Path | Kind::Star | Kind::Image => true,
        Kind::Group => c.step == 0.,
        _ => false,
    };
    kind && c.parts.is_empty() && c.depth.is_none() && c.grade.as_ref().is_none_or(|g| g.input_lut.is_none() && g.look.is_none())
}

pub fn stays(c: &Clip) -> bool {
    c.kind != Kind::Group && tame(c) && c.matte.is_none() && c.fx.is_empty()
}

pub fn frozen(c: &Clip) -> bool {
    stays(c) && c.fade == (0., 0.) && still(c, &[])
}

pub fn values(c: &Clip, t: f64, fps: f64) -> Vec<u64> {
    let t = held(c, t);
    let (i, points) = (nth(c, t, fps) as usize, c.points.iter().flat_map(|p| [&p.0, &p.1]));
    let all = points.chain(&c.dash).chain(c.vals().map(|v| v.1));
    [alpha(c, t).to_bits()].into_iter().chain(all.map(|v| v.at(i).to_bits())).collect()
}

pub fn drifts(c: &Clip) -> bool {
    let varies = |v: &Val| matches!(v, Val::Frames(_, s, _) if s.iter().any(|x| *x != s[0]));
    c.kind == Kind::Text
        && c.background.is_empty()
        && c.fx.is_empty()
        && c.grade.is_none()
        && c.rotate == Val::Fixed(0.)
        && c.scale.fixed()
        && [&c.pos.0, &c.pos.1].into_iter().flatten().any(varies)
}

pub fn unmoved(c: &Clip, from: usize, to: usize) -> bool {
    let parts = c.parts.iter().flat_map(|p| [&p.opacity, &p.x, &p.y, &p.scale, &p.rotate]);
    let rig = c.rig.iter().flat_map(Joint::vals);
    let fx = c.fx.iter().flat_map(|f| match f {
        Fx::Lens(v) | Fx::Blur(v) | Fx::Noise(_, v) => [Some(v), None],
        Fx::Fractal { seed, .. } | Fx::Roughen { seed, .. } => [Some(seed), None],
        Fx::Displace { amount, seed, .. } => [Some(amount), Some(seed)],
        Fx::Levels(..) => [None, None],
    });
    let all = c
        .vals()
        .map(|v| v.1)
        .chain([&c.pitch, &c.yaw])
        .chain(&c.focus)
        .chain(c.aim.iter().flatten());
    let all = all.chain(c.points.iter().flat_map(|p| [&p.0, &p.1])).chain(&c.dash);
    let same = |v: &Val| v.fixed() || (from..to).all(|i| v.at(i).to_bits() == v.at(i + 1).to_bits());
    all.chain(parts).chain(rig).chain(fx.flatten()).all(same)
}

pub fn leaps(c: &Clip, i: f64, open: f64) -> Vec<f64> {
    let own = [&c.scale, &c.rotate, &c.pitch, &c.yaw].into_iter();
    let set = [&c.pos.0, &c.pos.1, &c.depth, &c.focus].into_iter().flatten();
    let all = own
        .chain(set)
        .chain(c.aim.iter().flatten())
        .chain(c.rig.iter().flat_map(Joint::vals));
    all.flat_map(|v| match v {
        Val::Frames(_, _, j) => &j[j.partition_point(|x| *x < i - open / 2.)..j.partition_point(|x| *x <= i + open / 2.)],
        Val::Fixed(_) => &[],
    })
    .map(|x| x - i)
    .collect()
}

pub fn live(c: &Clip, t: f64) -> bool {
    c.start <= t + 1e-6 && t + 1e-6 < c.end
}

pub fn cut(c: &Clip) -> (f64, f64) {
    (c.start + c.handles.0, c.end - c.start - c.handles.0 - c.handles.1)
}

pub fn between(c: &Clip) -> Clip {
    let (footage, (start, len)) = (if c.reverse { c.handles.1 } else { c.handles.0 }, cut(c));
    let timed = matches!(c.kind, Kind::Video | Kind::Sound);
    Clip {
        start,
        end: start + len,
        src_in: c.src_in + if timed { footage * c.speed } else { 0. },
        handles: (0., 0.),
        ..c.clone()
    }
}

pub fn opens(c: &Clip, fps: f64) -> f64 {
    ((c.start + c.handles.0) * fps + 1e-6).round()
}

pub fn passed(c: &Clip, t: f64, fps: f64) -> f64 {
    match c.step > 0. {
        true => ((t - c.start - c.handles.0) * fps).round(),
        false => (t * fps + 1e-6).round() - opens(c, fps),
    }
}

pub fn nth(c: &Clip, t: f64, fps: f64) -> f64 {
    let lead = (c.handles.0 * fps).round();
    let last = (((c.end - c.start - c.handles.0) * fps - 1e-6).ceil() - 1.).max(0.);
    passed(c, t, fps).clamp(-lead, last)
}

pub fn held(c: &Clip, t: f64) -> f64 {
    let cut = c.start + c.handles.0;
    if c.step > 0. {
        cut + ((t - cut) * c.step + 1e-6).floor() / c.step
    } else {
        t
    }
}

pub fn bent(x: f64, mid: f64) -> f64 {
    match mid == 0.5 {
        true => x.clamp(0., 1.),
        false => x.clamp(0., 1.).powf(mid.ln() / 0.5f64.ln()),
    }
}

fn ramp(since: f64, left: f64, (a, b): (f64, f64), bend: Bend) -> f64 {
    let side = |d: f64, f: f64, mid| if f > 0. { bent(d / f, mid) } else { 1. };
    side(since, a, bend.0).min(side(left, b, bend.1))
}

fn eased(x: f64, heard: bool) -> f64 {
    let x = x.clamp(0., 1.);
    if heard { (x * FRAC_PI_2).sin() } else { x * x * (3. - 2. * x) }
}

pub fn sounding(c: &Clip) -> impl Iterator<Item = (f64, f64, f64, f64)> {
    let first = -c.src_in / c.speed;
    let last = if c.total > 0. { (c.total - c.src_in) / c.speed } else { f64::MAX };
    let (first, last) = match (c.reverse, c.end - c.start) {
        (true, len) => (len - last, if first > 0. { len - first } else { f64::MAX }),
        _ => (first, last),
    };
    c.dissolves.iter().map(move |v| {
        let (from, to) = (v.0.max(first.max(0.)), v.1.min(last));
        let (a, b) = (v.0 + v.2 - from, to - (v.1 - v.3));
        (from, to, a.clamp(0., v.2), b.clamp(0., v.3))
    })
}

pub fn alpha(c: &Clip, t: f64) -> f64 {
    let (since, left) = (t - c.start, c.end - t);
    let own = ramp(since - c.handles.0, left - c.handles.1, c.fade, c.bend);
    own * c
        .veils
        .iter()
        .filter(|v| v.4)
        .map(|v| ramp(since - v.0, v.1 - since, (v.2, v.3), v.5))
        .product::<f64>()
}

pub fn sees(m: &Clip, by: &[Dissolve], t: f64) -> bool {
    let cut = m.start + m.handles.0 <= t + 1e-6 && t + 1e-6 < m.end - m.handles.1;
    let side = |v: &Dissolve| by.iter().find(|b| b.5 == v.5).map(|b| (b.2 > 0.) == (v.2 > 0.));
    live(m, t) && m.dissolves.iter().all(|v| side(v).unwrap_or(cut))
}

pub fn mixes(c: &Clip, t: f64) -> impl Iterator<Item = (u32, bool, f64)> {
    let since = t - c.start;
    let side = move |v: &Dissolve| match v.2 > 0. {
        true => (v.5, true, eased((since - v.0) / v.2, false)),
        false => (v.5, false, eased((v.1 - since) / v.3, false)),
    };
    c.dissolves.iter().filter(|v| v.4).map(side).filter(|m| m.2 < 1.)
}

pub fn level(c: &Clip, t: f64, heard: bool) -> f64 {
    let since = t - c.start;
    let side = |d: f64, f: f64| if f > 0. { eased(d / f, heard) } else { 1. };
    let fades = |(from, to, a, b): (f64, f64, f64, f64)| side(since - from, a).min(side(to - since, b));
    match heard {
        true => {
            let own = ramp(since - c.handles.0, c.end - t - c.handles.1, c.fade, c.bend);
            let veils = c.veils.iter().map(|v| ramp(since - v.0, v.1 - since, (v.2, v.3), v.5));
            own * veils.product::<f64>() * sounding(c).map(fades).product::<f64>()
        }
        false => alpha(c, t) * mixes(c, t).map(|m| m.2).product::<f64>(),
    }
}
