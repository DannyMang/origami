use crate::{
    Origami, agent, crash,
    feel::{ENTER, Hit, Moved, SLIDE, calm, chip, enter, group, knob, mix},
    keys::named,
    menu, plug,
    prefs::{COMMANDS, Prefs, TAKEN, caps, chord, chorded, file},
    pulse,
    release::newer,
    scene::LINE,
    ship::{CODECS, GRADES, SIZES, button, home},
    view::{BAR, BG, BLUE, BORDER, DIM, FONT, GREEN, INK, MUTED, ORANGE, PANEL, RED, TEXT, card},
};
use gpui::{
    Animation, AnimationExt, App, Bounds, ClipboardItem, Context, Div, FontWeight, KeyDownEvent, Keystroke, MouseButton, MouseDownEvent,
    PathBuilder, PathPromptOptions, Pixels, PromptLevel, Stateful, Window, canvas, deferred, div, point, prelude::*, px, rgb, rgba,
};
use origami_engine::{Preview, forget, inputs, outputs, remembered};
use std::{fs, path::PathBuf, time::Instant};

const PANES: [(&str, &str); 10] = [
    ("General", "Updates, new projects and the settings file."),
    ("Editor", "How the code pane reads and responds to keys."),
    ("Timeline", "Dragging, scrolling and what the clips show."),
    ("Preview", "How sharp the picture is and how much memory it may use."),
    ("Audio", "Where sound plays and which microphone records."),
    ("Export", "What the Export dialog starts with. Each project then remembers its own."),
    ("Files", "What happens when a script changes outside Origami, and saved versions."),
    ("Agent", "Agents on this Mac can read the open project and its frames."),
    ("Plugins", "Extra tools Origami downloads from origami.video when you ask."),
    ("Keyboard", "Click a shortcut, then press the new keys."),
];
const AGENT: usize = 7;
pub const PLUGINS: usize = 8;
const KEYBOARD: usize = 9;
const LOST: &str = "This cannot be undone.";
const QUALITIES: [(usize, &str); 4] = [(0, "Auto"), (1, "Full"), (2, "Half"), (3, "Quarter")];

#[derive(Default)]
pub struct Page {
    pub pane: usize,
    query: String,
    changed: bool,
    pub hearing: Option<&'static str>,
    clash: Option<(&'static str, String, &'static str)>,
    said: &'static str,
    port: Option<String>,
    open: &'static str,
    devices: Vec<String>,
    held: (u64, u64, usize),
    warm: Option<(usize, Instant)>,
    cool: Option<(usize, Instant)>,
    pub ticks: u8,
}

type Row = (usize, &'static str, &'static str, Div);

pub fn gear() -> Div {
    let draw = |b: Bounds<Pixels>, _, window: &mut Window, _: &mut App| {
        let (mid, r, step) = (b.center(), f32::from(b.size.width) / 2., std::f32::consts::TAU / 32.);
        let at = |turn: f32, r: f32| mid + point(px(r * turn.cos()), px(r * turn.sin()));
        let rim = (0..32).map(|i| at((i as f32 - 0.5) * step, if i % 4 < 2 { r } else { r * 0.72 }));
        let hub = (0..16).map(|i| at(i as f32 * step * 2., r * 0.3));
        for ring in [rim.collect::<Vec<_>>(), hub.collect()] {
            let mut line = PathBuilder::stroke(px(1.2));
            line.add_polygon(&ring, true);
            if let Ok(line) = line.build() {
                window.paint_path(line, rgb(MUTED));
            }
        }
    };
    div()
        .size(px(14.))
        .debug_selector(|| "gear".into())
        .child(canvas(|_, _, _| (), draw).size_full())
}

fn history() -> PathBuf {
    crash::home().join("Library/Application Support/Origami/history")
}

fn weigh() -> (u64, u64, usize) {
    let dirs = || fs::read_dir(history()).into_iter().flatten().flatten().map(|e| e.path());
    let files = dirs().flat_map(|d| fs::read_dir(d).into_iter().flatten().flatten());
    (
        remembered(),
        files.filter_map(|f| f.metadata().ok()).map(|m| m.len()).sum(),
        dirs().count(),
    )
}

fn size(bytes: u64) -> String {
    match bytes {
        0 => "empty".into(),
        b if b < 1 << 20 => format!("{} KB", b.div_ceil(1024)),
        b => format!("{:.1} MB", b as f64 / (1 << 20) as f64),
    }
}

fn restore(p: &mut Prefs, pane: usize) {
    let d = Prefs::default();
    match pane {
        0 => (p.updates, p.folder, p.fps, p.layout) = (d.updates, d.folder, d.fps, d.layout),
        1 => (p.vim, p.font, p.tab, p.numbers, p.complete, p.fold) = (d.vim, d.font, d.tab, d.numbers, d.complete, d.fold),
        2 => (p.snap, p.looping, p.pans, p.thumbs, p.waves, p.text) = (d.snap, d.looping, d.pans, d.thumbs, d.waves, d.text),
        3 => (p.quality, p.proxy, p.cache) = (d.quality, d.proxy, d.cache),
        4 => (p.output, p.mic) = (d.output, d.mic),
        5 => (p.codec, p.grade, p.height, p.audio, p.ffmpeg) = (d.codec, d.grade, d.height, d.audio, d.ffmpeg),
        6 => (p.reload, p.merge, p.history) = (d.reload, d.merge, d.history),
        AGENT => p.port = d.port,
        PLUGINS => {}
        _ => p.keys.clear(),
    }
}

fn set(cx: &Context<Origami>, f: impl Fn(&mut Prefs) + 'static) -> impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static {
    cx.listener(move |this, _, _, cx| {
        f(&mut this.prefs);
        if let Some(page) = &mut this.desk {
            page.open = "";
        }
        this.tuned(cx);
        cx.stop_propagation();
        cx.notify();
    })
}

fn turn(cx: &Context<Origami>, f: impl Fn(&mut Page) + 'static) -> impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static {
    cx.listener(move |this, _, _, cx| {
        if let Some(page) = &mut this.desk {
            f(page);
        }
        cx.stop_propagation();
        cx.notify();
    })
}

fn switch(name: &'static str, moved: Moved, on: bool, cx: &Context<Origami>, f: fn(&mut Prefs)) -> Div {
    let flip = cx.listener(move |this, _: &MouseDownEvent, _, cx| {
        f(&mut this.prefs);
        this.moved = Some((name, 0, Instant::now()));
        if let Some(page) = &mut this.desk {
            page.open = "";
        }
        this.tuned(cx);
        cx.stop_propagation();
    });
    knob(name, on, moved).on_mouse_down(MouseButton::Left, flip)
}

