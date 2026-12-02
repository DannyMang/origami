use crate::scene::Scene;
use anyhow::Result;
use serde_json::{Value, json};

fn poses(scene: &Scene, node: usize, fps: f32) -> Vec<[f32; 12]> {
    let all: Vec<_> = (0..=(scene.length * fps) as usize)
        .map(|k| scene.aim(node, k as f32 / fps))
        .collect();
    let still = all.iter().all(|pose| pose.iter().zip(&all[0]).all(|(a, b)| (a - b).abs() < 1e-6));
    if still { all[..1].to_vec() } else { all }
}

pub fn print(src: &str, fps: f32, animation: Option<&str>) -> Result<()> {
    let scene = crate::scene::load(src, animation, false)?;
    let [lo, hi] = scene.bounds();
    let named = |(name, seconds): &(String, f32)| json!({ "name": name, "seconds": seconds });
    let cameras: Vec<Value> = scene
        .eyes
        .iter()
        .map(|eye| json!({ "name": eye.name, "yfov": eye.yfov, "poses": poses(&scene, eye.node, fps) }))
        .collect();
    let lights: Vec<Value> = scene
        .lamps
        .iter()
        .map(|lamp| {
            let poses = poses(&scene, lamp.node, fps);
            let away: f32 = (0..3).map(|i| (poses[0][i * 4 + 3] - (lo[i] + hi[i]) / 2.).powi(2)).sum();
            let power = lamp.power / if lamp.kind == "parallel" { 1. } else { away.max(1e-6) };
            json!({ "name": lamp.name, "kind": lamp.kind, "color": lamp.color, "power": power, "cone": lamp.cone, "inner": lamp.inner, "poses": poses })
        })
        .collect();
    let animations: Vec<Value> = scene.clips.iter().map(named).collect();
    println!(
        "{}",
        json!({ "bounds": [lo, hi], "animations": animations, "cameras": cameras, "lights": lights })
    );
    Ok(())
}
