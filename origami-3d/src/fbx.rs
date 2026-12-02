use crate::{
    fbxmat::Shelf,
    mat::Mat,
    scene::{Eye, Lamp, Node, Part, Scene, Track, corners},
};
use anyhow::{Result, anyhow};
use gltf::animation::Interpolation::Linear;
use std::{collections::HashMap, f32::consts::PI, path::Path};
use ufbx::{LightType, Matrix, Vec3};

fn wide(m: &Matrix) -> Mat {
    let rows = [
        m.m00, m.m10, m.m20, 0., m.m01, m.m11, m.m21, 0., m.m02, m.m12, m.m22, 0., m.m03, m.m13, m.m23, 1.,
    ];
    rows.map(|v| v as f32)
}

fn three(v: Vec3) -> [f32; 3] {
    [v.x as f32, v.y as f32, v.z as f32]
}

fn shapes(mesh: &ufbx::Mesh) -> Vec<&ufbx::BlendChannel> {
    mesh.blend_deformers.iter().flat_map(|d| &d.channels).collect()
}

fn part(mesh: &ufbx::Mesh, faces: &ufbx::MeshPart, material: Option<usize>) -> Option<Part> {
    let skin = mesh.skin_deformers.iter().next();
    let shapes: Vec<_> = shapes(mesh).into_iter().map(|c| c.target_shape.as_ref()).collect();
    let moved: Vec<HashMap<u32, usize>> = shapes
        .iter()
        .map(|s| {
            s.iter()
                .flat_map(|s| s.offset_vertices.iter().enumerate().map(|(i, v)| (*v, i)))
                .collect()
        })
        .collect();
    let (mut points, mut index, mut bones, mut seen) = (Vec::new(), Vec::new(), Vec::new(), HashMap::new());
    let mut tints = Vec::new();
    let mut morphs = vec![Vec::new(); shapes.len()];
    let mut corner = vec![0; mesh.max_face_triangles * 3];
    for face in faces.face_indices.iter().map(|f| mesh.faces[*f as usize]) {
        let count = ufbx::triangulate_face(&mut corner, mesh, face) as usize * 3;
        for &at in &corner[..count] {
            let at = at as usize;
            let spot = mesh.vertex_indices[at];
            let face = if mesh.vertex_normal.exists {
                mesh.vertex_normal.indices[at]
            } else {
                0
            };
            let map = if mesh.vertex_uv.exists { mesh.vertex_uv.indices[at] } else { 0 };
            let next = seen.len() as u32;
            let dye = if mesh.vertex_color.exists {
                mesh.vertex_color.indices[at]
            } else {
                0
            };
            let id = *seen.entry((spot, face, map, dye)).or_insert(next);
            index.push(id);
            if id < next {
                continue;
            }
            let normal = if mesh.vertex_normal.exists {
                three(mesh.vertex_normal.values[face as usize])
            } else {
                [0.; 3]
            };
            let uv = if mesh.vertex_uv.exists {
                let uv = mesh.vertex_uv.values[map as usize];
                [uv.x as f32, 1. - uv.y as f32]
            } else {
                [0.; 2]
            };
            points.extend(three(mesh.vertices[spot as usize]).into_iter().chain(normal).chain(uv).chain(uv));
            if mesh.vertex_color.exists {
                let c = mesh.vertex_color.values[dye as usize];
                tints.extend([c.x, c.y, c.z, c.w].map(|v| v as f32));
            }
            for ((shape, moved), morph) in shapes.iter().zip(&moved).zip(&mut morphs) {
                let by = shape.zip(moved.get(&spot)).map_or([0.; 6], |(shape, &i)| {
                    let (p, n) = (
                        three(shape.position_offsets[i]),
                        shape.normal_offsets.get(i).map_or([0.; 3], |n| three(*n)),
                    );
                    [p[0], p[1], p[2], n[0], n[1], n[2]]
                });
                morph.push(by);
            }
            if let Some(skin) = skin {
                let pulls = skin.vertices[spot as usize];
                let (mut joints, mut pull) = ([0; 4], [0.; 4]);
                let all: &[ufbx::SkinWeight] = &skin.weights;
                let most = &all[pulls.weight_begin as usize..][..(pulls.num_weights as usize).min(4)];
                for (i, w) in most.iter().enumerate() {
                    (joints[i], pull[i]) = (w.cluster_index as u16, w.weight as f32);
                }
                let sum: f32 = pull.iter().sum();
                bones.push((joints, if sum > 0. { pull.map(|v| v / sum) } else { pull }));
            }
        }
    }
    Some(Part {
        corners: corners(&points),
        points,
        material,
        bones,
        morphs,
        tints,
        index,
    })
    .filter(|p| !p.index.is_empty())
}

