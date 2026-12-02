use crate::{
    light::{Light, WIDE},
    look,
    mat::{self, Mat},
    scene::{self, MAPS, Scene},
};
use anyhow::{Result, anyhow, bail};
use std::{
    collections::HashMap,
    f32::consts::PI,
    ops::Range,
    pin::pin,
    task::{Context, Poll, Waker},
};
use wgpu::{
    util::{BufferInitDescriptor, DeviceExt},
    *,
};

const DEEP: TextureFormat = TextureFormat::Rgba16Float;
pub const SEEN: TextureFormat = TextureFormat::Rgba8UnormSrgb;
const FAR: TextureFormat = TextureFormat::Depth32Float;
const STEP: usize = 256;

struct Piece {
    points: Buffer,
    tints: Option<Buffer>,
    index: Buffer,
    count: u32,
    skin: usize,
    kind: usize,
}

type Item<'a> = (&'a Piece, &'a Buffer, Mat, f32);

pub struct Lamp {
    pub kind: f32,
    pub glow: [f32; 3],
    pub cone: f32,
    pub soft: f32,
    pub away: f32,
    pub seen: Mat,
}

struct Film {
    sheet: Texture,
    wide: usize,
    size: (u32, u32),
    read: Buffer,
}

pub struct Shade {
    pub wide: u32,
    pub lens: Mat,
    pub zoom: f32,
    pub texel: f32,
    pub own: bool,
}

struct Cast {
    lamp: usize,
    sky: BindGroup,
    depth: TextureView,
    from: BindGroup,
    wide: u32,
    lens: Mat,
    texel: f32,
    own: bool,
}

pub struct Draw {
    device: Device,
    queue: Queue,
    blurred: bool,
    gauged: bool,
    pipes: Vec<RenderPipeline>,
    hollow: Vec<RenderPipeline>,
    veils: Vec<RenderPipeline>,
    cores: Vec<RenderPipeline>,
    add: RenderPipeline,
    small: RenderPipeline,
    last: RenderPipeline,
    near: RenderPipeline,
    gauge: RenderPipeline,
    shadow: RenderPipeline,
    lamps: Buffer,
    casts: Vec<Cast>,
    widest: u32,
    sky: BindGroup,
    skins: Vec<BindGroup>,
    pieces: Vec<Vec<Piece>>,
    white: Buffer,
    soft: HashMap<(usize, usize), Buffer>,
    places: Buffer,
    place: BindGroup,
    many: TextureView,
    depth: TextureView,
    flat: TextureView,
    sum: TextureView,
    back: Vec<(TextureView, BindGroup)>,
    behind: TextureView,
    window: Option<BindGroup>,
    nearest: TextureView,
    middle: TextureView,
    depths: BindGroup,
    closest: BindGroup,
    drawn: BindGroup,
    summed: BindGroup,
    films: Vec<Film>,
}

fn wait<T>(f: impl Future<Output = T>) -> T {
    let mut f = pin!(f);
    loop {
        if let Poll::Ready(v) = f.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
            return v;
        }
    }
}

pub fn bytes(v: &[f32]) -> Vec<u8> {
    v.iter().flat_map(|f| f.to_le_bytes()).collect()
}

fn layout(device: &Device, kinds: &[BindingType]) -> BindGroupLayout {
    let entry = |(i, &ty)| BindGroupLayoutEntry {
        binding: i as u32,
        visibility: ShaderStages::VERTEX_FRAGMENT,
        ty,
        count: None,
    };
    let entries: Vec<_> = kinds.iter().enumerate().map(entry).collect();
    device.create_bind_group_layout(&BindGroupLayoutDescriptor {
        label: None,
        entries: &entries,
    })
}

pub fn group(device: &Device, layout: &BindGroupLayout, items: Vec<BindingResource>) -> BindGroup {
    let entries: Vec<_> = items
        .into_iter()
        .enumerate()
        .map(|(i, resource)| BindGroupEntry {
            binding: i as u32,
            resource,
        })
        .collect();
    device.create_bind_group(&BindGroupDescriptor {
        label: None,
        layout,
        entries: &entries,
    })
}

