use std::{
    env, fs,
    process::{self, Command},
};

fn deep() -> Vec<u8> {
    let be = |v: &[i64], n: usize| -> Vec<u8> { v.iter().flat_map(|x| x.to_be_bytes()[8 - n..].to_vec()).collect() };
    let node = |g: i64| be(&[-1, 0, 0, 9, 9, 0x22, g + 1, 0, 2, g + 1, 0], 2);
    let leaf = [be(&[1, 0, 0, 9, 9, 2, 0], 2), vec![1; 3], be(&[0, 9, 0, 0, 0, 9], 2)].concat();
    let glyf = [(0..24).flat_map(node).collect(), leaf].concat();
    let loca: Vec<i64> = (0..25).map(|g| g * 22).chain([glyf.len() as i64]).collect();
    let tables = [
        (b"glyf", glyf),
        (
            b"head",
            [
                be(&[0x10000, 0x10000, 0, 0x5F0F3CF5], 4),
                be(&[0, 1000, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 9, 9, 0, 8, 2, 1, 0], 2),
            ]
            .concat(),
        ),
        (
            b"hhea",
            [be(&[0x10000], 4), be(&[800, -200, 0, 600, 0, 0, 9, 1, 0, 0, 0, 0, 0, 0, 0, 25], 2)].concat(),
        ),
        (b"loca", be(&loca, 4)),
        (b"maxp", [be(&[0x5000], 4), be(&[25], 2)].concat()),
    ];
    let mut at = 12 + 16 * tables.len() as i64;
    let mut out = [be(&[0x10000], 4), be(&[5, 64, 2, 16], 2)].concat();
    for (tag, t) in &tables {
        out.extend([&tag[..], &be(&[0, at, t.len() as i64], 4)].concat());
        at += t.len() as i64;
    }
    out.extend(tables.iter().flat_map(|t| t.1.clone()));
    out
}

// the origami command reads a script and prints its timeline or its error, and a script that
// uses too much memory or is absurdly nested is stopped with a plain error
#[test]
fn scripts_run_in_a_helper() {
    let dir = env::temp_dir().join(format!("origami-engine-helper-{}", process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("subs.srt"), "1\n00:00:01,000 --> 00:00:02,500\nhello there\n").unwrap();
    for (input, file) in [("color=black:s=64x36:d=2", "v.mp4"), ("sine=d=2", "a.wav")] {
        let made = origami_lang::status(
            origami_lang::ffmpeg()
                .args(["-v", "error", "-f", "lavfi", "-i", input])
                .arg(dir.join(file)),
        );
        assert!(made.unwrap().success());
    }
    let script = dir.join("edit.js");
    let there = |src: &str| {
        fs::write(&script, src).unwrap();
        let out = Command::new(env!("CARGO_BIN_EXE_origami")).arg("ir").arg(&script).output().unwrap();
        String::from_utf8_lossy(if out.status.success() { &out.stdout } else { &out.stderr }).into_owned()
    };
    for src in [
        "settings({ fps: 24 })
const t = text('hi', { size: 80, align: 'left' }).for(2.5).pos(keys([0, 0.1], [2, 0.9, 'bounceOut']), 0.3).rotate(t => t * 7.3)
const tag = text('tag').for(3).pos(t.pos.x, add(t.pos.y, 0.05)).opacity(mul(t.opacity, 0.5)).scale(keys([0, 1], ['50%', 1.7]))
stack(cat(t, rect(300, 80, { radius: 9 }).for(1).loop(2)), tag, line(0, 0, 1, 1).speed(2).saturation(40),
  text('a b c').each('word', (i, n) => ({ opacity: delay(t => t, i / n) })), captions('subs.srt'))",
        "cat(video('v.mp4').trim(0.5), sound('a.wav').volume(0.5), video('./v.mp4'))",
        "text('a')\n  video('none.mp4')",
        "text('a')\nconst x = (",
        "const t = text('a')\nt.$.font = '/etc/hosts'\nt",
    ] {
        let said = there(src);
        let here = origami_lang::eval(&script, true, origami_engine::footprint);
        let here = here.map_or_else(|e| format!("Error: {e}"), |t| serde_json::to_string_pretty(&t).unwrap());
        assert_eq!(
            said.lines().take(here.lines().count()).collect::<Vec<_>>().join("\n"),
            here,
            "{src}"
        );
    }
    let fat = there("text('a')\nconst a = []\nfor (let i = 0; i < 400; i++) a.push(new Float64Array(2 ** 23))\ntext('b')");
    assert!(fat.starts_with("Error: script used too much memory: stopped at 2048 MB"), "{fat}");
    let deep = there(&format!("const r = /'/, x = {}{}\ntext('a')", "[".repeat(20000), "]".repeat(20000)));
    assert!(deep.ends_with("Error: line 1: brackets are nested more than 100 deep\n"), "{deep}");
    let big = there("const t = text('a')\nt.$.label = 'a'.repeat(1 << 12).repeat(1 << 12)\nt");
    assert!(
        big.starts_with("Error: the timeline is over 16 MB as text"),
        "{}",
        big.lines().next().unwrap_or_default()
    );
    fs::write(
        &script,
        "const a = text('a').for(1)\na.$.opacity = [1, new Array(3e6).fill(0)]\nconst b = text('b').for(1)\nb.$.kind = 'bogus'\ncat(a, b)",
    )
    .unwrap();
    let out = Command::new("/usr/bin/time")
        .arg("-l")
        .arg(env!("CARGO_BIN_EXE_origami"))
        .arg("ir")
        .arg(&script)
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&out.stderr);
    let peak: u64 = said
        .lines()
        .find_map(|l| l.strip_suffix("peak memory footprint")?.trim().parse().ok())
        .unwrap();
    assert!(
        said.starts_with("Error: line 3: unknown variant `bogus`") && peak < 128 << 20,
        "{said}"
    );
    let _ = fs::remove_dir_all(&dir);
}

