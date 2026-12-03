use crate::mat::{self, Mat};
use anyhow::{Error, Result, anyhow, bail};
use gltf::animation::Interpolation;
use std::path::Path;

pub const MAPS: usize = 9;

pub struct Part {
    pub points: Vec<f32>,
    pub index: Vec<u32>,
    pub material: Option<usize>,
    pub corners: [[f32; 3]; 8],
    pub bones: Vec<([u16; 4], [f32; 4])>,
    pub morphs: Vec<Vec<[f32; 6]>>,
    pub tints: Vec<f32>,
}

pub struct Node {
    pub pose: [[f32; 4]; 3],
    pub kids: Vec<usize>,
    pub mesh: Option<usize>,
    pub skin: Option<usize>,
    pub weights: Vec<f32>,
}

pub struct Track {
    pub node: usize,
    pub slot: usize,
    pub kind: Interpolation,
    pub times: Vec<f32>,
    pub values: Vec<f32>,
    pub wide: usize,
}

pub struct Placed {
    pub node: usize,
    pub mesh: usize,
    pub world: Mat,
    pub joints: Vec<Mat>,
    pub weights: Vec<f32>,
}

pub struct Picture {
    pub size: (u32, u32),
    pub px: Vec<u8>,
}

pub struct Map {
    pub picture: usize,
    pub wrap: [u8; 2],
    pub sharp: bool,
}

pub struct Look {
    pub facts: Vec<f32>,
    pub maps: [Option<Map>; MAPS],
    pub kind: usize,
}

pub struct Eye {
    pub name: String,
    pub node: usize,
    pub yfov: f32,
}

pub struct Lamp {
    pub name: String,
    pub node: usize,
    pub kind: &'static str,
    pub color: [f32; 3],
    pub power: f32,
    pub cone: f32,
    pub inner: f32,
}

pub struct Scene {
    pub pictures: Vec<Picture>,
    pub looks: Vec<Look>,
    pub meshes: Vec<Vec<Part>>,
    pub nodes: Vec<Node>,
    pub roots: Vec<usize>,
    pub skins: Vec<Vec<(usize, Mat)>>,
    pub tracks: Vec<Track>,
    pub clips: Vec<(String, f32)>,
    pub length: f32,
    pub eyes: Vec<Eye>,
    pub lamps: Vec<Lamp>,
}

pub fn load(src: &str, animation: Option<&str>, drawn: bool) -> Result<Scene> {
    if !Path::new(src).is_file() {
        bail!("cannot find the 3D model {src}");
    }
    let kind = Path::new(src).extension().and_then(|e| e.to_str()).map(str::to_lowercase);
    match kind.as_deref() {
        Some("glb" | "gltf") => crate::gltf::load(src, animation, drawn),
        Some("fbx" | "obj") => crate::fbx::load(src, animation, drawn),
        _ => bail!("{src} is not a .glb, .gltf, .fbx or .obj model"),
    }
}

pub fn lost(name: &str, wanted: &str, names: &[&str]) -> Error {
    let has = if names.is_empty() { "none".into() } else { names.join(", ") };
    anyhow!("{name} has no animation called {wanted}: it has {has}")
}

pub fn plain() -> Vec<f32> {
    let mut facts = vec![
        1., 1., 1., 1., 0., 0., 0., 0., 1., 1., 0., 0., 1., 0., 0.04, 0., 0., 1.5, 0., 0., 1., 1., 1., 0., 0., 1.3, 100., 400.,
    ];
    facts.extend([1., 0., 0., 1., 0., 0., 0., 0.].repeat(MAPS));
    facts
}

pub fn both(a: [f32; 3], b: [f32; 3], f: fn(f32, f32) -> f32) -> [f32; 3] {
    std::array::from_fn(|i| f(a[i], b[i]))
}

pub fn corners(points: &[f32]) -> [[f32; 3]; 8] {
    let (lo, hi) = points.chunks_exact(10).fold(([f32::MAX; 3], [f32::MIN; 3]), |(lo, hi), p| {
        (both(lo, [p[0], p[1], p[2]], f32::min), both(hi, [p[0], p[1], p[2]], f32::max))
    });
    std::array::from_fn(|c| std::array::from_fn(|i| if c >> i & 1 == 0 { lo[i] } else { hi[i] }))
}