pub fn whole(buffer: &Buffer, size: usize) -> BindingResource<'_> {
    BindingResource::Buffer(BufferBinding {
        buffer,
        offset: 0,
        size: BufferSize::new(size as u64),
    })
}

pub fn texture(size: (u32, u32), format: TextureFormat, levels: u32, samples: u32, usage: TextureUsages) -> TextureDescriptor<'static> {
    TextureDescriptor {
        label: None,
        size: Extent3d {
            width: size.0,
            height: size.1,
            depth_or_array_layers: 1,
        },
        mip_level_count: levels,
        sample_count: samples,
        dimension: TextureDimension::D2,
        format,
        usage,
        view_formats: &[],
    }
}

fn target<'a>(view: &'a TextureView, resolve: Option<&'a TextureView>, fresh: bool, keep: bool) -> Option<RenderPassColorAttachment<'a>> {
    Some(RenderPassColorAttachment {
        view,
        depth_slice: None,
        resolve_target: resolve,
        ops: Operations {
            load: if fresh { LoadOp::Clear(Color::TRANSPARENT) } else { LoadOp::Load },
            store: if keep { StoreOp::Store } else { StoreOp::Discard },
        },
    })
}

fn depths(view: &TextureView, fresh: bool) -> Option<RenderPassDepthStencilAttachment<'_>> {
    Some(RenderPassDepthStencilAttachment {
        view,
        depth_ops: Some(Operations {
            load: if fresh { LoadOp::Clear(0.) } else { LoadOp::Load },
            store: StoreOp::Store,
        }),
        stencil_ops: None,
    })
}

fn order(item: &Item) -> usize {
    [0, 2, 1][item.0.kind >> 2]
}

