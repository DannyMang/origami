use anyhow::{Context, Result};
use std::{f32::consts::PI, process::Command};

pub const WIDE: usize = 512;

pub struct Light {
    pub mips: Vec<u8>,
    pub levels: u32,
    pub waves: [[f32; 4]; 9],
}

fn aim(x: usize, y: usize, w: usize) -> ([f32; 3], f32) {
    let (turn, tilt) = (
        ((x as f32 + 0.5) / w as f32 - 0.5) * 2. * PI,
        (y as f32 + 0.5) / (w / 2) as f32 * PI,
    );
    ([tilt.sin() * turn.sin(), -tilt.cos(), tilt.sin() * turn.cos()], tilt.sin())
}

fn studio() -> Vec<[f32; 3]> {
    let lamps = [
        ([-0.35, -0.35, -0.85], 40., 9.8),
        ([0.8, -0.1, -0.6], 40., 6.5),
        ([0.3, -0.4, 0.9], 30., 5.),
        ([0., -1., -0.2], 4., 0.8),
    ];
    let glow = |d: [f32; 3]| {
        let lit = |(at, tight, power): ([f32; 3], f32, f32)| {
            let len = at.iter().map(|v| v * v).sum::<f32>().sqrt();
            power * ((d[0] * at[0] + d[1] * at[1] + d[2] * at[2]) / len).max(0.).powf(tight)
        };
        0.1 - 0.05 * d[1] + lamps.into_iter().map(lit).sum::<f32>()
    };
    (0..WIDE * WIDE / 2).map(|i| [glow(aim(i % WIDE, i / WIDE, WIDE).0); 3]).collect()
}

fn decode(path: &str, ffmpeg: &str) -> Option<Vec<[f32; 3]>> {
    let out = Command::new(ffmpeg)
        .args(["-v", "error", "-i", path, "-frames:v", "1", "-c:v", "pfm", "-f", "image2pipe", "-"])
        .output()
        .ok()?
        .stdout;
    let mut cut = out.splitn(5, |b| b.is_ascii_whitespace());
    let mut word = || std::str::from_utf8(cut.next()?).ok();
    let (_, w, h, order) = (word()?, word()?.parse::<usize>().ok()?, word()?.parse::<usize>().ok()?, word()?);
    let body = cut.next().filter(|b| w * h > 0 && b.len() == w * h * 12)?;
    let read = if order.starts_with('-') {
        f32::from_le_bytes
    } else {
        f32::from_be_bytes
    };
    let at = |x: usize, y: usize, c: usize| {
        let v = read(body[((h - 1 - y) * w + x) * 12 + c * 4..][..4].try_into().unwrap());
        if v > 0. { v.min(65504.) } else { 0. }
    };
    if w < WIDE || h < WIDE / 2 {
        return Some(
            (0..WIDE * WIDE / 2)
                .map(|i| std::array::from_fn(|c| at(i % WIDE * w / WIDE, i / WIDE * h * 2 / WIDE, c)))
                .collect(),
        );
    }
    let mut small = vec![([0.; 3], 0.); WIDE * WIDE / 2];
    for (x, y) in (0..w * h).map(|i| (i % w, i / w)) {
        let (sum, count) = &mut small[y * WIDE / 2 / h * WIDE + x * WIDE / w];
        (*sum, *count) = (std::array::from_fn(|c| sum[c] + at(x, y, c)), *count + 1.);
    }
    Some(small.iter().map(|(sum, count)| sum.map(|v| v / count)).collect())
}

fn half(v: f32) -> [u8; 2] {
    let bits = v.to_bits();
    let power = (bits >> 23) as i32 - 112;
    (if power <= 0 {
        0
    } else {
        (power as u16) << 10 | (bits >> 13 & 0x3ff) as u16
    })
    .to_le_bytes()
}

pub fn load(path: Option<&str>, ffmpeg: &str, fill: f32) -> Result<Light> {
    let mut level = match path {
        Some(path) => {
            decode(path, ffmpeg).with_context(|| format!("could not read the light {path}: it should be an HDR or EXR picture"))?
        }
        None => studio().iter().map(|glow| glow.map(|v| v * fill)).collect(),
    };
    let (mut w, mut mips, mut levels, mut waves) = (WIDE, Vec::new(), 0, [[0.; 4]; 9]);
    loop {
        mips.extend(level.iter().flat_map(|p| [p[0], p[1], p[2], 1.]).flat_map(half));
        levels += 1;
        if w == 64 {
            for (i, p) in level.iter().enumerate() {
                let ([x, y, z], ring) = aim(i % w, i / w, w);
                let area = ring * 2. * PI * PI / (w * w / 2) as f32;
                let basis = [
                    0.282095,
                    0.488603 * y,
                    0.488603 * z,
                    0.488603 * x,
                    1.092548 * x * y,
                    1.092548 * y * z,
                    0.315392 * (3. * z * z - 1.),
                    1.092548 * x * z,
                    0.546274 * (x * x - y * y),
                ];
                for (wave, b) in waves.iter_mut().zip(basis) {
                    *wave = std::array::from_fn(|c| wave[c] + if c < 3 { p[c] * b * area } else { 0. });
                }
            }
        }
        if w == 2 {
            return Ok(Light { mips, levels, waves });
        }
        w /= 2;
        level = (0..w * w / 2)
            .map(|i| {
                let from = [0, 1, w * 2, w * 2 + 1].map(|o| level[i / w * w * 4 + i % w * 2 + o]);
                std::array::from_fn(|c| from.iter().map(|p| p[c]).sum::<f32>() / 4.)
            })
            .collect();
    }
}
