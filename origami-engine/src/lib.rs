mod audio;
mod cast;
mod cli;
mod diff;
mod export;
mod fx;
mod grade;
mod guide;
mod lut;
pub mod marks;
mod mcp;
mod memo;
mod mic;
mod model;
pub mod notes;
mod pixels;
mod place;
mod preview;
mod rewind;
mod shade;
mod shape;
mod space;
mod text;
mod timing;

pub use audio::{Player, output, outputs};
pub use cli::cli;
pub use diff::diff;
pub use export::{Codec, Opts, cease, guard, halt, render, shell, sized};
pub use guide::{DEFS, GUIDES, guide};
pub use mcp::still;
pub use memo::{forget, remembered};
pub use mic::{Mic, inputs};
pub use model::{Film, film, look, plugin, wait};
pub use origami_lang::NEEDS;
pub use place::{between, cut, footprint, held, level, opens, passed, place, seat};
pub use preview::{Preview, near, peaks, pressure, thumb, warm};
pub use space::{Look, corners};
pub use text::{fontless, glyphs, tone};

#[cfg(test)]
mod tests {
    use crate::{
        cast::{Mips, Sheet},
        space::{Eye, Flat},
    };
    use origami_lang::{Clip, Timeline, ffmpeg, output, status};
    use std::{
        fs,
        path::{Path, PathBuf},
        sync::{LazyLock, RwLock},
        thread,
        time::{Duration, Instant},
    };

    pub static TIDY: RwLock<()> = RwLock::new(());

    pub fn clip(kind: &str, more: &str) -> Clip {
        let base = r##""src":"","w":40,"h":20,"start":0,"end":1,"src_in":0,"speed":1,"z":0,"scale":1,"pos":[null,null],
            "gain":1,"fade":[0,0],"label":"","line":1,"video":true,"audio":false,"size":6,"color":"#ff000080","opacity":1,"rotate":0,"shown":1"##;
        serde_json::from_str(&format!("{{\"kind\":\"{kind}\",{base}{more}}}")).unwrap()
    }

    unsafe extern "C" {
        fn kill(pid: i32, sig: i32) -> i32;
    }

    pub static MINE: LazyLock<PathBuf> = LazyLock::new(|| {
        let all = std::env::temp_dir().join("origami-engine");
        for old in fs::read_dir(&all).into_iter().flatten().flatten() {
            let pid = old.file_name().to_string_lossy().parse().unwrap_or(0);
            if unsafe { kill(pid, 0) } != 0 {
                let _ = fs::remove_dir_all(old.path());
            }
        }
        all.join(std::process::id().to_string())
    });

    pub fn scratch(name: &str) -> PathBuf {
        static WATCHER: std::sync::Once = std::sync::Once::new();
        WATCHER.call_once(|| {
            if std::env::var_os("GITHUB_ACTIONS").is_some() || std::env::var_os("HANG_AFTER").is_some() {
                thread::spawn(|| {
                    let secs = std::env::var("HANG_AFTER").ok().and_then(|s| s.parse().ok()).unwrap_or(900);
                    thread::sleep(Duration::from_secs(secs));
                    let me = std::process::id().to_string();
                    for (tool, args) in [
                        ("ps", vec!["axo", "pid,ppid,stat,etime,command"]),
                        ("sample", vec![&me, "2", "-mayDie"]),
                    ] {
                        let said = std::process::Command::new(tool).args(args).output().unwrap().stdout;
                        std::io::Write::write_all(&mut std::io::stderr(), &said).unwrap();
                    }
                    std::process::exit(7);
                });
            }
        });
        let dir = MINE.join(name);
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    pub fn timeline(fps: u32, size: (u32, u32), duration: f64, clips: Vec<Clip>) -> Timeline {
        Timeline {
            fps,
            size,
            duration,
            clips,
            ..Default::default()
        }
    }

    pub fn script(dir: &Path, src: &str) -> Timeline {
        fs::write(dir.join("edit.js"), src).unwrap();
        origami_lang::eval(&dir.join("edit.js"), false, crate::footprint).unwrap()
    }

    pub fn until(mut done: impl FnMut() -> bool) {
        let from = Instant::now();
        while !done() && from.elapsed() < Duration::from_secs(30) {
            thread::sleep(Duration::from_millis(10));
        }
    }

    pub fn grays(file: &str) -> Vec<u8> {
        let args = ["-v", "error", "-i", file, "-f", "rawvideo", "-pix_fmt", "gray", "-"];
        output(ffmpeg().args(args)).unwrap().stdout
    }

    pub fn eye(iris: f64) -> Eye {
        Eye {
            view: [[1., 0., 0., -160.], [0., 1., 0., -90.], [0., 0., 1., 400.]],
            zoom: 400.,
            focus: 400.,
            iris,
            lens: 50.,
        }
    }

    pub fn sheet(mips: &Mips, back: Flat, span: [usize; 4]) -> Sheet<'_> {
        Sheet {
            mips,
            depth: None,
            casts: false,
            takes: 0,
            back,
            span,
            alpha: 1.,
            mul: false,
            cut: None,
            nth: 0,
            part: None,
        }
    }

    pub fn film(out: &Path, src: &str, more: &[&str]) {
        let made = status(ffmpeg().args(["-v", "error", "-y", "-f", "lavfi", "-i", src]).args(more).arg(out));
        assert!(made.unwrap().success());
    }
}
