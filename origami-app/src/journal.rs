use crate::{
    crash::{MARK, home, reply},
    pulse::MAC,
    release::VERSION,
};
use std::{
    env,
    fs::{self, OpenOptions},
    hash::{DefaultHasher, Hash, Hasher},
    io::Write,
    path::{Path, PathBuf},
    process::Command,
    sync::Mutex,
};

const TO: &str = "support@origami.video";
const FILE: u64 = 1 << 20;
const ENTRY: usize = 32 << 10;
const SAME: usize = 3;
const RUN: usize = 64;
pub const SPARE: usize = 8;

static SEEN: Mutex<Vec<u64>> = Mutex::new(vec![]);

pub fn path() -> PathBuf {
    home().join("Library/Logs/Origami/origami.log")
}

pub fn shown() -> PathBuf {
    let log = path();
    if log.is_file() {
        return log;
    }
    let dir = log.parent().unwrap_or(&log).to_path_buf();
    let _ = fs::create_dir_all(&dir);
    dir
}

pub fn quote(text: &str) -> String {
    let plain = |b: u8| b.is_ascii_alphanumeric() || b"-._~".contains(&b);
    text.bytes()
        .map(|b| if plain(b) { (b as char).to_string() } else { format!("%{b:02X}") })
        .collect()
}

fn letter(version: &str, mac: &str, chip: &str) -> String {
    let body = format!(
        "Origami {version}, macOS {mac}, {chip}\n\nWhat happened:\n\n\nWhat you expected:\n\n\n\
         Attaching the crash log helps: in Origami choose Help > Show Crash Log and drag origami.log \
         (in ~/Library/Logs/Origami) into this message. It can include names of your files, never your code.\n"
    );
    let subject = quote(&format!("Origami {version} bug report"));
    format!("mailto:{TO}?subject={subject}&body={}", quote(&body.replace('\n', "\r\n")))
}

pub fn mail() -> String {
    letter(VERSION, &MAC, env::consts::ARCH)
}

fn cut(text: &str, most: usize) -> &str {
    let end = (0..=most.min(text.len())).rev().find(|&i| text.is_char_boundary(i));
    &text[..end.unwrap_or(0)]
}

fn admit(seen: &mut Vec<u64>, what: &str, spare: usize) -> bool {
    let mut hash = DefaultHasher::new();
    what.hash(&mut hash);
    let key = hash.finish();
    let room = seen.len() < RUN + spare && seen.iter().filter(|k| **k == key).count() < SAME;
    if room {
        seen.push(key);
    }
    room
}

fn tidy(text: &str, home: &Path) -> String {
    text.replace(&*home.to_string_lossy(), "~").replace(MARK, "")
}

fn append(log: &Path, entry: &str) {
    let old = log.with_extension("log.old");
    let size = |p: &Path| fs::symlink_metadata(p).map_or(0, |m| m.len());
    let _ = log.parent().map(fs::create_dir_all);
    if size(log) + entry.len() as u64 > FILE {
        let _ = fs::rename(log, &old).or_else(|_| fs::remove_file(log));
    }
    if size(&old) > FILE {
        let _ = fs::remove_file(&old);
    }
    let _ = OpenOptions::new()
        .create(true)
        .append(true)
        .open(log)
        .and_then(|mut f| f.write_all(entry.as_bytes()));
}

fn whole(head: &str, rest: &str, end: &str, home: &Path) -> String {
    let (body, end) = (tidy(&format!("{head}\n{rest}"), home), cut(end, 512));
    format!("{}{end}", cut(&body, ENTRY - end.len()))
}

pub fn entry(log: &Path, what: &str, rest: &str, end: &str, spare: usize) {
    if SEEN.try_lock().map_or(spare > 0, |mut seen| admit(&mut seen, what, spare)) {
        let when = reply(&mut Command::new("/bin/date"));
        append(log, &whole(&format!("{when} {VERSION} {what}"), rest, end, &home()));
    }
}

pub fn log(what: &str) {
    entry(&path(), what, "", "", 0);
}

#[cfg(test)]
mod tests {
    use super::*;

