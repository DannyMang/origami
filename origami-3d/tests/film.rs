use serde_json::{Value, json};
use std::{
    env, fs,
    io::Read,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::Duration,
};

const FLIP: [f32; 12] = [320., 0., 0., 0., 0., -320., 0., 0., 0., 0., 320., 320.];

fn ffmpeg() -> String {
    let brew = "/opt/homebrew/bin/ffmpeg";
    if Path::new(brew).is_file() { brew } else { "ffmpeg" }.into()
}

fn scratch(name: &str) -> PathBuf {
    let dir = env::temp_dir().join(format!("origami-3d-{name}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn model(material: Value) -> (Value, Vec<u8>) {
    let spots = [0., 0., 0., 0.5, 0., 0., 0.5, 0.5, 0., 0., 0.5, 0.];
    let moves = [0., 1., 0., 0., 0., -0.5, 0., 0.];
    let maps = [0., 1., 1., 1., 1., 0., 0., 0.];
    let mut bin: Vec<u8> = spots.iter().flat_map(|f: &f32| f.to_le_bytes()).collect();
    bin.extend([0u16, 2, 1, 0, 3, 2].iter().flat_map(|i| i.to_le_bytes()));
    bin.extend(moves.iter().chain(&maps).flat_map(|f: &f32| f.to_le_bytes()));
    let text = json!({
        "asset": { "version": "2.0" },
        "scenes": [{ "nodes": [0] }],
        "nodes": [{ "mesh": 0 }],
        "meshes": [{ "primitives": [{ "attributes": { "POSITION": 0, "TEXCOORD_0": 4 }, "indices": 1, "material": 0 }] }],
        "materials": [material],
        "animations": [{ "channels": [{ "sampler": 0, "target": { "node": 0, "path": "translation" } }], "samplers": [{ "input": 2, "output": 3 }] }],
        "buffers": [{ "byteLength": bin.len() }],
        "bufferViews": [
            { "buffer": 0, "byteLength": 48 },
            { "buffer": 0, "byteOffset": 48, "byteLength": 12 },
            { "buffer": 0, "byteOffset": 60, "byteLength": 8 },
            { "buffer": 0, "byteOffset": 68, "byteLength": 24 },
            { "buffer": 0, "byteOffset": 92, "byteLength": 32 }
        ],
        "accessors": [
            { "bufferView": 0, "componentType": 5126, "count": 4, "type": "VEC3", "min": [0, 0, 0], "max": [0.5, 0.5, 0] },
            { "bufferView": 1, "componentType": 5123, "count": 6, "type": "SCALAR" },
            { "bufferView": 2, "componentType": 5126, "count": 2, "type": "SCALAR", "min": [0], "max": [1] },
            { "bufferView": 3, "componentType": 5126, "count": 2, "type": "VEC3" },
            { "bufferView": 4, "componentType": 5126, "count": 4, "type": "VEC2" }
        ]
    });
    (text, bin)
}

fn pack((text, bin): (Value, Vec<u8>)) -> Vec<u8> {
    let mut text = text.to_string().into_bytes();
    text.resize(text.len().next_multiple_of(4), b' ');
    let size = |n: usize| (n as u32).to_le_bytes();
    [
        b"glTF",
        &size(2)[..],
        &size(28 + text.len() + bin.len()),
        &size(text.len()),
        b"JSON",
        &text,
        &size(bin.len()),
        b"BIN\0",
        &bin,
    ]
    .concat()
}

fn glb(material: Value) -> Vec<u8> {
    pack(model(material))
}

fn red() -> Value {
    json!({ "emissiveFactor": [1, 0, 0], "pbrMetallicRoughness": { "baseColorFactor": [0, 0, 0, 1], "metallicFactor": 0 } })
}

fn job(dir: &Path, src: &str, views: &[[f32; 12]], times: &[f32], more: Value) -> PathBuf {
    let mut job = json!({
        "src": dir.join(src), "out": dir.join("out.mov"), "ffmpeg": ffmpeg(),
        "size": [320, 180], "fps": 30, "zoom": 320, "views": views, "times": times
    });
    job.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    fs::write(dir.join("job.json"), job.to_string()).unwrap();
    dir.join("job.json")
}

fn render(dir: &Path, src: &str, views: &[[f32; 12]], times: &[f32], more: Value) -> (bool, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_origami-3d"))
        .arg("render")
        .arg(job(dir, src, views, times, more))
        .output()
        .unwrap();
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).into(),
        String::from_utf8_lossy(&out.stderr).into(),
    )
}

fn film(dir: &Path) -> impl Fn(usize, usize, usize) -> [u8; 4] {
    let args = ["-v", "error", "-i", "out.mov", "-f", "rawvideo", "-pix_fmt", "rgba", "-"];
    let px = Command::new(ffmpeg()).current_dir(dir).args(args).output().unwrap().stdout;
    move |frame, x, y| px[(frame * 180 + y) * 1280 + x * 4..][..4].try_into().unwrap()
}

