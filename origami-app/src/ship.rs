use crate::{
    Origami, crash,
    feel::{DIALOG, ENTER, Hit, enter, group, knob, press, sheen},
    journal,
    keys::stamp,
    menu::place,
    pulse,
    view::{BAR, BG, BLUE, BORDER, DIM, INK, MUTED, PANEL, TEXT, card},
};
use gpui::{
    AnyElement, App, Context, Div, MouseButton, MouseDownEvent, PromptLevel, SharedString, Stateful, Window, div, prelude::*, px, rgb, rgba,
};
use origami_engine::{Codec, Opts, SILENT, cease, marks, mp3, render, silent, sized};
use origami_lang::Clip;
use std::{
    env, fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    thread,
    time::Instant,
};

pub struct Ship {
    path: PathBuf,
    opts: Opts,
    sound: Codec,
    clip: bool,
    soft: bool,
}

pub const SIZES: [(u32, &str); 4] = [(0, "Timeline"), (2160, "4K"), (1080, "1080p"), (720, "720p")];
pub const CODECS: [(Codec, &str); 3] = [(Codec::H264, "H.264"), (Codec::Hevc, "HEVC"), (Codec::ProRes, "ProRes 422")];
const SOUNDS: [(Codec, &str); 3] = [(Codec::M4a, "M4A"), (Codec::Wav, "WAV"), (Codec::Mp3, "MP3")];
pub const GRADES: [(u8, &str); 3] = [(80, "High"), (70, "Standard"), (50, "Small")];

const VOID: &str = "nothing to export yet: add a clip first";

const MEDIA: [&str; 14] = [
    "mp4", "mov", "m4v", "mkv", "avi", "webm", "gif", "mp3", "wav", "m4a", "aac", "aif", "aiff", "flac",
];

fn most(o: &Opts, (w, h): (usize, usize), fps: u32, secs: f64) -> f64 {
    let (bits, small) = match (o.codec, o.quality) {
        (Codec::ProRes, _) => (2.6, 0.41),
        (Codec::H264, 80) => (1.2, 0.25),
        (Codec::H264, 70) => (0.74, 0.25),
        (Codec::Hevc, 80) => (0.8, 0.25),
        (Codec::Hevc, 70) => (0.45, 0.25),
        _ => (0.23, 0.25),
    };
    let area = (w * h) as f64;
    let sound = if o.audio { 256e3 } else { 0. };
    (bits * (2e6 / area).max(1.).powf(small) * area * fps as f64 + sound) * secs / 8e6
}

fn about(codec: Codec, secs: f64) -> String {
    let rate = if codec == Codec::Wav { 1536e3 } else { 256e3 };
    format!("\u{2248} {:.1} MB", (rate * secs / 8e6).max(0.1))
}

fn kinds(mp3: bool) -> &'static [(Codec, &'static str)] {
    &SOUNDS[..if mp3 { 3 } else { 2 }]
}

fn part(label: &str, (from, to): (f64, f64), room: usize) -> String {
    let brief = |t: f64| format!("{}:{:02}", t as u64 / 60, t as u64 % 60);
    let times = format!("{}\u{2013}{}", brief(from), brief(to));
    let room = room.saturating_sub(times.chars().count() + 3);
    match label.chars().count() {
        n if n == 0 || n > room && room < 5 => times,
        n if n > room => format!("{}\u{2026} \u{b7} {times}", label.chars().take(room - 1).collect::<String>()),
        _ => format!("{label} \u{b7} {times}"),
    }
}

fn upto(mb: f64) -> String {
    let step = if mb < 10. { 1. } else { 5. * 10f64.powf(mb.log10().floor() - 1.) };
    format!("up to {} MB", (mb / step).ceil() * step)
}

fn format(path: &Path) -> Option<String> {
    let ext = path.extension()?.to_string_lossy().to_lowercase();
    MEDIA.contains(&ext.as_str()).then_some(ext)
}

fn suffix(path: &Path, codec: Codec) -> PathBuf {
    let mut name = if format(path).is_some() {
        path.with_extension("")
    } else {
        path.to_path_buf()
    }
    .into_os_string();
    name.push(match codec {
        Codec::ProRes => ".mov",
        Codec::M4a => ".m4a",
        Codec::Wav => ".wav",
        Codec::Mp3 => ".mp3",
        _ => ".mp4",
    });
    name.into()
}

fn free(path: &Path) -> PathBuf {
    let (stem, ext) = (
        path.file_stem().unwrap_or_default().to_string_lossy(),
        path.extension().unwrap_or_default().to_string_lossy(),
    );
    (2..)
        .map(|n| path.with_file_name(format!("{stem} {n}.{ext}")))
        .find(|p| !p.exists())
        .unwrap()
}

pub fn home(path: &Path) -> String {
    let p = path.to_string_lossy().to_string();
    match env::var("HOME") {
        Ok(h) if p.starts_with(&h) => format!("~{}", &p[h.len()..]),
        _ => p,
    }
}

