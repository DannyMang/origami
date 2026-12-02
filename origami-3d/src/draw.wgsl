struct Shot {
    lens: mat4x4f,
    waves: array<vec4f, 9>,
    blur: vec4f,
}

struct Lamp {
    at: vec4f,
    aim: vec4f,
    glow: vec4f,
    edge: vec4f,
    map: vec4f,
    beam: mat4x4f,
}

struct Lamps {
    count: vec4f,
    all: array<Lamp, 8>,
}

struct Skin {
    base: vec4f,
    glow: vec4f,
    feel: vec4f,
    solid: vec4f,
    pane: vec4f,
    dye: vec4f,
    pearl: vec4f,
    warp: array<vec4f, 18>,
}

struct Place {
    model: mat4x4f,
    normal: mat4x4f,
    stage: vec4f,
}

struct Point {
    @builtin(position) clip: vec4f,
    @location(0) @interpolate(perspective, centroid) spot: vec3f,
    @location(1) @interpolate(perspective, centroid) face: vec3f,
    @location(2) @interpolate(perspective, centroid) map: vec2f,
    @location(3) @interpolate(perspective, centroid) more: vec2f,
    @location(4) @interpolate(perspective, centroid) tint: vec4f,
}

struct Lit {
    base: vec4f,
    n: vec3f,
    eye: vec3f,
    matte: vec3f,
    shine: vec3f,
    gloss: vec3f,
    glow: vec3f,
    shade: f32,
    rough: f32,
    dull: f32,
}

@group(0) @binding(0) var<uniform> shot: Shot;
@group(0) @binding(1) var sky: texture_2d<f32>;
@group(0) @binding(2) var sky_s: sampler;
@group(0) @binding(3) var<uniform> lamps: Lamps;
@group(0) @binding(4) var shades: texture_depth_2d_array;
@group(0) @binding(5) var shades_s: sampler_comparison;
@group(1) @binding(0) var<uniform> skin: Skin;
@group(1) @binding(1) var base_t: texture_2d<f32>;
@group(1) @binding(2) var feel_t: texture_2d<f32>;
@group(1) @binding(3) var bump_t: texture_2d<f32>;
@group(1) @binding(4) var shade_t: texture_2d<f32>;
@group(1) @binding(5) var glow_t: texture_2d<f32>;
@group(1) @binding(6) var clear_t: texture_2d<f32>;
@group(1) @binding(7) var thick_t: texture_2d<f32>;
@group(1) @binding(8) var pearl_t: texture_2d<f32>;
@group(1) @binding(9) var thin_t: texture_2d<f32>;
@group(1) @binding(10) var base_s: sampler;
@group(1) @binding(11) var feel_s: sampler;
@group(1) @binding(12) var bump_s: sampler;
@group(1) @binding(13) var shade_s: sampler;
@group(1) @binding(14) var glow_s: sampler;
@group(1) @binding(15) var clear_s: sampler;
@group(1) @binding(16) var thick_s: sampler;
@group(1) @binding(17) var pearl_s: sampler;
@group(1) @binding(18) var thin_s: sampler;
@group(2) @binding(0) var<uniform> place: Place;
@group(3) @binding(0) var back: texture_2d<f32>;
@group(3) @binding(1) var back_s: sampler;
@group(3) @binding(2) var behind: texture_depth_2d;

@vertex
fn point(
    @location(0) spot: vec3f,
    @location(1) face: vec3f,
    @location(2) map: vec2f,
    @location(3) more: vec2f,
    @location(4) tint: vec4f,
) -> Point {
    let seen = place.model * vec4f(spot, 1);
    return Point(shot.lens * seen, seen.xyz, (place.normal * vec4f(face, 0)).xyz, map, more, tint);
}

fn around(d: vec3f, level: f32) -> vec3f {
    let at = vec2f(atan2(d.x, d.z) / 6.2831853 + 0.5, acos(clamp(-d.y, -1, 1)) / 3.1415927);
    return textureSampleLevel(sky, sky_s, at, level).rgb;
}

fn spread(n: vec3f) -> vec3f {
    let w = shot.waves;
    return (0.429043 * w[8] * (n.x * n.x - n.y * n.y) + 0.743125 * w[6] * n.z * n.z + 0.886227 * w[0] - 0.247708 * w[6]
        + 0.858086 * (w[4] * n.x * n.y + w[7] * n.x * n.z + w[5] * n.y * n.z)
        + 1.023328 * (w[3] * n.x + w[1] * n.y + w[2] * n.z)).rgb / 3.1415927;
}

fn warp(in: Point, i: i32) -> vec2f {
    let by = skin.warp[i * 2];
    let map = select(in.map, in.more, skin.warp[i * 2 + 1].z == 1);
    return vec2f(by.x * map.x + by.z * map.y, by.y * map.x + by.w * map.y) + skin.warp[i * 2 + 1].xy;
}