fn is_red(px: [u8; 4]) -> bool {
    px[0] > 200 && px[1] < 70 && px[2] < 70 && px[3] > 250
}

// A half-metre square in the model's upper right quarter lands on the pixels the contract's
// projection gives, moves with the model's own animation, and the film keeps a clear background.
#[test]
fn square_lands_where_the_projection_says() {
    let dir = scratch("square");
    fs::write(dir.join("square.glb"), glb(red())).unwrap();
    let (ok, said, why) = render(&dir, "square.glb", &[FLIP, FLIP], &[0., 0.5], json!({}));
    assert!(ok && said == "frame 1 2\nframe 2 2\n", "{said}{why}");
    let px = film(&dir);
    assert!(
        [(160, 0), (319, 0), (160, 89), (319, 89), (240, 45)]
            .iter()
            .all(|&(x, y)| is_red(px(0, x, y))),
        "{:?}",
        px(0, 240, 45)
    );
    assert!([(159, 45), (240, 90), (10, 170)].iter().all(|&(x, y)| px(0, x, y)[3] == 0));
    assert!(
        [(80, 45), (239, 89)].iter().all(|&(x, y)| is_red(px(1, x, y))),
        "{:?}",
        px(1, 80, 45)
    );
    assert!([(79, 45), (240, 45), (160, 90)].iter().all(|&(x, y)| px(1, x, y)[3] == 0));
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 3);
}

// A one-sided face shows its front whether or not the view mirrors, and never its back.
#[test]
fn only_the_front_of_a_face_is_drawn() {
    let dir = scratch("faces");
    fs::write(dir.join("square.glb"), glb(red())).unwrap();
    let plain = [320., 0., 0., 0., 0., 320., 0., 0., 0., 0., 320., 320.];
    let behind = [-320., 0., 0., 0., 0., -320., 0., 0., 0., 0., -320., 320.];
    let (ok, _, why) = render(&dir, "square.glb", &[FLIP, plain, behind], &[0., 0., 0.], json!({}));
    assert!(ok, "{why}");
    let px = film(&dir);
    assert!(is_red(px(0, 240, 45)) && is_red(px(1, 240, 135)) && px(1, 240, 45)[3] == 0);
    assert!((0..320 * 180).all(|i| px(2, i % 320, i / 320)[3] == 0));
}

// An even light of a quarter brightness lights a white matte face to about that brightness.
#[test]
fn light_picture_lights_the_model() {
    let dir = scratch("light");
    let white = json!({ "pbrMetallicRoughness": { "metallicFactor": 0, "roughnessFactor": 1 } });
    fs::write(dir.join("square.glb"), glb(white)).unwrap();
    let even: Vec<u8> = [0.25f32; 64 * 32 * 3].iter().flat_map(|f| f.to_le_bytes()).collect();
    fs::write(dir.join("even.pfm"), [&b"PF\n64 32\n-1.0\n"[..], &even].concat()).unwrap();
    let (ok, _, why) = render(&dir, "square.glb", &[FLIP], &[0.], json!({ "light": dir.join("even.pfm") }));
    assert!(ok, "{why}");
    let px = film(&dir)(0, 240, 45);
    assert!(px[..3].iter().all(|&v| (130..150).contains(&v)) && px[3] == 255, "{px:?}");
}

// Under the built-in light a white matte face comes out a little under white, facing the camera or turned
// a quarter of the way round, so pale models keep their shading instead of clipping.
#[test]
fn built_in_light_leaves_white_unclipped() {
    let dir = scratch("studio");
    let white = json!({ "doubleSided": true, "pbrMetallicRoughness": { "metallicFactor": 0, "roughnessFactor": 1 } });
    fs::write(dir.join("square.glb"), glb(white)).unwrap();
    let turn = |s: f32| {
        [
            226.27417,
            0.,
            s * 226.27417,
            0.,
            0.,
            -320.,
            0.,
            80.,
            -s * 226.27417,
            0.,
            226.27417,
            640.,
        ]
    };
    let (ok, _, why) = render(&dir, "square.glb", &[FLIP, turn(1.), turn(-1.)], &[0.; 3], json!({}));
    assert!(ok, "{why}");
    let px = film(&dir);
    let seen = [px(0, 240, 45), px(1, 190, 90), px(2, 190, 90)];
    assert!(
        (222..=232).contains(&seen[0][0]) && seen.iter().all(|p| (200..245).contains(&p[0]) && p[3] == 255),
        "{seen:?}"
    );
}