// fonts made to use up memory, by nesting or with giant letters, are not drawn, and a normal font is
#[test]
fn crafted_fonts_stay_out() {
    let dir = env::temp_dir().join(format!("origami-engine-font-{}", process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("deep.ttf"), deep()).unwrap();
    fs::copy("/System/Library/Fonts/Supplemental/Arial.ttf", dir.join("good.ttf")).unwrap();
    let mut tall = fs::read(dir.join("good.ttf")).unwrap();
    let mut patch = |tag: &[u8], at: usize, to: &[u8]| {
        let row = (12..).step_by(16).find(|r| &tall[*r..*r + 4] == tag).unwrap();
        let from = at + u32::from_be_bytes(tall[row + 8..row + 12].try_into().unwrap()) as usize;
        tall[from..from + to.len()].copy_from_slice(to);
    };
    patch(b"head", 18, &[0, 16]);
    patch(b"hhea", 4, &[0, 1, 255, 255, 0, 1]);
    fs::write(dir.join("tall.ttf"), tall).unwrap();
    let frame = |text: &str, font: &str, more: &str| {
        let src = format!("settings({{ size: [64, 36] }})\ntext('{text}', {{ font: '{font}'{more} }}).for(1)");
        fs::write(dir.join("edit.js"), src).unwrap();
        let out = Command::new("/usr/bin/time")
            .arg("-l")
            .arg(env!("CARGO_BIN_EXE_origami"))
            .args(["frame", "edit.js", "0", "still.png"])
            .current_dir(&dir)
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&out.stderr);
        let peak: u64 = said
            .lines()
            .find_map(|l| l.strip_suffix("peak memory footprint")?.trim().parse().ok())
            .unwrap();
        assert!(peak < 256 << 20, "{said}");
        out.status
            .success()
            .then(|| fs::read(dir.join("still.png")).unwrap())
            .ok_or(said.to_string())
    };
    let round = format!("/System/Library/Fonts/../../..{}/deep.ttf", dir.canonicalize().unwrap().display());
    for more in ["", ", outline: '#f00', outlineWidth: 4"] {
        let small = |font| frame("Ag\\0", font, &format!(", size: 30{more}")).unwrap();
        let plain = small("deep.ttf");
        assert_ne!(plain, small("good.ttf"));
        assert_eq!(plain, small(&round));
        let tall = frame("/", "tall.ttf", &format!(", size: 400{more}")).unwrap_err();
        assert!(tall.contains("over 16384 on a side"), "{tall}");
    }
    let _ = fs::remove_dir_all(&dir);
}