pub fn smooth(spots: &[[f32; 3]], index: &[u32]) -> Vec<[f32; 3]> {
    let mut faces = vec![[0.; 3]; spots.len()];
    for tri in index.chunks_exact(3).filter(|tri| tri.iter().all(|&i| (i as usize) < spots.len())) {
        let [a, b, c] = [0, 1, 2].map(|i| spots[tri[i] as usize]);
        let (u, v) = (both(b, a, |p, q| p - q), both(c, a, |p, q| p - q));
        for &i in tri {
            faces[i as usize] =
                std::array::from_fn(|k| faces[i as usize][k] + u[(k + 1) % 3] * v[(k + 2) % 3] - u[(k + 2) % 3] * v[(k + 1) % 3]);
        }
    }
    faces
}

fn sample(track: &Track, t: f32) -> Vec<f32> {
    let (wide, curved) = (track.wide, track.kind == Interpolation::CubicSpline);
    let key = |i: usize, part: usize| &track.values[(if curved { i * 3 + part } else { i }) * wide..][..wide];
    let next = track.times.partition_point(|&at| at <= t);
    if next == 0 || next == track.times.len() || track.kind == Interpolation::Step {
        return key(next.saturating_sub(1), 1).to_vec();
    }
    let (a, b) = (key(next - 1, 1), key(next, 1));
    let gap = track.times[next] - track.times[next - 1];
    let f = (t - track.times[next - 1]) / gap;
    if !curved && track.slot == 1 {
        return mat::slerp(a.try_into().unwrap(), b.try_into().unwrap(), f).to_vec();
    }
    if !curved {
        return (0..wide).map(|i| a[i] + (b[i] - a[i]) * f).collect();
    }
    let (leave, arrive) = (key(next - 1, 2), key(next, 0));
    let (f2, f3) = (f * f, f * f * f);
    let bent: Vec<f32> = (0..wide)
        .map(|i| {
            (2. * f3 - 3. * f2 + 1.) * a[i] + (f3 - 2. * f2 + f) * gap * leave[i] + (3. * f2 - 2. * f3) * b[i] + (f3 - f2) * gap * arrive[i]
        })
        .collect();
    let len = if track.slot == 1 {
        bent.iter().map(|v| v * v).sum::<f32>().sqrt()
    } else {
        1.
    };
    bent.iter().map(|v| v / len).collect()
}

pub fn shape(part: &Part, placed: &Placed) -> Option<Vec<f32>> {
    let boned = !placed.joints.is_empty() && !part.bones.is_empty();
    if !boned && part.morphs.is_empty() {
        return None;
    }
    let mut points = part.points.clone();
    for (v, p) in points.chunks_exact_mut(10).enumerate() {
        for (target, pull) in part.morphs.iter().zip(&placed.weights) {
            (0..6).for_each(|i| p[i] += target[v][i] * pull);
        }
        let by = if boned {
            let (joints, pull) = part.bones[v];
            let joint = |k: usize, i: usize| placed.joints.get(joints[k] as usize).map_or(0., |m| m[i]);
            std::array::from_fn(|i| (0..4).map(|k| joint(k, i) * pull[k]).sum())
        } else {
            placed.world
        };
        let (at, face) = (
            mat::point(&by, [p[0], p[1], p[2]]),
            mat::point(&mat::normal(&by), [p[3], p[4], p[5]]),
        );
        p[..3].copy_from_slice(&at);
        p[3..6].copy_from_slice(&face);
    }
    Some(points)
}

impl Scene {
    pub fn bounds(&self) -> [[f32; 3]; 2] {
        let (mut lo, mut hi) = ([f32::MAX; 3], [f32::MIN; 3]);
        for placed in self.pose(0.) {
            for part in &self.meshes[placed.mesh] {
                let soft = shape(part, &placed);
                let (points, world) = soft.as_ref().map_or((&part.points, placed.world), |p| (p, mat::SAME));
                for spot in points.chunks_exact(10) {
                    let at = mat::point(&world, [spot[0], spot[1], spot[2]]);
                    (lo, hi) = (both(lo, at, f32::min), both(hi, at, f32::max));
                }
            }
        }
        [lo, hi]
    }

