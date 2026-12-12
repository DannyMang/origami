use crate::{
    mat,
    scene::{Eye, Lamp, Look, Map, Node, Part, Picture, Scene, Track, corners, lost, smooth},
};
use anyhow::{Result, anyhow, bail};
use gltf::{
    animation::{Interpolation, Property, util::ReadOutputs},
    binary::Glb,
    camera::Projection,
    image::Format,
    json::validation::{Error::Unsupported, Validate},
    material::AlphaMode,
    texture::{MagFilter, WrappingMode},
};
use serde_json::Value;
use std::{
    f32::consts::FRAC_PI_4,
    fs,
    path::{Path, PathBuf},
};

fn decoded(uri: &str) -> Option<String> {
    let (bytes, mut out, mut i) = (uri.as_bytes(), vec![], 0);
    while let Some(&b) = bytes.get(i) {
        let hex = uri
            .get(i + 1..i + 3)
            .filter(|_| b == b'%')
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        out.push(hex.unwrap_or(b));
        i += if hex.is_some() { 3 } else { 1 };
    }
    String::from_utf8(out).ok()
}

fn near(home: &Path, uri: &str) -> Option<String> {
    let path = match uri.strip_prefix("file://").or(uri.strip_prefix("file:")) {
        Some(path) => PathBuf::from(path),
        None if uri.contains(':') => return Some(uri.into()),
        None => home.join(decoded(uri)?),
    };
    match fs::metadata(&path) {
        Ok(m) if !m.is_file() => None,
        _ => Some(format!("file://{}", path.to_str()?)),
    }
}