fn hit(
    cx: &Context<Origami>,
    slid: Option<(&'static str, usize)>,
    f: impl Fn(&mut Ship) + 'static,
) -> impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static {
    Origami::touch(cx, move |this, _, _, _| {
        this.ship.iter_mut().for_each(&f);
        this.moved = slid.map(|(name, from)| (name, from, Instant::now())).or(this.moved);
    })
}

pub fn hint(text: &str) -> Div {
    div().text_size(px(11.)).text_color(rgb(DIM)).child(text.to_string())
}

pub fn quiet(text: &str) -> Div {
    let link = div().text_size(px(12.)).text_color(rgb(DIM)).cursor_pointer();
    link.hover(|s| s.text_color(rgb(TEXT))).child(text.to_string())
}

pub fn row(label: &str, body: Div) -> Div {
    div()
        .flex()
        .gap(px(16.))
        .child(
            div()
                .w(px(96.))
                .flex_none()
                .pt(px(6.))
                .text_color(rgb(MUTED))
                .child(label.to_string()),
        )
        .child(body.flex_1().min_w_0().flex().flex_col().items_start().gap(px(6.)))
}

pub fn button(label: &str, main: bool) -> Stateful<Div> {
    press(div(), SharedString::from(label.to_string()))
        .h(px(30.))
        .px(px(16.))
        .flex()
        .items_center()
        .gap(px(8.))
        .rounded(px(6.))
        .cursor_pointer()
        .when(main, |d| d.bg(rgb(BLUE)).text_color(rgb(INK)))
        .when(!main, |d| d.border_1().border_color(rgb(BORDER)).hover(|s| s.bg(rgb(BAR))))
        .relative()
        .child(label.to_string())
        .children(main.then(|| sheen(6.)))
}

pub fn frame(
    title: &str,
    head: String,
    body: impl Into<Option<Div>>,
    foot: Div,
    shut: impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static,
) -> Div {
    let body = body.into();
    let panel = div()
        .w(px(600.))
        .max_h_full()
        .flex()
        .flex_col()
        .bg(rgb(PANEL))
        .border_1()
        .border_color(rgb(BORDER))
        .rounded(px(10.))
        .occlude()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(
            div()
                .flex_none()
                .flex()
                .flex_col()
                .gap(px(4.))
                .px(px(24.))
                .pt(px(20.))
                .pb(px(16.))
                .when(body.is_some(), |d| d.border_b_1())
                .border_color(rgb(BORDER))
                .child(
                    div()
                        .text_size(px(15.))
                        .font_weight(gpui::FontWeight::BOLD)
                        .child(title.to_string()),
                )
                .children((!head.is_empty()).then(|| div().text_size(px(12.)).text_color(rgb(MUTED)).child(head))),
        )
        .children(body.map(|body| {
            body.id("choices")
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .gap(px(18.))
                .px(px(24.))
                .py(px(20.))
        }))
        .child(
            foot.flex_none()
                .flex()
                .items_center()
                .gap(px(10.))
                .px(px(24.))
                .py(px(14.))
                .border_t_1()
                .border_color(rgb(BORDER)),
        );
    div()
        .absolute()
        .inset_0()
        .flex()
        .justify_center()
        .items_start()
        .pt(px(96.))
        .bg(rgba(0x13161ba6))
        .occlude()
        .on_mouse_down(MouseButton::Left, shut)
        .child(panel)
}

impl Origami {
    fn kept(&self) -> PathBuf {
        crash::kept(&self.script, "export")
    }

    pub fn ask(&mut self) {
        self.enact();
        if self.export.is_some() {
            return self.note = "an export is already running: wait for it to finish".into();
        }
        if !self.usher() {
            return;
        }
        if self.bare() {
            return self.note = VOID.into();
        }
        let dir = self.script.parent().unwrap_or(Path::new(".")).to_path_buf();
        let name = dir.file_name().map_or("out".into(), |n| n.to_string_lossy().to_string());
        let kept = origami_lang::load(&self.kept()).ok();
        let kept: Option<(PathBuf, PathBuf, u32, usize, u8, bool)> = kept.and_then(|s| serde_json::from_str(&s).ok());
        thread::spawn(mp3);
        self.ship = Some(match kept {
            Some((script, path, height, codec, quality, audio)) if script == self.script && path.is_absolute() => {
                let was = CODECS.iter().chain(&SOUNDS).nth(codec).map_or(Codec::H264, |c| c.0);
                let codec = if was == Codec::Mp3 && !mp3() { Codec::M4a } else { was };
                Ship {
                    path: if codec == was { path } else { suffix(&path, codec) },
                    opts: Opts {
                        height: if SIZES.iter().any(|s| s.0 == height) { height } else { 0 },
                        codec,
                        quality: if GRADES.iter().any(|g| g.0 == quality) { quality } else { 80 },
                        audio,
                        range: None,
                    },
                    sound: if codec.sound() { codec } else { Codec::M4a },
                    clip: false,
                    soft: !self.keyed,
                }
            }
            _ => {
                let codec = CODECS.get(self.prefs.codec).map_or(Codec::H264, |c| c.0);
                Ship {
                    path: suffix(&dir.join(format!("{name}.mp4")), codec),
                    opts: Opts {
                        height: self.prefs.height,
                        codec,
                        quality: self.prefs.grade,
                        audio: self.prefs.audio,
                        range: None,
                    },
                    sound: Codec::M4a,
                    clip: false,
                    soft: !self.keyed,
                }
            }
        });
    }

    pub fn go(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((path, codec)) = self.ship.as_ref().map(|s| (s.path.clone(), s.opts.codec)) else {
            return;
        };
        if codec.sound() && silent(&self.tl) {
            return self.note = SILENT.into();
        }
        let part = self.focused().filter(|_| self.ship.as_ref().is_some_and(|s| s.clip));
        let heard = |c: &Clip| {
            self.tl
                .clips
                .iter()
                .any(|o| o.audio && o.gain > 0. && o.start < c.end && o.end > c.start)
        };
        if codec.sound() && part.is_some_and(|c| !heard(c)) {
            return self.note = "nothing to export: the selected clip has no sound".into();
        }
        self.vet(path, window, cx, |this, out, cx| this.ship_out(out, cx));
    }

    pub fn vet(
        &mut self,
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, Option<PathBuf>, &mut Context<Self>) + 'static,
    ) {
        if self.err.is_empty() || self.tl.clips.is_empty() {
            return self.spare(path, cx, then);
        }
        let ask = format!("{}\n\nExport the last version that worked?", self.err);
        let answer = window.prompt(
            PromptLevel::Warning,
            "The script has an error",
            Some(&ask),
            &["Export", "Cancel"],
            cx,
        );
        cx.spawn_in(window, async move |this, cx| {
            if matches!(answer.await, Ok(0)) {
                let _ = this.update_in(cx, |this, _, cx| {
                    this.spare(path, cx, then);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn spare(
        &mut self,
        path: PathBuf,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, Option<PathBuf>, &mut Context<Self>) + 'static,
    ) {
        if !path.exists() {
            return then(self, None, cx);
        }
        let both = free(&path);
        let ask = format!("Replace it, or keep it and save this export as \u{201c}{}\u{201d}?", place(&both).0);
        let line = format!("\u{201c}{}\u{201d} already exists", place(&path).0);
        self.mull(&line, &ask, &["Replace", "Keep Both"], move |this, pick, cx| {
            then(this, Some(both).filter(|_| pick == "Keep Both"), cx);
        });
    }

    fn ship_out(&mut self, out: Option<PathBuf>, cx: &mut Context<Self>) {
        let Some(mut s) = self.ship.take() else { return };
        let codec = CODECS.iter().chain(&SOUNDS).position(|c| c.0 == s.opts.codec).unwrap_or(0);
        let kept = (&self.script, &s.path, s.opts.height, codec, s.opts.quality, s.opts.audio);
        let _ = self.kept().parent().map(fs::create_dir_all);
        let _ = origami_lang::save(&self.kept(), serde_json::to_string(&kept).unwrap_or_default());
        s.opts.range = self.focused().filter(|_| s.clip).map(|c| (c.start, c.end));
        self.send(out.unwrap_or(s.path).to_string_lossy().to_string(), s.opts, cx);
    }

    pub fn send(&mut self, out: String, opts: Opts, cx: &mut Context<Self>) {
        if self.export.is_some() {
            return self.note = "an export is already running: wait for it to finish".into();
        }
        if self.bare() {
            return self.note = VOID.into();
        }
        let (tl, job) = (self.tl.clone(), Arc::new(Mutex::new(("exporting 0%".to_string(), false))));
        let (round, text) = self.round(&out);
        self.failed.clear();
        self.made = Some(PathBuf::from(&out));
        self.export = Some(job.clone());
        let work = async move {
            let mut last = String::new();
            let done = render(&tl, &out, &opts, |p| {
                if Arc::strong_count(&job) == 1 {
                    cease();
                }
                let note = format!("exporting {:.0}%", p * 100.);
                if note != last {
                    job.lock().unwrap().0 = note.clone();
                    last = note;
                }
            });
            if done.is_err() && Arc::strong_count(&job) == 1 {
                return;
            }
            if let Some(e) = done
                .is_ok()
                .then(|| marks::stamp(&out, &text, Some(round), &tl, &opts).err())
                .flatten()
            {
                journal::log(&format!("the export's .origami.json was not written: {e}"));
            }
            pulse::exported(&tl, &opts, done.is_ok());
            if let Some(e) = done.as_ref().err().filter(|e| !e.to_string().starts_with("line ")) {
                journal::log(&format!("export failed: {}", e.root_cause()));
            }
            let name = Path::new(&out).file_name().unwrap_or_default().to_string_lossy();
            let told = |notes: Vec<String>| match notes.is_empty() {
                true => format!("exported {out}"),
                false => format!("exported {name} \u{b7} {}", notes.join(" \u{b7} ")),
            };
            *job.lock().unwrap() = (done.map_or_else(|e| e.to_string().replace(&out, &name), told), true);
        };
        cx.background_executor().spawn(work).detach();
    }

    pub fn finished(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let path = self.made.as_ref().filter(|_| self.export.is_none())?;
        let shut = self
            .tool("\u{2715}", cx, |t, _, _| t.made = None)
            .debug_selector(|| "made-shut".into());
        let act = |label: &'static str, main: bool, f: fn(&App, &Path)| {
            let path = path.clone();
            let run = Self::touch(cx, move |this, _, _, cx| match path.exists() {
                true => f(cx, &path),
                false => this.note = format!("{} was moved or deleted", place(&path).0),
            });
            button(label, main)
                .debug_selector(move || format!("made-{label}"))
                .on_mouse_down(MouseButton::Left, run)
        };
        let title = div().flex_1().font_weight(gpui::FontWeight::BOLD).child("Export finished");
        let panel = card()
            .absolute()
            .right(px(12.))
            .bottom(px(40.))
            .w(px(320.))
            .p(px(16.))
            .flex()
            .flex_col()
            .gap(px(12.))
            .occlude()
            .debug_selector(|| "made".into())
            .child(div().flex().items_center().child(title).child(shut))
            .child(div().truncate().child(place(path).0))
            .child(
                div()
                    .flex()
                    .justify_end()
                    .gap(px(10.))
                    .child(act("Show in Finder", false, App::reveal_path))
                    .child(act("Open", true, App::open_with_system)),
            );
        Some(enter(panel, "made", ENTER, true))
    }

    fn locate(&mut self, cx: &mut Context<Self>) {
        let Some(s) = &self.ship else { return };
        let dir = s.path.parent().unwrap_or(Path::new(".")).to_path_buf();
        let name = place(&s.path).0;
        let path = cx.prompt_for_new_path(&dir, Some(&name));
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(path))) = path.await {
                let _ = this.update(cx, |this, cx| {
                    if let Some(s) = &mut this.ship {
                        s.path = suffix(&path, s.opts.codec);
                        if let Some(ext) = format(&path).filter(|e| Some(e) != format(&s.path).as_ref()) {
                            let kind = SOUNDS.iter().find(|k| k.0 == s.opts.codec).map_or("a video", |k| k.1);
                            this.note = format!("an export is {kind}, not .{ext}: it will be saved as {}", place(&s.path).0);
                        }
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub fn dialog(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let s = self.ship.as_ref()?;
        let (tl, o) = (&self.tl, s.opts);
        let (_, (w, h)) = sized(tl, &o);
        let clip = self.focused();
        let (from, to) = match (s.clip, clip) {
            (true, Some(c)) => (c.start, c.end),
            _ => (0., tl.duration),
        };
        let (sound, long) = (o.codec.sound(), stamp(to - from));
        let size = match sound {
            true => format!("{} \u{b7} {long}", about(o.codec, to - from)),
            false => format!("{} \u{b7} {w}\u{d7}{h} \u{b7} {long}", upto(most(&o, (w, h), tl.fps, to - from))),
        };
        let name = place(&self.script).1;
        let file = place(&s.path).0;
        let head = format!(
            "{name} \u{b7} {} \u{b7} timeline {}\u{d7}{} \u{b7} {} fps",
            stamp(tl.duration),
            tl.size.0,
            tl.size.1,
            tl.fps
        );
        let slot = |label: &str, sub: Option<String>, live: bool, hit: Option<Hit>| (label.to_string(), sub, live, hit);
        let (zoned, coded) = (
            SIZES.iter().position(|z| z.0 == o.height),
            CODECS.iter().position(|c| c.0 == o.codec).or(sound.then_some(CODECS.len())),
        );
        let sizes = SIZES.iter().map(|&(height, label)| {
            let sub = (height == 0).then(|| format!("{}\u{d7}{}", tl.size.0, tl.size.1));
            let pick = hit(cx, zoned.map(|at| ("size", at)), move |s| s.opts.height = height);
            slot(label, sub, true, Some(Box::new(pick)))
        });
        let codecs = CODECS.iter().map(|&(codec, label)| {
            let pick = hit(cx, coded.map(|at| ("format", at)), move |s| {
                s.opts.codec = codec;
                s.path = suffix(&s.path, codec);
            });
            slot(label, None, true, Some(Box::new(pick)))
        });
        let pick = hit(cx, coded.map(|at| ("format", at)), |s| {
            s.opts.codec = s.sound;
            s.path = suffix(&s.path, s.sound);
        });
        let codecs = codecs.chain([slot("Sound", None, true, Some(Box::new(pick)))]);
        let pro = o.codec == Codec::ProRes;
        let graded = GRADES.iter().position(|g| g.0 == o.quality).filter(|_| !pro);
        let grades = GRADES.iter().map(|&(q, label)| {
            let pick = hit(cx, graded.map(|at| ("quality", at)), move |s| s.opts.quality = q);
            slot(label, None, !pro, (!pro).then(|| Box::new(pick) as Hit))
        });
        let ranged = (s.clip && clip.is_some()) as usize;
        let whole = hit(cx, Some(("range", ranged)), |s| s.clip = false);
        let picked = hit(cx, Some(("range", ranged)), |s| s.clip = true);
        let all = sound.then(|| part("", (0., tl.duration), 0));
        let mine = clip.filter(|_| sound).zip(all.as_ref());
        let mine = mine.map(|(c, all)| part(&c.name(), (c.start, c.end), 24 - all.chars().count().min(24)));
        let range = vec![
            slot("Whole timeline", all, true, Some(Box::new(whole))),
            slot("Selected clip", mine, clip.is_some(), clip.map(|_| Box::new(picked) as Hit)),
        ];
        let span = match (s.clip, clip) {
            (true, Some(c)) => format!("{} \u{b7} {}\u{2013}{}", c.label, stamp(c.start), stamp(c.end)),
            (false, Some(_)) => format!("0:00\u{2013}{}", stamp(tl.duration)),
            (_, None) => format!(
                "0:00\u{2013}{} \u{b7} select a clip on the timeline to export only that clip",
                stamp(tl.duration)
            ),
        };
        let flip = hit(cx, Some(("audio", 0)), |s| s.opts.audio = !s.opts.audio);
        let switch = knob("audio", o.audio, self.moved).on_mouse_down(MouseButton::Left, flip);
        let saving = div()
            .flex()
            .gap(px(8.))
            .w_full()
            .child(
                press(div(), "file")
                    .hover(|s| s.border_color(rgb(DIM)))
                    .flex_1()
                    .min_w_0()
                    .h(px(30.))
                    .px(px(10.))
                    .flex()
                    .items_center()
                    .bg(rgb(BG))
                    .border_1()
                    .border_color(rgb(BORDER))
                    .rounded(px(6.))
                    .cursor_pointer()
                    .child(div().truncate().child(file))
                    .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| this.locate(cx))),
            )
            .child(
                button("Choose\u{2026}", false)
                    .flex_none()
                    .debug_selector(|| "export-choose".into())
                    .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| this.locate(cx))),
            );
        let say = match o.codec {
            Codec::H264 => "Plays everywhere.",
            Codec::Hevc => "Smaller files; plays on Apple devices and most recent players.",
            Codec::ProRes => "Large files for editing further in another app, saved as .mov.",
            _ => "",
        };
        let size_row = || {
            row(
                "Resolution",
                div().child(group("size", sizes.collect(), zoned, self.moved)).child(hint(
                    "4K draws text and name tags sharp at full size; video is scaled up from the clips.",
                )),
            )
        };
        let kind_row = || {
            let kinds = kinds(mp3());
            let on = kinds.iter().position(|k| k.0 == o.codec);
            let all = kinds.iter().map(|&(codec, label)| {
                let pick = hit(cx, on.map(|at| ("type", at)), move |s| {
                    (s.sound, s.opts.codec) = (codec, codec);
                    s.path = suffix(&s.path, codec);
                });
                slot(label, None, true, Some(Box::new(pick)))
            });
            row("File type", div().child(group("type", all.collect(), on, self.moved)))
        };
        let grade_row = || {
            row(
                "Quality",
                div()
                    .child(group("quality", grades.collect(), graded, self.moved))
                    .child(hint(match pro {
                        true => "ProRes has one quality.",
                        false => "High for the final cut, Small for a quick draft.",
                    })),
            )
        };
        let audio_row = || {
            row(
                "Audio",
                div().child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .child(switch)
                        .child("Include audio")
                        .child(hint("AAC 256 kb/s")),
                ),
            )
        };
        let body = div()
            .child(row("Save as", div().child(saving).child(hint(&home(&s.path)))))
            .children((!sound).then(size_row))
            .child(row(
                "Format",
                div()
                    .child(group("format", codecs.collect(), coded, self.moved))
                    .children((!sound).then(|| hint(say))),
            ))
            .child(if sound { kind_row() } else { grade_row() })
            .child(row(
                "Range",
                div()
                    .child(group("range", range, Some(ranged), self.moved))
                    .children((!sound).then(|| hint(&span))),
            ))
            .children((!sound).then(audio_row));
        let shut = |this: &mut Self, _: &MouseDownEvent, _: &mut Window, cx: &mut Context<Self>| {
            this.ship = None;
            cx.notify();
        };
        let foot = div()
            .child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(size)
                    .child(hint("Remembered for this project")),
            )
            .child(
                button("Cancel", false)
                    .debug_selector(|| "export-no".into())
                    .on_mouse_down(MouseButton::Left, cx.listener(shut)),
            )
            .child(
                button("Export", true)
                    .debug_selector(|| "export-go".into())
                    .child(div().text_size(px(11.)).child("\u{21b5}"))
                    .on_mouse_down(MouseButton::Left, cx.listener(|this, _, window, cx| this.go(window, cx))),
            );
        Some(enter(
            frame("Export", head, body, foot, cx.listener(shut)),
            "export",
            DIALOG,
            s.soft,
        ))
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::sync::Arc;

    pub static ONE: Mutex<()> = Mutex::new(());

    // an export that reaches the part a damaged film is missing says so after the name of the file it made
    #[gpui::test]
    fn damaged_films_are_noted(cx: &mut gpui::TestAppContext) {
        let _one = ONE.lock();
        let dir = env::temp_dir().join("origami-torn-test");
        fs::create_dir_all(&dir).unwrap();
        let whole = dir.join("whole.mp4");
        crate::tests::film(&whole, "testsrc=s=64x36:r=30:d=4", &["-movflags", "+faststart"]);
        let data = fs::read(&whole).unwrap();
        let cut = dir.join("cut.mp4");
        fs::write(&cut, &data[..data.len() * 3 / 5]).unwrap();
        let src = format!("settings({{ size: [64, 36] }})\nvideo('{}')", cut.display());
        let (view, cx) = crate::tests::window(cx, "torn", &src);
        view.update(cx, |o, cx| {
            o.send(dir.join("out.mp4").to_string_lossy().into(), Default::default(), cx)
        });
        cx.run_until_parked();
        let job = view.update(cx, |o, _| o.export.clone().unwrap());
        let (note, done) = job.lock().unwrap().clone();
        assert!(
            done && note.starts_with("exported out.mp4 \u{b7} line 2: cut.mp4 stops at "),
            "{note}"
        );
    }

    // a finished export says so with the file's name until it is closed, while keys still go to the code being edited,
    // and a running or failed one never does, also after the message of the failure is dismissed
    #[gpui::test]
    fn a_finished_export_says_so(cx: &mut gpui::TestAppContext) {
        let _one = ONE.lock();
        let dir = crate::tests::scratch("made");
        let (view, cx) = crate::tests::window(cx, "made", "settings({ size: [64, 36] })\ncolor('#203040').for(1)");
        view.update_in(cx, |o, window, _| window.focus(&o.focus));
        let told = |cx: &mut gpui::VisualTestContext| view.update(cx, |o, cx| o.finished(cx).is_some());
        let send = |cx: &mut gpui::VisualTestContext, name: &str| {
            let out = dir.join(name).to_string_lossy().to_string();
            view.update(cx, |o, cx| {
                o.send(out, Default::default(), cx);
                cx.notify();
            });
            assert!(!told(cx));
            cx.run_until_parked();
            view.update_in(cx, |o, window, cx| o.tick(window, cx));
            cx.run_until_parked();
        };
        view.update(cx, |o, _| o.cursor = Some((1, 0)));
        send(cx, "trip.mp4");
        assert!(dir.join("trip.mp4").is_file() && cx.debug_bounds("made").is_some());
        cx.simulate_keystrokes("x escape");
        let kept = view.update(cx, |o, _| (o.lines[1][..2].to_string(), o.cursor, o.made.is_some()));
        assert_eq!(kept, ("xc".into(), None, true));
        fs::remove_file(dir.join("trip.mp4")).unwrap();
        let press = |cx: &mut gpui::VisualTestContext, name: &'static str| {
            let at = cx.debug_bounds(name).unwrap().center();
            cx.simulate_click(at, Default::default());
            cx.run_until_parked();
        };
        press(cx, "made-Open");
        assert_eq!(view.update(cx, |o, _| o.note.clone()), "trip.mp4 was moved or deleted");
        press(cx, "made-shut");
        assert!(!told(cx));
        send(cx, "none/trip.mp4");
        assert!(view.update(cx, |o, _| !o.failed.is_empty()) && !told(cx));
        cx.simulate_keystrokes("escape");
        assert!(view.update(cx, |o, _| o.failed.is_empty()) && !told(cx));
    }

    // the export dialog starts from the defaults in settings, enter exports what was picked, escape cancels,
    // and exporting onto an existing file asks whether to cancel, keep both or replace
    #[gpui::test]
    fn exports_what_is_picked(cx: &mut gpui::TestAppContext) {
        let _one = ONE.lock();
        let dir = env::temp_dir().join("origami-ship-test").join("trip");
        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_file(crash::kept(&dir.join("edit.js"), "export"));
        fs::create_dir_all(&dir).unwrap();
        let src = "settings({ size: [64, 36] })\ncat(color('#ff0000').for(1), color('#00ff00').for(1))";
        fs::write(dir.join("edit.js"), src).unwrap();
        let tl = origami_lang::eval(&dir.join("edit.js"), false, origami_engine::footprint).unwrap();
        let (view, cx) = crate::tests::shown(cx, true, |app, _| (app.script, app.tl) = (dir.join("edit.js"), Arc::new(tl)));
        view.update(cx, |o, _| {
            (o.prefs.codec, o.prefs.grade, o.prefs.audio) = (2, 50, false);
            o.ask();
            let s = o.ship.as_ref().unwrap();
            assert_eq!((s.path.clone(), s.opts.quality, s.opts.audio), (dir.join("trip.mov"), 50, false));
            (o.prefs, o.ship) = (Default::default(), None);
            o.ask();
            let s = o.ship.as_mut().unwrap();
            assert_eq!((s.path.clone(), s.opts.quality), (dir.join("trip.mp4"), 80));
            (s.opts.codec, s.path, s.opts.height, s.clip) = (Codec::ProRes, suffix(&s.path, Codec::ProRes), 72, true);
            o.sel = Some(1);
        });
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        let job = view.update(cx, |o, _| o.export.clone().unwrap());
        let (note, done) = job.lock().unwrap().clone();
        assert!(done && note.ends_with("trip.mov"), "{note}");
        let out = dir.join("trip.mov").to_string_lossy().to_string();
        let args = ["-v", "error", "-i", &out, "-f", "rawvideo", "-pix_fmt", "rgb24", "-"];
        let px = origami_lang::output(origami_lang::ffmpeg().args(args)).unwrap().stdout;
        assert_eq!(px.len(), 128 * 72 * 3 * 30);
        assert!(px[(36 * 128 + 64) * 3 + 1] > 200 && px[(36 * 128 + 64) * 3] < 60);
        view.update(cx, |o, _| {
            o.export = None;
            o.ask();
            let s = o.ship.as_ref().unwrap();
            assert_eq!(
                (s.path.clone(), s.opts.codec, s.opts.height, s.clip),
                (dir.join("trip.mov"), Codec::ProRes, 0, false)
            );
        });
        cx.simulate_keystrokes("escape");
        assert!(view.update(cx, |o, _| o.ship.is_none() && o.export.is_none()));
        let before = fs::metadata(&out).unwrap().modified().unwrap();
        let again = |cx: &mut gpui::VisualTestContext, answer: &'static str| {
            view.update(cx, |o, _| (o.export, o.ship) = (None, None));
            view.update(cx, |o, _| o.ask());
            cx.simulate_keystrokes("enter");
            assert_eq!(
                crate::doubt::tests::asked(&view, cx).map(|p| p.0),
                Some("\u{201c}trip.mov\u{201d} already exists".into())
            );
            crate::doubt::tests::answer(&view, cx, answer);
            view.update(cx, |o, _| (o.ship.is_some(), o.export.is_some()))
        };
        assert_eq!(again(cx, "doubt-Cancel"), (true, false));
        assert_eq!(fs::metadata(&out).unwrap().modified().unwrap(), before);
        assert_eq!(again(cx, "doubt-Keep Both"), (false, true));
        assert!(dir.join("trip 2.mov").exists() && fs::metadata(&out).unwrap().modified().unwrap() == before);
        assert_eq!(again(cx, "doubt-Replace"), (false, true));
        assert!(fs::metadata(&out).unwrap().modified().unwrap() > before);
    }

    // "Selected clip" exports the clip outlined in the timeline: the one clicked, or else the one under the playhead,
    // and none after a click on an empty part
    #[gpui::test]
    fn exports_the_outlined_clip(cx: &mut gpui::TestAppContext) {
        let _one = ONE.lock();
        let dir = crate::tests::scratch("ship-outlined");
        let src = "settings({ size: [64, 36] })\ncat(color('#ff0000').for(1), color('#00ff00').for(1))";
        fs::write(dir.join("edit.js"), src).unwrap();
        let tl = origami_lang::eval(&dir.join("edit.js"), false, origami_engine::footprint).unwrap();
        let (view, cx) = crate::tests::shown(cx, true, |app, _| (app.script, app.tl) = (dir.join("edit.js"), Arc::new(tl)));
        for (sel, unpicked, want) in [(None, false, 1.), (Some(0), false, 1.), (None, true, 2.)] {
            view.update(cx, |o, cx| {
                (o.sel, o.unpicked, o.t, o.export, o.ship) = (sel, unpicked, 1.5, None, None);
                o.ask();
                let s = o.ship.as_mut().unwrap();
                (s.clip, s.path) = (true, dir.join(format!("{sel:?}{unpicked}.mp4")));
                o.ship_out(None, cx);
            });
            cx.run_until_parked();
            let out = dir.join(format!("{sel:?}{unpicked}.mp4"));
            let args = ["-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0"];
            let long = origami_lang::output(origami_lang::ffprobe().args(args).arg(&out)).unwrap().stdout;
            let long: f64 = String::from_utf8(long).unwrap().trim().parse().unwrap();
            assert!((long - want).abs() < 0.1, "{sel:?} {unpicked}: {long}");
        }
    }

    // a broken project opened after a working one exports nothing, rather than the previous project's video
    #[gpui::test]
    fn exports_nothing_of_another_script(cx: &mut gpui::TestAppContext) {
        let _one = ONE.lock();
        let dir = env::temp_dir().join("origami-ship-test").join("stale");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let (good, bad) = (dir.join("good.js"), dir.join("bad.js"));
        let _ = fs::remove_file(crash::kept(&bad, "export"));
        fs::write(&good, "settings({ size: [64, 36] })\ncolor('#ff0000').for(1)").unwrap();
        fs::write(&bad, "stack(\n  text('a'.for(1),\n").unwrap();
        let (view, cx) = crate::tests::shown(cx, true, |app, cx| app.open(good.clone(), cx));
        crate::tests::settle(&view, cx);
        assert_eq!(view.update(cx, |o, _| o.tl.duration), 1.);
        view.update(cx, |o, cx| o.open(bad.clone(), cx));
        crate::tests::settle(&view, cx);
        view.update(cx, |o, _| {
            assert!(!o.err.is_empty() && o.tl.clips.is_empty() && o.image.is_none());
            o.ask();
        });
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        let job = view.update(cx, |o, _| o.export.clone().unwrap());
        assert_eq!(job.lock().unwrap().0, "nothing to export: the timeline is empty");
        assert!(!dir.join("stale.mp4").exists());
    }

    // an export name keeps everything after a dot, and only a film extension is replaced
    #[test]
    fn names_keep_their_dots() {
        let named = |name: &str, codec| suffix(&Path::new("/a.b").join(name), codec);
        for (name, codec, want) in [
            ("cut v1.2", Codec::H264, "/a.b/cut v1.2.mp4"),
            ("cut v1.2.mp4", Codec::ProRes, "/a.b/cut v1.2.mov"),
            ("cut.MOV", Codec::Hevc, "/a.b/cut.mp4"),
            ("cut", Codec::ProRes, "/a.b/cut.mov"),
            ("my podcast.mp3", Codec::H264, "/a.b/my podcast.mp4"),
            ("cut v1.2.mp4", Codec::M4a, "/a.b/cut v1.2.m4a"),
            ("cut.m4a", Codec::Wav, "/a.b/cut.wav"),
            ("cut.wav", Codec::Mp3, "/a.b/cut.mp3"),
            ("cut.mp3", Codec::ProRes, "/a.b/cut.mov"),
        ] {
            assert_eq!(named(name, codec), Path::new(want));
        }
    }

    // the size in the export box is one that detailed footage stays under, in small frames too, without going far over it,
    // measured on films full of leaves, water and grass
    #[test]
    fn exports_stay_under_the_size_shown() {
        let with = |codec, quality| Opts {
            codec,
            quality,
            ..Opts::default()
        };
        for (o, size, secs, real) in [
            (with(Codec::H264, 80), (640, 360), 23., 28.84),
            (with(Codec::H264, 80), (1280, 720), 3.87, 14.06),
            (with(Codec::H264, 80), (1920, 1080), 3., 26.2),
            (with(Codec::H264, 70), (640, 360), 3., 3.28),
            (with(Codec::Hevc, 80), (640, 360), 3., 3.57),
            (with(Codec::Hevc, 50), (1920, 1080), 3., 3.15),
            (with(Codec::ProRes, 80), (1920, 1080), 2., 38.),
            (with(Codec::ProRes, 80), (640, 360), 2., 10.58),
        ] {
            let top = most(&o, size, 30, secs);
            assert!(real <= top && top < real * 2., "{size:?}: {top} MB for {real}");
        }
        assert_eq!(
            [6.2, 19.4, 40.9, 121., 1290.].map(upto).join(", "),
            "up to 7 MB, up to 20 MB, up to 45 MB, up to 150 MB, up to 1500 MB"
        );
    }

    // picking Sound in the export dialog names the file after the kind of sound, exports the sound alone and is remembered
    // for the project, and picking a video format again brings back its quality, size and audio
    #[gpui::test]
    fn exports_only_the_sound(cx: &mut gpui::TestAppContext) {
        let _one = ONE.lock();
        let dir = crate::tests::scratch("ship-sound").join("trip");
        fs::create_dir_all(&dir).unwrap();
        let _ = fs::remove_file(crash::kept(&dir.join("edit.js"), "export"));
        crate::tests::film(&dir.join("s.wav"), "sine=d=2", &[]);
        let src = "settings({ size: [64, 36] })\nstack(color('#ff0000').for(3), sound('s.wav'))";
        fs::write(dir.join("edit.js"), src).unwrap();
        let tl = origami_lang::eval(&dir.join("edit.js"), false, origami_engine::footprint).unwrap();
        let (view, cx) = crate::tests::shown(cx, true, |app, _| (app.script, app.tl) = (dir.join("edit.js"), Arc::new(tl)));
        let press = |cx: &mut gpui::VisualTestContext, name: &'static str| {
            let at = cx.debug_bounds(name).unwrap().center();
            cx.simulate_click(at, Default::default());
            cx.run_until_parked();
        };
        let now = |cx: &mut gpui::VisualTestContext| {
            view.update(cx, |o, _| {
                let s = o.ship.as_ref().unwrap();
                (place(&s.path).0, s.opts.codec, s.opts.height, s.opts.quality, s.opts.audio)
            })
        };
        view.update(cx, |o, cx| {
            (o.prefs.height, o.prefs.grade, o.prefs.audio) = (720, 50, false);
            o.ask();
            cx.notify();
        });
        cx.run_until_parked();
        assert!(cx.debug_bounds("quality-Small").is_some() && cx.debug_bounds("type-M4A").is_none());
        let tall = cx.debug_bounds("export-go").unwrap().top() - px(80.);
        press(cx, "format-Sound");
        assert_eq!(now(cx), ("trip.m4a".into(), Codec::M4a, 720, 50, false));
        assert!(cx.debug_bounds("type-M4A").is_some() && cx.debug_bounds("export-go").unwrap().top() < tall);
        assert_eq!(cx.debug_bounds("type-MP3").is_some(), mp3());
        press(cx, "type-WAV");
        press(cx, "format-HEVC");
        assert_eq!(now(cx), ("trip.mp4".into(), Codec::Hevc, 720, 50, false));
        press(cx, "format-Sound");
        assert_eq!(now(cx), ("trip.wav".into(), Codec::Wav, 720, 50, false));
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        let (note, done) = view.update(cx, |o, _| o.export.take().unwrap().lock().unwrap().clone());
        assert!(done && note.ends_with("trip.wav"), "{note}");
        let args = ["-v", "error", "-show_entries", "stream=codec_name,duration", "-of", "csv=p=0"];
        let told = origami_lang::output(origami_lang::ffprobe().args(args).arg(dir.join("trip.wav")))
            .unwrap()
            .stdout;
        assert_eq!(String::from_utf8_lossy(&told).trim(), "pcm_s16le,3.000000");
        view.update(cx, |o, _| o.ask());
        assert_eq!(now(cx), ("trip.wav".into(), Codec::Wav, 720, 50, false));
    }

    // exporting the sound of a project or a selected clip that has none says so and keeps the dialog open, and a clip that
    // another clip's sound plays under is exported with it
    #[gpui::test]
    fn no_sound_to_export_is_said(cx: &mut gpui::TestAppContext) {
        let _one = ONE.lock();
        let (view, cx) = crate::tests::window(cx, "ship-silent", "settings({ size: [64, 36] })\ncolor('#ff0000').for(1)");
        view.update_in(cx, |o, window, cx| {
            o.ask();
            let s = o.ship.as_mut().unwrap();
            (s.opts.codec, s.path) = (Codec::Wav, env::temp_dir().join("origami-ship-silent-test.wav"));
            o.go(window, cx);
            assert!(o.note == SILENT && o.ship.is_some() && o.export.is_none());
        });
        let dir = crate::tests::scratch("ship-part");
        crate::tests::film(&dir.join("s.wav"), "sine=d=2", &[]);
        let src = "stack(\n  color('#ff0000').for(2),\n  text('over').for(1).at(3),\n  sound('s.wav').at(2),\n)";
        fs::write(dir.join("edit.js"), src).unwrap();
        let (view, cx) = crate::tests::shown(cx, true, |app, cx| app.open(dir.join("edit.js"), cx));
        crate::tests::settle(&view, cx);
        for (z, made) in [(0, false), (1, true)] {
            view.update_in(cx, |o, window, cx| {
                o.sel = Some(z);
                o.ask();
                let s = o.ship.as_mut().unwrap();
                (s.opts.codec, s.clip, s.path) = (Codec::Wav, true, dir.join("out.wav"));
                o.go(window, cx);
                assert_eq!((o.ship.is_none(), o.export.take().is_some()), (made, made), "{z} {}", o.note);
                assert!(made || o.note == "nothing to export: the selected clip has no sound", "{}", o.note);
            });
        }
    }

    // with Sound picked the range ends inside the dialog, level with the buttons below it, however long the clip's name or
    // the project
    #[gpui::test]
    fn the_sound_range_stays_inside(cx: &mut gpui::TestAppContext) {
        let _one = ONE.lock();
        for (name, long, at) in [
            ("So here is it", 11, 2),
            ("cat", 11, 2),
            ("a", 900, 700),
            ("So here is it", 7200, 6000),
        ] {
            let src = format!("stack(\n  color('#203040').for({long}),\n  text('{name}').for(5).at({at}),\n)");
            let (view, cx) = crate::tests::window(cx, "ship-range", &src);
            view.update(cx, |o, cx| {
                o.sel = Some(1);
                o.ask();
                o.ship.as_mut().unwrap().opts.codec = Codec::M4a;
                cx.notify();
            });
            cx.run_until_parked();
            let [range, end] = ["range-Selected clip", "export-go"].map(|n| cx.debug_bounds(n).unwrap().right());
            assert!(range <= end, "{name} {long}: {range:?} {end:?}");
        }
    }

    // the sound's size and range fit the export dialog: a long clip name is cut short, and MP3 is offered only when it
    // can be made
    #[test]
    fn sound_choices_fit() {
        assert_eq!(about(Codec::M4a, 17.34), "\u{2248} 0.6 MB");
        assert_eq!(about(Codec::Wav, 60.), "\u{2248} 11.5 MB");
        assert_eq!(part("", (0., 17.34), 0), "0:00\u{2013}0:17");
        assert_eq!(part("funny", (4., 17.34), 17), "funny \u{b7} 0:04\u{2013}0:17");
        assert_eq!(part("interview", (4., 17.34), 17), "inte\u{2026} \u{b7} 0:04\u{2013}0:17");
        assert_eq!(part("interview", (4., 17.34), 16), "0:04\u{2013}0:17");
        assert_eq!(part("cat", (4., 17.34), 15), "cat \u{b7} 0:04\u{2013}0:17");
        assert_eq!([kinds(true), kinds(false)].map(|k| k.iter().any(|k| k.1 == "MP3")), [true, false]);
    }

    // a name typed with the extension of a sound or another film format says what the export will be called instead
    #[gpui::test]
    fn other_formats_say_what_is_saved(cx: &mut gpui::TestAppContext) {
        let (view, cx) = crate::tests::window(cx, "ship-format", "color('#203040').for(1)");
        let _ = fs::remove_file(view.update(cx, |o, _| o.kept()));
        for (name, saved, says) in [
            (
                "my podcast.mp3",
                "my podcast.mp4",
                "an export is a video, not .mp3: it will be saved as my podcast.mp4",
            ),
            ("cut v1.2", "cut v1.2.mp4", ""),
            ("trip.MP4", "trip.mp4", ""),
            ("trip.m4a", "trip.wav", "an export is WAV, not .m4a: it will be saved as trip.wav"),
        ] {
            view.update(cx, |o, cx| {
                o.note.clear();
                o.ask();
                if saved.ends_with("wav") {
                    o.ship.as_mut().unwrap().opts.codec = Codec::Wav;
                }
                o.locate(cx);
            });
            cx.simulate_new_path_selection(|dir| Some(dir.join(name)));
            cx.run_until_parked();
            let (path, note) = view.update(cx, |o, _| (o.ship.take().unwrap().path, o.note.clone()));
            assert_eq!((place(&path).0.as_str(), note.as_str()), (saved, says));
        }
    }

    // opening another project closes the export dialog, so enter cannot export it under the old name
    #[gpui::test]
    fn opening_another_script_closes_export(cx: &mut gpui::TestAppContext) {
        let _one = ONE.lock();
        let dir = env::temp_dir().join("origami-ship-test").join("swap");
        let _ = fs::remove_dir_all(&dir);
        let (a, b) = (dir.join("a").join("edit.js"), dir.join("b").join("edit.js"));
        for (script, tone) in [(&a, "#ff0000"), (&b, "#00ff00")] {
            let _ = fs::remove_file(crash::kept(script, "export"));
            fs::create_dir_all(script.parent().unwrap()).unwrap();
            fs::write(script, format!("settings({{ size: [64, 36] }})\ncolor('{tone}').for(1)")).unwrap();
        }
        let (view, cx) = crate::tests::shown(cx, true, |app, cx| app.open(a.clone(), cx));
        cx.run_until_parked();
        view.update(cx, |o, cx| {
            o.ask();
            o.open(b.clone(), cx);
        });
        cx.run_until_parked();
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert!(view.update(cx, |o, _| o.ship.is_none() && o.export.is_none()));
        assert!(!dir.join("a").join("a.mp4").exists());
    }

    // a remembered export destination that is a web address or belongs to another project is ignored,
    // and a remembered size the dialog does not offer falls back to the default
    #[gpui::test]
    fn ignores_a_remembered_web_address(cx: &mut gpui::TestAppContext) {
        let dir = env::temp_dir().join("origami-ship-test").join("far");
        fs::create_dir_all(dir.join(".origami")).unwrap();
        fs::write(dir.join(".origami/export.json"), r#"["http://127.0.0.1:9/a.ts",0,0,80,true]"#).unwrap();
        let (view, cx) = crate::tests::window(cx, "far", "color('#ff0000').for(1)");
        view.update(cx, |o, _| o.script = dir.join("edit.js"));
        let kept = view.update(cx, |o, _| o.kept());
        fs::create_dir_all(kept.parent().unwrap()).unwrap();
        let far = dir.join("x.mp4");
        let shown = |cx: &mut gpui::VisualTestContext, row: String| {
            fs::write(&kept, row).unwrap();
            view.update(cx, |o, _| {
                o.ship = None;
                o.ask();
                o.ship
                    .as_ref()
                    .map(|s| (s.path.clone(), s.opts.height, s.opts.codec, s.opts.quality))
            })
        };
        let want = |path: &Path, height, codec, quality| Some((path.to_path_buf(), height, codec, quality));
        let (me, other) = (dir.join("edit.js"), dir.join("other.js"));
        let rows = [
            (
                format!("[{me:?},\"http://127.0.0.1:9/a.ts\",720,0,50,true]"),
                want(&dir.join("far.mp4"), 0, Codec::H264, 80),
            ),
            (format!("[{me:?},{far:?},100000,2,7,true]"), want(&far, 0, Codec::ProRes, 80)),
            (format!("[{me:?},{far:?},720,2,50,true]"), want(&far, 720, Codec::ProRes, 50)),
            (
                format!("[{other:?},{far:?},720,2,50,true]"),
                want(&dir.join("far.mp4"), 0, Codec::H264, 80),
            ),
        ];
        for (row, want) in rows {
            assert_eq!(shown(cx, row.clone()), want, "{row}");
        }
        fs::remove_file(&kept).unwrap();
    }

    // a long file name is cut short in the export dialog, so the button that picks another place stays in it
    #[gpui::test]
    fn long_names_keep_the_choose_button(cx: &mut gpui::TestAppContext) {
        let _one = ONE.lock();
        let (view, cx) = crate::tests::window(cx, "long", "color('#ff0000').for(1)");
        view.update(cx, |o, cx| {
            o.ask();
            o.ship.as_mut().unwrap().path = format!("/tmp/{}.mp4", "long-name-".repeat(16)).into();
            cx.notify();
        });
        cx.run_until_parked();
        let (choose, go) = (cx.debug_bounds("export-choose").unwrap(), cx.debug_bounds("export-go").unwrap());
        assert!(choose.right() <= go.right() + px(1.), "{choose:?} {go:?}");
    }

    // in a short window the export dialog's cancel and export buttons stay visible and the options scroll
    #[gpui::test]
    fn buttons_stay_in_a_short_window(cx: &mut gpui::TestAppContext) {
        let _one = ONE.lock();
        let (view, cx) = crate::tests::window(cx, "short", "color('#ff0000').for(1)");
        view.update(cx, |o, _| o.ask());
        let mut tall = vec![];
        for h in [420., 681., 900.] {
            cx.simulate_resize(gpui::size(px(900.), px(h)));
            view.update(cx, |_, cx| cx.notify());
            cx.run_until_parked();
            for name in ["export-no", "export-go"] {
                let at = cx.debug_bounds(name).unwrap();
                assert!(at.top() > px(96.) && at.bottom() < px(h), "{name} at {at:?} in a window {h} tall");
                tall.push(at.bottom());
            }
        }
        assert!(tall[0] < tall[2] && tall[2] < tall[4] && tall[4] < px(800.), "{tall:?}");
    }
}