    pub fn fit(&self) -> Mat {
        let [lo, hi] = self.bounds();
        let size = 1. / (0..3).map(|i| hi[i] - lo[i]).fold(f32::MIN_POSITIVE, f32::max);
        mat::trs(std::array::from_fn(|i| -(lo[i] + hi[i]) / 2. * size), [0., 0., 0., 1.], [size; 3])
    }

    pub fn marks(&self, cam: &Mat, zoom: f32, t: f32) -> Vec<[f32; 2]> {
        let mut all = Vec::new();
        for placed in self.pose(t) {
            for part in &self.meshes[placed.mesh] {
                let (model, spots): (Mat, Vec<[f32; 3]>) = match shape(part, &placed) {
                    Some(points) => {
                        let few = points.chunks_exact(10).step_by((points.len() / 5120).max(1));
                        (*cam, few.map(|p| [p[0], p[1], p[2]]).collect())
                    }
                    None => (mat::mul(cam, &placed.world), part.corners.to_vec()),
                };
                all.extend(spots.iter().map(|&s| {
                    let [x, y, z] = mat::point(&model, s);
                    [x * zoom / z.max(1.), y * zoom / z.max(1.)]
                }));
            }
        }
        all
    }

    fn worlds(&self, t: f32) -> (Vec<Mat>, Vec<Vec<f32>>, Vec<usize>) {
        let mut poses: Vec<_> = self.nodes.iter().map(|n| (n.pose, n.weights.clone())).collect();
        for track in &self.tracks {
            let now = sample(track, t);
            match track.slot {
                3 => poses[track.node].1 = now,
                slot => poses[track.node].0[slot][..now.len()].copy_from_slice(&now),
            }
        }
        let mut worlds = vec![mat::SAME; self.nodes.len()];
        let mut seen = Vec::new();
        let mut todo: Vec<(usize, Mat)> = self.roots.iter().map(|&r| (r, mat::SAME)).collect();
        for _ in 0..self.nodes.len() {
            let Some((at, above)) = todo.pop() else { break };
            let [t, r, s] = poses[at].0;
            worlds[at] = mat::mul(&above, &mat::trs([t[0], t[1], t[2]], r, [s[0], s[1], s[2]]));
            seen.push(at);
            todo.extend(self.nodes[at].kids.iter().map(|&k| (k, worlds[at])));
        }
        (worlds, poses.into_iter().map(|p| p.1).collect(), seen)
    }

    pub fn aim(&self, node: usize, t: f32) -> [f32; 12] {
        let world = self.worlds(t).0[node];
        std::array::from_fn(|i| {
            let (row, col) = (i / 4, i % 4);
            let long = (0..3).map(|k| world[col % 3 * 4 + k].powi(2)).sum::<f32>().sqrt();
            match col {
                0 => world[row] / long,
                3 => world[12 + row],
                _ => -world[col * 4 + row] / long,
            }
        })
    }

