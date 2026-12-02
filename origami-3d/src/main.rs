mod draw;
mod fbx;
mod fbxmat;
mod gltf;
mod info;
mod light;
mod look;
mod mat;
mod scene;

use anyhow::{Context, Result, bail};
use serde::Deserialize;
use std::{
    env, fs,
    io::Write,
    process::{Child, Command, Stdio, exit},
};

type View = [f32; 12];

#[derive(Deserialize)]
struct Light {
    kind: String,
    color: [f32; 3],
    power: f32,
    powers: Option<Vec<f32>>,
    #[serde(default)]
    cone: f32,
    inner: Option<f32>,
    views: Vec<View>,
    shade: Option<String>,
    #[serde(default)]
    size: u32,
    #[serde(default)]
    span: f32,
    #[serde(default)]
    near: f32,
    #[serde(default)]
    far: f32,
    #[serde(default)]
    zoom: f32,
    #[serde(rename = "self")]
    own: Option<bool>,
}

#[derive(Deserialize)]
struct Job {
    src: String,
    out: String,
    depth: Option<String>,
    ffmpeg: String,
    size: (u32, u32),
    fps: f64,
    zoom: f32,
    times: Vec<f32>,
    views: Vec<View>,
    from: Option<Vec<View>>,
    to: Option<Vec<View>>,
    #[serde(default)]
    span: f32,
    light: Option<String>,
    animation: Option<String>,
    lights: Option<Vec<Light>>,
    #[serde(default)]
    fit: bool,
}

