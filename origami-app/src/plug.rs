use crate::{
    Origami, crash,
    release::{curl, ours, plain},
    view::{RED, TEXT},
};
use gpui::Context;
use origami_engine::{Film, NEEDS, film, plugin};
use origami_lang::Kind;
use std::{
    env, fs,
    os::unix::fs::{DirBuilderExt, PermissionsExt},
    path::{Path, PathBuf},
    process::Command,
};

const FEED: &str = "https://origami.video/plugins/3d.json";
const REACH: &str = "Could not reach origami.video";
const DAMAGED: &str = "The download was damaged: nothing installed";
const SAVE: &str = "Could not save the plugin";

pub type Feed = (String, String, String);
type Shot = (u32, u32, Film);

#[derive(Default)]
pub struct Plug {
    pub have: Option<String>,
    pub feed: Option<Feed>,
    pub busy: bool,
    pub said: &'static str,
    shots: Vec<Shot>,
}

pub fn place() -> PathBuf {
    crash::home().join("Library/Application Support/Origami/plugins/origami-3d")
}

pub fn part() -> PathBuf {
    place().with_extension("part")
}

pub fn read(feed: &[u8]) -> Option<Feed> {
    let found: serde_json::Value = serde_json::from_slice(feed).ok()?;
    let (tag, url, sum) = (found["version"].as_str()?, found["url"].as_str()?, found["sha256"].as_str()?);
    let (tag, hex) = (
        tag.trim_start_matches('v'),
        sum.len() == 64 && sum.bytes().all(|b| b.is_ascii_hexdigit()),
    );
    (ours(url) && plain(tag) && hex).then(|| (tag.into(), url.into(), sum.to_ascii_lowercase()))
}

fn feed() -> Option<Feed> {
    if cfg!(test) {
        return None;
    }
    read(&origami_lang::output(&mut curl("5", "65536", FEED)).ok()?.stdout)
}

fn version(tool: &Path) -> String {
    Some(crash::reply(Command::new(tool).arg("--version")))
        .filter(|v| plain(v))
        .unwrap_or_default()
}

fn seat(part: &Path, sum: &str, got: bool) -> Result<(), &'static str> {
    let said = crash::reply(Command::new("/usr/bin/shasum").args(["-a", "256"]).arg(part));
    let done = match (got, said.split(' ').next() == Some(sum)) {
        (false, _) => Err(REACH),
        (_, false) => Err(DAMAGED),
        _ => fs::set_permissions(part, fs::Permissions::from_mode(0o755))
            .and_then(|_| fs::rename(part, place()))
            .map_err(|_| SAVE),
    };
    if done.is_err() {
        let _ = fs::remove_file(part);
    }
    done
}

fn get() -> Result<(), &'static str> {
    let (feed, part) = (feed().ok_or(REACH)?, part());
    let _ = fs::remove_file(&part);
    let _ = part.parent().map(|d| fs::DirBuilder::new().recursive(true).mode(0o700).create(d));
    let got = origami_lang::status(curl("600", "268435456", &feed.1).arg("-o").arg(&part));
    seat(&part, &feed.2, got.is_ok_and(|s| s.success()))
}

fn turned(was: &[Shot], now: &[Shot]) -> bool {
    let done = |f: &Film| matches!(f, Film::Ready(_));
    let same = |w: &Shot, n: &Shot| w.2 == n.2 || !done(&w.2) && !done(&n.2);
    now.iter().any(|n| was.iter().any(|w| w.0 == n.0 && !same(w, n)))
}

fn told(shots: &[Shot]) -> Option<(u32, String)> {
    shots.iter().find_map(|(_, line, film)| match film {
        Film::Missing => Some((TEXT, NEEDS.into())),
        Film::Failed(why) => Some((RED, format!("line {line}: {why}"))),
        Film::Rendering(k, n) => Some((TEXT, format!("line {line}: drawing the 3D model, frame {k} of {n}"))),
        Film::Ready(_) => None,
    })
}