pub fn load(src: &str, animation: Option<&str>, drawn: bool) -> Result<Scene> {
    let name = Path::new(src).file_name().unwrap_or_default().to_string_lossy();
    let junk = || anyhow!("{name} is not a glTF model: export it again as a .glb file");
    let bytes = fs::read(src)?;
    let (text, blob) = if bytes.starts_with(b"glTF") {
        let glb = Glb::from_slice(&bytes).map_err(|_| junk())?;
        (glb.json.into_owned(), glb.bin.map(|b| b.into_owned()))
    } else {
        (bytes, None)
    };
    let raw: Value = serde_json::from_slice(&text).map_err(|_| junk())?;
    let squeezed = "without compression";
    let pictures = "with PNG or JPEG textures";
    for (needs, what, fix) in [
        ("KHR_draco_mesh_compression", "uses Draco compression", squeezed),
        ("EXT_meshopt_compression", "uses Meshopt compression", squeezed),
        ("KHR_texture_basisu", "has KTX2 textures", pictures),
        ("EXT_texture_webp", "has WebP textures", pictures),
    ] {
        if raw["extensionsRequired"]
            .as_array()
            .is_some_and(|all| all.iter().any(|e| e == needs))
        {
            bail!("{name} {what}, which is not supported: export it again {fix}");
        }
    }
    let mut root: gltf::json::Root = serde_json::from_slice(&text).map_err(|_| junk())?;
    let mut sound = true;
    root.validate(&root, gltf::json::Path::new, &mut |_, e| sound &= e == Unsupported);
    if !sound {
        bail!("{name} is damaged and cannot be read: export it again");
    }
    let home = Path::new(src).parent();
    let shown = root.images.iter_mut().filter(|_| drawn).map(|i| &mut i.uri);
    for uri in root.buffers.iter_mut().map(|b| &mut b.uri).chain(shown).flatten() {
        let found = near(home.unwrap_or(Path::new("")), uri);
        *uri = found.ok_or_else(|| anyhow!("{name} reads {uri:?}, which is not a file: export it again as a single .glb file"))?;
    }
    let doc = gltf::Document::from_json_without_validation(root);
    let buffers = gltf::import_buffers(&doc, home, blob)
        .map_err(|_| anyhow!("{name} is missing the .bin file that belongs to it: export it again as a single .glb file"))?;
    let images = if drawn {
        gltf::import_images(&doc, home, &buffers)
            .map_err(|_| anyhow!("{name} has a texture that cannot be read: export it again {pictures}"))?
    } else {
        vec![]
    };
    let pictures = images.into_iter().map(picture).collect::<Result<_>>()?;
    let looks = doc
        .materials()
        .map(|m| look(&doc, &m, &raw["materials"][m.index().unwrap()]))
        .collect();
    let meshes = doc
        .meshes()
        .map(|m| m.primitives().filter_map(|p| part(&p, &buffers)).collect())
        .collect();
    let nodes = doc
        .nodes()
        .map(|n| {
            let (t, r, s) = n.transform().decomposed();
            Node {
                pose: [[t[0], t[1], t[2], 0.], r, [s[0], s[1], s[2], 0.]],
                kids: n.children().map(|c| c.index()).collect(),
                mesh: n.mesh().map(|m| m.index()),
                skin: n.skin().map(|s| s.index()),
                weights: n.weights().or(n.mesh().and_then(|m| m.weights())).unwrap_or_default().to_vec(),
            }
        })
        .collect();
    let roots = doc
        .default_scene()
        .or(doc.scenes().next())
        .map(|s| s.nodes().map(|n| n.index()).collect())
        .unwrap_or_default();
    let skins = doc
        .skins()
        .map(|s| {
            let binds: Vec<[[f32; 4]; 4]> = s
                .reader(|b| Some(&buffers[b.index()]))
                .read_inverse_bind_matrices()
                .map_or(vec![], Iterator::collect);
            let bind = |i: usize| binds.get(i).map_or(mat::SAME, |b| std::array::from_fn(|k| b[k / 4][k % 4]));
            s.joints().enumerate().map(|(i, j)| (j.index(), bind(i))).collect()
        })
        .collect();
    let names: Vec<&str> = raw["animations"]
        .as_array()
        .map_or(vec![], |all| all.iter().filter_map(|a| a["name"].as_str()).collect());
    let played = match animation {
        Some(wanted) => doc
            .animations()
            .find(|a| raw["animations"][a.index()]["name"] == wanted)
            .ok_or_else(|| lost(&name, wanted, &names))
            .map(Some)?,
        None => doc.animations().next(),
    };
    let tracks = played
        .iter()
        .flat_map(|a| a.channels())
        .filter_map(|c| track(&c, &buffers))
        .collect();
    let seconds = |a: gltf::Animation| {
        let ends = a.samplers().filter_map(|s| s.input().max()?.get(0)?.as_f64());
        ends.fold(0., f64::max) as f32
    };
    let clips = doc
        .animations()
        .map(|a| (raw["animations"][a.index()]["name"].as_str().unwrap_or_default().into(), seconds(a)))
        .collect();
    let named = |n: &gltf::Node, kind: &str| raw["nodes"][n.index()]["name"].as_str().unwrap_or(kind).to_string();
    let eyes = doc
        .nodes()
        .filter_map(|n| match n.camera()?.projection() {
            Projection::Perspective(lens) => Some(Eye {
                name: named(&n, "Camera"),
                node: n.index(),
                yfov: lens.yfov(),
            }),
            Projection::Orthographic(_) => None,
        })
        .collect();
    let lamps = doc
        .nodes()
        .filter_map(|n| {
            let which = raw["nodes"][n.index()]["extensions"]["KHR_lights_punctual"]["light"].as_u64()?;
            let lamp = &raw["extensions"]["KHR_lights_punctual"]["lights"][which as usize];
            let kind = match lamp["type"].as_str()? {
                "directional" => "parallel",
                "spot" => "spot",
                _ => "point",
            };
            Some(Lamp {
                name: named(&n, "Light"),
                node: n.index(),
                kind,
                color: std::array::from_fn(|i| number(&lamp["color"][i], 1.)),
                power: number(&lamp["intensity"], 1.) / 683.,
                cone: number(&lamp["spot"]["outerConeAngle"], FRAC_PI_4).to_degrees() * 2.,
                inner: number(&lamp["spot"]["innerConeAngle"], 0.).to_degrees() * 2.,
            })
        })
        .collect();
    Ok(Scene {
        pictures,
        looks,
        meshes,
        nodes,
        roots,
        skins,
        tracks,
        length: played.map_or(0., seconds),
        clips,
        eyes,
        lamps,
    })
}