// With fit, a model 740 units across and one 0.7 across both land centred with their longest side one unit
// long, so one view frames either, and the model's own animation still moves it from there.
#[test]
fn fit_makes_any_size_one_unit() {
    let dir = scratch("fit");
    let view = [160., 0., 0., 0., 0., -160., 0., 0., 0., 0., 160., 320.];
    for grow in [1480., 1.4] {
        let (mut text, bin) = model(red());
        text["nodes"][0]["scale"] = json!([grow, grow, grow]);
        fs::write(dir.join("square.glb"), pack((text, bin))).unwrap();
        let (ok, _, why) = render(&dir, "square.glb", &[view, view], &[0., 0.5], json!({ "fit": true }));
        assert!(ok, "{why}");
        let px = film(&dir);
        let inside = [(80, 90), (239, 90), (160, 10), (160, 169)];
        let outside = [(79, 90), (240, 90), (160, 9), (160, 170)];
        assert!(inside.iter().all(|&(x, y)| is_red(px(0, x, y))), "{grow} {:?}", px(0, 80, 90));
        assert!(outside.iter().all(|&(x, y)| px(0, x, y)[3] == 0), "{grow} {:?}", px(0, 79, 90));
        let slid = (80. - 80. / grow) as usize;
        assert!(
            is_red(px(1, slid + 2, 90)) && px(1, slid - 2, 90)[3] == 0,
            "{grow} {:?}",
            px(1, slid + 2, 90)
        );
    }
}

// Glass lets what is behind show, tinted by its colour, an unlit material keeps its exact colour, a texture
// transform moves the picture, and an extension this renderer does not know is drawn as the plain material
// even when the file says it is required.
#[test]
fn extensions_are_drawn_or_passed_over() {
    let dir = scratch("extensions");
    let shot = |name: &str, model: (Value, Vec<u8>)| {
        fs::write(dir.join(name), pack(model)).unwrap();
        let (ok, _, why) = render(&dir, name, &[FLIP], &[0.], json!({}));
        assert!(ok, "{why}");
        film(&dir)
    };
    let glass = |tint: [f32; 3]| {
        json!({
            "doubleSided": true,
            "pbrMetallicRoughness": { "baseColorFactor": [tint[0], tint[1], tint[2], 1], "metallicFactor": 0 },
            "extensions": { "KHR_materials_transmission": { "transmissionFactor": 1 } }
        })
    };
    let (clear, tinted) = (
        shot("clear.glb", model(glass([1.; 3])))(0, 240, 45),
        shot("tinted.glb", model(glass([1., 0., 0.])))(0, 240, 45),
    );
    assert!(
        (1..60).contains(&clear[3]) && (170..215).contains(&tinted[3]),
        "{clear:?} {tinted:?}"
    );

    let flat =
        |more: Value| json!({ "pbrMetallicRoughness": { "baseColorFactor": [0, 1, 0, 1] }, "extensions": more, "doubleSided": true });
    let unlit = shot("unlit.glb", model(flat(json!({ "KHR_materials_unlit": {} }))))(0, 240, 45);
    assert!(unlit[0] < 3 && unlit[1] > 252 && unlit[2] < 3 && unlit[3] == 255, "{unlit:?}");

    let (mut text, bin) = model(red());
    text["extensionsRequired"] = json!(["KHR_materials_sheen"]);
    text["extensionsUsed"] = json!(["KHR_materials_sheen"]);
    text["materials"][0]["extensions"] = json!({ "KHR_materials_sheen": { "sheenColorFactor": [1, 1, 1] } });
    assert!(is_red(shot("pearl.glb", (text, bin))(0, 240, 45)));

    let halves = "color=red:s=32x64[a];color=blue:s=32x64[b];[a][b]hstack";
    let made = Command::new(ffmpeg())
        .current_dir(&dir)
        .args(["-v", "error", "-f", "lavfi", "-i", halves, "-frames:v", "1", "art.png"])
        .status();
    assert!(made.unwrap().success());
    for (moved, left) in [(0., [255, 0, 0, 255]), (0.5, [0, 0, 255, 255])] {
        let map = json!({ "index": 0, "extensions": { "KHR_texture_transform": { "offset": [moved, 0] } } });
        let paint = json!({ "pbrMetallicRoughness": { "baseColorTexture": map }, "extensions": { "KHR_materials_unlit": {} }, "doubleSided": true });
        let (mut text, bin) = model(paint);
        text["buffers"][0]["uri"] = json!("square.bin");
        text["images"] = json!([{ "uri": "art.png" }]);
        text["textures"] = json!([{ "source": 0 }]);
        fs::write(dir.join("square.bin"), bin).unwrap();
        fs::write(dir.join("square.gltf"), text.to_string()).unwrap();
        let (ok, _, why) = render(&dir, "square.gltf", &[FLIP], &[0.], json!({}));
        assert!(ok, "{why}");
        let px = film(&dir);
        let near = |a: [u8; 4], b: [u8; 4]| (0..4).all(|i| a[i].abs_diff(b[i]) < 12);
        assert!(
            near(px(0, 200, 45), left) && !near(px(0, 280, 45), left),
            "{moved} {:?} {:?}",
            px(0, 200, 45),
            px(0, 280, 45)
        );
    }
}

