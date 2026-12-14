use crate::scene::{Look, MAPS, Map, Picture, plain};
use std::{
    collections::HashMap,
    fs::{File, OpenOptions},
    io::Read,
    os::unix::fs::OpenOptionsExt,
    path::Path,
};
use ufbx::{MaterialMap, Texture};

const NONBLOCK: i32 = 4;

pub struct Shelf<'a> {
    home: &'a Path,
    held: HashMap<(u32, u32, u8), Option<usize>>,
    pub pictures: Vec<Picture>,
}

pub fn regular(path: &Path) -> Option<File> {
    let file = path
        .is_file()
        .then(|| OpenOptions::new().read(true).custom_flags(NONBLOCK).open(path).ok())??;
    file.metadata().ok()?.is_file().then_some(file)
}

fn file(from: &MaterialMap) -> Option<&Texture> {
    let texture = from.texture.as_ref().filter(|_| from.texture_enabled)?;
    Some(texture.file_textures.iter().next().unwrap_or(texture))
}

fn read(texture: &Texture, home: &Path) -> Option<Picture> {
    let named = [&texture.relative_filename, &texture.filename, &texture.absolute_filename].map(|n| n.replace('\\', "/"));
    let bare = named.iter().filter_map(|n| n.rsplit('/').next());
    let found = named
        .iter()
        .map(String::as_str)
        .chain(bare)
        .filter(|n| !n.is_empty())
        .map(|n| home.join(n))
        .find_map(|p| {
            let mut bytes = vec![];
            regular(&p)?.read_to_end(&mut bytes).ok()?;
            Some(bytes)
        });
    let bytes = if texture.content.is_empty() {
        found?
    } else {
        texture.content.to_vec()
    };
    let seen = image::load_from_memory(&bytes).ok()?.into_rgba8();
    Some(Picture {
        size: seen.dimensions(),
        px: seen.into_raw(),
    })
}

fn one(map: &MaterialMap, or: f32) -> f32 {
    if map.has_value { map.value_vec4.x as f32 } else { or }
}

fn tint(map: &MaterialMap, or: f32) -> [f32; 3] {
    if map.has_value {
        [map.value_vec4.x, map.value_vec4.y, map.value_vec4.z].map(|v| v as f32)
    } else {
        [or; 3]
    }
}

fn warp(texture: &Texture) -> [f32; 6] {
    let to = &texture.uv_to_texture;
    if !texture.has_uv_transform {
        return [1., 0., 0., 1., 0., 0.];
    }
    [to.m00, -to.m10, -to.m01, to.m11, to.m01 + to.m03, 1. - to.m11 - to.m13].map(|v| v as f32)
}

