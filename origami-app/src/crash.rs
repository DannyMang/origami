use crate::{Origami, journal, prefs::Prefs, pulse};
use gpui::{Context, EntityId};
use std::{
    backtrace::Backtrace,
    collections::BTreeMap,
    env, fs,
    future::{Ready, ready},
    os::unix::ffi::OsStrExt,
    panic,
    path::{Path, PathBuf},
    process::Command,
    sync::Mutex,
    thread,
    time::Duration,
};

pub static UNSAVED: Mutex<BTreeMap<EntityId, Option<(PathBuf, String)>>> = Mutex::new(BTreeMap::new());
pub const MARK: char = '\u{1e}';

pub fn home() -> PathBuf {
    match cfg!(test) {
        true => env::temp_dir().join(format!("origami-home-test-{}", std::process::id())),
        false => env::home_dir().filter(|h| h.is_absolute()).unwrap_or_else(|| "/var/empty".into()),
    }
}

pub fn reply(cmd: &mut Command) -> String {
    origami_lang::output(cmd)
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default()
}

pub fn kept(script: &Path, what: &str) -> PathBuf {
    let key = script
        .as_os_str()
        .as_bytes()
        .iter()
        .fold(0xcbf29ce484222325, |h: u64, b| (h ^ *b as u64).wrapping_mul(0x100000001b3));
    home()
        .join("Library/Application Support/Origami")
        .join(what)
        .join(format!("{key:016x}"))
}

pub fn spare(script: &Path) -> PathBuf {
    kept(script, "recovered")
}

fn stash(script: &Path, text: &str) {
    let spare = spare(script);
    let _ = spare.parent().map(fs::create_dir_all);
    if let Err(e) = origami_lang::save(&spare, format!("{}\0{text}", script.to_string_lossy())) {
        journal::log(&format!("unsaved code was not backed up: {e}"));
    }
}

pub fn mind(kept: &mut Option<(PathBuf, String)>, now: Option<(PathBuf, String)>) {
    match (&now, &*kept) {
        _ if *kept == now => return,
        (Some((script, text)), _) => stash(script, text),
        (None, Some((script, _))) => drop(fs::remove_file(spare(script))),
        _ => {}
    }
    *kept = now;
}

impl Origami {
    pub fn keep(&mut self, cx: &mut Context<Self>) -> Ready<()> {
        if self.prefs.layout {
            let mut disk = Prefs::load();
            (disk.window, disk.spot, disk.side, disk.dock) = (self.prefs.window, self.prefs.spot, self.side, self.dock);
            disk.save();
        }
        UNSAVED.lock().unwrap().remove(&cx.entity_id());
        match self.dirty {
            true => stash(&self.script, &self.text()),
            false => drop(fs::remove_file(spare(&self.script))),
        }
        if let Some(s) = &self.shelf {
            s.drain(true, Duration::from_millis(240));
        }
        ready(())
    }
}

pub fn record(what: &str, at: &str, log: &Path) {
    let me = thread::current();
    let head = format!("thread '{}' {what}", me.name().unwrap_or("<unnamed>"));
    let (trace, end) = (Backtrace::force_capture().to_string(), at.replace([MARK, '\n'], " "));
    journal::entry(log, &head, &trace, &format!("\n{MARK}{end}\n"), journal::SPARE);
}

fn rescue(what: &str, at: &str, log: &Path) {
    if let Ok(all) = UNSAVED.try_lock() {
        for (script, text) in all.values().flatten() {
            stash(script, text);
        }
    }
    record(what, at, log);
}

