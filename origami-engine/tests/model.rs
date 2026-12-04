use std::{
    env, fs,
    os::unix::fs::PermissionsExt,
    path::Path,
    process::{self, Command},
};

// The origami command waits for a model's film before it writes a frame or an export, so the picture
// holds the model and not its placeholder. With no plugin installed it stops and says where to get it,
// and a model the plugin cannot draw stops it with the plugin's words on the model's line.
#[test]
fn frames_and_exports_wait_for_models() {
    let dir = env::temp_dir().join(format!("origami-engine-model-cli-{}", process::id()));
    let _ = fs::remove_dir_all(&dir);
    let (bare, home) = (dir.join("bare"), dir.join("home"));
    let plugins = home.join("Library/Application Support/Origami/plugins");
    fs::create_dir_all(&bare).unwrap();
    fs::create_dir_all(&plugins).unwrap();
    fs::write(plugins.join("origami-3d"), include_str!("fake-3d.sh")).unwrap();
    fs::set_permissions(plugins.join("origami-3d"), fs::Permissions::from_mode(0o755)).unwrap();
    ["case.glb", "fail.glb"].iter().for_each(|f| fs::write(dir.join(f), "x").unwrap());
    let (script, cli) = (dir.join("edit.js"), dir.join("origami"));
    fs::copy(env!("CARGO_BIN_EXE_origami"), &cli).unwrap();
    let ran = |home: &Path, model: &str, args: &[&str]| {
        let src = format!("settings({{ fps: 30, size: [64, 36] }})\nstack(color('#0000ff'), model('{model}')).for(0.1)");
        fs::write(&script, src).unwrap();
        let mut cmd = Command::new(&cli);
        let out = cmd.arg(args[0]).arg(&script).args(&args[1..]).env("HOME", home).current_dir(&dir);
        String::from_utf8_lossy(&out.output().unwrap().stderr).trim().to_string()
    };
    let needs = "Error: model() needs the 3D plugin: get it in Settings, under Plugins";
    assert_eq!(ran(&bare, "case.glb", &["frame", "0", "no.png"]), needs);
    assert_eq!(ran(&bare, "case.glb", &["render", "no.mp4"]), needs);
    assert!(!dir.join("no.png").exists() && !dir.join("no.mp4").exists());
    assert_eq!(ran(&home, "case.glb", &["frame", "0", "out.png"]), "");
    let read = origami_lang::ffmpeg()
        .args(["-v", "error", "-i", "out.png", "-f", "rawvideo", "-pix_fmt", "bgra", "-"])
        .current_dir(&dir)
        .output()
        .unwrap();
    let px = |x: usize| (read.stdout[(18 * 64 + x) * 4] > 200, read.stdout[(18 * 64 + x) * 4 + 2] > 200);
    assert_eq!((px(8), px(56)), ((false, true), (true, false)));
    assert!(!ran(&home, "case.glb", &["render", "out.mp4"]).contains("Error") && dir.join("out.mp4").is_file());
    assert_eq!(
        ran(&home, "fail.glb", &["frame", "0", "bad.png"]),
        "Error: line 2: this model has no meshes"
    );
    assert_eq!(fs::read_to_string(dir.join("case.glb.runs")).unwrap(), "run\n");
    let _ = fs::remove_dir_all(&dir);
}
