use crate::{
    draw::{SEEN, bytes, group, texture, whole},
    scene::{Look, MAPS, Scene, plain},
};
use anyhow::Result;
use std::collections::{HashMap, hash_map::Entry};
use wgpu::{
    util::{BufferInitDescriptor, DeviceExt, TextureDataOrder},
    *,
};

fn mips(mut px: Vec<u8>, mut w: usize, mut h: usize) -> (Vec<u8>, u32) {
    let (mut all, mut levels) = (Vec::new(), 1);
    while w > 1 || h > 1 {
        let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
        let small = (0..nw * nh * 4)
            .map(|i| {
                let (x, y, c) = (i / 4 % nw * 2, i / 4 / nw * 2, i % 4);
                let sum: u32 = [(0, 0), (1, 0), (0, 1), (1, 1)]
                    .iter()
                    .map(|(dx, dy)| px[((y + dy).min(h - 1) * w + (x + dx).min(w - 1)) * 4 + c] as u32)
                    .sum();
                ((sum + 2) / 4) as u8
            })
            .collect();
        all.extend(std::mem::replace(&mut px, small));
        (w, h, levels) = (nw, nh, levels + 1);
    }
    all.extend(px);
    (all, levels)
}

pub fn sampler(device: &Device, u: AddressMode, v: AddressMode, sharp: bool) -> Sampler {
    device.create_sampler(&SamplerDescriptor {
        address_mode_u: u,
        address_mode_v: v,
        mag_filter: if sharp { FilterMode::Nearest } else { FilterMode::Linear },
        min_filter: FilterMode::Linear,
        mipmap_filter: MipmapFilterMode::Linear,
        anisotropy_clamp: if sharp { 1 } else { 8 },
        ..Default::default()
    })
}

pub fn upload(device: &Device, queue: &Queue, size: (u32, u32), format: TextureFormat, levels: u32, data: &[u8]) -> TextureView {
    let made = device.create_texture_with_data(
        queue,
        &texture(size, format, levels, 1, TextureUsages::TEXTURE_BINDING),
        TextureDataOrder::LayerMajor,
        data,
    );
    made.create_view(&Default::default())
}

pub fn skins(device: &Device, queue: &Queue, scene: &Scene, layout: &BindGroupLayout) -> Result<Vec<BindGroup>> {
    let white = (
        upload(device, queue, (1, 1), TextureFormat::Rgba8Unorm, 1, &[255; 4]),
        sampler(device, AddressMode::Repeat, AddressMode::Repeat, false),
    );
    let mut loads = HashMap::new();
    let mut skins = Vec::new();
    let bare = Look {
        facts: plain(),
        maps: [const { None }; MAPS],
        kind: 0,
    };
    for look in scene.looks.iter().chain([&bare]) {
        let mut held = Vec::new();
        for (slot, map) in look.maps.iter().enumerate() {
            let Some(map) = map.as_ref().filter(|m| m.picture < scene.pictures.len()) else {
                held.push(white.clone());
                continue;
            };
            let bright = slot == 0 || slot == 4;
            if let Entry::Vacant(slot) = loads.entry((map.picture, bright)) {
                let image = &scene.pictures[map.picture];
                let (data, levels) = mips(image.px.clone(), image.size.0 as usize, image.size.1 as usize);
                let format = if bright { SEEN } else { TextureFormat::Rgba8Unorm };
                slot.insert(upload(device, queue, image.size, format, levels, &data));
            }
            let wrap = |w| [AddressMode::Repeat, AddressMode::ClampToEdge, AddressMode::MirrorRepeat][w as usize];
            held.push((
                loads[&(map.picture, bright)].clone(),
                sampler(device, wrap(map.wrap[0]), wrap(map.wrap[1]), map.sharp),
            ));
        }
        let facts = device.create_buffer_init(&BufferInitDescriptor {
            label: None,
            contents: &bytes(&look.facts),
            usage: BufferUsages::UNIFORM,
        });
        let views = held.iter().map(|h| BindingResource::TextureView(&h.0));
        let items = [whole(&facts, look.facts.len() * 4)]
            .into_iter()
            .chain(views)
            .chain(held.iter().map(|h| BindingResource::Sampler(&h.1)))
            .collect();
        skins.push(group(device, layout, items));
    }
    Ok(skins)
}