    // the bug report opens a message to support with the versions filled in, and nothing else about the Mac
    #[test]
    fn writes_the_bug_report() {
        assert_eq!(quote("a b&c=d?é\r\n~x_1.2-3"), "a%20b%26c%3Dd%3F%C3%A9%0D%0A~x_1.2-3");
        let url = letter("1.2.3", "15.1", "aarch64");
        let head = "mailto:support@origami.video?subject=Origami%201.2.3%20bug%20report&body=Origami%201.2.3%2C%20macOS%2015.1%2C%20aarch64%0D%0A%0D%0AWhat%20happened%3A%0D%0A";
        assert!(url.starts_with(head), "{url}");
        assert!(url.contains("What%20you%20expected%3A") && url.contains("Help%20%3E%20Show%20Crash%20Log"));
        let (to, rest) = url.split_once('?').unwrap();
        assert!(to == format!("mailto:{TO}") && rest.matches('&').count() == 1 && rest.matches('=').count() == 2);
        let safe = |b: u8| b.is_ascii_alphanumeric() || b"-._~%&=".contains(&b);
        assert!(rest.bytes().all(safe) && !url.contains("Users") && url.len() < 1000);
        assert!(mail().contains(&format!("Origami%20{VERSION}%2C%20macOS%20")));
    }

    // the logs never take more than two megabytes of disk, however long one entry is and however often the app
    // crashes, and an older, bigger log is brought under the limit by the next entry
    #[test]
    fn the_log_stays_small() {
        let dir = crate::tests::scratch("journal");
        let (log, old) = (dir.join("origami.log"), dir.join("origami.log.old"));
        let size = |p: &Path| fs::metadata(p).map_or(0, |m| m.len());
        let huge = "é".repeat(ENTRY);
        for launch in 0..200 {
            let crash = whole(&format!("crash on launch {launch}"), &huge, "\u{1e}a.rs:1:1\tpanic\n", &dir);
            append(&log, &crash);
            assert!(size(&log) <= FILE && size(&old) <= FILE);
        }
        assert!(size(&old) > FILE / 2 && size(&log) > 0);
        let kept = fs::read_to_string(&log).unwrap();
        assert!(kept.ends_with("\u{1e}a.rs:1:1\tpanic\n") && kept.split_terminator("panic\n").all(|e| e.len() < ENTRY));
        fs::write(&log, vec![b'x'; 5 << 20]).unwrap();
        fs::write(&old, vec![b'x'; 5 << 20]).unwrap();
        append(&log, "after an older version\n");
        assert!(size(&log) < 200 && size(&old) == 0);
        fs::remove_file(&log).unwrap();
        fs::create_dir_all(&old).unwrap();
        fs::write(&log, vec![b'x'; FILE as usize]).unwrap();
        append(&log, "fits\n");
        assert_eq!(size(&log), 5);
        append(&dir.join("origami.log/under/a/file"), "nowhere to write\n");
    }

    // one run writes the same message at most three times and at most 64 errors in all, with room kept for a crash
    #[test]
    fn repeats_are_dropped() {
        let mut seen = vec![];
        let told: Vec<bool> = (0..5).map(|_| admit(&mut seen, "export failed", 0)).collect();
        assert_eq!(told, [true, true, true, false, false]);
        let many = (0..200).filter(|n| admit(&mut seen, &format!("frame {n} failed"), 0)).count();
        assert_eq!((many, seen.len()), (RUN - 3, RUN));
        let crashes = (0..200).filter(|n| admit(&mut seen, &format!("panicked {n}"), SPARE)).count();
        assert_eq!((crashes, seen.len()), (SPARE, RUN + SPARE));
    }

    // an entry names the home folder only as ~ and is cut at a whole character
    #[test]
    fn entries_are_tidied() {
        let said = tidy("save failed: /Users/me/Films/a.js\u{1e} and /Users/me", Path::new("/Users/me"));
        assert_eq!(said, "save failed: ~/Films/a.js and ~");
        assert_eq!((cut("héllo", 2), cut("héllo", 3), cut("hi", 9), cut("é", 1)), ("h", "hé", "hi", ""));
    }
}