impl Origami {
    pub fn stock(&mut self, online: bool, cx: &mut Context<Self>) {
        let ask = online && env::var_os("ORIGAMI_NO_UPDATE_CHECK").is_none();
        let seen = cx
            .background_executor()
            .spawn(async move { (plugin().map(|p| version(&p)), ask.then(feed).flatten()) });
        cx.spawn(async move |this, cx| {
            let (have, feed) = seen.await;
            this.update(cx, |this, cx| {
                (this.plug.have, this.plug.feed) = (have, feed.or(this.plug.feed.take()));
                cx.notify();
            })
        })
        .detach();
    }

    pub fn fetch(&mut self, cx: &mut Context<Self>) {
        (self.plug.busy, self.plug.said) = (true, "");
        let got = cx.background_executor().spawn(async { (get(), plugin().map(|p| version(&p))) });
        cx.spawn(async move |this, cx| {
            let (got, have) = got.await;
            this.update(cx, |this, cx| {
                (this.plug.busy, this.plug.said, this.plug.have) = (false, got.err().unwrap_or(""), have);
                cx.notify();
            })
        })
        .detach();
    }

    pub fn unplug(&mut self, cx: &mut Context<Self>) {
        let _ = fs::remove_file(place());
        self.plug.said = "";
        self.stock(false, cx);
    }

    pub fn films(&mut self, cx: &mut Context<Self>) {
        let live = self.under().into_iter().filter(|c| c.kind == Kind::Model);
        let now: Vec<Shot> = live.map(|c| (c.z, c.line, film(&self.tl, c))).collect();
        if now != self.plug.shots {
            if turned(&self.plug.shots, &now) {
                self.rev += 1;
            }
            self.plug.shots = now;
            cx.notify();
        }
    }