impl Job {
    fn lights(&self) -> &[Light] {
        self.lights.as_deref().unwrap_or_default()
    }
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let done = match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["--version"] => {
            println!("{}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        ["render", job] => render(job),
        ["info", src, ref more @ ..] => {
            let option = |name: &str| more.chunks(2).find(|pair| pair[0] == name).and_then(|pair| pair.get(1).copied());
            let fps = option("--fps").and_then(|f| f.parse().ok()).filter(|&f| f > 0.).unwrap_or(30.);
            info::print(src, fps, option("--animation"))
        }
        _ => Err(anyhow::anyhow!(
            "usage: origami-3d --version | origami-3d render <job.json> | origami-3d info <model> [--fps N] [--animation NAME]"
        )),
    };
    if let Err(e) = done {
        eprintln!("{}", e.to_string().lines().next().unwrap_or_default());
        exit(1);
    }
}

fn render(path: &str) -> Result<()> {
    let read = fs::read(path)
        .map_err(anyhow::Error::from)
        .and_then(|b| Ok(serde_json::from_slice::<Job>(&b)?));
    let job = read
        .with_context(|| format!("could not read the 3D job {path}"))
        .map_err(|e| anyhow::anyhow!("{e:#}"))?;
    let count = job.views.len();
    let ends = [&job.from, &job.to].map(|v| v.as_ref().map(Vec::len));
    if count == 0 || count != job.times.len() || job.size.0 * job.size.1 == 0 {
        bail!("could not read the 3D job {path}: it needs a size and one view for each time");
    }
    if ends != [None; 2] && ends != [Some(count); 2] {
        bail!("could not read the 3D job {path}: it needs one shutter opening and closing for each view");
    }
    let known = |l: &Light| {
        let cast = match (l.kind.as_str(), &l.shade) {
            (_, None) => true,
            ("parallel", _) => l.size > 0 && l.span > 0. && l.far > l.near,
            ("spot", _) => l.size > 0 && l.zoom > 0.,
            _ => false,
        };
        let timed = l.views.len() == count && l.powers.as_ref().is_none_or(|p| p.len() == count);
        cast && timed && ["parallel", "spot", "point"].contains(&l.kind.as_str())
    };
    if job.lights().len() > 8 || !job.lights().iter().all(known) {
        bail!(
            "could not read the 3D job {path}: it can have 8 lights, each with one view for each time, and only parallel and spot lights cast shadows"
        );
    }
    let shades = job.lights().iter().filter_map(|l| l.shade.as_ref());
    let films: Vec<_> = shades.chain(&job.depth).chain([&job.out]).collect();
    let made = model(&job);
    for film in films {
        let part = format!("{film}.part");
        match made {
            Ok(()) => fs::rename(&part, film)?,
            Err(_) => drop(fs::remove_file(&part)),
        }
    }
    made
}

fn encoder(job: &Job, pixels: &str, size: (u32, u32), codec: &[&str], film: &str) -> Result<Child> {
    let (size, rate) = (format!("{}x{}", size.0, size.1), job.fps.to_string());
    Command::new(&job.ffmpeg)
        .args(["-v", "error", "-f", "rawvideo", "-pixel_format", pixels])
        .args(["-video_size", &size, "-framerate", &rate, "-i", "-"])
        .args(codec)
        .args(["-y", &format!("{film}.part")])
        .stdin(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .with_context(|| format!("could not start {}", job.ffmpeg))
}

fn model(job: &Job) -> Result<()> {
    let scene = scene::load(&job.src, job.animation.as_deref(), true)?;
    let light = light::load(job.light.as_deref(), &job.ffmpeg, if job.lights().is_empty() { 1. } else { 0.25 })?;
    let casts: Vec<_> = job
        .lights()
        .iter()
        .map(|l| {
            let lens = if l.kind == "spot" {
                mat::lens(l.zoom, (l.size, l.size))
            } else {
                mat::flat(l.span, l.near, l.far)
            };
            l.shade.as_ref().map(|_| draw::Shade {
                wide: l.size,
                lens,
                zoom: if l.kind == "spot" { l.zoom } else { 0. },
                texel: if l.kind == "spot" {
                    1. / l.zoom
                } else {
                    l.span / l.size as f32 / (l.far - l.near)
                },
                own: l.own != Some(false),
            })
        })
        .collect();
    let draw = draw::Draw::new(&scene, &light, job.size, job.zoom, job.from.is_some(), job.depth.is_some(), &casts)?;
    let colour = [
        &["-vf", "scale=out_color_matrix=bt709"][..],
        &["-c:v", "prores_ks", "-profile:v", "4444", "-pix_fmt", "yuva444p10le"],
        &["-colorspace", "bt709", "-color_primaries", "bt709", "-color_trc", "iec61966-2-1"],
        &["-f", "mov"],
    ]
    .concat();
    let deep = ["-c:v", "ffv1", "-g", "1", "-pix_fmt", "gray16le", "-f", "matroska"];
    let mut films = vec![(encoder(job, "rgba", job.size, &colour, &job.out)?, &job.out)];
    if let Some(depth) = &job.depth {
        films.push((encoder(job, "gray16le", job.size, &deep, depth)?, depth));
    }
    for light in job.lights() {
        if let Some(shade) = &light.shade {
            films.push((encoder(job, "gray16le", (light.size, light.size), &deep, shade)?, shade));
        }
    }
    let mut pipes: Vec<_> = films.iter_mut().map(|f| f.0.stdin.take().unwrap()).collect();
    let fit = if job.fit { scene.fit() } else { mat::SAME };
    let cam = |view: &View| mat::mul(&mat::view(view), &fit);
    let drawn = (0..job.views.len()).try_for_each(|k| {
        let (view, t) = (&job.views[k], job.times[k]);
        let mut shots = vec![(cam(view), t)];
        if let (Some(from), Some(to)) = (&job.from, &job.to) {
            let [a, b] = [(&from[k], -job.span), (&to[k], job.span)].map(|(v, s)| scene.marks(&cam(v), job.zoom, t + s / 2.));
            let travel = a.iter().zip(&b).map(|(a, b)| (a[0] - b[0]).hypot(a[1] - b[1])).fold(0., f32::max);
            let count = (travel / 2.).round().min(31.) as usize * 2 + 1;
            shots = (0..count)
                .map(|i| {
                    let at = ((i + count / 2 + 1) % count * 2 + 1) as f32 / count as f32 - 1.;
                    let end = if at < 0. { &from[k] } else { &to[k] };
                    let seen: View = std::array::from_fn(|i| view[i] + (end[i] - view[i]) * at.abs());
                    (cam(&seen), t + job.span * at / 2.)
                })
                .collect();
        }
        let lamps: Vec<_> = job
            .lights()
            .iter()
            .map(|l| {
                let seen = mat::view(&l.views[k]);
                draw::Lamp {
                    kind: ["parallel", "spot", "point"].iter().position(|kind| *kind == l.kind).unwrap_or(0) as f32,
                    glow: l.color.map(|c| c * l.powers.as_ref().map_or(l.power, |p| p[k])),
                    cone: l.cone.to_radians() / 2.,
                    soft: l.inner.map_or(l.cone * 0.8, |inner| inner.min(l.cone)).to_radians() / 2.,
                    away: (seen[12].powi(2) + seen[13].powi(2) + seen[14].powi(2)).sqrt(),
                    seen: mat::mul(&seen, &fit),
                }
            })
            .collect();
        let frames = draw.frame(&scene, &shots, &lamps)?;
        if pipes.iter_mut().zip(&frames).all(|(pipe, px)| pipe.write_all(px).is_ok()) {
            println!("frame {} {}", k + 1, job.views.len());
        }
        anyhow::Ok(())
    });
    drop(pipes);
    let ended: Vec<_> = films.into_iter().map(|(film, path)| (film.wait_with_output(), path)).collect();
    drawn?;
    for (out, path) in ended {
        let out = out?;
        if !out.status.success() {
            bail!(
                "could not write {path}: {}",
                String::from_utf8_lossy(&out.stderr).lines().next().unwrap_or_default()
            );
        }
    }
    Ok(())
}
