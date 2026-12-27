use crate::{
    Origami, crash,
    feel::press,
    journal,
    menu::menus,
    release::VERSION,
    view::{BAR, BORDER, DIM, TEXT},
};
use gpui::{Context, Div, MouseButton, div, prelude::*, px, rgb};
use origami_engine::{Opts, sized};
use origami_lang::Timeline;
use regex::Regex;
use serde_json::{Value, json};
use std::{
    env,
    fs::{self, OpenOptions},
    io::{Read, Seek, SeekFrom, Write},
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        LazyLock, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
    thread,
};

const HOST: &str = "https://us.i.posthog.com";
const PRIVACY: &str = "https://origami.video/privacy";
const NOFOLLOW_NONBLOCK: i32 = 0x0100 | 0x0004;
const KEY: &str = match option_env!("ORIGAMI_POSTHOG_KEY") {
    Some(key) => key,
    None => "",
};

type Said = (String, String, usize);

static ON: AtomicBool = AtomicBool::new(false);
static SAID: LazyLock<Mutex<Said>> = LazyLock::new(|| Mutex::new(read(&file())));

pub static MAC: LazyLock<String> = LazyLock::new(|| crash::reply(Command::new("/usr/bin/sw_vers").arg("-productVersion")));

fn file() -> PathBuf {
    crash::home().join("Library/Application Support/Origami/pulse")
}

fn said() -> MutexGuard<'static, Said> {
    SAID.lock().unwrap_or_else(PoisonError::into_inner)
}

fn read(file: &Path) -> Said {
    let kept = origami_lang::load(file).unwrap_or_default();
    let mut lines = kept.lines();
    let mut next = || lines.next().unwrap_or_default().to_string();
    (next(), next(), next().parse().unwrap_or(0))
}

fn write(file: &Path, (answer, id, mark): &Said) {
    let _ = file.parent().map(fs::create_dir_all);
    let _ = origami_lang::save(file, format!("{answer}\n{id}\n{mark}\n"));
}

fn fresh() -> String {
    let mut raw = [0; 16];
    let read = fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut raw));
    read.map(|_| raw.iter().map(|b| format!("{b:02x}")).collect()).unwrap_or_default()
}

fn settle(said: &mut Said, yes: bool) {
    said.0 = if yes { "yes" } else { "no" }.into();
    if yes && said.1.is_empty() {
        said.1 = fresh();
    }
}

fn stance(key: &str, off: bool, answer: &str) -> Option<Option<bool>> {
    (!key.is_empty() && !off).then(|| (!answer.is_empty()).then(|| answer == "yes"))
}

fn now() -> Option<Option<bool>> {
    let off = cfg!(test) || env::var_os("ORIGAMI_NO_TELEMETRY").is_some();
    stance(KEY, off, &said().0)
}

pub fn shared() -> Option<bool> {
    now().map(|a| a == Some(true))
}

pub fn arm() {
    ON.store(shared() == Some(true), Relaxed);
}

pub fn ending(at: &str, what: &str) -> String {
    format!("{}\t{at}\t{what}", if ON.load(Relaxed) { "on" } else { "off" })
}

fn payload(key: &str, id: &str, event: &str, mut properties: Value) -> Value {
    properties["$process_person_profile"] = false.into();
    properties["$geoip_disable"] = true.into();
    properties["app"] = VERSION.into();
    properties["macos"] = MAC.as_str().into();
    properties["chip"] = env::consts::ARCH.into();
    json!({ "api_key": key, "event": event, "distinct_id": id, "properties": properties })
}

fn post(event: &'static str, properties: Value) {
    let id = said().1.clone();
    if now() != Some(Some(true)) || id.is_empty() {
        return;
    }
    let _ = thread::Builder::new().spawn(move || {
        let body = payload(KEY, &id, event, properties).to_string();
        let mut sent = origami_lang::start(
            curl(&format!("{HOST}/i/v0/e/"))
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null()),
        )?;
        let _ = sent.stdin.take().map(|mut i| i.write_all(body.as_bytes()));
        sent.wait()
    });
}

fn curl(to: &str) -> Command {
    let mut cmd = Command::new("/usr/bin/curl");
    let json = "Content-Type: application/json";
    cmd.args(["-q", "--proto", "=https", "-fs", "--max-time", "5", "-H", json, "-d", "@-", to]);
    cmd
}

pub fn beat(event: &'static str) {
    post(event, json!({}));
}

pub fn exported(tl: &Timeline, o: &Opts, succeeded: bool) {
    let (codec, (width, height)) = (format!("{:?}", o.codec).to_lowercase(), sized(tl, o).1);
    let seconds = o.range.map_or(tl.duration, |(a, b)| b - a).round() as u64;
    post(
        "exported",
        json!({ "codec": codec, "width": width, "height": height, "seconds": seconds, "succeeded": succeeded }),
    );
}