// A job that cannot be drawn ends with one plain line and leaves no film behind.
#[test]
fn failures_say_why_in_one_line() {
    let dir = scratch("failures");
    fs::write(dir.join("broken.glb"), "not a model").unwrap();
    let (mut squeezed, bin) = model(red());
    squeezed["extensionsRequired"] = json!(["KHR_draco_mesh_compression"]);
    fs::write(dir.join("squeezed.glb"), pack((squeezed, bin))).unwrap();
    fs::write(dir.join("notes.txt"), "").unwrap();
    fs::write(dir.join("scene.blend"), "").unwrap();
    for (src, why) in [
        ("gone.glb", "cannot find the 3D model"),
        ("broken.glb", "broken.glb is not a glTF model: export it again as a .glb file"),
        (
            "squeezed.glb",
            "squeezed.glb uses Draco compression, which is not supported: export it again without compression",
        ),
        ("notes.txt", "is not a .glb, .gltf, .fbx or .obj model"),
        ("scene.blend", "is not a .glb, .gltf, .fbx or .obj model"),
    ] {
        let (ok, said, err) = render(&dir, src, &[FLIP], &[0.], json!({}));
        assert!(!ok && said.is_empty() && err.contains(why) && err.lines().count() == 1, "{err}");
    }
    let (mut named, bin) = model(red());
    named["animations"][0]["name"] = json!("slide");
    fs::write(dir.join("named.glb"), pack((named, bin))).unwrap();
    let (ok, _, err) = render(&dir, "named.glb", &[FLIP], &[0.], json!({ "animation": "jump" }));
    assert!(!ok && err == "named.glb has no animation called jump: it has slide\n", "{err}");
    let (ok, _, err) = render(&dir, "named.glb", &[FLIP], &[0.], json!({ "animation": "slide" }));
    assert!(ok, "{err}");
    fs::remove_file(dir.join("out.mov")).unwrap();
    let (ok, _, err) = render(&dir, "broken.glb", &[FLIP], &[], json!({}));
    assert!(!ok && err.contains("one view for each time") && err.lines().count() == 1, "{err}");
    fs::write(dir.join("job.json"), "{").unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_origami-3d"))
        .arg("render")
        .arg(dir.join("job.json"))
        .output()
        .unwrap();
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        !out.status.success() && err.starts_with("could not read the 3D job") && err.lines().count() == 1,
        "{err}"
    );
    assert!(
        fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .all(|e| !e.file_name().to_string_lossy().starts_with("out."))
    );
}

fn depths(dir: &Path) -> impl Fn(usize, usize, usize) -> u16 {
    let args = ["-v", "error", "-i", "out.depth.mkv", "-f", "rawvideo", "-pix_fmt", "gray16le", "-"];
    let px = Command::new(ffmpeg()).current_dir(dir).args(args).output().unwrap().stdout;
    move |frame, x, y| u16::from_le_bytes(px[((frame * 180 + y) * 320 + x) * 2..][..2].try_into().unwrap())
}

// The depth film holds, for every pixel the colour film draws, how far the nearest surface is: a square
// 320 away with a zoom of 320 reads half of full scale, one tilted away reads the depth at the middle of each
// pixel, and see-through glass counts as a surface. Nothing else is left beside the two films.
#[test]
fn depth_film_measures_the_nearest_surface() {
    let dir = scratch("depth");
    fs::write(dir.join("square.glb"), glb(red())).unwrap();
    let tilted = [226.27417, 0., -226.27417, 0., 0., -320., 0., 0., 226.27417, 0., 226.27417, 320.];
    let deep = json!({ "depth": dir.join("out.depth.mkv") });
    let (ok, _, why) = render(&dir, "square.glb", &[FLIP, tilted], &[0., 0.], deep.clone());
    assert!(ok, "{why}");
    let (px, far) = (film(&dir), depths(&dir));
    assert!((0..2 * 320 * 180).all(|i| (px(i / 57600, i % 320, i / 320 % 180)[3] > 0) == (far(i / 57600, i % 320, i / 320 % 180) > 0)));
    assert_eq!((far(0, 240, 45), far(0, 100, 45)), (32768, 0));
    let at = |x: f32| 65535. * 320. / (640. + 320. * (x - 160.) / (480. - x));
    let slope = [170usize, 200, 240].map(|x| far(1, x, 45) as f32 - at(x as f32 + 0.5));
    assert!(slope.iter().all(|off| off.abs() <= 1.), "{slope:?}");
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 4);

    let glass = json!({ "doubleSided": true, "extensions": { "KHR_materials_transmission": { "transmissionFactor": 1 } } });
    fs::write(dir.join("square.glb"), glb(glass)).unwrap();
    let (ok, _, why) = render(&dir, "square.glb", &[FLIP], &[0.], deep);
    assert!(ok, "{why}");
    assert_eq!(depths(&dir)(0, 240, 45), 32768);
}

