use std::{
    env, fs,
    os::unix::{fs::PermissionsExt, process::CommandExt},
    process::{self, Command, Stdio},
    thread,
    time::{Duration, Instant},
};

// An export or a still whose look for the first frame of a cut gets no answer in time, as on a Mac too busy
// to run ffmpeg promptly, fails and says so instead of finishing with that cut a frame off.
#[test]
fn busy_renders_fail() {
    let dir = env::temp_dir().join(format!("origami-engine-busy-{}", process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("tools")).unwrap();
    let real = origami_lang::ffmpeg().get_program().to_string_lossy().into_owned();
    let made = origami_lang::status(
        origami_lang::ffmpeg()
            .args(["-v", "error", "-f", "lavfi", "-i", "testsrc=s=64x36:r=30:d=3", "-bf", "2"])
            .arg(dir.join("b.mp4")),
    );
    assert!(made.unwrap().success());
    let slow = dir.join("tools/ffmpeg");
    fs::write(
        &slow,
        format!("#!/bin/sh\ncase \"$*\" in *showinfo*) exec sleep 30 ;; esac\nexec '{real}' \"$@\"\n"),
    )
    .unwrap();
    fs::set_permissions(&slow, fs::Permissions::from_mode(0o755)).unwrap();
    fs::write(
        dir.join("edit.js"),
        "settings({ size: [64, 36] })\nstack(video('b.mp4').trim(0.52, 1.5), text('x').opacity(0.5))",
    )
    .unwrap();
    let path = format!("{}:{}", dir.join("tools").display(), env::var("PATH").unwrap_or_default());
    let run = |args: &[&str]| {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_origami"));
        cmd.args(args)
            .current_dir(&dir)
            .env("PATH", &path)
            .stdout(Stdio::null())
            .stderr(Stdio::piped());
        cmd.spawn().unwrap()
    };
    let jobs = [
        run(&["render", "edit.js", "out.mp4"]),
        run(&["frame", "edit.js", "0.5", "still.png"]),
    ];
    let said: Vec<_> = jobs
        .map(|j| j.wait_with_output().unwrap())
        .into_iter()
        .map(|o| (o.status.success(), String::from_utf8_lossy(&o.stderr).into_owned()))
        .collect();
    let left = fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .filter(|e| ["out.mp4", "still.png"].iter().any(|n| e.file_name().to_string_lossy().contains(n)));
    let loud = |s: &str| s.contains("took too long") || s.contains("made no progress");
    assert!(said.iter().all(|(ok, s)| !ok && loud(s)) && left.count() == 0, "{said:?}");
    let _ = fs::remove_dir_all(&dir);
}

// An `origami render` that is force quit, or ended together with every program it started, as ctrl-C
// in a terminal does, should leave neither a hidden half-written file beside its output nor its
// temporary folder.
#[test]
fn killed_renders_leave_nothing() {
    let dir = env::temp_dir().join(format!("origami-engine-killed-{}", process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("edit.js"), "stack(color('#203040').for(900), text('hi').for(900))").unwrap();
    for target in ["", "-"] {
        let mut child = Command::new(env!("CARGO_BIN_EXE_origami"))
            .arg("render")
            .args([dir.join("edit.js"), dir.join("out.mp4")])
            .process_group(0)
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let room = env::temp_dir().join(format!("origami-{}-0", child.id()));
        let left = || (fs::read_dir(&dir).unwrap().count() > 1, room.exists());
        let wait = |want| {
            let since = Instant::now();
            while left() != want && since.elapsed() < Duration::from_secs(30) {
                thread::sleep(Duration::from_millis(50));
            }
            left()
        };
        let before = wait((true, true));
        let sign = if target.is_empty() { "-KILL" } else { "-TERM" };
        let sent = Command::new("/bin/kill")
            .args([sign, "--", &format!("{target}{}", child.id())])
            .status();
        assert!(sent.unwrap().success() && !child.wait().unwrap().success());
        assert_eq!((before, wait((false, false))), ((true, true), (false, false)), "{sign}");
    }
    let _ = fs::remove_dir_all(&dir);
}
