use crate::output;
use std::{
    fs,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    process::{self, Command},
    sync::{Mutex, OnceLock, PoisonError},
};

pub const UNTRUSTED: &str = "the installed 3D plugin is not signed by Origami: get it again in Settings, under Plugins";

type Stamp = (PathBuf, u64, u64, u64, i64, i64, i64, i64);

static TEAM: OnceLock<Option<String>> = OnceLock::new();
static SEEN: Mutex<Option<(Stamp, bool)>> = Mutex::new(None);

fn team(said: &str, done: bool) -> Option<Option<String>> {
    let id = said.lines().rev().find_map(|l| l.strip_prefix("TeamIdentifier="));
    let shaped = |id: &str| id.len() == 10 && id.bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit());
    match (done, id) {
        (true, Some("not set")) => Some(None),
        (true, Some(id)) if shaped(id) => Some(Some(id.into())),
        (false, _) if said.trim_end().ends_with(": code object is not signed at all") => Some(None),
        _ => None,
    }
}

fn ask(pid: u32) -> Option<Option<String>> {
    let said = output(Command::new("/usr/bin/codesign").arg("-dv").arg(pid.to_string())).ok()?;
    team(&String::from_utf8_lossy(&said.stderr), said.status.success())
}

fn rule(team: &str) -> String {
    format!(
        "=identifier \"video.origami.app.3d\" and anchor apple generic and certificate 1[field.1.2.840.113635.100.6.2.6] exists \
         and certificate leaf[field.1.2.840.113635.100.6.1.13] exists and certificate leaf[subject.OU] = \"{team}\""
    )
}

fn signed(tool: &Path, team: &str) -> Option<bool> {
    let check = output(
        Command::new("/usr/bin/codesign")
            .args(["--verify", "--strict", "-R", &rule(team)])
            .arg(tool),
    )
    .ok()?;
    check.status.code().map(|c| c == 0)
}

fn stamp(tool: &Path) -> Option<Stamp> {
    let m = fs::metadata(tool).ok()?;
    Some((
        tool.into(),
        m.dev(),
        m.ino(),
        m.len(),
        m.mtime(),
        m.mtime_nsec(),
        m.ctime(),
        m.ctime_nsec(),
    ))
}

fn vouched(tool: &Path, team: &str) -> bool {
    let Some(id) = stamp(tool) else {
        return false;
    };
    let mut seen = SEEN.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((s, ok)) = &*seen
        && *s == id
    {
        return *ok;
    }
    let ok = signed(tool, team).filter(|_| stamp(tool).as_ref() == Some(&id));
    *seen = ok.map(|ok| (id, ok));
    ok == Some(true)
}

pub fn trusted(tool: &Path) -> bool {
    let team = match TEAM.get() {
        Some(team) => Some(team),
        None => ask(process::id()).map(|t| TEAM.get_or_init(|| t)),
    };
    team.is_some_and(|t| t.as_deref().is_none_or(|t| vouched(tool, t)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{env, fs::FileTimes, io::Write};

    // the app's team is taken only from a clear answer about the running program, and any other answer trusts no plugin
    #[test]
    fn the_team_comes_only_from_a_clear_answer() {
        let shown =
            |path: &str, id: &str| format!("Executable={path}\nIdentifier=video.origami.app\nTeamIdentifier={id}\nSealed Resources=none\n");
        let (real, ours) = (
            "/Applications/Origami.app/Contents/MacOS/origami-app",
            Some(Some("ABCDE12345".into())),
        );
        assert_eq!(team(&shown(real, "ABCDE12345"), true), ours);
        assert_eq!(team(&shown(real, "not set"), true), Some(None));
        for planted in ["not set", "ZZZZZ99999"] {
            assert_eq!(
                team(&shown(&format!("/a\nTeamIdentifier={planted}\nb/origami-app"), "ABCDE12345"), true),
                ours
            );
        }
        for odd in ["", "abcde12345", "ABCDE1234", "ABCDE123456", "ABCDE 1234", "A\" or true"] {
            assert_eq!(team(&shown(real, odd), true), None, "{odd}");
        }
        assert_eq!(team(&shown(real, "ABCDE12345"), false), None);
        assert_eq!(team("Executable=/a\nIdentifier=a\n", true), None);
        assert_eq!(team("4242: code object is not signed at all\n", false), Some(None));
        for failed in ["4242: No such file or directory\n", "4242: No such process\n", ""] {
            assert_eq!(team(failed, false), None, "{failed}");
        }
        assert_eq!(ask(process::id()), Some(None));
        let mut gone = Command::new("/usr/bin/true").spawn().unwrap();
        gone.wait().unwrap();
        assert_eq!(ask(gone.id()), None);
    }

    // a signed app runs only a 3d plugin its own team signed under the plugin's name, checked again when the file changes
    #[test]
    fn plugins_need_the_apps_own_team() {
        let compiled = output(Command::new("/usr/bin/csreq").args(["-r", &rule("ABCDE12345"), "-t"])).unwrap();
        assert!(compiled.status.success());
        let script = include_str!("../../plugin.sh").replace("\\\"", "\"").replace("$team", "ABCDE12345");
        assert!(script.contains(&rule("ABCDE12345")));
        let dir = crate::tests::scratch("plugin-team");
        let (me, copy, text) = (env::current_exe().unwrap(), dir.join("origami-3d"), dir.join("text"));
        fs::copy("/bin/ls", &copy).unwrap();
        let adhoc = output(
            Command::new("/usr/bin/codesign")
                .args(["-fs", "-", "--identifier", "video.origami.app.3d"])
                .arg(&copy),
        );
        assert!(adhoc.unwrap().status.success());
        fs::write(&text, "#!/bin/sh\necho 0.1.0\n").unwrap();
        for tool in [Path::new("/bin/ls"), &me, &copy, &text] {
            assert_eq!(signed(tool, "ABCDE12345"), Some(false), "{tool:?}");
            assert!(!vouched(tool, "ABCDE12345"), "{tool:?}");
        }
        assert!(!vouched(&dir.join("gone"), "ABCDE12345") && trusted(&text));
        let vouch = |f: &Path| *SEEN.lock().unwrap() = Some((stamp(f).unwrap(), true));
        vouch(&text);
        assert!(vouched(&text, "ABCDE12345"));
        fs::OpenOptions::new().append(true).open(&text).unwrap().write_all(b"\n").unwrap();
        assert!(!vouched(&text, "ABCDE12345"));
        vouch(&text);
        let (twin, when) = (dir.join("twin"), fs::metadata(&text).unwrap().modified().unwrap());
        let backdate = |f: &Path| {
            fs::File::options()
                .write(true)
                .open(f)
                .unwrap()
                .set_times(FileTimes::new().set_modified(when))
                .unwrap()
        };
        fs::copy(&text, &twin).unwrap();
        backdate(&twin);
        fs::rename(&twin, &text).unwrap();
        assert!(!vouched(&text, "ABCDE12345"));
        vouch(&text);
        let was = stamp(&text).unwrap();
        fs::write(&text, fs::read_to_string(&text).unwrap().replace("0.1.0", "0.2.0")).unwrap();
        backdate(&text);
        let now = stamp(&text).unwrap();
        assert_eq!((was.1, was.2, was.3, was.4, was.5), (now.1, now.2, now.3, now.4, now.5));
        assert!(!vouched(&text, "ABCDE12345"));
    }
}