// With the shutter open, a square that slides 16 pixels during the frame is smeared over those 16 pixels:
// its edge fades in evenly across them, the depth film covers every pixel of the smear, and a view that
// does not move is drawn as sharp as without a shutter.
#[test]
fn open_shutter_smears_what_moves() {
    let dir = scratch("blur");
    fs::write(dir.join("square.glb"), glb(red())).unwrap();
    let slid = |by: f32| {
        let mut view = FLIP;
        view[3] = by;
        view
    };
    let open = |from: f32, to: f32| json!({ "from": [slid(from)], "to": [slid(to)], "span": 0, "depth": dir.join("out.depth.mkv") });
    let (ok, _, why) = render(&dir, "square.glb", &[FLIP], &[0.], open(-8., 8.));
    assert!(ok, "{why}");
    let (px, far) = (film(&dir), depths(&dir));
    let fade: Vec<f32> = (150..170).map(|x| px(0, x, 45)[3] as f32 / 255.).collect();
    let even = (0..20).all(|i| (fade[i] - ((i as f32 - 1.5) / 16.).clamp(0., 1.)).abs() < 0.07);
    assert!(even && fade[1] == 0. && fade[18] == 1., "{fade:?}");
    assert!((150..170).all(|x| (px(0, x, 45)[3] > 0) == (far(0, x, 45) == 32768)));

    let (ok, _, why) = render(&dir, "square.glb", &[FLIP], &[0.], open(0., 0.));
    assert!(ok, "{why}");
    let px = film(&dir);
    assert!(px(0, 159, 45)[3] == 0 && px(0, 160, 45)[3] == 255);
}

fn map(dir: &Path, name: &str) -> Vec<u16> {
    let args = ["-v", "error", "-i", name, "-f", "rawvideo", "-pix_fmt", "gray16le", "-"];
    let px = Command::new(ffmpeg()).current_dir(dir).args(args).output().unwrap().stdout;
    px.chunks_exact(2).map(|p| u16::from_le_bytes([p[0], p[1]])).collect()
}