fn tone(gap: f32, shift: vec3f) -> vec3f {
    let phase = 6.2831853 * gap * 1e-9;
    let val = vec3f(5.4856e-13, 4.4201e-13, 5.2481e-13);
    let pos = vec3f(1.6810e+06, 1.7953e+06, 2.2084e+06);
    let wide = vec3f(4.3278e+09, 9.3046e+09, 6.6121e+09);
    var xyz = val * sqrt(6.2831853 * wide) * cos(pos * phase + shift) * exp(-phase * phase * wide);
    xyz.x += 9.7470e-14 * sqrt(6.2831853 * 4.5282e+09) * cos(2.2399e+06 * phase + shift.x) * exp(-4.5282e+09 * phase * phase);
    return mat3x3f(3.2404542, -0.9692660, 0.0556434, -1.5371385, 1.8760108, -0.2040259, -0.4985314, 0.0415560, 1.0572252)
        * (xyz / 1.0685e-7);
}

fn film(ior: f32, facing: f32, thick: f32, under: vec3f) -> vec3f {
    let coat = mix(1, ior, smoothstep(0, 0.03, thick));
    let slant = 1 - (1 - facing * facing) / (coat * coat);
    if slant < 0 {
        return vec3f(1);
    }
    let inner = sqrt(slant);
    let r0 = (coat - 1) * (coat - 1) / ((coat + 1) * (coat + 1));
    let r12 = r0 + (1 - r0) * pow(1 - facing, 5);
    let t121 = 1 - r12;
    let root = sqrt(clamp(under, vec3f(0), vec3f(0.9999)));
    let base = (1 + root) / (1 - root);
    let r1 = (base - coat) * (base - coat) / ((base + coat) * (base + coat));
    let r23 = r1 + (1 - r1) * pow(1 - inner, 5);
    let phi = select(3.1415927, 0., coat < 1) + select(vec3f(0), vec3f(3.1415927), base < vec3f(coat));
    let gap = 2 * coat * thick * inner;
    let r123 = clamp(r12 * r23, vec3f(1e-5), vec3f(0.9999));
    let rs = t121 * t121 * r23 / (1 - r123);
    var all = r12 + rs;
    var cm = rs - t121;
    for (var m = 1; m <= 2; m++) {
        cm *= sqrt(r123);
        all += cm * 2 * tone(f32(m) * gap, f32(m) * phi);
    }
    return max(all, vec3f(0));
}

fn open(i: i32, spot: vec3f, slope: f32) -> f32 {
    let lamp = lamps.all[i];
    let to = lamp.beam * vec4f(spot, 1);
    let at = to.xyz / to.w;
    if lamp.edge.w == 0 || to.w <= 0 || at.z <= 0 || max(abs(at.x), abs(at.y)) >= 1 {
        return 1;
    }
    let uv = (at.xy * vec2f(0.5, -0.5) + 0.5) * lamp.map.y;
    let near = at.z + lamp.map.x * (1.5 + 2 * slope) * select(1., at.z, lamp.at.w == 1);
    var lit = 0.;
    for (var k = 0; k < 9; k++) {
        let by = vec2f(f32(k % 3 - 1), f32(k / 3 - 1)) * lamp.map.z;
        lit += textureSampleCompareLevel(shades, shades_s, uv + by, i32(lamp.edge.w) - 1, near);
    }
    return lit / 9;
}