fn picture(image: gltf::image::Data) -> Result<Picture> {
    let (parts, wide) = match image.format {
        Format::R8 => (1, 1),
        Format::R8G8 => (2, 1),
        Format::R8G8B8 => (3, 1),
        Format::R8G8B8A8 => (4, 1),
        Format::R16 => (1, 2),
        Format::R16G16 => (2, 2),
        Format::R16G16B16 => (3, 2),
        Format::R16G16B16A16 => (4, 2),
        _ => bail!("the 3D model has a floating-point texture, which is not supported"),
    };
    let px = |p: &[u8]| {
        let at = |c: usize| p[c * wide + wide - 1];
        match parts {
            1 => [at(0), at(0), at(0), 255],
            2 => [at(0), at(0), at(0), at(1)],
            3 => [at(0), at(1), at(2), 255],
            _ => [at(0), at(1), at(2), at(3)],
        }
    };
    Ok(Picture {
        size: (image.width, image.height),
        px: image.pixels.chunks_exact(parts * wide).flat_map(px).collect(),
    })
}

fn number(v: &Value, or: f32) -> f32 {
    v.as_f64().map_or(or, |v| v as f32)
}

fn warp(map: &Value) -> [f32; 8] {
    let to = &map["extensions"]["KHR_texture_transform"];
    let (turn, wide, tall) = (
        number(&to["rotation"], 0.),
        number(&to["scale"][0], 1.),
        number(&to["scale"][1], 1.),
    );
    [
        turn.cos() * wide,
        -turn.sin() * wide,
        turn.sin() * tall,
        turn.cos() * tall,
        number(&to["offset"][0], 0.),
        number(&to["offset"][1], 0.),
        number(&to["texCoord"], number(&map["texCoord"], 0.)),
        0.,
    ]
}

fn look(doc: &gltf::Document, m: &gltf::Material, raw: &Value) -> Look {
    let more = &raw["extensions"];
    let pbr = m.pbr_metallic_roughness();
    let (bump, shade) = (m.normal_texture(), m.occlusion_texture());
    let strong = number(&more["KHR_materials_emissive_strength"]["emissiveStrength"], 1.);
    let cut = if m.alpha_mode() == AlphaMode::Mask {
        m.alpha_cutoff().unwrap_or(0.5)
    } else {
        0.
    };
    let feel = [
        pbr.metallic_factor(),
        pbr.roughness_factor(),
        bump.as_ref().map_or(0., |b| b.scale()),
        shade.as_ref().map_or(0., |s| s.strength()),
    ];
    let bend = number(&more["KHR_materials_ior"]["ior"], 1.5).max(1.);
    let clear = number(&more["KHR_materials_transmission"]["transmissionFactor"], 0.);
    let solid = [
        (m.alpha_mode() != AlphaMode::Blend) as u8 as f32,
        clear,
        ((bend - 1.) / (bend + 1.)).powi(2),
        more["KHR_materials_unlit"].is_object() as u8 as f32,
    ];
    let (pane, bulk) = (
        &more["KHR_materials_transmission"]["transmissionTexture"],
        &more["KHR_materials_volume"],
    );
    let film = &more["KHR_materials_iridescence"];
    let far = number(&bulk["attenuationDistance"], 0.);
    let dye: [f32; 3] = std::array::from_fn(|i| number(&bulk["attenuationColor"][i], 1.).clamp(1e-4, 1.));
    let rough = &raw["pbrMetallicRoughness"];
    let maps = [
        &rough["baseColorTexture"],
        &rough["metallicRoughnessTexture"],
        &raw["normalTexture"],
        &raw["occlusionTexture"],
        &raw["emissiveTexture"],
        pane,
        &bulk["thicknessTexture"],
        &film["iridescenceTexture"],
        &film["iridescenceThicknessTexture"],
    ];
    let mut facts = [
        &pbr.base_color_factor()[..],
        &m.emissive_factor().map(|v| v * strong),
        &[cut],
        &feel,
        &solid,
        &[number(&bulk["thicknessFactor"], 0.), bend, if far > 0. { 1. / far } else { 0. }, 0.],
        &dye,
        &[0.],
        &[
            number(&film["iridescenceFactor"], 0.),
            number(&film["iridescenceIor"], 1.3),
            number(&film["iridescenceThicknessMinimum"], 100.),
            number(&film["iridescenceThicknessMaximum"], 400.),
        ],
    ]
    .concat();
    facts.extend(maps.into_iter().flat_map(warp));
    let wrap = |w| match w {
        WrappingMode::Repeat => 0,
        WrappingMode::ClampToEdge => 1,
        WrappingMode::MirroredRepeat => 2,
    };
    let held = |map: &Value| {
        let from = doc.textures().nth(map["index"].as_u64()? as usize)?;
        let with = from.sampler();
        Some(Map {
            picture: from.source().index(),
            wrap: [wrap(with.wrap_s()), wrap(with.wrap_t())],
            sharp: with.mag_filter() == Some(MagFilter::Nearest),
        })
    };
    let mode = match (clear > 0., m.alpha_mode()) {
        (true, _) => 2,
        (_, AlphaMode::Blend) => 1,
        _ => 0,
    };
    Look {
        facts,
        maps: maps.map(held),
        kind: (m.double_sided() as usize) << 1 | mode << 2,
    }
}