#[allow(clippy::too_many_arguments)]
fn pipe(
    device: &Device,
    module: &ShaderModule,
    groups: &[Option<&BindGroupLayout>],
    points: (&str, &[Option<VertexBufferLayout>]),
    paint: Option<(&str, &[Option<ColorTargetState>])>,
    faces: (FrontFace, Option<Face>),
    depth: Option<(bool, CompareFunction)>,
    samples: u32,
) -> RenderPipeline {
    let layout = device.create_pipeline_layout(&PipelineLayoutDescriptor {
        label: None,
        bind_group_layouts: groups,
        immediate_size: 0,
    });
    device.create_render_pipeline(&RenderPipelineDescriptor {
        label: None,
        layout: Some(&layout),
        vertex: VertexState {
            module,
            entry_point: Some(points.0),
            compilation_options: Default::default(),
            buffers: points.1,
        },
        primitive: PrimitiveState {
            front_face: faces.0,
            cull_mode: faces.1,
            ..Default::default()
        },
        depth_stencil: depth.map(|(write, compare)| DepthStencilState {
            format: FAR,
            depth_write_enabled: Some(write),
            depth_compare: Some(compare),
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: MultisampleState {
            count: samples,
            ..Default::default()
        },
        fragment: paint.map(|(entry, targets)| FragmentState {
            module,
            entry_point: Some(entry),
            compilation_options: Default::default(),
            targets,
        }),
        multiview_mask: None,
        cache: None,
    })
}

impl Draw {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        scene: &Scene,
        light: &Light,
        size: (u32, u32),
        zoom: f32,
        blurred: bool,
        gauged: bool,
        shades: &[Option<Shade>],
    ) -> Result<Draw> {
        let instance = Instance::new(InstanceDescriptor::new_without_display_handle());
        let options = RequestAdapterOptions {
            power_preference: PowerPreference::HighPerformance,
            ..Default::default()
        };
        let adapter =
            wait(instance.request_adapter(&options)).map_err(|_| anyhow!("this Mac has no graphics device that can draw 3D models"))?;
        let (device, queue) = wait(adapter.request_device(&DeviceDescriptor::default()))?;
        device.on_uncaptured_error(std::sync::Arc::new(|e| {
            eprintln!(
                "the graphics device could not draw the 3D model: {}",
                e.to_string().lines().next().unwrap_or_default()
            );
            std::process::exit(1)
        }));
        let most = device.limits().max_texture_dimension_2d;
        if size.0.max(size.1) > most {
            bail!("a 3D model can be drawn at most {most} pixels wide or tall");
        }

        let uniform = |moving| BindingType::Buffer {
            ty: BufferBindingType::Uniform,
            has_dynamic_offset: moving,
            min_binding_size: None,
        };
        let image = BindingType::Texture {
            sample_type: TextureSampleType::Float { filterable: true },
            view_dimension: TextureViewDimension::D2,
            multisampled: false,
        };
        let far = |multisampled| BindingType::Texture {
            sample_type: TextureSampleType::Depth,
            view_dimension: TextureViewDimension::D2,
            multisampled,
        };
        let smooth = BindingType::Sampler(SamplerBindingType::Filtering);
        let stack = BindingType::Texture {
            sample_type: TextureSampleType::Depth,
            view_dimension: TextureViewDimension::D2Array,
            multisampled: false,
        };
        let weigh = BindingType::Sampler(SamplerBindingType::Comparison);
        let around = layout(&device, &[uniform(false), image, smooth, uniform(false), stack, weigh]);
        let skin = layout(&device, &[&[uniform(false)][..], &[image; MAPS], &[smooth; MAPS]].concat());
        let placed = layout(&device, &[uniform(true)]);
        let glass = layout(&device, &[image, smooth, far(false)]);
        let loaded = layout(&device, &[image, smooth]);
        let sampled = layout(&device, &[far(true), uniform(false)]);
        let single = layout(&device, &[far(false), far(false)]);
        let thrown = layout(&device, &[far(false), uniform(false)]);

        let module = |source: &str| {
            device.create_shader_module(ShaderModuleDescriptor {
                label: None,
                source: ShaderSource::Wgsl(source.into()),
            })
        };
        let (solid, post) = (module(include_str!("draw.wgsl")), module(include_str!("post.wgsl")));
        let mix = |src_factor, dst_factor| BlendComponent {
            src_factor,
            dst_factor,
            operation: BlendOperation::Add,
        };
        let both = |by| Some(BlendState { color: by, alpha: by });
        let onto = |format, blend| {
            [Some(ColorTargetState {
                format,
                blend,
                write_mask: ColorWrites::ALL,
            })]
        };
        let attributes = vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x2, 3 => Float32x2];
        let dyes = vertex_attr_array![4 => Float32x4];
        let points = [(40, &attributes[..]), (16, &dyes[..])].map(|(array_stride, attributes)| {
            Some(VertexBufferLayout {
                array_stride,
                step_mode: VertexStepMode::Vertex,
                attributes,
            })
        });
        let faces = |kind: usize| {
            (
                if kind & 1 == 0 { FrontFace::Ccw } else { FrontFace::Cw },
                (kind & 2 == 0).then_some(Face::Back),
            )
        };
        let nearer = CompareFunction::GreaterEqual;
        let pipes = (0..12)
            .map(|kind| {
                let (mode, groups) = (kind >> 2, [Some(&around), Some(&skin), Some(&placed), Some(&glass)]);
                let paint = onto(
                    DEEP,
                    (mode == 1)
                        .then_some(mix(BlendFactor::One, BlendFactor::OneMinusSrcAlpha))
                        .and_then(both),
                );
                pipe(
                    &device,
                    &solid,
                    &groups[..3 + mode / 2],
                    ("point", &points),
                    Some((["paint", "paint", "glass"][mode], &paint)),
                    faces(kind),
                    Some((mode != 1, nearer)),
                    4,
                )
            })
            .collect();
        let shell = [Some(&around), None, Some(&placed)];
        let hollow = (0..2)
            .map(|kind| {
                let faces = (faces(kind).0, Some(Face::Front));
                pipe(
                    &device,
                    &solid,
                    &shell,
                    ("point", &points),
                    None,
                    faces,
                    Some((true, CompareFunction::Greater)),
                    1,
                )
            })
            .collect();
        let [veils, cores] = [4, 1].map(|samples| {
            let groups = [Some(&around), Some(&skin), Some(&placed)];
            let veil = |kind| {
                pipe(
                    &device,
                    &solid,
                    &groups,
                    ("point", &points),
                    Some(("veil", &[])),
                    faces(kind),
                    Some((true, nearer)),
                    samples,
                )
            };
            (0..4).map(veil).collect()
        });
        let screen = |groups: &[Option<&BindGroupLayout>], paint: (&str, &[Option<ColorTargetState>]), depth| {
            pipe(
                &device,
                &post,
                groups,
                ("corner", &[]),
                Some(paint),
                (FrontFace::Ccw, None),
                depth,
                1,
            )
        };
        let add = screen(
            &[Some(&loaded)],
            ("copy", &onto(DEEP, both(mix(BlendFactor::Constant, BlendFactor::OneMinusConstant)))),
            None,
        );
        let small = screen(&[Some(&loaded)], ("shrink", &onto(DEEP, None)), None);
        let last = screen(&[Some(&loaded)], ("straight", &onto(SEEN, None)), None);
        let near = screen(&[None, Some(&sampled)], ("near", &[]), Some((true, CompareFunction::Greater)));
        let tally = onto(TextureFormat::R16Uint, None);
        let gauge = screen(&[None, Some(&sampled), Some(&single)], ("deep", &tally), None);
        let shadow = screen(&[Some(&thrown)], ("shadow", &tally), None);

        let buffer = |contents: &[u8], usage| {
            device.create_buffer_init(&BufferInitDescriptor {
                label: None,
                contents,
                usage,
            })
        };
        let lamps = device.create_buffer(&BufferDescriptor {
            label: None,
            size: 1168,
            usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let clamp = look::sampler(&device, AddressMode::ClampToEdge, AddressMode::ClampToEdge, false);
        let dome = look::upload(&device, &queue, (WIDE as u32, WIDE as u32 / 2), DEEP, light.levels, &light.mips);
        let wrapped = look::sampler(&device, AddressMode::Repeat, AddressMode::ClampToEdge, false);
        let widest = shades.iter().flatten().map(|s| s.wide).max().unwrap_or(1);
        let layers = |wide: u32, count: usize| {
            let mut all = texture(
                (wide, wide),
                FAR,
                1,
                1,
                TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
            );
            all.size.depth_or_array_layers = count.max(1) as u32;
            device.create_texture(&all)
        };
        let (maps, none) = (layers(widest, shades.iter().flatten().count()), layers(1, 1));
        let piled = |maps: &Texture| {
            maps.create_view(&TextureViewDescriptor {
                dimension: Some(TextureViewDimension::D2Array),
                ..Default::default()
            })
        };
        let nearer = device.create_sampler(&SamplerDescriptor {
            mag_filter: FilterMode::Linear,
            min_filter: FilterMode::Linear,
            compare: Some(CompareFunction::GreaterEqual),
            ..Default::default()
        });
        let sky = |lens: &Mat, wide: u32, maps: &Texture| {
            let blur = [WIDE as f32 / PI, (light.levels - 1) as f32, 0., (wide as f32).log2()];
            let shot = buffer(
                &bytes(&[&lens[..], light.waves.as_flattened(), &blur].concat()),
                BufferUsages::UNIFORM,
            );
            let pile = piled(maps);
            let all = vec![
                whole(&shot, 224),
                BindingResource::TextureView(&dome),
                BindingResource::Sampler(&wrapped),
                whole(&lamps, 1168),
                BindingResource::TextureView(&pile),
                BindingResource::Sampler(&nearer),
            ];
            group(&device, &around, all)
        };
        let skins = look::skins(&device, &queue, scene, &skin)?;

        let piece = |p: &scene::Part| Piece {
            points: buffer(&bytes(&p.points), BufferUsages::VERTEX),
            tints: (p.tints.len() * 10 == p.points.len() * 4).then(|| buffer(&bytes(&p.tints), BufferUsages::VERTEX)),
            index: buffer(
                &p.index.iter().flat_map(|i| i.to_le_bytes()).collect::<Vec<_>>(),
                BufferUsages::INDEX,
            ),
            count: p.index.len() as u32,
            skin: p.material.unwrap_or(skins.len() - 1),
            kind: p.material.map_or(0, |i| scene.looks[i].kind),
        };
        let pieces: Vec<Vec<Piece>> = scene.meshes.iter().map(|m| m.iter().map(piece).collect()).collect();
        let most = scene.meshes.iter().flatten().map(|p| p.points.len() / 10).max().unwrap_or(0);
        let white = buffer(&bytes(&vec![1.; most.max(1) * 4]), BufferUsages::VERTEX);
        let (mut soft, mut count) = (HashMap::new(), 0);
        for placed in scene.pose(0.) {
            for (i, part) in scene.meshes[placed.mesh].iter().enumerate() {
                count += 1;
                if let Some(points) = scene::shape(part, &placed) {
                    soft.insert(
                        (placed.node, i),
                        buffer(&bytes(&points), BufferUsages::VERTEX | BufferUsages::COPY_DST),
                    );
                }
            }
        }
        let places = device.create_buffer(&BufferDescriptor {
            label: None,
            size: (count.max(1) * (1 + shades.len()) * STEP) as u64,
            usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let place = group(&device, &placed, vec![whole(&places, 144)]);

        let glassy = pieces.iter().flatten().any(|p| p.kind >> 2 == 2);
        let (aimed, held) = (
            TextureUsages::RENDER_ATTACHMENT,
            TextureUsages::RENDER_ATTACHMENT | TextureUsages::TEXTURE_BINDING,
        );
        let make = |on, format, levels, samples, usage| {
            device.create_texture(&texture(if on { size } else { (1, 1) }, format, levels, samples, usage))
        };
        let sheet = |on, format, samples, usage| make(on, format, 1, samples, usage).create_view(&Default::default());
        let seen = |view: &TextureView| {
            group(
                &device,
                &loaded,
                vec![BindingResource::TextureView(view), BindingResource::Sampler(&clamp)],
            )
        };
        let (many, depth) = (sheet(true, DEEP, 4, aimed), sheet(true, FAR, 4, held));
        let (flat, sum) = (sheet(true, DEEP, 1, held), sheet(blurred, DEEP, 1, held));
        let levels = if glassy { size.0.max(size.1).ilog2() + 1 } else { 1 };
        let pane = make(glassy, DEEP, levels, 1, held);
        let back = (0..levels)
            .map(|level| {
                let view = pane.create_view(&TextureViewDescriptor {
                    base_mip_level: level,
                    mip_level_count: Some(1),
                    ..Default::default()
                });
                let from = seen(&view);
                (view, from)
            })
            .collect();
        let behind = sheet(glassy, FAR, 1, held);
        let window = glassy.then(|| {
            let all = [
                BindingResource::TextureView(&pane.create_view(&Default::default())),
                BindingResource::Sampler(&clamp),
                BindingResource::TextureView(&behind),
            ];
            group(&device, &glass, all.to_vec())
        });
        let (nearest, middle) = (sheet(gauged, FAR, 1, held), sheet(gauged, FAR, 1, held));
        let lens = buffer(&bytes(&[zoom, 0., 0., 0.]), BufferUsages::UNIFORM);
        let depths = group(&device, &sampled, vec![BindingResource::TextureView(&depth), whole(&lens, 16)]);
        let closest = group(
            &device,
            &single,
            vec![BindingResource::TextureView(&nearest), BindingResource::TextureView(&middle)],
        );
        let (drawn, summed) = (seen(&flat), seen(&sum));
        let film = |on: bool, format, wide: usize, size: (u32, u32)| Film {
            sheet: device.create_texture(&texture(
                if on { size } else { (1, 1) },
                format,
                1,
                1,
                aimed | TextureUsages::COPY_SRC,
            )),
            wide,
            size,
            read: device.create_buffer(&BufferDescriptor {
                label: None,
                size: if on {
                    (size.0 as usize * wide).next_multiple_of(STEP) * size.1 as usize
                } else {
                    STEP
                } as u64,
                usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
                mapped_at_creation: false,
            }),
        };
        let mut films = vec![film(true, SEEN, 4, size), film(gauged, TextureFormat::R16Uint, 2, size)];
        let mut casts = Vec::new();
        for (lamp, shade) in shades.iter().enumerate().filter_map(|(lamp, shade)| Some((lamp, shade.as_ref()?))) {
            let depth = maps.create_view(&TextureViewDescriptor {
                dimension: Some(TextureViewDimension::D2),
                base_array_layer: casts.len() as u32,
                array_layer_count: Some(1),
                ..Default::default()
            });
            let lens = buffer(&bytes(&[shade.zoom, 0., 0., 0.]), BufferUsages::UNIFORM);
            let from = group(&device, &thrown, vec![BindingResource::TextureView(&depth), whole(&lens, 16)]);
            films.push(film(true, TextureFormat::R16Uint, 2, (shade.wide, shade.wide)));
            casts.push(Cast {
                lamp,
                sky: sky(&shade.lens, shade.wide, &none),
                depth,
                from,
                wide: shade.wide,
                lens: shade.lens,
                texel: shade.texel,
                own: shade.own,
            });
        }
        let sky = sky(&mat::lens(zoom, size), size.0, &maps);
        Ok(Draw {
            device,
            queue,
            blurred,
            gauged,
            pipes,
            hollow,
            veils,
            cores,
            add,
            small,
            last,
            near,
            gauge,
            shadow,
            lamps,
            casts,
            widest,
            sky,
            skins,
            pieces,
            white,
            soft,
            places,
            place,
            many,
            depth,
            flat,
            sum,
            back,
            behind,
            window,
            nearest,
            middle,
            depths,
            closest,
            drawn,
            summed,
            films,
        })
    }

    fn each(
        &self,
        pass: &mut RenderPass,
        list: &[Item],
        range: Range<usize>,
        pipes: &[RenderPipeline],
        bits: usize,
        sky: &BindGroup,
        base: usize,
    ) {
        pass.set_bind_group(0, sky, &[]);
        for (i, (piece, points, model, _)) in list.iter().enumerate().skip(range.start).take(range.len()) {
            pass.set_pipeline(&pipes[piece.kind & bits | (mat::det(model) < 0.) as usize]);
            pass.set_bind_group(1, &self.skins[piece.skin], &[]);
            pass.set_bind_group(2, &self.place, &[((base + i) * STEP) as u32]);
            pass.set_vertex_buffer(0, points.slice(..));
            pass.set_vertex_buffer(1, piece.tints.as_ref().unwrap_or(&self.white).slice(..));
            pass.set_index_buffer(piece.index.slice(..), IndexFormat::Uint32);
            pass.draw_indexed(0..piece.count, 0, 0..1);
        }
    }

    fn paint(&self, encoder: &mut CommandEncoder, list: &[Item], range: Range<usize>, onto: &TextureView) {
        let last = range.end == list.len();
        let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
            color_attachments: &[target(&self.many, Some(onto), range.start == 0, !last)],
            depth_stencil_attachment: depths(&self.depth, range.start == 0),
            ..Default::default()
        });
        if let Some(window) = self.window.as_ref().filter(|_| last) {
            pass.set_bind_group(3, window, &[]);
        }
        self.each(&mut pass, list, range, &self.pipes, 14, &self.sky, 0);
    }

    fn fill(&self, encoder: &mut CommandEncoder, onto: &TextureView, fresh: bool, pipe: &RenderPipeline, from: &BindGroup) {
        let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
            color_attachments: &[target(onto, None, fresh, true)],
            ..Default::default()
        });
        pass.set_pipeline(pipe);
        pass.set_bind_group(0, from, &[]);
        pass.draw(0..3, 0..1);
    }

    fn shot(&self, scene: &Scene, cam: &Mat, t: f32, turn: usize, last: bool, lamps: &[Lamp]) {
        let (first, share) = (turn == 0, 1. / (turn + 1) as f64);
        let (mut list, mut worlds): (Vec<Item>, Vec<Mat>) = (Vec::new(), Vec::new());
        let mut glows = vec![lamps.len() as f32, 0., 0., 0.];
        for (i, lamp) in lamps.iter().enumerate() {
            let to = mat::mul(cam, &mat::back(&lamp.seen));
            let cast = self.casts.iter().enumerate().find(|(_, c)| c.lamp == i && c.own);
            let long = (to[8] * to[8] + to[9] * to[9] + to[10] * to[10]).sqrt();
            glows.extend([
                to[12],
                to[13],
                to[14],
                lamp.kind,
                to[8] / long,
                to[9] / long,
                to[10] / long,
                lamp.away,
            ]);
            glows.extend(lamp.glow);
            let layer = cast.map_or(0., |(layer, _)| layer as f32 + 1.);
            glows.extend([0., lamp.cone.cos(), lamp.soft.cos().max(lamp.cone.cos() + 1e-4), 0., layer]);
            let (texel, part) = cast.map_or((0., 0.), |(_, c)| (c.texel, c.wide as f32 / self.widest as f32));
            glows.extend([texel, part, 1. / self.widest as f32, 0.]);
            glows.extend(cast.map_or(mat::SAME, |(_, c)| mat::mul(&c.lens, &mat::mul(&lamp.seen, &mat::back(cam)))));
        }
        self.queue.write_buffer(&self.lamps, 0, &bytes(&glows));
        for placed in scene.pose(t) {
            for (i, (piece, part)) in self.pieces[placed.mesh].iter().zip(&scene.meshes[placed.mesh]).enumerate() {
                let (points, model, corners) = match (self.soft.get(&(placed.node, i)), scene::shape(part, &placed)) {
                    (Some(points), Some(shaped)) => {
                        self.queue.write_buffer(points, 0, &bytes(&shaped));
                        worlds.push(mat::SAME);
                        (points, *cam, scene::corners(&shaped))
                    }
                    _ => {
                        worlds.push(placed.world);
                        (&piece.points, mat::mul(cam, &placed.world), part.corners)
                    }
                };
                let deep = corners.map(|c| mat::point(&model, c)[2]);
                let (lo, hi) = deep.iter().fold((f32::MAX, f32::MIN), |(lo, hi), &d| (lo.min(d), hi.max(d)));
                list.push((piece, points, model, lo + hi));
            }
        }
        let mut thrown: Vec<Vec<Item>> = Vec::new();
        for cast in &self.casts {
            let solid = list.iter().zip(&worlds).filter(|(item, _)| item.0.kind < 4);
            thrown.push(
                solid
                    .map(|(item, world)| (item.0, item.1, mat::mul(&lamps[cast.lamp].seen, world), 0.))
                    .collect(),
            );
        }
        list.sort_by(|a, b| order(a).cmp(&order(b)).then(b.3.total_cmp(&a.3)));
        let mut spots = vec![0; (list.len() + thrown.iter().map(Vec::len).sum::<usize>()) * STEP];
        for (spot, (_, _, model, _)) in spots.chunks_exact_mut(STEP).zip(list.iter().chain(thrown.iter().flatten())) {
            let stage = [mat::size(model), mat::size(cam), 0., 0.];
            spot[..144].copy_from_slice(&bytes(&[&model[..], &mat::normal(model), &stage].concat()));
        }
        self.queue.write_buffer(&self.places, 0, &spots);

        let [solid, clear] = [1, 2].map(|rank| list.partition_point(|item| order(item) < rank));
        let mut encoder = self.device.create_command_encoder(&Default::default());
        let mut base = list.len();
        for (cast, items) in self.casts.iter().zip(&thrown) {
            let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
                depth_stencil_attachment: depths(&cast.depth, true),
                ..Default::default()
            });
            pass.set_viewport(0., 0., cast.wide as f32, cast.wide as f32, 0., 1.);
            self.each(&mut pass, items, 0..items.len(), &self.cores, 2, &cast.sky, base);
            base += items.len();
        }
        if self.window.is_some() {
            let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
                depth_stencil_attachment: depths(&self.behind, true),
                ..Default::default()
            });
            self.each(&mut pass, &list, solid..clear, &self.hollow, 0, &self.sky, 0);
            drop(pass);
            self.paint(&mut encoder, &list, 0..solid, &self.back[0].0);
            for level in self.back.windows(2) {
                self.fill(&mut encoder, &level[1].0, true, &self.small, &level[0].1);
            }
            self.paint(&mut encoder, &list, solid..list.len(), &self.flat);
        } else {
            self.paint(&mut encoder, &list, 0..list.len(), &self.flat);
        }
        if self.gauged {
            let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
                depth_stencil_attachment: depths(&self.depth, false),
                ..Default::default()
            });
            self.each(&mut pass, &list, clear..list.len(), &self.veils, 2, &self.sky, 0);
            drop(pass);
            if last {
                let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
                    depth_stencil_attachment: depths(&self.middle, true),
                    ..Default::default()
                });
                self.each(&mut pass, &list, 0..list.len(), &self.cores, 2, &self.sky, 0);
            }
            let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
                depth_stencil_attachment: depths(&self.nearest, first),
                ..Default::default()
            });
            pass.set_pipeline(&self.near);
            pass.set_bind_group(1, &self.depths, &[]);
            pass.draw(0..3, 0..1);
        }
        if self.blurred {
            let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
                color_attachments: &[target(&self.sum, None, first, true)],
                ..Default::default()
            });
            pass.set_blend_constant(Color {
                r: share,
                g: share,
                b: share,
                a: share,
            });
            pass.set_pipeline(&self.add);
            pass.set_bind_group(0, &self.drawn, &[]);
            pass.draw(0..3, 0..1);
        }
        self.queue.submit([encoder.finish()]);
    }

    pub fn frame(&self, scene: &Scene, shots: &[(Mat, f32)], lamps: &[Lamp]) -> Result<Vec<Vec<u8>>> {
        for (i, (cam, t)) in shots.iter().enumerate() {
            self.shot(scene, cam, *t, i, i + 1 == shots.len(), lamps);
            self.device.poll(PollType::wait_indefinitely())?;
        }
        let mut encoder = self.device.create_command_encoder(&Default::default());
        let shown: Vec<_> = self.films.iter().map(|f| f.sheet.create_view(&Default::default())).collect();
        let from = if self.blurred { &self.summed } else { &self.drawn };
        self.fill(&mut encoder, &shown[0], true, &self.last, from);
        if self.gauged {
            let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
                color_attachments: &[target(&shown[1], None, true, true)],
                ..Default::default()
            });
            pass.set_pipeline(&self.gauge);
            pass.set_bind_group(1, &self.depths, &[]);
            pass.set_bind_group(2, &self.closest, &[]);
            pass.draw(0..3, 0..1);
        }
        for (cast, onto) in self.casts.iter().zip(&shown[2..]) {
            self.fill(&mut encoder, onto, true, &self.shadow, &cast.from);
        }
        let films = self.films.iter().enumerate().filter(|(i, _)| *i != 1 || self.gauged).map(|f| f.1);
        let row = |film: &Film| (film.size.0 as usize * film.wide).next_multiple_of(STEP);
        for film in films.clone() {
            encoder.copy_texture_to_buffer(
                film.sheet.as_image_copy(),
                TexelCopyBufferInfo {
                    buffer: &film.read,
                    layout: TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(row(film) as u32),
                        rows_per_image: None,
                    },
                },
                Extent3d {
                    width: film.size.0,
                    height: film.size.1,
                    depth_or_array_layers: 1,
                },
            );
        }
        self.queue.submit([encoder.finish()]);
        for film in films.clone() {
            film.read.map_async(MapMode::Read, .., |_| {});
        }
        self.device.poll(PollType::wait_indefinitely())?;
        films
            .map(|film| {
                let px = film
                    .read
                    .get_mapped_range(..)?
                    .chunks_exact(row(film))
                    .take(film.size.1 as usize)
                    .flat_map(|r| &r[..film.size.0 as usize * film.wide])
                    .copied()
                    .collect();
                film.read.unmap();
                Ok(px)
            })
            .collect()
    }
}