fn surface(in: Point, front: bool) -> Lit {
    let base = skin.base * in.tint * textureSample(base_t, base_s, warp(in, 0));
    let feel = textureSample(feel_t, feel_s, warp(in, 1));
    let ridge = warp(in, 2);
    let bump = textureSample(bump_t, bump_s, ridge).xyz * 2 - 1;
    let shade = 1 + skin.feel.w * (textureSample(shade_t, shade_s, warp(in, 3)).r - 1);
    let glow = skin.glow.rgb * textureSample(glow_t, glow_s, warp(in, 4)).rgb;
    let pearl = skin.pearl.x * textureSample(pearl_t, pearl_s, warp(in, 7)).r;
    let thin = mix(skin.pearl.z, skin.pearl.w, textureSample(thin_t, thin_s, warp(in, 8)).g);
    if base.a < skin.glow.w {
        discard;
    }
    var n = normalize(in.face) * select(-1., 1., front);
    let across = dpdx(in.spot);
    let down = dpdy(in.spot);
    let u = cross(down, n);
    let v = cross(n, across);
    let side = sign(dot(across, u));
    let tangent = (u * dpdx(ridge).x + v * dpdy(ridge).x) * side;
    let cotangent = (u * dpdx(ridge).y + v * dpdy(ridge).y) * side;
    let longest = max(dot(tangent, tangent), dot(cotangent, cotangent));
    if skin.feel.z != 0 && longest > 0 {
        n = normalize((tangent * bump.x - cotangent * bump.y) * skin.feel.z * inverseSqrt(longest) + n * bump.z);
    }
    let eye = normalize(in.spot);
    let metal = skin.feel.x * feel.b;
    let rough = skin.feel.y * feel.g;
    let coarse = clamp(rough, 0.03, 1);
    let shine = mix(vec3f(skin.solid.z), base.rgb, metal);
    let facing = max(dot(n, -eye), 0);
    let r = coarse * vec4f(-1, -0.0275, -0.572, 0.022) + vec4f(1, 0.0425, 1.04, -0.04);
    let fit = vec2f(-1.04, 1.04) * (min(r.x * r.x, exp2(-9.28 * facing)) * r.x + r.y) + r.zw;
    let mirror = around(reflect(eye, n), clamp(log2(coarse * coarse * shot.blur.x), 0, shot.blur.y));
    var bounce = shine;
    if pearl > 0 && thin > 0 {
        bounce = mix(shine, film(skin.pearl.y, facing, thin, shine), pearl);
    }
    let gloss = bounce * fit.x + fit.y;
    var beam = vec3f(0);
    var glint = vec3f(0);
    for (var i = 0; i < i32(lamps.count.x); i++) {
        let lamp = lamps.all[i];
        var to = -lamp.aim.xyz;
        var reach = 1.;
        if lamp.at.w > 0 {
            let off = lamp.at.xyz - in.spot;
            to = normalize(off);
            reach = lamp.aim.w * lamp.aim.w / dot(off, off);
            if lamp.at.w == 1 {
                reach *= smoothstep(lamp.edge.x, lamp.edge.y, dot(-to, lamp.aim.xyz));
            }
        }
        let tilt = max(dot(n, to), 0);
        let slope = min(sqrt(1 - tilt * tilt) / max(tilt, 0.1), 10);
        let lit = lamp.glow.rgb * reach * tilt * open(i, in.spot, slope);
        let half = normalize(to - eye);
        let grain = coarse * coarse * coarse * coarse;
        let lobe = max(dot(n, half), 0);
        let peak = lobe * lobe * (grain - 1) + 1;
        let k = coarse * coarse / 2;
        let seen = (max(dot(n, to), 0) * (1 - k) + k) * (facing * (1 - k) + k) * 4;
        let edge = shine + (1 - shine) * pow(1 - max(dot(to, half), 0), 5);
        beam += lit;
        glint += lit * edge * grain / (3.1415927 * peak * peak * seen);
    }
    let matte = base.rgb * (1 - metal) * (spread(n) + beam / 3.1415927);
    return Lit(base, n, eye, matte, mirror * gloss + glint, gloss, glow, shade, rough, 1 - metal);
}

fn lit(s: Lit, matte: vec3f) -> vec3f {
    return min(mix((matte + s.shine) * s.shade + s.glow, s.base.rgb, skin.solid.w), vec3f(1));
}

@fragment
fn paint(in: Point, @builtin(front_facing) front: bool) -> @location(0) vec4f {
    let s = surface(in, front);
    let cover = max(s.base.a, skin.solid.x);
    return vec4f(lit(s, s.matte) * cover, cover);
}

@fragment
fn glass(in: Point, @builtin(front_facing) front: bool) -> @location(0) vec4f {
    let clear = skin.solid.y * textureSample(clear_t, clear_s, warp(in, 5)).r;
    let told = skin.pane.x * textureSample(thick_t, thick_s, warp(in, 6)).g * place.stage.x;
    let s = surface(in, front);
    let bend = refract(s.eye, s.n, 1 / skin.pane.y);
    let far = textureLoad(behind, vec2i(in.clip.xy), 0);
    let found = max(1 / max(far, 1e-9) - in.spot.z, 0) / s.eye.z * max(dot(s.eye, s.n) / min(dot(bend, s.n), -1e-3), 0);
    let reach = select(found, told, told > 0);
    let out = shot.lens * vec4f(in.spot + bend * reach, 1);
    let soft = shot.blur.w * max(s.rough - 0.05, 0) * clamp(skin.pane.y * 2 - 2, 0, 1);
    let seen = textureSampleLevel(back, back_s, out.xy / out.w * vec2f(0.5, -0.5) + 0.5, soft);
    let fade = pow(skin.dye.rgb, vec3f(reach / place.stage.y * skin.pane.z));
    let through = s.base.rgb * (1 - s.gloss) * fade * clear * s.dull;
    let rgb = min(lit(s, s.matte * (1 - clear)) + through * seen.rgb, vec3f(1));
    let cover = max(1 - (through.r + through.g + through.b) / 3 * (1 - seen.a), max(rgb.r, max(rgb.g, rgb.b)));
    return vec4f(rgb, cover);
}

@fragment
fn veil(in: Point) {
    let cover = skin.base.a * in.tint.a * textureSample(base_t, base_s, warp(in, 0)).a;
    if cover < skin.glow.w || max(cover, skin.solid.x) <= 0 {
        discard;
    }
}