// A light in the job brightens what faces it and leaves the built-in light as a dim fill, frame by frame when
// its power is given per frame, and its shadow
// map holds how far from the light the square is, on the pixels the square covers as the light sees it:
// straight on for a parallel light, in perspective for a spot. A second square between the light and the
// first takes that light's share away where it covers it, unless the job turns the model's own shadow off.
#[test]
fn lights_shade_the_model_and_map_their_shadows() {
    let dir = scratch("lights");
    let white = json!({ "pbrMetallicRoughness": { "metallicFactor": 0, "roughnessFactor": 1 } });
    fs::write(dir.join("square.glb"), glb(white)).unwrap();
    let from = [320., 0., 0., 0., 0., -320., 0., 0., 0., 0., 320., 640.];
    let light = |kind: &str, power: f32, more: Value| {
        let mut light = json!({ "kind": kind, "color": [1, 1, 1], "power": power, "cone": 60, "views": [from] });
        light.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        light
    };
    let shot = |lights: Value| {
        let (ok, _, why) = render(&dir, "square.glb", &[FLIP], &[0.], json!({ "lights": lights }));
        assert!(ok, "{why}");
        film(&dir)(0, 240, 45)[0]
    };
    let (dim, lit) = (
        shot(json!([light("parallel", 0., json!({}))])),
        shot(json!([light("parallel", 1., json!({}))])),
    );
    assert!((112..132).contains(&dim) && (180..200).contains(&lit), "{dim} {lit}");
    let blink = json!({ "lights": [light("parallel", 9., json!({ "views": [from, from], "powers": [1, 0], "inner": 20, "self": true }))] });
    let (ok, _, why) = render(&dir, "square.glb", &[FLIP, FLIP], &[0., 0.], blink);
    assert!(ok, "{why}");
    let px = film(&dir);
    assert_eq!((px(0, 240, 45)[0], px(1, 240, 45)[0]), (lit, dim));
    let (ok, _, why) = render(&dir, "square.glb", &[FLIP], &[0.], json!({ "lights": null }));
    assert!(ok, "{why}");
    let short = json!({ "lights": [light("parallel", 1., json!({ "powers": [1, 0] }))] });
    let (ok, _, why) = render(&dir, "square.glb", &[FLIP], &[0.], short);
    assert!(!ok && why.contains("it can have 8 lights") && why.lines().count() == 1, "{why}");
    let spot = shot(json!([light("spot", 1., json!({})), light("point", 0., json!({}))]));
    assert!(spot.abs_diff(lit) < 3, "{spot} {lit}");

    let flat = json!({ "shade": dir.join("flat.mkv"), "size": 64, "span": 640, "near": 0, "far": 2560 });
    let cone = json!({ "shade": dir.join("cone.mkv"), "size": 64, "zoom": 64 });
    shot(json!([light("parallel", 1., flat), light("spot", 1., cone)]));
    let (flat, cone) = (map(&dir, "flat.mkv"), map(&dir, "cone.mkv"));
    assert!((0..4096).all(|i| (flat[i] == 16384) == ((32..48).contains(&(i % 64)) && (16..32).contains(&(i / 64)))));
    assert!((0..4096).all(|i| (cone[i] == 5958) == ((32..48).contains(&(i % 64)) && (16..32).contains(&(i / 64)))));
    let (mut text, bin) = model(json!({ "pbrMetallicRoughness": { "metallicFactor": 0, "roughnessFactor": 1 } }));
    text["nodes"] = json!([{ "mesh": 0 }, { "mesh": 0, "translation": [0.25, 0, -0.5] }]);
    text["scenes"] = json!([{ "nodes": [0, 1] }]);
    fs::write(dir.join("square.glb"), pack((text, bin))).unwrap();
    let wide = |own: bool| json!({ "shade": dir.join("flat.mkv"), "size": 256, "span": 640, "near": 0, "far": 2560, "self": own });
    let shaded = |own: bool| {
        shot(json!([light("parallel", 1., wide(own))]));
        [200, 280].map(|x| film(&dir)(0, x, 45)[0])
    };
    let (cast, bare) = (shaded(true), shaded(false));
    let near = |a: u8, b: u8| a.abs_diff(b) < 3;
    assert!(
        near(cast[0], lit) && near(cast[1], dim) && near(bare[0], lit) && near(bare[1], lit),
        "{cast:?} {bare:?} {lit} {dim}"
    );
    let (ok, _, why) = render(
        &dir,
        "square.glb",
        &[FLIP],
        &[0.],
        json!({ "lights": [light("point", 1., json!({ "shade": "x.mkv", "size": 8 }))] }),
    );
    assert!(
        !ok && why.contains("only parallel and spot lights cast shadows") && why.lines().count() == 1,
        "{why}"
    );
}

// info lists a model's size, animations, cameras and lights in one line, with each camera and light posed
// the way it looks: x right, y down, z forward.
#[test]
fn info_describes_the_model() {
    let dir = scratch("info");
    let (mut text, bin) = model(red());
    text["cameras"] = json!([{ "type": "perspective", "perspective": { "yfov": 0.5, "znear": 0.1 } }]);
    text["extensions"] = json!({ "KHR_lights_punctual": { "lights": [{ "type": "directional", "intensity": 1366 }] } });
    text["nodes"] = json!([
        { "mesh": 0 },
        { "camera": 0, "name": "Shot", "translation": [0, 0, 2] },
        { "name": "Sun", "translation": [0, 3, 0], "extensions": { "KHR_lights_punctual": { "light": 0 } } }
    ]);
    text["scenes"] = json!([{ "nodes": [0, 1, 2] }]);
    text["animations"][0]["name"] = json!("slide");
    fs::write(dir.join("square.glb"), pack((text, bin))).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_origami-3d"))
        .args(["info", dir.join("square.glb").to_str().unwrap(), "--fps", "2"])
        .output()
        .unwrap();
    let said: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(said["bounds"], json!([[0.0, 0.0, 0.0], [0.5, 0.5, 0.0]]));
    assert_eq!(said["animations"], json!([{ "name": "slide", "seconds": 1.0 }]));
    let facing = json!([[1.0, -0.0, -0.0, 0.0, 0.0, -1.0, -0.0, 0.0, 0.0, -0.0, -1.0, 2.0]]);
    assert_eq!(said["cameras"], json!([{ "name": "Shot", "yfov": 0.5, "poses": facing }]));
    let sun = &said["lights"][0];
    assert_eq!(
        (&sun["name"], &sun["kind"], &sun["power"], sun["poses"][0][7].as_f64()),
        (&json!("Sun"), &json!("parallel"), &json!(2.0), Some(3.))
    );
    let none = Command::new(env!("CARGO_BIN_EXE_origami-3d"))
        .args(["info", "gone.glb"])
        .output()
        .unwrap();
    assert!(!none.status.success() && String::from_utf8_lossy(&none.stderr) == "cannot find the 3D model gone.glb\n");
}