pub fn load(src: &str, animation: Option<&str>, drawn: bool) -> Result<Scene> {
    let name = Path::new(src).file_name().unwrap_or_default().to_string_lossy();
    let opts = ufbx::LoadOpts {
        target_axes: ufbx::CoordinateAxes::right_handed_y_up(),
        target_camera_axes: ufbx::CoordinateAxes::right_handed_y_up(),
        target_light_axes: ufbx::CoordinateAxes::right_handed_y_up(),
        target_unit_meters: 1.,
        space_conversion: ufbx::SpaceConversion::AdjustTransforms,
        geometry_transform_handling: ufbx::GeometryTransformHandling::HelperNodes,
        inherit_mode_handling: ufbx::InheritModeHandling::Compensate,
        generate_missing_normals: true,
        load_external_files: true,
        ignore_missing_external_files: true,
        ..Default::default()
    };
    let file = ufbx::load_file(src, opts).map_err(|e| anyhow!("{name} cannot be read ({}): export it again", &*e.description))?;
    let home = Path::new(src).parent().unwrap_or(Path::new("."));
    let mut shelf = Shelf::new(home);
    let looks = if drawn {
        file.materials.iter().map(|m| shelf.look(m)).collect()
    } else {
        vec![]
    };
    let paint = |mesh: &ufbx::Mesh, slot: usize| {
        let material = mesh.materials.get(slot)?;
        Some(material.element.typed_id as usize).filter(|_| drawn)
    };
    let meshes: Vec<Vec<Part>> = file
        .meshes
        .iter()
        .map(|mesh| {
            let parts = mesh.material_parts.iter();
            parts
                .filter_map(|faces| part(mesh, faces, paint(mesh, faces.index as usize)))
                .collect()
        })
        .collect();
    let nodes = file
        .nodes
        .iter()
        .map(|n| {
            let (at, mesh) = (&n.local_transform, n.mesh.as_ref());
            let turn = [at.rotation.x, at.rotation.y, at.rotation.z, at.rotation.w].map(|v| v as f32);
            let (t, s) = (three(at.translation), three(at.scale));
            Node {
                pose: [[t[0], t[1], t[2], 0.], turn, [s[0], s[1], s[2], 0.]],
                kids: n.children.iter().map(|c| c.element.typed_id as usize).collect(),
                mesh: mesh.map(|m| m.element.typed_id as usize),
                skin: mesh
                    .and_then(|m| m.skin_deformers.iter().next())
                    .map(|s| s.element.typed_id as usize),
                weights: mesh.map_or(vec![], |m| shapes(m).iter().map(|c| c.weight as f32).collect()),
            }
        })
        .collect();
    let skins = file
        .skin_deformers
        .iter()
        .map(|skin| {
            let joint = |c: &ufbx::Ref<ufbx::SkinCluster>| {
                (
                    c.bone_node.as_ref().map_or(0, |n| n.element.typed_id as usize),
                    wide(&c.geometry_to_bone),
                )
            };
            skin.clusters.iter().map(joint).collect()
        })
        .collect();
    let stacks = &file.anim_stacks;
    let played = match animation {
        Some(wanted) => stacks
            .iter()
            .find(|s| &*s.element.name == wanted)
            .ok_or_else(|| {
                let names: Vec<&str> = stacks.iter().map(|s| &*s.element.name).collect();
                anyhow!(
                    "{name} has no animation called {wanted}: it has {}",
                    if names.is_empty() { "none".into() } else { names.join(", ") }
                )
            })
            .map(Some)?,
        None => stacks.iter().next(),
    };
    let (mut tracks, mut length) = (Vec::new(), 0.);
    if let Some(stack) = played {
        let baked = ufbx::bake_anim(&file, &stack.anim, Default::default())
            .map_err(|_| anyhow!("{name} has an animation that cannot be read: export it again"))?;
        length = stack.time_end as f32;
        for node in &baked.nodes {
            let moves = [(0, &node.translation_keys), (2, &node.scale_keys)];
            for (slot, keys) in moves.into_iter().filter(|m| !m.1.is_empty()) {
                tracks.push(Track {
                    node: node.typed_id as usize,
                    slot,
                    kind: Linear,
                    times: keys.iter().map(|k| k.time as f32).collect(),
                    values: keys.iter().flat_map(|k| three(k.value)).collect(),
                    wide: 3,
                });
            }
            let turns = &node.rotation_keys;
            tracks.extend((!turns.is_empty()).then(|| {
                Track {
                    node: node.typed_id as usize,
                    slot: 1,
                    kind: Linear,
                    times: turns.iter().map(|k| k.time as f32).collect(),
                    values: turns
                        .iter()
                        .flat_map(|k| [k.value.x, k.value.y, k.value.z, k.value.w].map(|v| v as f32))
                        .collect(),
                    wide: 4,
                }
            }));
        }
        let steps = (length * 30.).ceil() as usize;
        for (at, node) in file.nodes.iter().enumerate() {
            let pulls = node.mesh.as_ref().map_or(vec![], |m| shapes(m));
            let times: Vec<f32> = (0..=steps).map(|k| k as f32 / 30.).collect();
            let weigh = |t: &f32| {
                let at = *t as f64;
                pulls
                    .iter()
                    .map(|c| ufbx::evaluate_blend_weight(&stack.anim, c, at) as f32)
                    .collect::<Vec<_>>()
            };
            tracks.extend((!pulls.is_empty()).then(|| Track {
                node: at,
                slot: 3,
                kind: Linear,
                values: times.iter().flat_map(weigh).collect(),
                times,
                wide: pulls.len(),
            }));
        }
    }
    let named = |n: &ufbx::Node| n.element.name.to_string();
    let eyes = file
        .nodes
        .iter()
        .filter_map(|n| {
            Some(Eye {
                name: named(n),
                node: n.element.typed_id as usize,
                yfov: (n.camera.as_ref()?.field_of_view_deg.y as f32).to_radians(),
            })
        })
        .collect();
    let lamps = file
        .nodes
        .iter()
        .filter_map(|n| {
            let lamp = n.light.as_ref()?;
            let kind = match lamp.type_ {
                LightType::Directional => "parallel",
                LightType::Spot => "spot",
                _ => "point",
            };
            Some(Lamp {
                name: named(n),
                node: n.element.typed_id as usize,
                kind,
                color: three(lamp.color),
                power: lamp.intensity as f32 / if kind == "parallel" { 1. } else { 4. * PI },
                cone: lamp.outer_angle as f32,
                inner: lamp.inner_angle as f32,
            })
        })
        .collect();
    Ok(Scene {
        pictures: shelf.pictures,
        looks,
        meshes,
        nodes,
        roots: vec![file.root_node.element.typed_id as usize],
        skins,
        tracks,
        clips: stacks.iter().map(|s| (s.element.name.to_string(), s.time_end as f32)).collect(),
        length,
        eyes,
        lamps,
    })
}
