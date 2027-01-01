use crate::{Look, Opts, Preview, footprint, guard, marks, memo::store, notes, render, shell, wait};
use anyhow::{Result, anyhow, bail};
use std::{env, fs, io::Write, path::Path, process::Stdio};

pub fn cli() -> Result<()> {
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
            let (tl, opts) = (read(script)?, Opts::named(out));
            if flag("--dry-run") {
                println!("{}", shell(&tl, out, &opts));
            } else {
                let said = render(&tl, out, &opts, |p| eprint!("\r{:3.0}%", p * 100.))?;
                eprintln!();
                said.iter().for_each(|n| eprintln!("{n}"));
                let (text, script) = (origami_lang::load(script.as_ref())?, fs::canonicalize(script)?);
                let round = notes::rounds(&notes::kept(&script, "rounds")).into_iter().rfind(|r| r.text == text);
                marks::stamp(out, &text, round.map(|r| r.n), &tl, &opts)?;
            }
        }
        ["mcp", script] => crate::mcp::mcp(script)?,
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
            (preview.wait, preview.once) = (true, true);
            let t: f64 = t
                .parse()
                .map_err(|_| anyhow!("the time {t:?} is not a number: origami frame takes it in seconds, like 1 or 1.5"))?;
            if !(0. ..=tl.duration + 1e-6).contains(&t) {
                let long = (tl.duration * 1e3).round() / 1e3;
                bail!("{t} s is outside the timeline, which is {long} s long");
            }
            let fps = tl.fps as f64;
            let at = (t * fps).round().min((tl.duration * fps - 1e-6).ceil() - 1.).max(0.) / fps;
            if preview.look.is_none() {
                wait(&tl, (at, at), |_, _| {})?;
            }
            let px = preview.frame(&tl, at, (tl.size.0 as usize, tl.size.1 as usize));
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
        ["notes", "import", file, ref rest @ ..] => {
            let script = fs::canonicalize(rest.first().copied().unwrap_or("edit.js"))?;
            let named = |f: &str| args.iter().find_map(|a| a.strip_prefix(f));
            let (files, rate) = (
                ["comments", "placed", "rounds"].map(|w| notes::kept(&script, w)),
                named("--fps=").map(str::parse).transpose()?,
            );
            let took = marks::import(
                &script,
                file.as_ref(),
                named("--export=").map(Path::new),
                rate,
                [&files[0], &files[1], &files[2]],
            )?;
            println!("{}", took.told(file));
        }
        ["notes", "export", script, ref rest @ ..] => {
            let (tl, script) = (read(script)?, fs::canonicalize(script)?);
            let format = args
                .iter()
                .find_map(|a| a.strip_prefix("--format="))
                .or(rest.iter().copied().find(|a| *a != "--format"));
            let rows = notes::lines(&origami_lang::load(&script)?);
            let based = origami_lang::load(&notes::kept(&script, "placed")).map_or_else(|_| rows.clone(), |t| notes::lines(&t));
            let mut all = notes::read(&notes::kept(&script, "comments"));
            notes::follow(&mut all, &based, &rows, &tl);
            print!("{}", marks::write(&all, &tl, format.unwrap_or("csv"))?);
        }
        _ => bail!(
            "usage: origami render <script> <out.mp4|.m4a|.wav|.mp3> [--dry-run] [--relock] | origami frame <script> <seconds> <out.png> [--view=free|top|front|side] | origami ir <script> | origami mcp <script> | origami notes import <file> [script] [--export=<video>] [--fps=<rate>] | origami notes export <script> [--format csv|edl|fcpxml]"
        ),
    }
    store();
    Ok(())
}