// The same square arrives from an OBJ file with its MTL colours, picture and cut-out mask, and from a text FBX file with
// its own colour and a quarter-metre shift on its node: each lands where the glTF square does, in metres,
// facing the same way.
#[test]
fn obj_and_fbx_models_are_drawn() {
    let dir = scratch("formats");
    let halves = "color=red:s=32x64[a];color=blue:s=32x64[b];[a][b]hstack";
    let made = Command::new(ffmpeg())
        .current_dir(&dir)
        .args(["-v", "error", "-f", "lavfi", "-i", halves, "-frames:v", "1", "art.png"])
        .status();
    assert!(made.unwrap().success());
    let corners = "v 0 0 0\nv 0.5 0 0\nv 0.5 0.5 0\nv 0 0.5 0\nvt 0 0\nvt 1 0\nvt 1 1\nvt 0 1\n";
    fs::write(
        dir.join("square.obj"),
        format!("mtllib square.mtl\n{corners}usemtl paint\nf 1/1 3/3 2/2\nf 1/1 4/4 3/3\n"),
    )
    .unwrap();
    fs::write(dir.join("square.mtl"), "newmtl paint\nKd 0 1 0\nKe 0 1 0\n").unwrap();
    let (ok, _, why) = render(&dir, "square.obj", &[FLIP], &[0.], json!({}));
    assert!(ok, "{why}");
    let px = film(&dir);
    assert!(
        px(0, 240, 45)[1] > 250 && px(0, 240, 45)[0] < 60 && px(0, 159, 45)[3] == 0 && px(0, 240, 91)[3] == 0,
        "{:?}",
        px(0, 240, 45)
    );
    fs::write(dir.join("square.mtl"), "newmtl paint\nKd 1 1 1\nmap_Kd art.png\n").unwrap();
    let (ok, _, why) = render(&dir, "square.obj", &[FLIP], &[0.], json!({}));
    assert!(ok, "{why}");
    let px = film(&dir);
    let (left, right) = (px(0, 200, 45), px(0, 280, 45));
    assert!(left[0] > left[2] + 60 && right[2] > right[0] + 60, "{left:?} {right:?}");

    let mask = "color=white:s=64x64,drawbox=x=0:y=0:w=32:h=64:color=black:t=fill";
    let made = Command::new(ffmpeg())
        .current_dir(&dir)
        .args(["-v", "error", "-f", "lavfi", "-i", mask, "-frames:v", "1", "mask.png"])
        .status();
    assert!(made.unwrap().success());
    fs::write(dir.join("square.mtl"), "newmtl paint\nKd 1 1 1\nmap_Kd art.png\nmap_d mask.png\n").unwrap();
    let (ok, _, why) = render(&dir, "square.obj", &[FLIP], &[0.], json!({}));
    assert!(ok, "{why}");
    let px = film(&dir);
    assert!(
        px(0, 200, 45)[3] == 0 && px(0, 280, 45)[3] == 255,
        "{:?} {:?}",
        px(0, 200, 45),
        px(0, 280, 45)
    );

    let text = r#"; FBX 7.4.0 project file
FBXHeaderExtension: { FBXHeaderVersion: 1003  FBXVersion: 7400 }
GlobalSettings: { Version: 1000 Properties70: {
    P: "UpAxis", "int", "Integer", "",1  P: "UpAxisSign", "int", "Integer", "",1
    P: "FrontAxis", "int", "Integer", "",2  P: "FrontAxisSign", "int", "Integer", "",1
    P: "CoordAxis", "int", "Integer", "",0  P: "CoordAxisSign", "int", "Integer", "",1
    P: "UnitScaleFactor", "double", "Number", "",100
} }
Objects: {
    Geometry: 1, "Geometry::square", "Mesh" {
        Vertices: *12 { a: 0,0,0, 0.5,0,0, 0.5,0.5,0, 0,0.5,0 }
        PolygonVertexIndex: *4 { a: 0,3,2,-2 }
    }
    Model: 2, "Model::square", "Mesh" { Properties70: { P: "Lcl Translation", "Lcl Translation", "", "A",-0.25,0,0 } }
    Material: 3, "Material::paint", "" { ShadingModel: "lambert" Properties70: {
        P: "DiffuseColor", "Color", "", "A",0,0,0  P: "EmissiveColor", "Color", "", "A",0,0,1  P: "EmissiveFactor", "Number", "", "A",1
    } }
}
Connections: { C: "OO",2,0  C: "OO",1,2  C: "OO",3,2 }
"#;
    fs::write(dir.join("square.fbx"), text).unwrap();
    let (ok, _, why) = render(&dir, "square.fbx", &[FLIP], &[0.], json!({}));
    assert!(ok, "{why}");
    let px = film(&dir);
    assert!(
        px(0, 120, 45)[2] > 250 && px(0, 120, 45)[0] < 90 && px(0, 79, 45)[3] == 0 && px(0, 241, 45)[3] == 0,
        "{:?}",
        px(0, 120, 45)
    );
    fs::write(dir.join("broken.fbx"), "not a model").unwrap();
    let (ok, _, why) = render(&dir, "broken.fbx", &[FLIP], &[0.], json!({}));
    assert!(
        !ok && why == "broken.fbx cannot be read (Unsupported version): export it again\n",
        "{why}"
    );
}

