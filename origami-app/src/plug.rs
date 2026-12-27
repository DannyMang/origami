use crate::{
    Origami, crash, journal,
    release::{VERSION, curl, newer, ours, plain},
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
const FOREIGN: &str = "The download is not signed by Origami: nothing installed";
const STRANGER: &str = "The installed plugin is not signed by Origami: download it again";
const SAVE: &str = "Could not save the plugin";

pub type Feed = (String, String, String, String);
type Shot = (u32, u32, Film);

#[derive(Default)]
pub struct Plug {
    pub have: Option<String>,
    pub feed: Option<Feed>,
    pub busy: bool,
    pub said: String,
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
    let needs = match found.get("needs") {
        Some(needs) => needs.as_str()?.trim_start_matches('v'),
        None => "",
    };
    let (tag, hex) = (
        tag.trim_start_matches('v'),
        sum.len() == 64 && sum.bytes().all(|b| b.is_ascii_hexdigit()),
    );
    (ours(url) && plain(tag) && plain(needs) && hex).then(|| (tag.into(), url.into(), sum.to_ascii_lowercase(), needs.into()))
}

fn suits(needs: &str, app: &str) -> Result<(), String> {
    match newer(needs, app) {
        true => Err(format!("This plugin needs Origami {needs} or later")),
        false => Ok(()),
    }
}

fn feed() -> Option<Feed> {
    if cfg!(test) {
        return None;
    }
    read(&origami_lang::output(&mut curl("5", "65536", FEED)).ok()?.stdout)
}

fn version(tool: &Path) -> Option<String> {
    let said = || Some(crash::reply(Command::new(tool).arg("--version"))).filter(|v| plain(v));
    origami_lang::trusted(tool).then(|| said().unwrap_or_default())
}

fn seat(part: &Path, sum: &str, got: bool) -> Result<(), &'static str> {
    let said = crash::reply(Command::new("/usr/bin/shasum").args(["-a", "256"]).arg(part));
    match (got, said.split(' ').next() == Some(sum)) {
        (false, _) => Err(REACH),
        (_, false) => Err(DAMAGED),
        _ if !origami_lang::trusted(part) => Err(FOREIGN),
        _ => fs::set_permissions(part, fs::Permissions::from_mode(0o755))
            .and_then(|_| fs::rename(part, place()))
            .map_err(|_| SAVE),
    }
    .inspect_err(|_| drop(fs::remove_file(part)))
}

fn get() -> Result<(), String> {
    let (feed, part) = (feed().ok_or(REACH)?, part());
    suits(&feed.3, VERSION)?;
    let _ = fs::remove_file(&part);
    let _ = part.parent().map(|d| fs::DirBuilder::new().recursive(true).mode(0o700).create(d));
    let got = origami_lang::status(curl("600", "268435456", &feed.1).arg("-o").arg(&part));
    Ok(seat(&part, &feed.2, got.is_ok_and(|s| s.success()))?)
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
                if have == Some(None) {
                    this.plug.said = STRANGER.into();
                } else if this.plug.said == STRANGER {
                    this.plug.said = "".into();
                }
                (this.plug.have, this.plug.feed) = (have.flatten(), feed.or(this.plug.feed.take()));
                cx.notify();
            })
        })
        .detach();
    }

    pub fn fetch(&mut self, cx: &mut Context<Self>) {
        (self.plug.busy, self.plug.said) = (true, String::new());
        let got = cx.background_executor().spawn(async {
            (
                get().inspect_err(|e| journal::log(&format!("plugin download failed: {e}"))),
                plugin().and_then(|p| version(&p)),
            )
        });
        cx.spawn(async move |this, cx| {
            let (got, have) = got.await;
            this.update(cx, |this, cx| {
                (this.plug.busy, this.plug.said, this.plug.have) = (false, got.err().unwrap_or_default(), have);
                cx.notify();
            })
        })
        .detach();
    }

    pub fn unplug(&mut self, cx: &mut Context<Self>) {
        let _ = fs::remove_file(place());
        self.plug.said.clear();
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

    pub fn filming(&self) -> bool {
        self.plug.shots.iter().any(|s| matches!(s.2, Film::Rendering(..)))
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

    // the plugin feed is trusted only with a plain version, a download address on the official site and a checksum,
    // and a plugin whose feed asks for a newer Origami than this one is refused by name, while a feed that asks
    // for nothing installs as before
    #[test]
    fn reads() {
        let (get, sum) = ("https://origami.video/plugins/origami-3d-0.1.0", "AB".repeat(32));
        let feed =
            |tag: &str, url: &str, sum: &str| read(format!(r#"{{ "version": "{tag}", "url": "{url}", "sha256": "{sum}" }}"#).as_bytes());
        assert_eq!(
            feed("v0.1.0", get, &sum),
            Some(("0.1.0".into(), get.into(), "ab".repeat(32), String::new()))
        );
        let asks = |needs: &str| {
            let feed = format!(r#"{{ "version": "0.2.0", "url": "{get}", "sha256": "{sum}", "needs": {needs} }}"#);
            read(feed.as_bytes()).map(|f| f.3)
        };
        assert_eq!([asks(r#""v0.4.0""#), asks(r#""""#)], [Some("0.4.0".into()), Some(String::new())]);
        assert_eq!([asks("4"), asks(r#""0.4 or so""#), asks("null")], [None, None, None]);
        assert_eq!(suits("0.4.0", "0.3.9"), Err("This plugin needs Origami 0.4.0 or later".into()));
        assert_eq!(
            [suits("0.4.0", "0.4.0"), suits("0.4.0", "0.10.0"), suits("", "0.3.0")],
            [Ok(()), Ok(()), Ok(())]
        );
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

    // a plugin download is installed only when its checksum matches, a "not signed" warning clears once none is refused,
    // remove asks first, and a failed download says so and installs nothing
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
        assert_eq!(version(&place()), Some("0.1.0".into()));
        let (view, cx) = window(cx, "plug", "stack(color('#203040').for(1))");
        view.update(cx, |o, cx| {
            o.plug.said = STRANGER.into();
            o.stock(false, cx);
        });
        cx.run_until_parked();
        assert!(view.update(cx, |o, _| o.plug.said.is_empty()));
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
        assert_eq!(
            crate::doubt::tests::asked(&view, cx).map(|p| p.0),
            Some("Remove the 3D objects plugin?".into())
        );
        assert!(place().exists());
        crate::doubt::tests::answer(&view, cx, "doubt-Remove");
        cx.run_until_parked();
        assert!(!place().exists());
        show(cx, None);
        click(cx, "get");
        assert!(view.update(cx, |o, _| !o.plug.busy && o.plug.said == REACH));
        assert!(!part.exists() && !place().exists());
    }

    // the status bar says what a 3d model is waiting for, and the preview redraws when its render arrives,
    // not on every step of progress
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