    pub fn pose(&self, t: f32) -> Vec<Placed> {
        let (worlds, mut weights, seen) = self.worlds(t);
        let joints = |skin: usize| {
            self.skins[skin]
                .iter()
                .map(|(joint, bind)| mat::mul(&worlds[*joint], bind))
                .collect()
        };
        seen.into_iter()
            .filter_map(|node| {
                Some(Placed {
                    node,
                    mesh: self.nodes[node].mesh?,
                    world: worlds[node],
                    joints: self.nodes[node].skin.map_or(vec![], joints),
                    weights: std::mem::take(&mut weights[node]),
                })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Interpolation::{CubicSpline, Linear, Step};

    fn track(slot: usize, kind: Interpolation, wide: usize, values: &[f32]) -> Track {
        Track {
            node: 0,
            slot,
            kind,
            times: vec![1., 3.],
            values: values.to_vec(),
            wide,
        }
    }

    fn node(x: f32, kids: Vec<usize>, mesh: Option<usize>) -> Node {
        Node {
            pose: [[x, 0., 0., 0.], [0., 0., 0., 1.], [2., 2., 2., 0.]],
            kids,
            mesh,
            skin: mesh.map(|_| 0),
            weights: vec![0.5],
        }
    }

    fn scene(tracks: Vec<Track>) -> Scene {
        Scene {
            pictures: vec![],
            looks: vec![],
            meshes: vec![],
            nodes: vec![node(1., vec![1], None), node(0., vec![], Some(0))],
            roots: vec![0],
            skins: vec![vec![(0, mat::trs([0., 5., 0.], [0., 0., 0., 1.], [1.; 3]))]],
            tracks,
            clips: vec![],
            length: 0.,
            eyes: vec![],
            lamps: vec![],
        }
    }

    // A linear track blends between its keys and holds the first and last key outside them.
    #[test]
    fn linear_tracks_blend_between_keys() {
        let slide = track(0, Linear, 3, &[0., 2., 0., 4., 2., 8.]);
        assert_eq!([0., 1.5, 3., 9.].map(|t| sample(&slide, t)[0]), [0., 1., 4., 4.]);
        assert_eq!(sample(&slide, 2.), [2., 2., 4.]);
    }

    // A step track keeps a key's value until the next key.
    #[test]
    fn step_tracks_hold_each_key() {
        let jump = track(2, Step, 3, &[1., 1., 1., 2., 2., 2.]);
        assert_eq!([0., 2.9, 3.].map(|t| sample(&jump, t)[0]), [1., 1., 2.]);
    }

    // A spline track passes through its keys, leaves a key along its out-tangent and, with flat tangents,
    // eases: a quarter of the way in time it has covered less than a quarter of the distance.
    #[test]
    fn spline_tracks_follow_their_tangents() {
        let eased = track(3, CubicSpline, 1, &[9., 0., 0., 0., 8., 9.]);
        assert_eq!([1., 2., 3.].map(|t| sample(&eased, t)[0]), [0., 4., 8.]);
        assert!((sample(&eased, 1.5)[0] - 1.25).abs() < 1e-6);
        let thrown = track(3, CubicSpline, 1, &[0., 0., 6., 0., 0., 0.]);
        assert!((sample(&thrown, 1.01)[0] - 0.06).abs() < 1e-3 && sample(&thrown, 3.)[0] == 0.);
    }

    // Halfway through a half turn about Y the node has made a quarter turn, at full length.
    #[test]
    fn rotations_turn_evenly() {
        let turn = track(1, Linear, 4, &[0., 0., 0., 1., 0., 1., 0., 0.]);
        let half = sample(&turn, 2.);
        assert!(
            (half[1] - 0.5f32.sqrt()).abs() < 1e-6 && (half[3] - 0.5f32.sqrt()).abs() < 1e-6,
            "{half:?}"
        );
    }

    // A child's mesh is placed by its parent's pose and its own animated one.
    #[test]
    fn poses_follow_parents() {
        let slide = Track {
            node: 1,
            ..track(0, Linear, 3, &[0., 0., 0., 4., 0., 0.])
        };
        let placed = scene(vec![slide]).pose(2.);
        assert_eq!(
            (placed.len(), placed[0].mesh, mat::point(&placed[0].world, [1., 0., 0.])),
            (1, 0, [9., 0., 0.])
        );
    }

    // A morph target moves a point by its weight, which a weights track animates, and a skin then carries
    // the point with its joint: here the bind matrix lifts it 5 and the joint doubles it and shifts it 1.
    #[test]
    fn points_follow_morphs_and_joints() {
        let mut point = vec![0.; 10];
        point[5] = 1.;
        let part = Part {
            points: point,
            index: vec![0; 3],
            material: None,
            corners: [[0.; 3]; 8],
            bones: vec![([0; 4], [1., 0., 0., 0.])],
            morphs: vec![vec![[4., 0., 0., 0., 0., 0.]]],
            tints: vec![],
        };
        let rest = scene(vec![]).pose(0.);
        assert_eq!(shape(&part, &rest[0]).unwrap()[..6], [5., 10., 0., 0., 0., 4.]);
        let pull = Track {
            node: 1,
            ..track(3, Linear, 1, &[0., 1.])
        };
        let moved = scene(vec![pull]).pose(3.);
        assert_eq!(shape(&part, &moved[0]).unwrap()[..3], [9., 10., 0.]);
        let loose = Placed {
            joints: vec![],
            weights: vec![],
            ..scene(vec![]).pose(0.).remove(0)
        };
        assert!(shape(&Part { morphs: vec![], ..part }, &loose).is_none());
    }
}