fn soon(job: &Path) -> Option<(bool, String)> {
    let mut run = Command::new(env!("CARGO_BIN_EXE_origami-3d"))
        .arg("render")
        .arg(job)
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let ended = (0..100).find_map(|_| {
        thread::sleep(Duration::from_millis(100));
        run.try_wait().unwrap()
    });
    let _ = (run.kill(), run.wait());
    let mut err = String::new();
    run.stderr.take()?.read_to_string(&mut err).ok()?;
    Some((ended?.success(), err))
}

// A model whose buffer, picture or material file is a folder or anything else that is not a plain file, or is
// named with escapes that do not spell text, is refused in one plain line or drawn without it.
#[test]
fn models_read_only_plain_files() {
    let dir = scratch("plain");
    for shelf in ["shelf.png", "shelf.mtl"] {
        fs::create_dir(dir.join(shelf)).unwrap();
    }
    let (mut shelved, bin) = model(json!({ "pbrMetallicRoughness": { "baseColorTexture": { "index": 0 } } }));
    (shelved["textures"], shelved["images"]) = (json!([{ "source": 0 }]), json!([{ "uri": "shelf.png" }]));
    fs::write(dir.join("shelved.glb"), pack((shelved, bin))).unwrap();
    let (mut odd, _) = model(red());
    odd["buffers"][0]["uri"] = json!("%ff");
    fs::write(dir.join("odd.gltf"), odd.to_string()).unwrap();
    let corner = "v 0 0 0\nv 0.5 0 0\nv 0.5 0.5 0\nvt 0 0\nvt 1 0\nvt 1 1\n";
    fs::write(dir.join("square.obj"), format!("mtllib shelf.mtl\n{corner}f 1/1 2/2 3/3\n")).unwrap();
    fs::write(dir.join("paint.mtl"), "newmtl paint\nKd 1 1 1\nmap_Kd shelf.png\n").unwrap();
    fs::write(
        dir.join("framed.obj"),
        format!("mtllib paint.mtl\n{corner}usemtl paint\nf 1/1 2/2 3/3\n"),
    )
    .unwrap();
    let refused = |name: &str, uri: &str| format!("{name} reads {uri:?}, which is not a file: export it again as a single .glb file\n");
    for (src, said) in [
        ("shelved.glb", Some(refused("shelved.glb", "shelf.png"))),
        ("odd.gltf", Some(refused("odd.gltf", "%ff"))),
        ("square.obj", None),
        ("framed.obj", None),
    ] {
        let ended = soon(&job(&dir, src, &[FLIP], &[0.], json!({})));
        assert_eq!(ended, Some((said.is_none(), said.unwrap_or_default())), "{src}");
    }
}

// A model can name its buffer by an absolute path in any spelling a URI allows, or by a name with a percent sign
// that starts no escape, and the file read is the one that was checked, wherever the plugin is started from.
#[test]
fn models_read_the_file_they_name_from_anywhere() {
    let (dir, (text, bin)) = (scratch("anywhere"), model(red()));
    let far = dir.join("far.bin");
    fs::write(&far, &bin).unwrap();
    fs::write(dir.join("b%+1.bin"), bin).unwrap();
    let from = dir.join("from");
    fs::create_dir_all(from.join(far.strip_prefix("/").unwrap())).unwrap();
    let bare = far.to_str().unwrap().trim_start_matches('/');
    for uri in [
        format!("file:///{bare}"),
        format!("file:////{bare}"),
        format!("%2F%2F{bare}"),
        format!("%2F{bare}"),
        "b%+1.bin".into(),
    ] {
        let mut named = text.clone();
        named["buffers"][0]["uri"] = json!(uri);
        fs::write(dir.join("named.gltf"), named.to_string()).unwrap();
        let out = Command::new(env!("CARGO_BIN_EXE_origami-3d"))
            .current_dir(&from)
            .arg("info")
            .arg(dir.join("named.gltf"))
            .args(["--fps", "30"])
            .output()
            .unwrap();
        assert!(out.status.success(), "{uri}: {}", String::from_utf8_lossy(&out.stderr));
    }
}
