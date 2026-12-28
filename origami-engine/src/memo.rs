use lru::LruCache;
use origami_lang::{load, save};
use std::{
    fs,
    os::unix::fs::{DirBuilderExt, MetadataExt},
    path::{Path, PathBuf},
    process::Command,
    sync::{
        LazyLock, Mutex,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
    thread,
    time::Duration,
};

const CAP: usize = 4 << 20;

type Memo = LruCache<String, String>;

static MEMO: LazyLock<Mutex<Memo>> = LazyLock::new(|| Mutex::new(read(&load(&file()).unwrap_or_default())));
static FRESH: AtomicBool = AtomicBool::new(false);

pub fn home() -> PathBuf {
    #[cfg(test)]
    return crate::tests::MINE.join("home");
    #[cfg(not(test))]
    std::env::home_dir()
        .filter(|h| h.is_absolute())
        .unwrap_or_else(|| "/var/empty".into())
}

fn file() -> PathBuf {
    home().join("Library/Caches/Origami/media.json")
}

pub fn films() -> PathBuf {
    home().join("Library/Caches/Origami/3d")
}

pub fn backs() -> PathBuf {
    home().join("Library/Caches/Origami/reverse")
}

fn turned() -> impl Iterator<Item = PathBuf> {
    fs::read_dir(backs()).into_iter().flatten().flatten().map(|e| e.path())
}

pub fn made() -> impl Iterator<Item = PathBuf> {
    fs::read_dir(films()).into_iter().flatten().flatten().map(|e| e.path())
}

fn read(text: &str) -> Memo {
    let mut memo = Memo::unbounded();
    for (key, told) in serde_json::from_str::<Vec<(String, String)>>(text).unwrap_or_default() {
        memo.put(key, told);
    }
    memo
}

fn write(memo: &mut Memo) -> String {
    let mut size = 0;
    let fits = |(key, told): &(&String, &String)| {
        size += key.len() + told.len();
        size <= CAP
    };
    let keep = memo.iter().take_while(fits).count();
    while memo.len() > keep {
        memo.pop_lru();
    }
    serde_json::to_string(&memo.iter().rev().collect::<Vec<_>>()).unwrap_or_default()
}

fn stamp(path: &Path) -> Option<String> {
    let m = fs::metadata(path).ok()?;
    let times = [m.mtime(), m.mtime_nsec(), m.ctime(), m.ctime_nsec()];
    Some(format!("{} {} {} {times:?}", m.dev(), m.ino(), m.size()))
}

pub fn key(cmd: &Command, src: &str) -> Option<String> {
    let (tool, src) = (Path::new(cmd.get_program()), Path::new(src));
    let args: Vec<_> = cmd.get_args().collect();
    let stamps = format!("{args:?}\n{}\n{}\n{}", stamp(src)?, tool.display(), stamp(tool)?);
    Some(stamps).filter(|_| src.is_absolute())
}

pub fn memo(key: Option<String>, make: impl FnOnce() -> (String, bool)) -> String {
    let known = key.as_ref().and_then(|k| MEMO.lock().unwrap().get(k).cloned());
    known.unwrap_or_else(|| {
        let (told, keep) = make();
        if let Some(key) = key.filter(|_| keep) {
            MEMO.lock().unwrap().put(key, told.clone());
            if !FRESH.swap(true, Relaxed) {
                thread::spawn(|| {
                    thread::sleep(Duration::from_secs(2));
                    store();
                });
            }
        }
        told
    })
}

pub fn remembered() -> u64 {
    let films: u64 = made().chain(turned()).filter_map(|f| f.metadata().ok()).map(|m| m.len()).sum();
    fs::metadata(file()).map_or(0, |m| m.len()) + films
}

pub fn forget() {
    MEMO.lock().unwrap().clear();
    let _ = fs::remove_file(file());
    let whole = |f: &PathBuf| !f.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.'));
    made().chain(turned().filter(whole)).for_each(|f| drop(fs::remove_file(f)));
}

pub fn store() {
    if !FRESH.swap(false, Relaxed) {
        return;
    }
    let text = write(&mut MEMO.lock().unwrap());
    let file = file();
    let _ = file.parent().map(|d| fs::DirBuilder::new().recursive(true).mode(0o700).create(d));
    let _ = save(&file, text);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::scratch;

    fn asked(dir: &Path) -> Option<String> {
        key(Command::new(dir.join("tool")).arg("-i"), &dir.join("a.mp4").to_string_lossy())
    }

    // what was learned about a media file is remembered, so the file is only examined once
    #[test]
    fn kept_answers_are_not_asked_twice() {
        let dir = scratch("memo-hit");
        ["tool", "a.mp4"].iter().for_each(|f| fs::write(dir.join(f), "one").unwrap());
        let mut asks = 0;
        let mut ask = |keep| {
            memo(asked(&dir), || {
                asks += 1;
                (asks.to_string(), keep)
            })
        };
        assert_eq!([ask(false), ask(true), ask(true)], ["1", "2", "2"]);
    }

    // a media file that was replaced or deleted is examined again instead of trusting what was remembered
    #[test]
    fn changed_files_and_tools_ask_again() {
        let dir = scratch("memo-miss");
        ["tool", "a.mp4"].iter().for_each(|f| fs::write(dir.join(f), "one").unwrap());
        let first = asked(&dir).unwrap();
        assert_eq!(asked(&dir).unwrap(), first);
        fs::write(dir.join("a.mp4"), "two").unwrap();
        let second = asked(&dir).unwrap();
        fs::write(dir.join("tool"), "two").unwrap();
        let third = asked(&dir).unwrap();
        assert!(first != second && second != third);
        fs::remove_file(dir.join("a.mp4")).unwrap();
        assert!(asked(&dir).is_none() && key(&Command::new(dir.join("tool")), "tool").is_none());
    }

    // a damaged cache file on disk is treated as empty instead of crashing
    #[test]
    fn broken_cache_files_are_ignored() {
        let mut memo = read(r#"[["a","1"],["b","2"]]"#);
        assert_eq!(memo.len(), 2);
        let whole = write(&mut memo);
        for text in [
            "",
            "\0\u{1}",
            &whole[..whole.len() - 3],
            r#"{"a":"1"}"#,
            r#"[["a",1]]"#,
            r#"[["a"]]"#,
        ] {
            assert_eq!(read(text).len(), 0);
        }
    }

    // the cache file on disk stays under its size limit by forgetting what was used longest ago
    #[test]
    fn old_answers_are_dropped_at_the_limit() {
        let mut memo = Memo::unbounded();
        (0..6).for_each(|i| drop(memo.put(i.to_string(), "x".repeat(CAP / 4))));
        memo.get("2");
        let text = write(&mut memo);
        let kept = |memo: &Memo| memo.iter().map(|e| e.0.clone()).collect::<Vec<_>>();
        assert!(text.len() < CAP + 64 && kept(&memo) == ["2", "5", "4"]);
        assert_eq!(kept(&read(&text)), kept(&memo));
    }
}