const SHAPES: &str = concat!(
    r"^(index out of bounds: the len is \d+ but the index is \d+$",
    r"|called `Option::unwrap\(\)` on a `None` value$",
    r"|called `Result::unwrap\(\)` on an `Err` value",
    r"|attempt to (add|subtract|multiply|negate|shift left|shift right) with overflow$",
    r"|attempt to (divide|calculate the remainder) (by|with a divisor of) zero$",
    r"|byte index \d+ is (not a char boundary|out of bounds)",
    r"|range (start|end) index \d+ out of range for slice of length \d+$",
    r"|slice index starts at \d+ but ends at \d+$",
    r"|capacity overflow$)"
);

pub fn shape(what: &str) -> String {
    let known = Regex::new(SHAPES).ok().and_then(|shapes| shapes.find(what));
    known.map_or("panic", |m| m.as_str()).to_string()
}

fn crash(log: &str) -> Option<(String, String, bool)> {
    let end = log.split_once(crash::MARK)?.1.lines().next()?;
    let on = end.strip_prefix("on\t");
    let (at, what) = on.or(end.strip_prefix("off\t")).unwrap_or(end).split_once('\t')?;
    let from = at.rfind("/src/").and_then(|i| at[..i].rfind('/'));
    let from = from.or(at.rfind('/').filter(|_| at.starts_with('/'))).map_or(0, |i| i + 1);
    let at = Regex::new(r"^[a-z0-9_./-]+\.rs:\d+:\d+$").ok()?.find(&at[from..]);
    Some((shape(what), at.map_or("unknown", |m| m.as_str()).to_string(), on.is_some()))
}

fn tail(log: &Path, mark: u64) -> Option<(String, u64)> {
    let mut f = OpenOptions::new().read(true).custom_flags(NOFOLLOW_NONBLOCK).open(log).ok()?;
    let end = f.metadata().ok().filter(|m| m.is_file())?.len();
    let from = if mark <= end { mark } else { 0 }.max(end.saturating_sub(1 << 20));
    f.seek(SeekFrom::Start(from)).ok()?;
    let mut buf = vec![];
    f.take(end - from).read_to_end(&mut buf).ok()?;
    Some((String::from_utf8_lossy(&buf).into(), end))
}

pub fn launch() -> bool {
    let mark = said().2;
    let (log, end) = tail(&journal::path(), mark as u64).unwrap_or_default();
    if mark as u64 != end {
        said().2 = end as usize;
        write(&file(), &said());
    }
    let crashed = crash(&log);
    if let Some((message, at, true)) = &crashed {
        post("crash", json!({ "message": message, "at": at }));
    }
    beat("app opened");
    crashed.is_some()
}

impl Origami {
    pub fn share(&mut self, yes: bool, cx: &mut Context<Self>) {
        let mut said = said();
        settle(&mut said, yes);
        write(&file(), &said);
        drop(said);
        arm();
        cx.set_menus(menus(&self.recent));
        cx.notify();
    }