// origami frame refuses to write a still over a file the script reads, and writes it under a new name
#[test]
fn frames_keep_sources_safe() {
    let dir = env::temp_dir().join(format!("origami-engine-frame-{}", process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    for (input, file) in [("color=red:s=64x36:d=1", "pic.png"), ("color=blue:s=64x36:d=1", "v.mp4")] {
        let made = origami_lang::status(
            origami_lang::ffmpeg()
                .args(["-v", "error", "-f", "lavfi", "-i", input, "-frames:v", "1"])
                .arg(dir.join(file)),
        );
        assert!(made.unwrap().success());
    }
    std::os::unix::fs::symlink(dir.join("v.mp4"), dir.join("link.mp4")).unwrap();
    fs::write(
        dir.join("edit.js"),
        "settings({ size: [64, 36] })\nstack(image('pic.png').for(1),\n  video('v.mp4'))",
    )
    .unwrap();
    let before = [fs::read(dir.join("pic.png")).unwrap(), fs::read(dir.join("v.mp4")).unwrap()];
    let frame = |out: &str| {
        let made = Command::new(env!("CARGO_BIN_EXE_origami"))
            .arg("frame")
            .arg(dir.join("edit.js"))
            .arg("0")
            .arg(dir.join(out))
            .output()
            .unwrap();
        (made.status.success(), String::from_utf8_lossy(&made.stderr).into_owned())
    };
    for (out, line) in [("pic.png", 2), ("v.mp4", 3), ("link.mp4", 3)] {
        let (done, said) = frame(out);
        assert!(
            !done && said.contains("would overwrite") && said.contains(&format!("which line {line} reads")),
            "{said}"
        );
    }
    assert_eq!(
        [fs::read(dir.join("pic.png")).unwrap(), fs::read(dir.join("v.mp4")).unwrap()],
        before
    );
    assert!(frame("still.png").0 && dir.join("still.png").is_file());
    let _ = fs::remove_dir_all(&dir);
}

// origami frame at a time between two frames draws the nearer one, as the app and the export
// show it, so a child that starts between frames turns with its parent there, and a time in the
// last half frame draws the last frame
#[test]
fn frames_between_frames_are_the_nearer_one() {
    let dir = env::temp_dir().join(format!("origami-engine-between-{}", process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let still = |at: &str, t: &str| {
        let src = format!(
            "settings({{ size: [320, 180] }})\nconst e = empty().pos(0.5, 0.5).rotate(keys([2.06, 0], [2.51, 90]))\nstack(rect(150, 4).centered().pos(0.5, 0.5).parent(e){at}).for(4)"
        );
        fs::write(dir.join("edit.js"), src).unwrap();
        let made = Command::new(env!("CARGO_BIN_EXE_origami"))
            .arg("frame")
            .arg(dir.join("edit.js"))
            .arg(t)
            .arg(dir.join("still.png"))
            .output()
            .unwrap();
        assert!(made.status.success(), "{}", String::from_utf8_lossy(&made.stderr));
        fs::read(dir.join("still.png")).unwrap()
    };
    assert!(still("", "2.26") == still(".at(1.98).for(2)", "2.26"));
    assert!(still("", "3.99") == still("", "3.96"));
    let _ = fs::remove_dir_all(&dir);
}

// a script path that is not valid text gives a plain error instead of a crash
#[test]
fn odd_paths_are_errors() {
    use std::{ffi::OsStr, os::unix::ffi::OsStrExt};
    let odd = OsStr::from_bytes(b"/nowhere/x\xff.js");
    let out = Command::new(env!("CARGO_BIN_EXE_origami")).arg("ir").arg(odd).output().unwrap();
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(
        !out.status.success() && said.starts_with("Error: missing script: /nowhere/x"),
        "{said}"
    );
}