impl Shelf<'_> {
    pub fn new(home: &Path) -> Shelf<'_> {
        Shelf {
            home,
            held: HashMap::new(),
            pictures: Vec::new(),
        }
    }

    fn keep(&mut self, key: (u32, u32, u8), make: impl FnOnce(&mut Self) -> Option<Picture>) -> Option<usize> {
        if let Some(known) = self.held.get(&key) {
            return *known;
        }
        let made = make(self).map(|picture| {
            self.pictures.push(picture);
            self.pictures.len() - 1
        });
        self.held.insert(key, made);
        made
    }

    fn plain(&mut self, texture: &Texture) -> Option<usize> {
        self.keep((texture.element.typed_id, 0, 0), |shelf| read(texture, shelf.home))
    }

    fn mixed(
        &mut self,
        kind: u8,
        first: Option<&Texture>,
        second: Option<&Texture>,
        mix: impl Fn([u8; 4], [u8; 4]) -> [u8; 4],
    ) -> Option<usize> {
        let id = |t: Option<&Texture>| t.map_or(u32::MAX, |t| t.element.typed_id);
        self.keep((id(first), id(second), kind), |shelf| {
            let found = [first, second].map(|t| t.and_then(|t| shelf.plain(t)));
            let size = shelf.pictures[found[0].or(found[1])?].size;
            let at = |which: Option<usize>, x: u32, y: u32| {
                which.map_or([255; 4], |i| {
                    let from = &shelf.pictures[i];
                    let spot = (y * from.size.1 / size.1 * from.size.0 + x * from.size.0 / size.0) as usize * 4;
                    from.px[spot..spot + 4].try_into().unwrap()
                })
            };
            let px = (0..size.0 * size.1).flat_map(|i| mix(at(found[0], i % size.0, i / size.0), at(found[1], i % size.0, i / size.0)));
            Some(Picture { size, px: px.collect() })
        })
    }

    pub fn look(&mut self, m: &ufbx::Material) -> Look {
        let (pbr, fbx) = (&m.pbr, &m.fbx);
        let set = |map: &MaterialMap| map.has_value || map.texture.is_some();
        let [paint, shine] = [(&pbr.base_color, &fbx.diffuse_color), (&pbr.emission_color, &fbx.emission_color)]
            .map(|(new, old)| if set(new) { new } else { old });
        let base = tint(paint, 0.8).map(|c| c * one(&pbr.base_factor, one(&fbx.diffuse_factor, 1.)));
        let seen = one(&pbr.opacity, 1.);
        let glow = tint(shine, 0.).map(|c| c * one(&pbr.emission_factor, one(&fbx.emission_factor, 1.)));
        let glossy = m.features.roughness_as_glossiness.enabled;
        let rough = match (pbr.roughness.has_value, glossy) {
            (true, false) => one(&pbr.roughness, 0.5),
            (true, true) => 1. - one(&pbr.roughness, 0.5),
            _ => (2. / (one(&fbx.specular_exponent, 20.) + 2.)).powf(0.25),
        };
        let clear = if m.features.pbr.enabled && m.features.transmission.enabled {
            one(&pbr.transmission_factor, 0.)
        } else {
            0.
        };
        let bend = if m.features.ior.enabled {
            one(&pbr.specular_ior, 1.5).max(1.)
        } else {
            1.5
        };
        let (coarse, metal, veil) = (file(&pbr.roughness), file(&pbr.metalness), file(&pbr.opacity));
        let ridge = file(&pbr.normal_map).or(file(&fbx.normal_map)).or(file(&fbx.bump).filter(|t| {
            let bumps = self.plain(t).map(|i| &self.pictures[i].px);
            bumps.is_some_and(|px| px.chunks_exact(4).step_by(61).all(|p| p[2] > 120 && p[2] >= p[0].max(p[1]) / 2))
        }));
        let pack = move |a: [u8; 4], b: [u8; 4]| [255, if glossy { 255 - a[0] } else { a[0] }, b[0], 255];
        let fade = |a: [u8; 4], b: [u8; 4]| [a[0], a[1], a[2], if b[3] < 255 { b[3] } else { b[0] }];
        let sources = [
            (file(paint), veil.map(|_| self.mixed(2, file(paint), veil, fade))),
            (coarse.or(metal), (coarse.or(metal)).map(|_| self.mixed(1, coarse, metal, pack))),
            (ridge, None),
            (file(&pbr.ambient_occlusion), None),
            (file(shine), None),
        ];
        let (mut maps, mut facts) = ([const { None }; MAPS], plain());
        for (slot, (texture, made)) in sources.into_iter().enumerate() {
            let Some(texture) = texture.or(veil.filter(|_| slot == 0)) else {
                continue;
            };
            let Some(picture) = made.unwrap_or_else(|| self.plain(texture)) else {
                continue;
            };
            let wrap = |w| (w == ufbx::WrapMode::Clamp) as u8;
            maps[slot] = Some(Map {
                picture,
                wrap: [wrap(texture.wrap_u), wrap(texture.wrap_v)],
                sharp: false,
            });
            facts[28 + slot * 8..][..6].copy_from_slice(&warp(texture));
        }
        let held = |slot: usize| maps[slot].is_some();
        let faded = seen < 1. || (veil.is_some() && held(0));
        facts[..3].copy_from_slice(&if file(paint).is_some() && held(0) { [1.; 3] } else { base });
        facts[3] = seen;
        facts[4..7].copy_from_slice(&if held(4) { [1.; 3] } else { glow });
        let dull = if coarse.is_some() && held(1) { 1. } else { rough };
        let hard = if metal.is_some() && held(1) { 1. } else { one(&pbr.metalness, 0.) };
        facts[8..12].copy_from_slice(&[hard, dull, held(2) as u8 as f32, held(3) as u8 as f32]);
        facts[12..15].copy_from_slice(&[!faded as u8 as f32, clear, ((bend - 1.) / (bend + 1.)).powi(2)]);
        facts[17] = bend;
        let mode = match (clear > 0., faded) {
            (true, _) => 2,
            (_, true) => 1,
            _ => 0,
        };
        let sided = &m.features.double_sided;
        Look {
            facts,
            maps,
            kind: ((!sided.is_explicit || sided.enabled) as usize) << 1 | mode << 2,
        }
    }
}