fn picks<T: Copy + PartialEq + 'static>(
    name: &'static str,
    moved: Moved,
    now: T,
    all: &[(T, &str)],
    cx: &Context<Origami>,
    f: fn(&mut Prefs, T),
) -> Div {
    let at = all.iter().position(|a| a.0 == now);
    let pick = |&(value, label): &(T, &str)| {
        let hit = cx.listener(move |this, _: &MouseDownEvent, _, cx| {
            f(&mut this.prefs, value);
            this.moved = Some((name, at.unwrap_or(usize::MAX), Instant::now()));
            if let Some(page) = &mut this.desk {
                page.open = "";
            }
            this.tuned(cx);
            cx.stop_propagation();
        });
        (label.to_string(), None, true, Some(Box::new(hit) as Hit))
    };
    group(name, all.iter().map(pick).collect(), at, moved).bg(rgb(PANEL))
}

fn stepper(shown: String, cx: &Context<Origami>, f: fn(&mut Prefs, f32)) -> Div {
    let end = |label: &'static str, by: f32| {
        div()
            .w(px(30.))
            .h(px(28.))
            .flex()
            .items_center()
            .justify_center()
            .text_color(rgb(MUTED))
            .cursor_pointer()
            .hover(|s| s.text_color(rgb(TEXT)))
            .child(label)
            .on_mouse_down(MouseButton::Left, set(cx, move |p| f(p, by)))
    };
    let value = div().min_w(px(44.)).h(px(28.)).px_2().flex().items_center().justify_center();
    card()
        .flex()
        .flex_none()
        .items_center()
        .child(end("-", -1.))
        .child(value.border_l_1().border_r_1().border_color(rgb(BORDER)).child(shown))
        .child(end("+", 1.))
}

fn field(text: String) -> Div {
    card().h(px(30.)).px(px(10.)).flex().flex_none().items_center().child(text)
}

fn keycaps(key: &str, tone: u32) -> Div {
    let cap = |c: String| {
        div()
            .min_w(px(24.))
            .h(px(22.))
            .px(px(6.))
            .flex()
            .items_center()
            .justify_center()
            .border_1()
            .border_color(rgb(tone))
            .rounded(px(4.))
            .bg(rgb(PANEL))
            .text_size(px(12.))
            .child(c)
    };
    match key.is_empty() {
        true => div().text_color(rgb(DIM)).child("not set"),
        false => div().flex().gap(px(4.)).children(caps(key).into_iter().map(cap)),
    }
}

fn line((_, label, hint, control): Row) -> Div {
    let words = div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(4.))
        .child(div().font_weight(FontWeight::MEDIUM).child(label))
        .children((!hint.is_empty()).then(|| div().text_size(px(12.)).text_color(rgb(DIM)).child(hint)));
    let row = div().flex().items_center().justify_between().gap(px(24.)).py(px(14.));
    row.border_b_1().border_color(rgb(LINE)).child(words).child(control)
}

impl Origami {
    pub fn tuning(&mut self, cx: &mut Context<Self>) {
        self.desk = match self.desk.take() {
            Some(_) => None,
            None => {
                self.player = None;
                self.stock(false, cx);
                Some(Page {
                    held: weigh(),
                    ..Default::default()
                })
            }
        };
        cx.notify();
    }

    pub fn room(&self) {
        let room = match self.prefs.cache {
            0 => Preview::default().room,
            mb => mb << 20,
        };
        for preview in [&self.preview, &self.scout] {
            preview.lock().unwrap().room = room;
        }
    }

    pub fn tuned(&mut self, cx: &mut Context<Self>) {
        let was = std::mem::replace(&mut self.prior, self.prefs.clone());
        self.prefs.save();
        self.prefs.apply();
        self.mouse |= !self.prefs.vim;
        if (&was.quality, was.proxy) != (&self.prefs.quality, self.prefs.proxy) {
            self.mtime = None;
        }
        if was.cache != self.prefs.cache {
            self.room();
        }
        self.deaf |= was.keys != self.prefs.keys;
        cx.notify();
    }

    pub fn poll(&mut self, cx: &mut Context<Self>) {
        let hearing = self.desk.as_ref().is_some_and(|d| d.hearing.is_some());
        if self.deaf && !hearing {
            self.deaf = false;
            menu::bind(cx, &self.prefs);
            cx.set_menus(menu::menus(&self.recent));
        }
        if let Some(page) = &mut self.desk {
            page.ticks = page.ticks.wrapping_add(1);
            if (page.pane == AGENT || self.plug.busy) && page.ticks % 32 == 0 {
                cx.notify();
            }
        }
    }

    pub fn steer(&mut self, key: &Keystroke, cx: &mut Context<Self>) {
        let Some(mut page) = self.desk.take() else { return };
        let (k, held) = (named(key), key.modifiers.platform || key.modifiers.control);
        page.said = "";
        if let Some(id) = page.hearing {
            let wants = COMMANDS.iter().any(|c| c.0 == id && chorded(c.3));
            let new = if wants { chord(key) } else { k.clone() };
            match k.as_str() {
                "escape" => page.hearing = None,
                _ if wants && !key.modifiers.platform => page.said = "hold \u{2318} with it",
                _ if !wants && (held || key.modifiers.alt || k == "enter") => page.said = "one key, without \u{2318}",
                _ => {
                    page.hearing = None;
                    match self.prefs.holder(id, &new) {
                        Some(by) => page.clash = Some((id, new, by)),
                        None => self.rebind(id, &new, cx),
                    }
                }
            }
        } else if let Some((id, new, _)) = page.clash.take() {
            if k == "enter" && !TAKEN.iter().any(|t| t.0 == new) {
                self.rebind(id, &new, cx);
            }
        } else if let Some(port) = &mut page.port {
            match (k.as_str(), port.parse::<u16>().ok().filter(|n| *n >= 1024)) {
                ("escape", _) => page.port = None,
                ("enter", Some(n)) => {
                    (self.prefs.port, page.port) = (n, None);
                    self.tuned(cx);
                }
                ("enter", None) => page.said = "a number from 1024 to 65535",
                ("backspace", _) => drop(port.pop()),
                (d, _) if d.len() == 1 && d.as_bytes()[0].is_ascii_digit() && port.len() < 5 => port.push_str(d),
                _ => {}
            }
        } else {
            match k.as_str() {
                "escape" if page.query.is_empty() && page.open.is_empty() => return cx.notify(),
                "escape" => (page.query, page.open) = (String::new(), ""),
                "backspace" => drop(page.query.pop()),
                "space" => page.query.push(' '),
                k if !held && k.chars().count() == 1 => page.query.push_str(k),
                _ => {}
            }
        }
        self.desk = Some(page);
        cx.notify();
    }

    fn rebind(&mut self, id: &str, key: &str, cx: &mut Context<Self>) {
        self.prefs.assign(id, key);
        self.tuned(cx);
    }