pub fn guard() {
    let log = journal::path();
    pulse::arm();
    let default = panic::take_hook();
    panic::set_hook(Box::new(move |info| {
        origami_engine::halt();
        let at = info
            .location()
            .map_or(String::new(), |l| format!("{}:{}:{}", l.file(), l.line(), l.column()));
        let what = pulse::shape(info.payload_as_str().unwrap_or_default().lines().next().unwrap_or_default());
        rescue(&format!("panicked at {at}: {what}"), &pulse::ending(&at, &what), &log);
        default(info);
    }));
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::TestAppContext;
    use std::time::{Instant, SystemTime};

    // a crash with unsaved changes keeps the code and offers it back when the project is opened again,
    // and recovery files planted by someone else are never read
    #[gpui::test]
    fn crash_keeps_unsaved(cx: &mut TestAppContext) {
        let _alone = crate::tests::ALONE.write();
        let dir = crate::tests::scratch("crash");
        let (script, log) = (dir.join("edit.js"), dir.join("Logs/origami.log"));
        fs::write(&script, "text(\"a\")\n").unwrap();
        fs::write(dir.join("other"), "precious").unwrap();
        let _ = fs::remove_file(spare(&script));
        fs::create_dir_all(spare(&script).parent().unwrap()).unwrap();
        std::os::unix::fs::symlink(dir.join("other"), spare(&script)).unwrap();
        let id = EntityId::from(u64::MAX);
        UNSAVED.lock().unwrap().insert(id, Some((script.clone(), "text(\"b\")\n".into())));
        rescue("panicked at here: boom", "here\tboom", &log);
        UNSAVED.lock().unwrap().remove(&id);
        assert_eq!(
            fs::read_to_string(spare(&script)).unwrap(),
            format!("{}\0text(\"b\")\n", script.display())
        );
        assert_eq!(fs::read_to_string(dir.join("other")).unwrap(), "precious");
        let logged = fs::read_to_string(&log).unwrap();
        assert!(logged.contains(" thread '") && logged.contains("' panicked at here: boom\n"));
        assert!(logged.ends_with("\n\u{1e}here\tboom\n"));
        let (view, cx) = cx.add_window_view(|_, cx| {
            let mut app = crate::fresh(cx.focus_handle(), vec![]);
            app.open(script.clone(), cx);
            app
        });
        cx.run_until_parked();
        view.update(cx, |o, cx| o.watch(cx));
        cx.run_until_parked();
        let shown = view.update(cx, |o, _| (o.lines.clone(), o.clash, o.dirty));
        assert_eq!(shown, (vec!["text(\"b\")".to_string()], true, true));
        assert!(!spare(&script).exists());
        std::os::unix::fs::symlink(dir.join("other"), spare(&script)).unwrap();
        view.update(cx, |o, cx| o.open(script.clone(), cx));
        assert!(!view.update(cx, |o, _| o.dirty) && spare(&script).is_symlink());
        fs::remove_file(spare(&script)).unwrap();
        fs::write(dir.join("edit.js.recovered"), "text(\"c\")\n").unwrap();
        view.update(cx, |o, cx| o.open(script.clone(), cx));
        assert!(!view.update(cx, |o, _| o.dirty));
        fs::write(spare(&script), format!("{}\0text(\"d\")\n", dir.join("other.js").display())).unwrap();
        view.update(cx, |o, cx| o.open(script.clone(), cx));
        assert!(!view.update(cx, |o, _| o.dirty) && spare(&script).exists());
    }

    // unsaved code is offered back even when the script was changed by something else after the crash
    #[gpui::test]
    fn older_unsaved_code_is_offered(cx: &mut TestAppContext) {
        let script = crate::tests::scratch("crash-older").join("edit.js");
        fs::write(&script, "text(\"theirs\")\n").unwrap();
        stash(&script, "text(\"mine\")\n");
        let kept = fs::File::options().write(true).open(spare(&script)).unwrap();
        kept.set_modified(SystemTime::now() - Duration::from_secs(60)).unwrap();
        let (view, cx) = cx.add_window_view(|_, cx| {
            let mut app = crate::fresh(cx.focus_handle(), vec![]);
            app.open(script.clone(), cx);
            app
        });
        cx.run_until_parked();
        view.update(cx, |o, _| {
            assert_eq!((o.lines.join("\n").as_str(), o.clash, o.dirty), ("text(\"mine\")", true, true));
            assert!(o.note.starts_with("recovered unsaved changes"), "{}", o.note);
            assert_eq!(fs::read_to_string(&script).unwrap(), "text(\"theirs\")\n");
            o.stay();
            o.store();
        });
        assert_eq!(fs::read_to_string(&script).unwrap(), "text(\"mine\")\n");
    }

    // unsaved code is backed up every time it changes, and the backup is removed once everything is saved
    #[test]
    fn minds_unsaved() {
        let dir = crate::tests::scratch("mind");
        let script = dir.join("edit.js");
        fs::write(&script, "a\n").unwrap();
        let _ = fs::remove_file(spare(&script));
        let (mut kept, kept_text) = (None, |s: &Path| fs::read_to_string(spare(s)).ok());
        for text in ["ab\n", "abc\n"] {
            mind(&mut kept, Some((script.clone(), text.into())));
            assert_eq!(kept_text(&script), Some(format!("{}\0{text}", script.display())));
        }
        mind(&mut kept, None);
        assert_eq!((kept_text(&script), kept), (None, None));
        assert_eq!(fs::read_to_string(&script).unwrap(), "a\n");
    }

    // quitting does not hang when another program holds the version history, and the missed version is saved later
    #[gpui::test]
    fn quits_past_a_held_history(cx: &mut TestAppContext) {
        let dir = crate::tests::scratch("quit");
        let script = dir.join("edit.js");
        fs::write(&script, "a\n").unwrap();
        let history = kept(&script, "history");
        let _ = fs::remove_dir_all(&history);
        fs::create_dir_all(&history).unwrap();
        let held = fs::File::create(history.join("lock")).unwrap();
        held.lock().unwrap();
        let (view, cx) = cx.add_window_view(|_, cx| {
            let mut app = crate::fresh(cx.focus_handle(), vec![]);
            app.open(script.clone(), cx);
            app
        });
        let start = Instant::now();
        let shelf = view.update(cx, |o, cx| {
            o.shelve("b\n".into());
            drop(o.keep(cx));
            o.shelf.clone().unwrap()
        });
        assert!(start.elapsed() < Duration::from_millis(400) && shelf.list().is_empty());
        drop(held);
        assert!(shelf.drain(true, Duration::from_secs(5)) && shelf.list().len() == 1);
    }
}