fn part(p: &gltf::Primitive, buffers: &[gltf::buffer::Data]) -> Option<Part> {
    let reader = p.reader(|b| Some(&buffers[b.index()]));
    let spots: Vec<[f32; 3]> = reader
        .read_positions()
        .filter(|_| p.mode() == gltf::mesh::Mode::Triangles)?
        .collect();
    let index: Vec<u32> = reader
        .read_indices()
        .map_or((0..spots.len() as u32).collect(), |i| i.into_u32().collect());
    let faces: Vec<[f32; 3]> = reader.read_normals().map_or_else(|| smooth(&spots, &index), Iterator::collect);
    let [maps, more] = [0, 1].map(|set| {
        reader
            .read_tex_coords(set)
            .map_or(vec![[0.; 2]; spots.len()], |t| t.into_f32().collect())
    });
    let points: Vec<f32> = (0..spots.len())
        .flat_map(|i| spots[i].into_iter().chain(faces[i]).chain(maps[i]).chain(more[i]))
        .collect();
    let even = |(joints, pull): ([u16; 4], [f32; 4])| {
        let sum: f32 = pull.iter().sum();
        (joints, if sum > 0. { pull.map(|v| v / sum) } else { pull })
    };
    let bones: Vec<_> = match (reader.read_joints(0), reader.read_weights(0)) {
        (Some(joints), Some(pull)) => joints.into_u16().zip(pull.into_f32()).map(even).collect(),
        _ => vec![],
    };
    let morphs = reader
        .read_morph_targets()
        .map(|(moves, turns, _)| {
            let moves: Vec<[f32; 3]> = moves.map_or(vec![], Iterator::collect);
            let turns: Vec<[f32; 3]> = turns.map_or(vec![], Iterator::collect);
            let at = |from: &[[f32; 3]], i: usize| from.get(i).copied().unwrap_or_default();
            (0..spots.len())
                .map(|i| {
                    let (m, t) = (at(&moves, i), at(&turns, i));
                    [m[0], m[1], m[2], t[0], t[1], t[2]]
                })
                .collect()
        })
        .collect();
    Some(Part {
        corners: corners(&points),
        points,
        material: p.material().index(),
        bones: if bones.len() == spots.len() { bones } else { vec![] },
        morphs,
        tints: reader.read_colors(0).map_or(vec![], |c| c.into_rgba_f32().flatten().collect()),
        index,
    })
    .filter(|p| !p.index.is_empty())
}

fn track(c: &gltf::animation::Channel, buffers: &[gltf::buffer::Data]) -> Option<Track> {
    let reader = c.reader(|b| Some(&buffers[b.index()]));
    let values: Vec<f32> = match reader.read_outputs()? {
        ReadOutputs::Translations(v) | ReadOutputs::Scales(v) => v.flatten().collect(),
        ReadOutputs::Rotations(v) => v.into_f32().flatten().collect(),
        ReadOutputs::MorphTargetWeights(v) => v.into_f32().collect(),
    };
    let (kind, times): (_, Vec<f32>) = (c.sampler().interpolation(), reader.read_inputs()?.collect());
    let keys = times.len() * if kind == Interpolation::CubicSpline { 3 } else { 1 };
    let (slot, wide) = match c.target().property() {
        Property::Translation => (0, 3),
        Property::Rotation => (1, 4),
        Property::Scale => (2, 3),
        Property::MorphTargetWeights => (3, values.len() / keys.max(1)),
    };
    Some(Track {
        node: c.target().node().index(),
        slot,
        kind,
        times,
        values,
        wide,
    })
    .filter(|t| keys > 0 && t.values.len() == keys * wide)
}