    pub fn consent(&self, cx: &mut Context<Self>) -> Option<Div> {
        let pick = |label: &'static str, yes: bool| {
            press(div(), label)
                .px_2()
                .rounded(px(3.))
                .bg(rgb(BAR))
                .hover(|s| s.bg(rgb(BORDER)))
                .text_color(rgb(TEXT))
                .cursor_pointer()
                .child(label)
                .on_mouse_down(MouseButton::Left, cx.listener(move |this, _, _, cx| this.share(yes, cx)))
        };
        (now() == Some(None)).then(|| {
            div()
                .absolute()
                .bottom(px(52.))
                .flex()
                .items_center()
                .gap_2()
                .text_size(px(12.))
                .text_color(rgb(DIM))
                .child("Help improve Origami? Send anonymous usage and crash reports.")
                .child(
                    press(div(), "sent")
                        .underline()
                        .cursor_pointer()
                        .hover(|s| s.text_color(rgb(TEXT)))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.open_url(PRIVACY))
                        .child("What is sent"),
                )
                .child(pick("Yes", true))
                .child(pick("No thanks", false))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // no usage data is sent unless the person said yes, and never when it is switched off
    #[test]
    fn sends_only_after_a_yes() {
        for answer in ["", "yes", "no"] {
            assert_eq!(stance("", false, answer), None);
            assert_eq!(stance("key", true, answer), None);
        }
        assert_eq!(stance("key", false, ""), Some(None));
        assert_eq!(stance("key", false, "yes"), Some(Some(true)));
        assert_eq!(stance("key", false, "no"), Some(Some(false)));
        assert_eq!(stance("key", false, "junk"), Some(Some(false)));
        assert_eq!((now(), shared()), (None, None));
    }

    // a usage event carries only its own details plus the app version, system version and chip type, over https only
    #[test]
    fn builds_the_payload() {
        let sent = payload("key", "abc", "exported", json!({ "codec": "h264", "seconds": 12 }));
        let properties = json!({
            "codec": "h264",
            "seconds": 12,
            "$process_person_profile": false,
            "$geoip_disable": true,
            "app": VERSION,
            "macos": MAC.as_str(),
            "chip": env::consts::ARCH,
        });
        let whole = json!({ "api_key": "key", "event": "exported", "distinct_id": "abc", "properties": properties });
        assert_eq!(sent, whole);
        assert_eq!(
            payload("key", "abc", "font picked", json!({}))["properties"]
                .as_object()
                .unwrap()
                .len(),
            5
        );
        let args: Vec<String> = curl("https://x/").get_args().map(|a| a.to_string_lossy().into()).collect();
        assert!(args[..3] == ["-q", "--proto", "=https"] && args.ends_with(&["-d".into(), "@-".into(), "https://x/".into()]));
    }

    // a crash report keeps only a standard error message and where in the code it happened,
    // never file names or text from the project, and names the first failure of the run, not the abort that follows it
    #[test]
    fn scrubs_a_crash() {
        let log = |at: &str, what: &str| {
            let first = what.lines().next().unwrap_or_default();
            let cause = "/rustc/abc/library/core/src/panicking.rs:225:5\tpanic in a function that cannot unwind";
            format!(
                "Mon export failed\nTue thread 'main' panicked at {at}: {first}\n   0: frame\n\u{1e}{at}\t{first}\nTue thread 'main' panicked\n\u{1e}{cause}\n"
            )
        };
        let report = |at: &str, what: &str| crash(&log(at, what)).map(|c| (c.0, c.1)).unwrap();
        let app = "/Users/me/code/origami-app/src/view.rs:10:5";
        assert_eq!(
            report(app, "called `Result::unwrap()` on an `Err` value: missing /Users/me/trip/clip.mp4"),
            (
                "called `Result::unwrap()` on an `Err` value".into(),
                "origami-app/src/view.rs:10:5".into()
            )
        );
        for kept in [
            "called `Option::unwrap()` on a `None` value",
            "index out of bounds: the len is 3 but the index is 7",
            "attempt to subtract with overflow",
            "attempt to divide by zero",
            "range end index 9 out of range for slice of length 4",
            "capacity overflow",
        ] {
            assert_eq!(report("src/main.rs:3:9", kept).0, kept);
        }
        assert_eq!(
            report(
                "src/main.rs:3:9",
                "byte index 2 is not a char boundary; it is inside 'é' of `text(\"héllo\")`"
            )
            .0,
            "byte index 2 is not a char boundary"
        );
        for dropped in [
            "clip Acme merger teaser for Bob Smith has no frames",
            "no file at /Users/me/My Films/a.mov today",
            "\u{201c}smart quoted secret\u{201d}",
            "Token ghp_abcdefghijklmnop leaked",
            "index out of bounds: the len is 3 but the index is 7 for Bob",
            &"x".repeat(900),
        ] {
            assert_eq!(report("src/main.rs:3:9", dropped).0, "panic");
        }
        assert_eq!(
            report("/Users/me/.cargo/registry/src/index/gpui-0.2.2/src/app.rs:7:1", "x").1,
            "gpui-0.2.2/src/app.rs:7:1"
        );
        assert_eq!(report("/Users/me/odd.rs:7:1", "x").1, "odd.rs:7:1");
        assert_eq!(
            report("origami/origami-engine/src/lut.rs:4:2", "x").1,
            "origami-engine/src/lut.rs:4:2"
        );
        assert_eq!(
            report(
                "~/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/gpui-0.2.2/src/app.rs:7:1",
                "x"
            )
            .1,
            "gpui-0.2.2/src/app.rs:7:1"
        );
        assert_eq!(report("src/main.rs:3:9", "x").1, "src/main.rs:3:9");
        assert_eq!(report("Bob Smith.rs:1:1", "x").1, "unknown");
        assert_eq!(crash("Mon saved unsaved code\n"), None);
        let file = env::temp_dir().join("origami-scrub-test/origami.log");
        let _ = fs::remove_file(&file);
        let fake = "`x panicked at acme-merger/q3-layoffs-draft.rs:1:1:\nindex out of bounds: the len is 1 but the index is 2`";
        let what = format!("byte index 1 is not a char boundary; it is inside 'é' of {fake}\n\u{1e}acme.rs:1:1\tcapacity overflow");
        let at = format!("origami-app/src/words.rs:9:9\t{}", what.lines().next().unwrap());
        crash::record(&format!("panicked at origami-app/src/words.rs:9:9:\n{what}"), &at, &file);
        assert_eq!(
            tail(&file, 0).and_then(|(log, _)| crash(&log)),
            Some((
                "byte index 1 is not a char boundary".into(),
                "origami-app/src/words.rs:9:9".into(),
                false
            ))
        );
    }

    // a crash is sent only when its log entry says reports were on as it happened; one that says off or says nothing is not
    #[test]
    fn sends_only_crashes_made_while_on() {
        let log = crate::tests::scratch("crash-off").join("origami.log");
        crash::record("panicked at a.rs:1:1: boom", &ending("a.rs:1:1", "capacity overflow"), &log);
        let off = fs::read_to_string(&log).unwrap();
        assert!(off.ends_with("\n\u{1e}off\ta.rs:1:1\tcapacity overflow\n"), "{off}");
        let read = |log: &str| crash(log).unwrap();
        let said = |on| ("capacity overflow".to_string(), "a.rs:1:1".to_string(), on);
        assert_eq!(read(&off), said(false));
        assert_eq!(read(&off.replace("\u{1e}off", "\u{1e}on")), said(true));
        assert_eq!(read(&off.replace("\u{1e}off\t", "\u{1e}")), said(false));
    }

    // only crashes since the last launch are reported, the log is capped in size, and links or pipes are never read
    #[test]
    fn reads_only_new_crashes() {
        let dir = crate::tests::scratch("tail");
        let log = dir.join("origami.log");
        fs::write(&log, vec![b'x'; 3 << 20]).unwrap();
        let read = |mark| tail(&log, mark).map(|(text, end)| (text.len(), end));
        let want = [(1 << 20, 3 << 20), (5, 3 << 20), (1 << 20, 3 << 20)].map(Some);
        assert_eq!([0, (3 << 20) - 5, 4 << 20].map(read), want);
        fs::write(&log, vec![b'x'; 1 << 20]).unwrap();
        crash::record("panicked at a.rs:1:1: boom", "a.rs:1:1\tboom", &log);
        let (text, end) = tail(&log, 1 << 20).unwrap();
        assert_eq!(
            (crash(&text), end as usize),
            (Some(("panic".into(), "a.rs:1:1".into(), false)), text.len())
        );
        assert_eq!(fs::metadata(dir.join("origami.log.old")).unwrap().len(), 1 << 20);
        fs::remove_file(&log).unwrap();
        std::os::unix::fs::symlink(dir.join("origami.log.old"), &log).unwrap();
        assert_eq!(tail(&log, 0), None);
        fs::remove_file(&log).unwrap();
        assert!(origami_lang::status(Command::new("mkfifo").arg(&log)).unwrap().success());
        assert_eq!(tail(&log, 0), None);
    }

    // the yes or no answer and the random install id survive a relaunch,
    // and a damaged or planted file reads as not answered yet
    #[test]
    fn keeps_the_answer_and_id() {
        let file = env::temp_dir().join("origami-pulse-test/Origami/pulse");
        let _ = fs::remove_dir_all(file.parent().unwrap());
        assert_eq!(read(&file), (String::new(), String::new(), 0));
        let mut said = read(&file);
        settle(&mut said, false);
        assert_eq!(said, ("no".into(), String::new(), 0));
        settle(&mut said, true);
        let id = said.1.clone();
        assert!(id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit()) && id != fresh());
        said.2 = 77;
        write(&file, &said);
        assert_eq!(read(&file), ("yes".into(), id.clone(), 77));
        let mut again = read(&file);
        settle(&mut again, false);
        settle(&mut again, true);
        write(&file, &again);
        assert_eq!(read(&file), ("yes".into(), id, 77));
        fs::write(&file, "yes").unwrap();
        assert_eq!(read(&file), ("yes".into(), String::new(), 0));
        let other = file.with_file_name("other");
        fs::write(&other, "keep").unwrap();
        fs::remove_file(&file).unwrap();
        std::os::unix::fs::symlink(&other, &file).unwrap();
        write(&file, &again);
        assert!(fs::read_to_string(&other).unwrap() == "keep" && !file.is_symlink());
        fs::remove_file(&file).unwrap();
        assert!(origami_lang::status(Command::new("mkfifo").arg(&file)).unwrap().success());
        assert_eq!(read(&file), (String::new(), String::new(), 0));
        write(&file, &again);
        assert_eq!(read(&file), again);
    }
}
