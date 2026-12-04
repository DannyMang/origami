use crate::{Look, Preview, footprint, guard, render, shell, wait};
use anyhow::{Result, bail};
use std::{env, io::Write, process::Stdio};

unsafe extern "C" {
    fn getrlimit(what: i32, limit: *mut u64) -> i32;
    fn setrlimit(what: i32, limit: *const u64) -> i32;
}

pub fn widen() {
    let mut files = [0u64; 2];
    if unsafe { getrlimit(8, files.as_mut_ptr()) } == 0 {
        files[0] = files[0].max(files[1].min(10240));
        unsafe { setrlimit(8, files.as_ptr()) };
    }
}

pub fn cli() -> Result<()> {
    widen();
    origami_lang::serve(footprint);
    let args: Vec<String> = env::args_os().skip(1).map(|a| a.to_string_lossy().into()).collect();
    let flag = |f: &str| args.iter().any(|a| a == f);
    let pos: Vec<&str> = args.iter().map(String::as_str).filter(|a| !a.starts_with("--")).collect();
    let read = |script: &str| {
        let tl = origami_lang::eval(script.as_ref(), flag("--relock"), footprint)?;
        if !tl.note.is_empty() {
            eprintln!("{}", tl.note);
        }
        anyhow::Ok(tl)
    };
    match pos[..] {
        ["ir", script] => println!(
            "{}",
            serde_json::to_string_pretty(&origami_lang::eval(script.as_ref(), true, footprint)?)?
        ),
        ["render", script, out] => {
            let tl = read(script)?;
            if flag("--dry-run") {
                println!("{}", shell(&tl, out, &Default::default()));
            } else {
                render(&tl, out, &Default::default(), |p| eprint!("\r{:3.0}%", p * 100.))?;
                eprintln!();
            }
        }
        ["frame", script, t, out] => {
            let tl = read(script)?;
            guard(&tl, out)?;
            let (size, calm) = (format!("{}x{}", tl.size.0, tl.size.1), origami_lang::lost());
            let look = [
                ("--view=free", Look::Free(-35., -20.)),
                ("--view=top", Look::Top),
                ("--view=front", Look::Front),
                ("--view=side", Look::Side),
            ];
            let mut preview = Preview::default();
            preview.look = look.into_iter().find(|l| flag(l.0)).map(|l| l.1);
            preview.wait = true;
            let t: f64 = t.parse()?;
            if preview.look.is_none() {
                wait(&tl, (t, t), |_, _| {})?;
            }
            let px = preview.frame(&tl, t, (tl.size.0 as usize, tl.size.1 as usize));
            if origami_lang::lost() != calm {
                bail!("could not draw the frame at {t} seconds: reading the media took too long while the Mac was busy: try again");
            }
            let mut child = origami_lang::start(
                origami_lang::ffmpeg()
                    .args([
                        "-v",
                        "error",
                        "-f",
                        "rawvideo",
                        "-pixel_format",
                        "bgra",
                        "-video_size",
                        &size,
                        "-i",
                        "-",
                        "-y",
                        out,
                    ])
                    .stdin(Stdio::piped()),
            )?;
            child.stdin.take().unwrap().write_all(&px)?;
            if !child.wait()?.success() {
                bail!("could not write {out}");
            }
        }
        _ => bail!(
            "usage: origami render <script> <out.mp4> [--dry-run] [--relock] | origami frame <script> <seconds> <out.png> [--view=free|top|front|side] | origami ir <script>"
        ),
    }
    Ok(())
}