    pub fn filmed(&self) -> Option<(u32, String)> {
        told(&self.plug.shots)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{settings::PLUGINS, tests::window};
    use gpui::{Modifiers, MouseButton, TestAppContext, VisualTestContext};

    // The plugin feed names a version as plain numbers, an address on origami.video and the download's
    // SHA-256 as 64 hex digits; an address anywhere else or climbing out, a version with words in it, a
    // checksum of another shape, a missing part or no JSON at all reads as no feed.
    #[test]
    fn reads() {
        let (get, sum) = ("https://origami.video/plugins/origami-3d-0.1.0", "AB".repeat(32));
        let feed =
            |tag: &str, url: &str, sum: &str| read(format!(r#"{{ "version": "{tag}", "url": "{url}", "sha256": "{sum}" }}"#).as_bytes());
        assert_eq!(feed("v0.1.0", get, &sum), Some(("0.1.0".into(), get.into(), "ab".repeat(32))));
        for far in [
            "http://origami.video/plugins/origami-3d",
            "https://example.com/origami-3d",
            "https://origami.video.evil.com/origami-3d",
            "https://origami.video@evil.com/origami-3d",
            "https://origami.video/../origami-3d",
            "https://origami.video/%2e%2e/origami-3d",
            "https://origami.video/get?to=https://evil.com",
            "file:///tmp/origami-3d",
        ] {
            assert_eq!(feed("0.1.0", far, &sum), None, "{far}");
        }
        for odd in ["0.1.0 from evil.com", "0.1.0-beta", "9999999999999999.0"] {
            assert_eq!(feed(odd, get, &sum), None, "{odd}");
        }
        for bad in ["", "abcd", &"g".repeat(64), &"ab".repeat(33)] {
            assert_eq!(feed("0.1.0", get, bad), None, "{bad}");
        }
        assert_eq!(read(format!(r#"{{ "version": "0.1.0", "url": "{get}" }}"#).as_bytes()), None);
        assert_eq!(read(b"404: Not Found"), None);
        assert_eq!(read(b""), None);
    }

    // A download is only put in place, and made runnable, when its SHA-256 is the one the feed gave: a
    // different checksum or a download that did not finish installs nothing and leaves no temporary file
    // behind, and a good one lands where the engine looks for the plugin and answers with its version.
    // Remove in Settings asks first and then deletes it, and a Download that cannot reach the feed says
    // so calmly and installs nothing.
    #[gpui::test]
    fn only_a_matching_download_is_installed(cx: &mut TestAppContext) {
        let (part, wrong) = (part(), "0".repeat(64));
        let lay = || {
            let _ = (fs::remove_file(place()), fs::create_dir_all(part.parent().unwrap()));
            fs::write(&part, "#!/bin/sh\necho 0.1.0\n").unwrap();
        };
        lay();
        let sum = crash::reply(Command::new("/usr/bin/shasum").args(["-a", "256"]).arg(&part));
        let sum = sum.split(' ').next().unwrap();
        assert_eq!(sum.len(), 64);
        assert_eq!(seat(&part, &wrong, true), Err(DAMAGED));
        assert!(!part.exists() && !place().exists());
        lay();
        assert_eq!(seat(&part, sum, false), Err(REACH));
        assert!(!part.exists() && !place().exists());
        lay();
        assert_eq!(seat(&part, sum, true), Ok(()));
        assert!(!part.exists() && place().ends_with("Library/Application Support/Origami/plugins/origami-3d"));
        assert_eq!(fs::metadata(place()).unwrap().permissions().mode() & 0o777, 0o755);
        assert_eq!(version(&place()), "0.1.0");
        let (view, cx) = window(cx, "plug", "stack(color('#203040').for(1))");
        let show = |cx: &mut VisualTestContext, have: Option<&str>| {
            view.update(cx, |o, cx| {
                if o.desk.is_none() {
                    o.tuning(cx);
                }
                o.desk.as_mut().unwrap().pane = PLUGINS;
            });
            cx.run_until_parked();
            view.update(cx, |o, cx| {
                o.plug.have = have.map(String::from);
                cx.notify();
            });
            cx.run_until_parked();
        };
        let click = |cx: &mut VisualTestContext, name: &'static str| {
            let at = cx.debug_bounds(name).unwrap().center();
            cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
            cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
            cx.run_until_parked();
        };
        show(cx, Some("0.1.0"));
        click(cx, "drop");
        assert_eq!(cx.pending_prompt().map(|p| p.0), Some("Remove the 3D objects plugin?".into()));
        assert!(place().exists());
        cx.simulate_prompt_answer("Remove");
        cx.run_until_parked();
        assert!(!place().exists());
        show(cx, None);
        click(cx, "get");
        assert!(view.update(cx, |o, _| !o.plug.busy && o.plug.said == REACH));
        assert!(!part.exists() && !place().exists());
    }

    // The preview is drawn again when a model's film arrives or is replaced, not for each frame of
    // progress, and the status line says what the model under the playhead is waiting for: the plugin,
    // the render with its progress, or the plugin's own words when it failed.
    #[test]
    fn films_are_told_and_redrawn_once() {
        let shot = |film: Film| vec![(7, 3, film)];
        let (ready, drawing) = (shot(Film::Ready("a.mov".into())), shot(Film::Rendering(2, 9)));
        assert!(turned(&drawing, &ready) && turned(&ready, &drawing));
        assert!(turned(&ready, &shot(Film::Ready("b.mov".into()))));
        assert!(!turned(&drawing, &shot(Film::Rendering(3, 9))) && !turned(&[], &ready) && !turned(&ready, &ready));
        assert!(!turned(&shot(Film::Missing), &drawing));
        assert_eq!(told(&shot(Film::Missing)), Some((TEXT, NEEDS.into())));
        assert_eq!(told(&drawing), Some((TEXT, "line 3: drawing the 3D model, frame 2 of 9".into())));
        let failed = told(&shot(Film::Failed("this model has no meshes".into())));
        assert_eq!(failed, Some((RED, "line 3: this model has no meshes".into())));
        assert_eq!(told(&ready), None);
    }
}