    fn point(&mut self, dirs: bool, cx: &mut Context<Self>, f: fn(&mut Prefs, String)) {
        let options = PathPromptOptions {
            files: !dirs,
            directories: dirs,
            multiple: false,
            prompt: None,
        };
        let picked = cx.prompt_for_paths(options);
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(mut paths))) = picked.await
                && let Some(path) = paths.pop()
            {
                let _ = this.update(cx, |this, cx| {
                    f(&mut this.prefs, path.to_string_lossy().to_string());
                    this.tuned(cx);
                });
            }
        })
        .detach();
    }

    fn confirm(&mut self, (ask, cost): (&str, &str), window: &mut Window, cx: &mut Context<Self>, then: fn(&mut Self, &mut Context<Self>)) {
        let answer = window.prompt(PromptLevel::Warning, ask, Some(cost), &["Remove", "Cancel"], cx);
        cx.spawn(async move |this, cx| {
            if answer.await == Ok(0) {
                let _ = this.update(cx, |this, cx| {
                    then(this, cx);
                    if let Some(page) = &mut this.desk {
                        page.held = weigh();
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn clear(&mut self, cx: &mut Context<Self>) {
        let mine = crash::kept(&self.script, "history");
        let others = fs::read_dir(history()).into_iter().flatten().flatten().map(|e| e.path());
        for dir in others.filter(|d| *d != mine) {
            let _ = fs::remove_dir_all(dir);
        }
        self.wipe(cx);
    }

    fn defaults(&mut self, cx: &mut Context<Self>) {
        self.prefs = Prefs {
            window: self.prefs.window,
            spot: self.prefs.spot,
            side: self.prefs.side,
            dock: self.prefs.dock,
            ..Default::default()
        };
        self.tuned(cx);
    }

    fn device(&self, page: &Page, id: &'static str, now: &str, cx: &Context<Self>, f: fn(&mut Prefs, String)) -> Div {
        let name = |n: &str| {
            if n.is_empty() {
                "System default".to_string()
            } else {
                n.to_string()
            }
        };
        let option = |n: String| {
            let to = n.clone();
            div()
                .h(px(26.))
                .px(px(8.))
                .flex()
                .items_center()
                .rounded(px(4.))
                .whitespace_nowrap()
                .cursor_pointer()
                .text_color(rgb(if n == now { TEXT } else { MUTED }))
                .hover(|s| s.bg(rgb(BAR)).text_color(rgb(TEXT)))
                .child(name(&n))
                .on_mouse_down(MouseButton::Left, set(cx, move |p| f(p, to.clone())))
        };
        let all = [String::new()].into_iter().chain(page.devices.iter().cloned());
        let list = card().absolute().top(px(34.)).right_0().min_w(px(240.)).p_1().flex().flex_col();
        let open = move |page: &mut Page| {
            page.open = if page.open == id { "" } else { id };
            page.devices = if id == "mic" { inputs() } else { outputs() };
        };
        field(name(now))
            .relative()
            .w(px(240.))
            .justify_between()
            .cursor_pointer()
            .child(div().text_color(rgb(MUTED)).child("\u{25be}"))
            .on_mouse_down(MouseButton::Left, turn(cx, open))
            .children((page.open == id).then(|| deferred(enter(list.occlude().children(all.map(option)), id, ENTER, true))))
    }

    fn options(&self, page: &Page, cx: &Context<Self>) -> Vec<Row> {
        let (p, moved) = (&self.prefs, self.moved);
        fn pair(a: impl IntoElement, b: impl IntoElement) -> Div {
            div().flex().flex_none().items_center().gap(px(8.)).child(a).child(b)
        }
        let act = |label: &str, f: fn(&mut Self, &mut Window, &mut Context<Self>)| {
            button(label, false).px(px(12.)).on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, window, cx| {
                    f(this, window, cx);
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
        };
        let note = |text: String| div().text_size(px(12.)).text_color(rgb(MUTED)).child(text);
        let folder = match p.folder.is_empty() {
            true => "~/Movies/Origami".into(),
            false => home(&PathBuf::from(&p.folder)),
        };
        let tool = match p.ffmpeg.is_empty() {
            true => "Found automatically".into(),
            false => home(&PathBuf::from(&p.ffmpeg)),
        };
        let quality = QUALITIES.iter().position(|q| q.1.to_lowercase() == p.quality).unwrap_or(0);
        let codecs: Vec<(usize, &str)> = CODECS.iter().enumerate().map(|(i, c)| (i, c.1)).collect();
        let share = pulse::shared().map(|on| {
            let flip = cx.listener(move |this, _: &MouseDownEvent, _, cx| {
                if let Some(page) = &mut this.desk {
                    page.open = "";
                }
                this.moved = Some(("share", 0, Instant::now()));
                this.share(!on, cx)
            });
            let said = "Anonymous: which tools get used, and what went wrong in a crash.";
            (
                0,
                "Share usage and crash reports",
                said,
                knob("share", on, moved).on_mouse_down(MouseButton::Left, flip),
            )
        });
        let plug = &self.plug;
        let update = plug
            .have
            .as_ref()
            .zip(plug.feed.as_ref())
            .is_some_and(|(have, feed)| newer(&feed.0, have));
        let got = fs::metadata(plug::part()).map_or(0, |m| m.len());
        let (tone, state) = match &plug.have {
            _ if plug.busy && got > 0 => (MUTED, format!("Downloading\u{2026} {}", size(got))),
            _ if plug.busy => (MUTED, "Downloading\u{2026}".into()),
            _ if !plug.said.is_empty() => (ORANGE, plug.said.into()),
            Some(v) if v.is_empty() => (MUTED, "Installed".into()),
            Some(v) => (MUTED, format!("Installed \u{b7} v{v}")),
            None => (MUTED, "Not installed".into()),
        };
        let get = (!plug.busy && (update || plug.have.is_none()))
            .then(|| act(if update { "Update" } else { "Download" }, |this, _, cx| this.fetch(cx)).debug_selector(|| "get".into()));
        let rid = (!plug.busy && plug.have.is_some()).then(|| {
            act("Remove\u{2026}", |this, window, cx| {
                let ask = (
                    "Remove the 3D objects plugin?",
                    "model() clips stop drawing until it is downloaded again.",
                );
                this.confirm(ask, window, cx, Self::unplug)
            })
            .text_color(rgb(RED))
            .debug_selector(|| "drop".into())
        });
        let tools = div().flex().flex_none().items_center().gap(px(8.));
        let mut rows = vec![(
            0,
            "Check for updates on launch",
            "Shows a newer version on the launch screen. Nothing installs by itself.",
            switch("Check for updates on launch", moved, p.updates, cx, |p| p.updates = !p.updates),
        )];
        rows.extend(share);
        rows.extend([
            (
                0,
                "New project folder",
                "Where the New project dialog starts.",
                pair(
                    field(folder).w(px(220.)).text_color(rgb(MUTED)),
                    act("Choose\u{2026}", |this, _, cx| this.point(true, cx, |p, dir| p.folder = dir)),
                ),
            ),
            (
                0,
                "New project frame rate",
                "A new script starts with settings({ fps }) when this is not 30.",
                picks(
                    "New project frame rate",
                    moved,
                    p.fps,
                    &[(24, "24"), (30, "30"), (60, "60")],
                    cx,
                    |p, fps| p.fps = fps,
                ),
            ),
            (
                0,
                "Remember window size and layout",
                "Reopen with the same window size and place, code width and timeline height.",
                switch("Remember window size and layout", moved, p.layout, cx, |p| p.layout = !p.layout),
            ),
            (
                0,
                "Settings file",
                "",
                pair(
                    act("Reveal in Finder", |this, _, cx| {
                        this.prefs.save();
                        cx.reveal_path(&file());
                    }),
                    act("Reset all settings\u{2026}", |this, window, cx| {
                        this.confirm(
                            ("Put every setting and shortcut back to its default?", LOST),
                            window,
                            cx,
                            Self::defaults,
                        )
                    })
                    .text_color(rgb(RED)),
                ),
            ),
            (
                1,
                "Vim mode",
                "Escape puts the timeline in NORMAL mode, with h j k l, counts and marks. When off, Escape only closes what is open.",
                switch("Vim mode", moved, p.vim, cx, |p| p.vim = !p.vim),
            ),
            (
                1,
                "Font size",
                "9 to 28. The Bigger and Smaller code text shortcuts change it too.",
                stepper(format!("{}", p.font), cx, |p, by| p.font = (p.font + by).clamp(9., 28.)),
            ),
            (
                1,
                "Tab width",
                "Spaces added by Tab and by a new line after an open bracket.",
                picks("Tab width", moved, p.tab, &[(2, "2"), (4, "4"), (8, "8")], cx, |p, tab| p.tab = tab),
            ),
            (
                1,
                "Line numbers",
                "",
                switch("Line numbers", moved, p.numbers, cx, |p| p.numbers = !p.numbers),
            ),
            (
                1,
                "Autocomplete",
                "Suggest clip names, methods and file paths as you type.",
                switch("Autocomplete", moved, p.complete, cx, |p| p.complete = !p.complete),
            ),
            (
                1,
                "Fold long blocks on open",
                "Blocks of 8 or more lines start folded when a script opens.",
                switch("Fold long blocks on open", moved, p.fold, cx, |p| p.fold = !p.fold),
            ),
            (
                2,
                "Snapping",
                "A dragged clip catches on other clips' edges, the playhead and 0:00.",
                switch("Snapping", moved, p.snap, cx, |p| p.snap = !p.snap),
            ),
            (
                2,
                "Loop playback",
                "Repeat the whole timeline, or the range between marks a and b.",
                switch("Loop playback", moved, p.looping, cx, |p| p.looping = !p.looping),
            ),
            (
                2,
                "Scroll wheel",
                "Pans moves along the timeline, and \u{2318} scroll zooms.",
                picks("Scroll wheel", moved, p.pans, &[(false, "Zooms"), (true, "Pans")], cx, |p, pans| {
                    p.pans = pans
                }),
            ),
            (
                2,
                "Thumbnails on video clips",
                "",
                switch("Thumbnails on video clips", moved, p.thumbs, cx, |p| p.thumbs = !p.thumbs),
            ),
            (
                2,
                "Waveforms on audio clips",
                "",
                switch("Waveforms on audio clips", moved, p.waves, cx, |p| p.waves = !p.waves),
            ),
            (
                2,
                "New text clip length",
                "How long text from the type tool and the + menu, and pictures dropped on the timeline, stay on screen.",
                stepper(format!("{} s", p.text), cx, |p, by| {
                    p.text = (p.text + by as f64 / 2.).clamp(0.5, 60.)
                }),
            ),
            (
                3,
                "Default quality",
                "Used when a script does not set its own with settings({ preview }).",
                picks("Default quality", moved, quality, &QUALITIES, cx, |p, q| {
                    p.quality = QUALITIES[q].1.to_lowercase()
                }),
            ),
            (
                3,
                "Use proxy files while scrubbing",
                "Scrub on the camera's small .LRF copy when one sits beside the clip.",
                switch("Use proxy files while scrubbing", moved, p.proxy, cx, |p| p.proxy = !p.proxy),
            ),
            (
                3,
                "Frame cache memory",
                "Auto uses an eighth of this Mac's memory, up to 1 GB.",
                picks(
                    "Frame cache memory",
                    moved,
                    p.cache,
                    &[(0, "Auto"), (512, "512 MB"), (1024, "1 GB"), (2048, "2 GB"), (4096, "4 GB")],
                    cx,
                    |p, mb| p.cache = mb,
                ),
            ),
            (
                3,
                "Media cache",
                "Clip details Origami has already read and 3D models it has already drawn. Safe to clear.",
                pair(
                    note(size(page.held.0)),
                    act("Clear", |this, _, _| {
                        forget();
                        if let Some(page) = &mut this.desk {
                            page.held.0 = 0;
                        }
                    }),
                ),
            ),
            (
                4,
                "Output device",
                "",
                self.device(page, "out", &p.output, cx, |p, name| p.output = name),
            ),
            (
                4,
                "Microphone",
                "Used for voiceover takes.",
                self.device(page, "mic", &p.mic, cx, |p, name| p.mic = name),
            ),
            (
                5,
                "Format",
                "",
                picks("Format", moved, p.codec, &codecs, cx, |p, codec| p.codec = codec),
            ),
            (
                5,
                "Quality",
                "",
                picks("Quality", moved, p.grade, &GRADES, cx, |p, grade| p.grade = grade),
            ),
            (
                5,
                "Resolution",
                "",
                picks("Resolution", moved, p.height, &SIZES, cx, |p, height| p.height = height),
            ),
            (
                5,
                "Include audio",
                "",
                switch("Include audio", moved, p.audio, cx, |p| p.audio = !p.audio),
            ),
            (
                5,
                "ffmpeg",
                "Pick an ffmpeg with ffprobe beside it. Used the next time Origami opens.",
                pair(
                    field(tool).w(px(220.)).text_color(rgb(MUTED)),
                    match p.ffmpeg.is_empty() {
                        true => act("Choose\u{2026}", |this, _, cx| this.point(false, cx, |p, tool| p.ffmpeg = tool)),
                        false => act("Use default", |this, _, cx| {
                            this.prefs.ffmpeg.clear();
                            this.tuned(cx);
                        }),
                    },
                ),
            ),
            (
                6,
                "Reload when the script changes on disk",
                "Picks up edits made in another editor or by an agent. When off, you are asked which version to keep.",
                switch("Reload when the script changes on disk", moved, p.reload, cx, |p| {
                    p.reload = !p.reload
                }),
            ),
            (
                6,
                "Merge disk changes into unsaved code",
                "When off, you pick between your version and the one on disk.",
                switch("Merge disk changes into unsaved code", moved, p.merge, cx, |p| p.merge = !p.merge),
            ),
            (
                6,
                "History size per project",
                "The oldest saved versions drop off past this.",
                picks(
                    "History size per project",
                    moved,
                    p.history,
                    &[(20, "20 MB"), (50, "50 MB"), (200, "200 MB"), (1024, "1 GB")],
                    cx,
                    |p, mb| p.history = mb,
                ),
            ),
            (
                6,
                "Saved history",
                "",
                pair(
                    note(match page.held.2 {
                        0 => "empty".into(),
                        1 => format!("{} in 1 project", size(page.held.1)),
                        n => format!("{} in {n} projects", size(page.held.1)),
                    }),
                    act("Clear all\u{2026}", |this, window, cx| {
                        this.confirm(("Remove every project's saved versions?", LOST), window, cx, Self::clear)
                    })
                    .text_color(rgb(RED)),
                ),
            ),
            (
                PLUGINS,
                "3D objects",
                "Adds model() clips from .glb, .gltf, .fbx and .obj files.",
                tools.child(note(state).text_color(rgb(tone))).children(get).children(rid),
            ),
        ]);
        rows
    }

    fn agents(&self, page: &Page, cx: &Context<Self>) -> Vec<Div> {
        let panel = || card().h(px(40.)).px(px(12.)).flex().items_center().gap(px(10.));
        let dot = |tone: u32| div().size(px(8.)).flex_none().rounded_full().bg(rgb(tone));
        let caller = |(name, did, ago): (String, &'static str, u64)| {
            panel()
                .child(dot(GREEN))
                .child(div().w(px(150.)).flex_none().font_weight(FontWeight::MEDIUM).child(name))
                .child(div().flex_1().text_size(px(12.)).text_color(rgb(MUTED)).child(did))
                .child(div().text_size(px(12.)).text_color(rgb(DIM)).child(format!("{ago} s ago")))
        };
        let mut callers: Vec<Div> = agent::callers().into_iter().map(caller).collect();
        if callers.is_empty() {
            let none = "No agent connected. Run the setup command below in a terminal to add one.";
            callers.push(
                panel()
                    .child(dot(BORDER))
                    .child(div().text_size(px(12.)).text_color(rgb(MUTED)).child(none)),
            );
        }
        let (tone, state) = match (agent::port(), self.prefs.port) {
            (Some(on), want) if on == want => (GREEN, "Listening".to_string()),
            (Some(on), want) => (ORANGE, format!("Listening on {on}. Reopen Origami to move to {want}.")),
            (None, want) => (
                RED,
                format!("Port {want} is in use, so no agent can connect. Pick another, then reopen Origami."),
            ),
        };
        let typing = page.port.clone();
        let port = field(typing.clone().unwrap_or(self.prefs.port.to_string()))
            .w(px(90.))
            .cursor_text()
            .when(typing.is_some(), |d| {
                d.border_color(rgb(BLUE)).child(div().w(px(1.)).h(px(14.)).bg(rgb(BLUE)))
            })
            .on_mouse_down(MouseButton::Left, turn(cx, |page| page.port = Some(String::new())));
        let status = div().flex().items_center().gap(px(6.)).text_size(px(12.)).text_color(rgb(tone));
        let said = (!page.said.is_empty()).then(|| div().text_color(rgb(ORANGE)).child(page.said));
        let words = div()
            .flex_1()
            .flex()
            .flex_col()
            .gap(px(4.))
            .child(div().font_weight(FontWeight::MEDIUM).child("Port"))
            .child(status.child(dot(tone).size(px(6.))).child(state).children(said));
        let row = || div().py(px(14.)).border_b_1().border_color(rgb(LINE));
        let copy = cx.listener(|this, _: &MouseDownEvent, _, cx| {
            cx.write_to_clipboard(ClipboardItem::new_string(agent::link()));
            this.note = "copied: paste it in a terminal to connect Claude Code".into();
            cx.stop_propagation();
        });
        let command = card()
            .h(px(36.))
            .pl(px(12.))
            .pr(px(6.))
            .flex()
            .items_center()
            .justify_between()
            .gap(px(12.))
            .bg(rgb(INK))
            .child(div().text_size(px(12.)).child(agent::link()))
            .child(chip("Copy").cursor_pointer().on_mouse_down(MouseButton::Left, copy));
        vec![
            row().flex().flex_col().gap(px(8.)).children(callers),
            row().flex().items_center().justify_between().gap(px(24.)).child(words).child(port),
            row()
                .flex()
                .flex_col()
                .gap(px(10.))
                .child(div().font_weight(FontWeight::MEDIUM).child("Setup command"))
                .child(command),
        ]
    }

    fn shortcut(&self, page: &Page, (id, _, label, default): (&'static str, &str, &'static str, &str), cx: &Context<Self>) -> Div {
        let (key, changed) = (self.prefs.key(id), self.prefs.keys.contains_key(id));
        let hear = cx.listener(move |this, _: &MouseDownEvent, _, cx| {
            if let Some(page) = &mut this.desk {
                (page.hearing, page.clash, page.said, page.port) = (Some(id), None, "", None);
            }
            this.deaf = true;
            cx.clear_key_bindings();
            cx.stop_propagation();
            cx.notify();
        });
        let undo = set(cx, move |p| p.assign(id, COMMANDS.iter().find(|c| c.0 == id).map_or("", |c| c.3)));
        let slot = match (page.hearing == Some(id), &page.clash) {
            (true, _) => {
                let ask = if page.said.is_empty() { "Press keys\u{2026}" } else { page.said };
                field(ask.into())
                    .h(px(24.))
                    .border_color(rgb(BLUE))
                    .bg(rgb(BG))
                    .text_size(px(12.))
                    .text_color(rgb(BLUE))
            }
            (_, Some(clash)) if clash.0 == id => keycaps(&clash.1, ORANGE).text_color(rgb(ORANGE)),
            _ => keycaps(key, BORDER),
        };
        let dot = div()
            .w(px(14.))
            .flex_none()
            .children(changed.then(|| div().size(px(6.)).rounded_full().bg(rgb(BLUE))));
        let reset = div()
            .text_size(px(12.))
            .text_color(rgb(DIM))
            .cursor_pointer()
            .hover(|s| s.text_color(rgb(TEXT)));
        let row = div()
            .h(px(36.))
            .flex()
            .items_center()
            .child(dot)
            .child(div().flex_1().child(label))
            .children((changed && default != key).then(|| reset.mr(px(14.)).child("Reset").on_mouse_down(MouseButton::Left, undo)))
            .child(slot.cursor_pointer().on_mouse_down(MouseButton::Left, hear));
        let Some((_, new, by)) = page.clash.as_ref().filter(|c| c.0 == id) else {
            return row.border_b_1().border_color(rgb(LINE));
        };
        let (new, fixed) = (new.clone(), TAKEN.iter().any(|t| t.0 == new));
        let said = match fixed {
            true => format!("{} is kept for {by} and cannot be moved.", caps(&new).concat()),
            false => format!("{} already runs {by}.", caps(&new).concat()),
        };
        let cancel = turn(cx, |page| page.clash = None);
        let other = COMMANDS.iter().find(|c| c.2 == *by).map(|c| c.0);
        let took = move |next: Option<&'static str>| {
            let new = new.clone();
            cx.listener(move |this, _: &MouseDownEvent, _, cx| {
                this.rebind(id, &new, cx);
                if let Some(page) = &mut this.desk {
                    (page.clash, page.hearing) = (None, next);
                }
                if next.is_some() {
                    this.deaf = true;
                    cx.clear_key_bindings();
                }
                cx.stop_propagation();
            })
        };
        let (take, then) = (took(None), other.filter(|_| !fixed).map(|_| took(other)));
        let after = format!("Use here, then set {}", by.trim_end_matches('\u{2026}'));
        let plain = |label: &'static str| div().text_color(rgb(MUTED)).cursor_pointer().child(label);
        let answer = div()
            .h(px(36.))
            .px(px(12.))
            .flex()
            .items_center()
            .gap(px(16.))
            .border_t_1()
            .border_color(rgb(BORDER))
            .text_size(px(12.))
            .child(div().flex_1().text_color(rgb(ORANGE)).child(said))
            .child(plain("Cancel").on_mouse_down(MouseButton::Left, cancel))
            .children((!fixed).then(|| chip("Use here instead").cursor_pointer().on_mouse_down(MouseButton::Left, take)))
            .children(then.map(|then| {
                chip(&after)
                    .debug_selector(|| "then".into())
                    .cursor_pointer()
                    .on_mouse_down(MouseButton::Left, then)
            }));
        card()
            .border_color(rgb(ORANGE))
            .flex()
            .flex_col()
            .child(row.pr(px(8.)))
            .child(answer)
    }

    fn shortcuts(&self, page: &Page, query: &str, cx: &Context<Self>) -> Vec<Div> {
        let met = |c: &&(&str, &str, &str, &str)| {
            let named = c.2.to_lowercase().contains(query) || caps(self.prefs.key(c.0)).concat().to_lowercase().contains(query);
            named && (!page.changed || self.prefs.keys.contains_key(c.0))
        };
        let (mut out, mut group) = (vec![], "");
        for c in COMMANDS.iter().filter(met) {
            if std::mem::replace(&mut group, c.1) != c.1 {
                let head = div().pt(px(18.)).pb(px(6.)).text_size(px(11.)).text_color(rgb(DIM));
                out.push(head.child(c.1.to_uppercase()));
            }
            out.push(self.shortcut(page, *c, cx));
        }
        out
    }

    pub fn settings(&self, cx: &mut Context<Self>) -> Div {
        let Some(page) = &self.desk else { return div() };
        let query = page.query.to_lowercase();
        let (pane, searching) = (page.pane, !query.is_empty());
        let rows = self.options(page, cx);
        let met = |r: &Row| match searching {
            true => r.1.to_lowercase().contains(&query) || r.2.to_lowercase().contains(&query),
            false => r.0 == pane,
        };
        let mut body: Vec<Div> = rows.into_iter().filter(met).map(line).collect();
        if pane == AGENT && !searching {
            body.extend(self.agents(page, cx));
        }
        if pane == KEYBOARD || searching {
            body.extend(self.shortcuts(page, &query, cx));
        }
        if body.is_empty() {
            body.push(div().py(px(24.)).text_color(rgb(DIM)).child("Nothing matches."));
        }
        let moved = self.prefs.keys.len();
        let filter = |label: String, changed: bool| {
            let from = page.changed as usize;
            let hit = cx.listener(move |this, _: &MouseDownEvent, _, cx| {
                this.moved = Some(("changed", from, Instant::now()));
                if let Some(page) = &mut this.desk {
                    page.changed = changed;
                }
                cx.stop_propagation();
                cx.notify();
            });
            (label, None, true, Some(Box::new(hit) as Hit))
        };
        let filters = (pane == KEYBOARD && !searching).then(|| {
            let both = vec![filter("All".into(), false), filter(format!("Changed \u{b7} {moved}"), true)];
            let on = Some(page.changed as usize);
            div()
                .pt(px(14.))
                .flex()
                .child(group("changed", both, on, self.moved).bg(rgb(PANEL)))
        });
        let (title, about) = match searching {
            true => ("Search", "Settings and shortcuts that match."),
            false => PANES[pane],
        };
        let undo = div()
            .text_size(px(12.))
            .text_color(rgb(DIM))
            .cursor_pointer()
            .hover(|s| s.text_color(rgb(TEXT)))
            .child(if pane == KEYBOARD {
                "Reset all shortcuts"
            } else {
                "Reset this page"
            })
            .on_mouse_down(MouseButton::Left, set(cx, move |p| restore(p, pane)));
        let head = div()
            .flex()
            .items_end()
            .justify_between()
            .pb(px(20.))
            .border_b_1()
            .border_color(rgb(BORDER))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(div().text_size(px(22.)).font_weight(FontWeight::BOLD).child(title))
                    .child(div().text_color(rgb(MUTED)).child(about)),
            )
            .children((!searching && pane != PLUGINS).then_some(undo));
        let nav = |(i, name): (usize, &(&'static str, &str))| {
            let on = !searching && pane == i;
            let count = (i == KEYBOARD).then(|| div().text_size(px(12.)).text_color(rgb(DIM)).child(COMMANDS.len().to_string()));
            let over = cx.listener(move |this, over: &bool, _, cx| {
                if let Some(page) = &mut this.desk {
                    let now = Some((i, Instant::now()));
                    (page.warm, page.cool) = if *over {
                        (now, page.cool)
                    } else {
                        (page.warm.filter(|w| w.0 != i), now)
                    };
                }
                cx.notify();
            });
            let item = div()
                .id(("nav", i))
                .h(px(30.))
                .px(px(10.))
                .flex()
                .flex_none()
                .items_center()
                .justify_between()
                .rounded(px(6.))
                .cursor_pointer()
                .text_color(rgb(if on { TEXT } else { MUTED }))
                .when(on, |d| d.bg(rgb(BAR)).font_weight(FontWeight::MEDIUM))
                .when(calm() && !on, |d| d.hover(|s| s.bg(rgba(BAR << 8 | 0x80)).text_color(rgb(TEXT))))
                .on_hover(over)
                .child(name.0)
                .children(count)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _, _, cx| {
                        if let Some(page) = &mut this.desk {
                            (page.pane, page.query, page.open, page.port, page.clash, page.hearing) =
                                (i, String::new(), "", None, None, None)
                        }
                        if i == PLUGINS {
                            this.stock(true, cx);
                        }
                        cx.stop_propagation();
                        cx.notify();
                    }),
                );
            let lit = |d: Stateful<Div>, t: f32| d.bg(rgba(BAR << 8 | (t * 128.) as u32)).text_color(rgb(mix(MUTED, TEXT, t)));
            let fade = Animation::new(SLIDE);
            let leaving = page.cool.filter(|c| c.0 == i && c.1.elapsed() < SLIDE * 2);
            match (on || calm(), page.warm.filter(|w| w.0 == i), leaving) {
                (false, Some(_), _) => item.with_animation(("warm", i), fade, lit).into_any_element(),
                (false, None, Some(_)) => item
                    .with_animation(("cool", i), fade, move |d, t| lit(d, 1. - t))
                    .into_any_element(),
                _ => item.into_any_element(),
            }
        };
        let search = card()
            .h(px(30.))
            .mb(px(14.))
            .px(px(10.))
            .flex()
            .flex_none()
            .items_center()
            .bg(rgb(BG))
            .children(searching.then(|| page.query.clone()))
            .child(div().w(px(1.)).h(px(14.)).bg(rgb(BLUE)))
            .children((!searching).then(|| div().text_color(rgb(DIM)).child("Search settings")));
        let back = div()
            .h(px(24.))
            .px(px(8.))
            .flex()
            .flex_none()
            .items_center()
            .gap(px(8.))
            .rounded(px(4.))
            .debug_selector(|| "back".into())
            .text_color(rgb(MUTED))
            .cursor_pointer()
            .hover(|s| s.bg(rgb(BORDER)).text_color(rgb(TEXT)))
            .text_size(px(16.))
            .child("\u{2190}")
            .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| this.tuning(cx)));
        let side = div()
            .w(px(248.))
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(2.))
            .px(px(12.))
            .py(px(20.))
            .bg(rgb(PANEL))
            .border_r_1()
            .border_color(rgb(BORDER))
            .debug_selector(|| "settings".into())
            .child(search)
            .children(PANES.iter().enumerate().take(KEYBOARD).map(&nav))
            .child(div().h(px(1.)).my(px(6.)).flex_none().bg(rgb(BORDER)))
            .child(nav((KEYBOARD, &PANES[KEYBOARD])));
        let sheet = div()
            .id("settings")
            .flex_1()
            .min_w_0()
            .overflow_y_scroll()
            .px(px(64.))
            .py(px(36.))
            .child(
                div()
                    .w(px(760.))
                    .max_w_full()
                    .flex()
                    .flex_col()
                    .child(head)
                    .children(filters)
                    .children(body),
            );
        let bar = |text: String| div().text_size(px(12.)).text_color(rgb(DIM)).child(text);
        self.listen(div(), cx)
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(BG))
            .text_color(rgb(TEXT))
            .text_size(px(13.))
            .font_family(FONT)
            .on_key_down(cx.listener(|this, e: &KeyDownEvent, window, cx| this.typed(e, window, cx)))
            .on_mouse_down(
                MouseButton::Left,
                turn(cx, |page| (page.open, page.port, page.hearing) = ("", None, None)),
            )
            .child(
                div()
                    .h(px(34.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .pl(px(74.))
                    .gap(px(8.))
                    .bg(rgb(BAR))
                    .border_b_1()
                    .border_color(rgb(BORDER))
                    .child(back)
                    .child(div().text_color(rgb(DIM)).child("Settings")),
            )
            .child(div().flex().flex_1().min_h_0().child(side).child(sheet))
            .child(
                div()
                    .h(px(28.))
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px_3()
                    .bg(rgb(BAR))
                    .border_t_1()
                    .border_color(rgb(BORDER))
                    .child(bar(home(&file())))
                    .child(bar("changes save as you make them \u{b7} esc closes".into())),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::menu::install;
    use gpui::{Entity, TestAppContext, VisualTestContext};
    use std::sync::Arc;

    fn open<'a>(cx: &'a mut TestAppContext, name: &str) -> (Entity<Origami>, &'a mut VisualTestContext, PathBuf) {
        let path = fs::canonicalize(crate::tests::scratch(name)).unwrap().join("edit.js");
        let src = "stack(\n  color(\"#203040\").for(4),\n)";
        fs::write(&path, src).unwrap();
        let tl = origami_lang::eval(&path, false, origami_engine::footprint).unwrap();
        cx.update(install);
        let (view, cx) = cx.add_window_view(|window, cx| {
            let mut app = crate::fresh(cx.focus_handle(), vec![]);
            (app.script, app.lines, app.tl) = (path.clone(), src.lines().map(String::from).collect(), Arc::new(tl));
            window.focus(&app.focus);
            window.activate_window();
            app
        });
        cx.run_until_parked();
        (view, cx, path)
    }

    // Vim mode is off unless Settings turns it on: Escape then leaves mouse mode alone, with it on
    // Escape enters NORMAL mode, and turning it off again brings the mouse back.
    #[gpui::test]
    fn vim_mode_is_opt_in(cx: &mut TestAppContext) {
        let (view, cx, _) = open(cx, "vim-off");
        let flip = |cx: &mut VisualTestContext, on: bool| {
            view.update(cx, |o, cx| {
                o.prefs.vim = on;
                o.tuned(cx);
            })
        };
        cx.simulate_keystrokes("escape");
        assert!(view.update(cx, |o, _| o.mouse && !o.prefs.vim));
        flip(cx, true);
        cx.simulate_keystrokes("escape");
        assert!(view.update(cx, |o, _| !o.mouse));
        flip(cx, false);
        assert!(view.update(cx, |o, _| o.mouse));
    }

    // A shortcut recorded in Settings takes over at once: a plain key moved elsewhere stops doing its
    // old job, a key another command holds is only taken after asking, with the choice to go straight
    // on to giving that command a new key, a key the app keeps for itself is refused, and a shortcut
    // with cmd moves the same way, its old keys then doing nothing.
    #[gpui::test]
    fn recorded_keys_take_over(cx: &mut TestAppContext) {
        let (view, cx, path) = open(cx, "rebind");
        let hear = |cx: &mut VisualTestContext, id: &'static str, keys: &str| {
            view.update(cx, |o, cx| {
                o.desk = Some(Page {
                    hearing: Some(id),
                    ..Default::default()
                });
                o.deaf = true;
                cx.clear_key_bindings();
                cx.notify();
            });
            cx.run_until_parked();
            cx.simulate_keystrokes(keys);
            view.update(cx, |o, cx| o.poll(cx));
        };
        let shut = |cx: &mut VisualTestContext| {
            view.update(cx, |o, cx| o.tuning(cx));
            cx.run_until_parked();
        };
        let keys = |cx: &mut VisualTestContext, ids: [&str; 2]| view.update(cx, |o, _| ids.map(|id| o.prefs.key(id).to_string()));
        hear(cx, "play", "p");
        shut(cx);
        cx.simulate_keystrokes("space");
        assert!(view.update(cx, |o, _| o.player.is_none()));
        cx.simulate_keystrokes("p");
        assert!(view.update(cx, |o, _| o.player.take().is_some()));
        hear(cx, "split", "t");
        assert_eq!(keys(cx, ["split", "type"]), ["s", "t"]);
        cx.simulate_keystrokes("enter");
        assert_eq!(keys(cx, ["split", "type"]), ["t", ""]);
        hear(cx, "type", "t");
        view.update(cx, |o, cx| {
            o.desk.as_mut().unwrap().pane = KEYBOARD;
            cx.notify();
        });
        cx.run_until_parked();
        let then = cx.debug_bounds("then").unwrap().center();
        cx.simulate_mouse_down(then, MouseButton::Left, gpui::Modifiers::default());
        cx.simulate_mouse_up(then, MouseButton::Left, gpui::Modifiers::default());
        assert_eq!(keys(cx, ["type", "split"]), ["t", ""]);
        assert!(view.update(cx, |o, _| o.desk.as_ref().unwrap().hearing == Some("split")));
        cx.simulate_keystrokes("s");
        view.update(cx, |o, cx| o.poll(cx));
        assert_eq!(keys(cx, ["type", "split"]), ["t", "s"]);
        hear(cx, "save", "cmd-q");
        cx.simulate_keystrokes("enter");
        hear(cx, "save", "e");
        assert!(view.update(cx, |o, _| o.desk.as_ref().unwrap().hearing == Some("save")));
        cx.simulate_keystrokes("cmd-e");
        view.update(cx, |o, cx| o.poll(cx));
        assert_eq!(keys(cx, ["save", "find"]), ["cmd-e", "cmd-f"]);
        shut(cx);
        let edit = |cx: &mut VisualTestContext, keys: &str| {
            view.update(cx, |o, _| {
                o.lines.push("// mine".into());
                o.dirty = true;
            });
            cx.simulate_keystrokes(keys);
            view.update(cx, |o, _| o.dirty)
        };
        assert!(edit(cx, "cmd-s"));
        assert!(!edit(cx, "cmd-e") && fs::read_to_string(path).unwrap().contains("// mine"));
    }

    // Going to another pane while a shortcut waits for its new keys stops waiting, so typing there
    // searches instead of quietly giving the command those keys, and the menu keys work again.
    #[gpui::test]
    fn leaving_the_keyboard_pane_stops_recording(cx: &mut TestAppContext) {
        let (view, cx, _) = open(cx, "hear-leave");
        view.update(cx, |o, cx| {
            o.desk = Some(Page {
                pane: KEYBOARD,
                hearing: Some("play"),
                ..Default::default()
            });
            o.deaf = true;
            cx.clear_key_bindings();
            cx.notify();
        });
        cx.run_until_parked();
        let side = cx.debug_bounds("settings").unwrap();
        cx.simulate_click(
            side.origin + gpui::point(px(40.), px(20. + 30. + 14. + 32. + 15.)),
            Default::default(),
        );
        cx.simulate_keystrokes("v");
        view.update(cx, |o, cx| o.poll(cx));
        let page = view.update(cx, |o, _| o.desk.as_ref().map(|d| (d.pane, d.query.clone(), d.hearing)));
        assert_eq!(page, Some((1, "v".into(), None)));
        assert!(view.update(cx, |o, _| o.prefs.keys.is_empty() && !o.deaf));
    }

    // The gear at the top right opens the Settings page, which draws every pane, with a switch and a
    // segmented choice in mid-slide and the sidebar's hover fading in and out; typing filters
    // settings and shortcuts by name, Escape first clears the search and then closes the page, and
    // Back, at the top left beside the window buttons, closes it too.
    #[gpui::test]
    fn page_draws_searches_and_closes(cx: &mut TestAppContext) {
        let (view, cx, _) = open(cx, "settings-page");
        let gear = cx.debug_bounds("gear").unwrap().center();
        cx.simulate_mouse_down(gear, MouseButton::Left, gpui::Modifiers::default());
        cx.simulate_mouse_up(gear, MouseButton::Left, gpui::Modifiers::default());
        assert!(view.update(cx, |o, _| o.desk.is_some()));
        for pane in 0..PANES.len() {
            view.update(cx, |o, cx| {
                let page = o.desk.as_mut().unwrap();
                (page.pane, page.warm, page.cool) = (pane, Some((0, Instant::now())), Some((1, Instant::now())));
                o.prefs.tab = 4;
                o.moved = Some((["Vim mode", "Tab width"][pane % 2], 0, Instant::now()));
                cx.notify();
            });
            cx.run_until_parked();
            assert!(cx.debug_bounds("settings").is_some(), "{pane}");
        }
        cx.simulate_keystrokes("v i m");
        let found = view.update(cx, |o, cx| {
            let page = o.desk.as_ref().unwrap();
            let rows = o.options(page, cx).into_iter().filter(|r| r.1.to_lowercase().contains(&page.query));
            (
                page.query.clone(),
                rows.map(|r| r.1).collect::<Vec<_>>(),
                o.shortcuts(page, &page.query, cx).len(),
            )
        });
        assert_eq!(found, ("vim".into(), vec!["Vim mode"], 0));
        cx.simulate_keystrokes("escape");
        assert!(view.update(cx, |o, _| o.desk.as_ref().is_some_and(|d| d.query.is_empty())));
        cx.simulate_keystrokes("escape");
        assert!(view.update(cx, |o, _| o.desk.is_none()));
        view.update(cx, |o, cx| o.tuning(cx));
        cx.run_until_parked();
        let back = cx.debug_bounds("back").unwrap();
        assert!(f32::from(back.top()) < 34. && f32::from(back.left()) < 120.);
        cx.simulate_mouse_down(back.center(), MouseButton::Left, gpui::Modifiers::default());
        assert!(view.update(cx, |o, _| o.desk.is_none()));
    }

    // Each setting reaches the code it is meant to change: tab width and text length shape what is
    // typed, line numbers narrow the gutter, and with reloading off a script changed on disk waits
    // for an answer instead of replacing the code.
    #[gpui::test]
    fn settings_reach_the_editor(cx: &mut TestAppContext) {
        let (view, cx, path) = open(cx, "settings-reach");
        view.update(cx, |o, cx| {
            (o.prefs.tab, o.prefs.text, o.prefs.numbers, o.prefs.reload) = (4, 1.5, false, false);
            o.tuned(cx);
            assert_eq!(o.gutter(), 12. + 1.5 * o.glyph());
            o.cursor = Some((0, 6));
            o.edit("enter", false);
            assert_eq!(o.lines[1], "    ");
            o.lines.remove(1);
            o.write("text");
            assert!(o.lines.iter().any(|l| l.contains(".for(1.5)")));
            o.agreed = o.lines.clone();
            (o.dirty, o.clash) = (false, false);
            fs::write(&path, "stack(\n  color(\"#000000\").for(1),\n)\n").unwrap();
            let mine = o.lines.clone();
            o.load(cx);
            assert!(o.clash && o.lines == mine);
            o.stay();
            o.dirty = false;
            o.load(cx);
            assert!(!o.clash && o.lines[1].contains("#000000"));
        });
    }
}
