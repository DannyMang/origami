use crate::memo::{backs, key};
use origami_lang::{ffmpeg, status};
use std::{
    collections::HashMap,
    fs::{self, DirBuilder, File, FileTimes},
    hash::{DefaultHasher, Hash, Hasher},
    io::{self, BufWriter, Write},
    os::unix::fs::{DirBuilderExt, FileExt},
    path::{Path, PathBuf},
    process::{self, Command},
    sync::{Arc, LazyLock, Mutex},
    time::{Duration, SystemTime},
};

const ROOM: u64 = 4 << 30;
static TURNS: LazyLock<Mutex<HashMap<PathBuf, Arc<Mutex<()>>>>> = LazyLock::new(Mutex::default);

fn flip(plain: &Path, part: &Path) -> io::Result<()> {
    let (from, mut to) = (File::open(plain)?, BufWriter::new(File::create(part)?));
    let (mut left, mut buf) = (from.metadata()?.len() / 8 * 8, vec![0; 1 << 20]);
    while left > 0 {
        let n = (left as usize).min(buf.len());
        left -= n as u64;
        from.read_exact_at(&mut buf[..n], left)?;
        buf[..n].rchunks_exact(8).try_for_each(|frame| to.write_all(frame))?;
    }
    to.flush()
}

fn evict(dir: &Path, kept: &Path) {
    let day = Duration::from_secs(86400);
    let aged = |p: PathBuf| {
        let m = p.metadata().ok()?;
        let left = p.file_name()?.to_str()?.starts_with('.') && m.modified().ok()?.elapsed().ok()? > day;
        if left {
            let _ = fs::remove_file(&p);
        }
        Some((m.accessed().ok()?, m.len(), p)).filter(|_| !left)
    };
    let mut all: Vec<_> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| aged(e.path()))
        .collect();
    let mut held: u64 = all.iter().map(|f| f.1).sum();
    all.sort();
    let idle = |at: &SystemTime| at.elapsed().is_ok_and(|d| d > Duration::from_secs(3600));
    for (_, len, p) in all.into_iter().filter(|f| f.2 != kept && idle(&f.0)) {
        if held > ROOM {
            let _ = fs::remove_file(p);
            held -= len;
        }
    }
}

fn kept(key: Option<String>, kind: &str, make: impl FnOnce(&Path) -> io::Result<()>) -> io::Result<PathBuf> {
    let mut h = DefaultHasher::new();
    key.ok_or(io::ErrorKind::NotFound)?.hash(&mut h);
    let (dir, name) = (backs(), format!("{:016x}", h.finish()));
    let out = dir.join(format!("{name}.{kind}"));
    let turn = TURNS.lock().unwrap().entry(out.clone()).or_default().clone();
    let _turn = turn.lock().unwrap();
    if let Ok(f) = File::open(&out) {
        let _ = f.set_times(FileTimes::new().set_accessed(SystemTime::now()));
        return Ok(out);
    }
    DirBuilder::new().recursive(true).mode(0o700).create(&dir)?;
    let part = dir.join(format!(".{name}.{}.{kind}", process::id()));
    let made = make(&part).and_then(|_| fs::rename(&part, &out));
    let _ = fs::remove_file(&part);
    made?;
    evict(&dir, &out);
    Ok(out)
}

fn run(cmd: &mut Command) -> io::Result<()> {
    match status(cmd)?.success() {
        true => Ok(()),
        false => Err(io::Error::other("ffmpeg could not read it")),
    }
}

pub fn reversed(src: &str, args: &[String]) -> io::Result<PathBuf> {
    let mut cmd = ffmpeg();
    cmd.args(["-v", "error", "-nostdin"]).args(args);
    kept(key(&cmd, src), "pcm", |part| {
        let plain = part.with_extension("plain");
        let made = run(cmd.args(["-f", "f32le", "-y"]).arg(&plain)).and_then(|_| flip(&plain, part));
        let _ = fs::remove_file(&plain);
        made
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        memo::{forget, remembered},
        tests::{TIDY, film, scratch},
    };
    use origami_lang::output;

    // four seconds of sound, more than one chunk, come back sample for sample in the opposite order with left
    // and right kept in place; asking again returns the same file without making it anew, a changed range
    // makes another, and clearing the media cache removes them
    #[test]
    fn sound_is_turned_round_once() {
        let _tidy = TIDY.write();
        let dir = scratch("rewind");
        let src = dir.join("s.wav").to_string_lossy().to_string();
        film(Path::new(&src), "aevalsrc='sin(t*t*900)|t/8':s=48000:d=4", &[]);
        let args = |from: &str| ["-ss", from, "-i", &src, "-ar", "48000", "-ac", "2"].map(String::from);
        let plain = output(ffmpeg().args(["-v", "error"]).args(args("0")).args(["-f", "f32le", "-"]))
            .unwrap()
            .stdout;
        let file = reversed(&src, &args("0")).unwrap();
        let (back, made) = (fs::read(&file).unwrap(), file.metadata().unwrap().modified().unwrap());
        assert_eq!(plain.len(), 4 * 48000 * 8);
        assert!(back.chunks(8).eq(plain.rchunks(8)));
        assert_eq!(reversed(&src, &args("0")).unwrap(), file);
        assert_eq!(file.metadata().unwrap().modified().unwrap(), made);
        let part = reversed(&src, &args("1")).unwrap();
        assert!(part != file && part.metadata().unwrap().len() == 3 * 48000 * 8);
        assert!(
            fs::read_dir(backs())
                .unwrap()
                .flatten()
                .all(|e| e.path().extension().is_some_and(|x| x == "pcm"))
        );
        assert!(remembered() >= 7 * 48000 * 8);
        forget();
        assert!(!file.exists() && !part.exists());
    }
}
