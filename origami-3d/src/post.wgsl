@group(0) @binding(0) var drawn: texture_2d<f32>;
@group(0) @binding(1) var drawn_s: sampler;
@group(1) @binding(0) var depths: texture_depth_multisampled_2d;
@group(1) @binding(1) var<uniform> zoom: vec4f;
@group(2) @binding(0) var nearest: texture_depth_2d;
@group(2) @binding(1) var middle: texture_depth_2d;

@vertex
fn corner(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
    return vec4f(f32(i & 1) * 4 - 1, f32(i >> 1) * 4 - 1, 0, 1);
}

@fragment
fn copy(@builtin(position) at: vec4f) -> @location(0) vec4f {
    return textureLoad(drawn, vec2i(at.xy), 0);
}

@fragment
fn shrink(@builtin(position) at: vec4f) -> @location(0) vec4f {
    return textureSampleLevel(drawn, drawn_s, at.xy / vec2f(max(textureDimensions(drawn) / 2, vec2u(1))), 0);
}

@fragment
fn straight(@builtin(position) at: vec4f) -> @location(0) vec4f {
    let px = textureLoad(drawn, vec2i(at.xy), 0);
    return vec4f(px.rgb / max(px.a, 0.0001), px.a);
}

fn gauge(d: f32) -> f32 {
    return zoom.x * d / (zoom.x * d + 1);
}

fn close(at: vec2i) -> f32 {
    return gauge(max(max(textureLoad(depths, at, 0), textureLoad(depths, at, 1)), max(textureLoad(depths, at, 2), textureLoad(depths, at, 3))));
}

@fragment
fn near(@builtin(position) at: vec4f) -> @builtin(frag_depth) f32 {
    return close(vec2i(at.xy));
}

@fragment
fn deep(@builtin(position) at: vec4f) -> @location(0) u32 {
    let px = vec2i(at.xy);
    let here = gauge(textureLoad(middle, px, 0));
    let edge = select(here, close(px), here == 0);
    let v = select(edge, textureLoad(nearest, px, 0), edge == 0);
    return select(0u, u32(clamp(round(v * 65535), 1, 65535)), v > 0);
}

@group(0) @binding(0) var thrown: texture_depth_2d;
@group(0) @binding(1) var<uniform> lamp: vec4f;

@fragment
fn shadow(@builtin(position) at: vec4f) -> @location(0) u32 {
    let d = textureLoad(thrown, vec2i(at.xy), 0);
    let v = select(1 - d, lamp.x * d / (lamp.x * d + 1), lamp.x > 0);
    return select(0u, u32(clamp(round(v * 65535), 1, 65535)), d > 0);
}
