use crate::{
    Origami,
    clip::short,
    complete::DEFS,
    keys::stamp,
    mouse::down,
    view::{BAR, BG, BORDER, MUTED, TEXT, tint},
    voice::added,
};
use gpui::{Bounds, Context, Div, Pixels, Point, Window, div, prelude::*, px, relative, rgb, rgba};
use origami_engine::footprint;
use origami_lang::{Clip, Kind};
use std::{
    collections::HashSet,
    mem,
    path::{Path, PathBuf},
    time::Duration,
};

const RESERVED: &str = "await break case catch class const continue debugger default delete do else enum eval export extends \
false finally for function if implements import in instanceof interface let new null package private protected public return \
static super switch this throw true try typeof undefined var void while with yield arguments";

pub type Part = Option<(f64, Option<f64>)>;

pub struct Carry(pub PathBuf, pub Part);

pub struct Chip(pub String, pub Point<Pixels>);

impl Render for Chip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let chip = div().px(px(8.)).py(px(4.)).rounded(px(4.)).border_1().border_color(rgb(BORDER));
        let chip = chip.bg(rgb(BAR)).text_size(px(12.)).text_color(rgb(TEXT)).whitespace_nowrap();
        div()
            .flex()
            .pl(self.1.x + px(12.))
            .pt(self.1.y + px(12.))
            .child(chip.child(self.0.clone()))
    }
}

pub fn kind(path: &Path) -> Option<&'static str> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    Some(match ext.as_str() {
        "mp4" | "m4v" | "mov" | "mkv" | "webm" | "mts" | "ts" | "mpg" | "mpeg" | "avi" | "flv" | "wmv" | "gif" => "video",
        "png" | "jpg" | "jpeg" | "tif" | "tiff" | "bmp" | "tga" | "exr" | "psd" | "jp2" | "heic" | "heif" | "avif" | "jxl" | "webp" => {
            "image"
        }
        "mp3" | "m4a" | "aac" | "flac" | "wav" | "aif" | "aiff" | "ac3" | "eac3" | "opus" | "ogg" | "wma" => "sound",
        "srt" => "captions",
        _ => return None,
    })
}

fn refusal(path: &Path, why: &str) -> String {
    let why = why
        .split_once("\"): ")
        .map_or("it cannot be read, the file may be empty or damaged", |w| w.1);
    format!("{} was not added: {why}", path.file_name().unwrap_or_default().to_string_lossy())
}

pub fn worded(stem: &str, kind: &str) -> String {
    let stem = stem.to_ascii_lowercase();
    let words: Vec<&str> = stem.split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| !w.is_empty()).collect();
    match words.first() {
        Some(w) if !w.starts_with(|c: char| c.is_ascii_digit()) => words.join("_"),
        _ => [kind].into_iter().chain(words).collect::<Vec<_>>().join("_"),
    }
}

pub fn unused(base: String, lines: &[String]) -> String {
    let used: HashSet<&str> = lines
        .iter()
        .flat_map(|l| l.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')))
        .collect();
    let taken = |n: &str| used.contains(n) || RESERVED.split_whitespace().any(|r| r == n) || DEFS.iter().any(|d| d.name == n);
    let name = |i: usize| if i == 1 { base.clone() } else { format!("{base}_{i}") };
    (1..).map(name).find(|n| !taken(n)).unwrap_or(base)
}

fn named(path: &Path, kind: &str, lines: &[String]) -> String {
    unused(worded(&path.file_stem().unwrap_or_default().to_string_lossy(), kind), lines)
}

pub fn call(p: &Path, kind: &str, dir: &Path, secs: f64) -> String {
    let src = p.strip_prefix(dir).unwrap_or(p).to_string_lossy().to_string();
    let call = format!("{kind}({})", serde_json::to_string(&src).unwrap_or_default());
    if kind == "image" { format!("{call}.for({secs})") } else { call }
}

fn cut(call: String, part: Part) -> String {
    match part {
        Some((a, Some(b))) => format!("{call}.trim({}, {})", short(a), short(b)),
        Some((a, None)) => format!("{call}.trim({})", short(a)),
        None => call,
    }
}

impl Origami {
    pub fn hover(
        &mut self,
        paths: &[PathBuf],
        part: Part,
        dock: Bounds<Pixels>,
        at: Point<Pixels>,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        let over = dock.contains(&at) && !self.motion && !self.web && !self.posed();
        let empty = self.tl.clips.is_empty();
        let t = if empty { 0. } else { self.at(at.x, window).max(0.) };
        let reach = 8. * self.per_px(window);
        let near = self
            .stops(|_| false)
            .into_iter()
            .min_by(|a, b| (a - t).abs().total_cmp(&(b - t).abs()))
            .filter(|e| (e - t).abs() < reach && self.prefs.snap && !window.modifiers().platform);
        self.approach(paths, part, over.then_some(near.unwrap_or(t)), cx);
    }

    pub fn tail(&self) -> f64 {
        let ended = (self.tl.duration - self.t) * self.fps() < 1.5;
        if ended { self.tl.duration } else { self.t }
    }

    pub fn insert(&mut self, paths: &[PathBuf], part: Part, cx: &mut Context<Self>) {
        if self.posed() {
            return;
        }
        self.landing = Some((self.tail(), true));
        self.alight(paths, part, cx);
    }

    pub fn adding(&self) -> bool {
        self.media.adding && !self.falling.is_empty()
    }

    pub fn put_down(&mut self, path: PathBuf, part: Part, cx: &mut Context<Self>) {
        let t = self.tail();
        let ends = self.tl.clips.iter().map(|c| c.end);
        let near = ends.filter(|e| (0. ..1. / self.fps()).contains(&(t - e))).reduce(f64::max);
        (self.landing, self.arrivals, self.player) = (Some((near.unwrap_or(t), true)), Default::default(), None);
        self.alight(&[path], part, cx);
        self.media.adding = true;
    }

    pub fn alight(&mut self, paths: &[PathBuf], part: Part, cx: &mut Context<Self>) {
        let Some((t, ..)) = self.landing.take() else { return };
        self.media.adding = false;
        cx.notify();
        let (known, clips) = mem::take(&mut self.arrivals);
        if known.0 == paths && known.1 == part && !clips.is_empty() {
            return self.land(paths, part, t, &clips);
        }
        self.note = "reading what was dropped".into();
        let (script, load) = (self.script.clone(), (paths.to_vec(), part));
        self.falling.push(load.clone());
        let work = cx.background_executor().spawn(self.lineup(paths, part));
        cx.spawn(async move |this, cx| {
            let (good, clips, bad) = work.await;
            while this.read_with(cx, |this, _| !this.rifts.is_empty() && this.falling.contains(&load))? {
                cx.background_executor().timer(Duration::from_millis(100)).await;
            }
            this.update(cx, |this, cx| {
                let Some(i) = this.falling.iter().position(|f| this.script == script && *f == load) else {
                    return;
                };
                this.falling.remove(i);
                this.drop_drag();
                let old = this.lines.clone();
                this.note.clear();
                if !good.is_empty() {
                    this.land(&good, part, t, &clips);
                    this.follow(&old);
                    let long = clips.iter().map(|c| c.end).fold(0., f64::max);
                    let next = down(t, 1e3) + long;
                    this.media.next = Some(next).filter(|_| mem::take(&mut this.media.adding) && this.lines != old);
                }
                let said = mem::take(&mut this.note);
                this.note = bad
                    .into_iter()
                    .chain(Some(said).filter(|s| !s.is_empty()))
                    .collect::<Vec<_>>()
                    .join(" \u{b7} ");
                cx.notify();
            })
        })
        .detach();
    }

    fn lineup(&self, paths: &[PathBuf], part: Part) -> impl Future<Output = (Vec<PathBuf>, Vec<Clip>, Vec<String>)> + use<> {
        let (script, dir, secs) = (self.script.clone(), self.script.parent().unwrap_or(Path::new("")), self.prefs.text);
        let line = |p: &PathBuf| kind(p).map(|k| cut(call(&self.local(p, dir), k, dir, secs), part));
        let files: Vec<_> = paths.iter().map(|p| (p.clone(), line(p))).collect();
        async move {
            let peek = |files: &[(PathBuf, Option<String>)]| {
                let calls: Vec<&str> = files.iter().filter_map(|f| f.1.as_deref()).collect();
                origami_lang::peek(&script, &format!("stack({})", calls.join(", ")), footprint)
            };
            let (mut all, mut good, mut bad) = (peek(&files), files, vec![]);
            if all.is_err() && script.exists() {
                good.retain(|f| {
                    let why = f.1.as_ref().and_then(|_| peek(std::slice::from_ref(f)).err());
                    bad.extend(why.iter().map(|e| refusal(&f.0, &e.to_string())));
                    why.is_none()
                });
                all = peek(&good);
            }
            let mut clips = all.map_or(vec![], |tl| tl.clips);
            let mut ends = [0.; 2];
            for c in clips.iter_mut().filter(|c| c.kind != Kind::Text) {
                let end = &mut ends[(c.kind == Kind::Sound) as usize];
                (c.start, c.end) = (*end, *end + c.end - c.start);
                *end = c.end;
            }
            (good.into_iter().map(|f| f.0).collect(), clips, bad)
        }
    }

    pub fn approach(&mut self, paths: &[PathBuf], part: Part, t: Option<f64>, cx: &mut Context<Self>) {
        let landing = t.map(|t| (t, paths.iter().any(|p| kind(p).is_some())));
        if landing != self.landing {
            self.landing = landing;
            cx.notify();
        }
        if self.arrivals.0.0 == paths && self.arrivals.0.1 == part {
            return;
        }
        let want = (paths.to_vec(), part);
        self.arrivals = (want.clone(), vec![]);
        Self::job(cx, self.lineup(paths, part), move |this, (_, clips, bad), cx| {
            if this.arrivals.0 == want && bad.is_empty() {
                this.arrivals.1 = clips;
                cx.notify();
            }
        });
    }

    pub fn phantom(&self, c: &Clip) -> Div {
        let (d, color) = (self.span(), tint(c.kind));
        let name = Path::new(&c.src)
            .file_name()
            .map_or(c.label.clone(), |n| n.to_string_lossy().to_string());
        let chip = div().absolute().top(px(3.)).left(px(4.)).px_1().flex().gap(px(6.)).rounded(px(3.));
        let chip = chip.bg(rgba(BG << 8 | 0xd9)).text_size(px(11.)).whitespace_nowrap();
        div()
            .absolute()
            .top(px(3.))
            .bottom(px(3.))
            .left(relative(((c.start - self.pan) / d) as f32))
            .w(relative(((c.end - c.start) / d) as f32))
            .rounded(px(3.))
            .border_1()
            .border_dashed()
            .border_color(rgb(color))
            .bg(rgba(color << 8 | 0x24))
            .overflow_hidden()
            .debug_selector(|| "ghost".into())
            .child(chip.child(name).child(div().text_color(rgb(MUTED)).child(stamp(c.end - c.start))))
    }

    pub fn land(&mut self, paths: &[impl AsRef<Path>], part: Part, t: f64, clips: &[Clip]) {
        if self.locked() {
            return;
        }
        let dir = self.script.parent().unwrap_or(Path::new("")).to_path_buf();
        let all: Vec<&Path> = paths.iter().map(AsRef::as_ref).collect();
        let fit: Vec<(PathBuf, &str)> = all.iter().filter_map(|p| Some((self.local(p, &dir), kind(p)?))).collect();
        let (mut row, mut made, mut names, secs) = (0, vec![], vec![], self.prefs.text);
        let mut runs = [false, true].map(|heard| {
            let run = move |c: &&Clip| c.kind != Kind::Text && (c.kind == Kind::Sound) == heard;
            clips.iter().filter(run)
        });
        if !fit.is_empty() {
            let grown = self.graft(|this| {
                for (p, kind) in &fit {
                    let next = match *kind {
                        "captions" => None,
                        _ => runs[(*kind == "sound") as usize].next(),
                    };
                    let t = down(t + next.map_or(0., |c| c.start), 1e3);
                    let (name, call) = (named(p, kind, &this.lines), cut(call(p, kind, &dir, secs), part));
                    row = added(&mut this.lines, &name, &call, t);
                    made.push((name, call, t));
                }
            });
            if !grown {
                return;
            }
            for (name, call, t) in made {
                if let Some(w) = &mut self.words {
                    w.grow(|base| _ = added(base, &name, &call, t));
                }
                names.push(name);
            }
            self.reveal(row);
        }
        let odd = all.iter().filter(|p| kind(p).is_none()).filter_map(|p| p.file_name());
        let skipped = odd.map(|n| n.to_string_lossy()).collect::<Vec<_>>().join(", ");
        self.note = match (names.is_empty(), skipped.is_empty()) {
            (false, true) => format!("added {} \u{b7} cmd+z removes it", names.join(", ")),
            (false, false) => format!(
                "added {} \u{b7} skipped {skipped}: not a video, sound, picture or .srt",
                names.join(", ")
            ),
            _ => format!("{skipped} cannot go on the timeline: use a video, sound, picture or .srt file"),
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{film, scratch};
    use std::fs;

    // a dropped file gets a name in the script from its file name that never clashes with existing or reserved names
    #[test]
    fn names_stay_clear() {
        let lines = vec!["const drums = sound(\"a.mp3\")".to_string()];
        let at = |p: &str, k: &str| named(Path::new(p), k, &lines);
        assert_eq!(
            (
                at("Kick Drum (final).wav", "sound"),
                at("drums.mp3", "sound"),
                at("new.mp3", "sound")
            ),
            ("kick_drum_final".into(), "drums_2".into(), "new_2".into())
        );
        assert_eq!(
            (at("text.png", "image"), at("01 intro.mp4", "video")),
            ("text_2".into(), "video_01_intro".into())
        );
    }

    // a file dropped on the picture starts at the playhead, or after everything when the playhead rests on the last frame
    #[gpui::test]
    fn drops_on_the_picture_start_at_the_playhead(cx: &mut gpui::TestAppContext) {
        let dir = scratch("land-picture");
        film(&dir.join("shot.mp4"), "color=red:s=64x36:r=30:d=2", &[]);
        for (t, want) in [(0., "  shot,"), (1., "  shot.at(1),"), (3.967, "  shot.at(4),")] {
            let script = dir.join("edit.js");
            fs::write(&script, "stack(\n  color(\"#203040\").for(4),\n)").unwrap();
            let (view, cx) = crate::tests::shown(cx, true, |o, cx| o.open(script, cx));
            crate::tests::settle(&view, cx);
            view.update(cx, |o, cx| {
                o.t = t;
                o.insert(&[dir.join("shot.mp4")], None, cx)
            });
            crate::tests::settle(&view, cx);
            view.update(cx, |o, _| assert!(o.lines.iter().any(|l| l == want), "{t}: {:?}", o.lines));
        }
    }

    // a file held near the start, a clip's edge or the playhead lands exactly there, and anywhere else or with snapping off
    // it lands where it is; a playhead on the last frame does not pull it off the end of the clip
    #[gpui::test]
    fn drops_snap(cx: &mut gpui::TestAppContext) {
        use gpui::point;
        let (view, cx) = crate::tests::window(cx, "land-snap", "stack(color(\"#203040\").for(60))");
        cx.run_until_parked();
        view.update_in(cx, |o, window, cx| {
            o.t = 20.;
            let (dock, per, lead) = (
                Bounds::new(point(px(0.), px(0.)), gpui::size(px(1e5), px(1e5))),
                o.per_px(window),
                o.lead(),
            );
            for (from, by, want) in [(0., 5., 0.), (20., -6., 20.), (60., -5., 60.), (40., 5., 40. + 5. * per)] {
                let at = point(px(lead + (from / per) as f32 + by as f32), px(0.));
                o.hover(&[PathBuf::from("a.mp4")], None, dock, at, window, cx);
                let t = o.landing.unwrap().0;
                assert!((t - want).abs() < per / 10., "{from} {by}: {t}");
                o.prefs.snap = false;
                o.hover(&[PathBuf::from("a.mp4")], None, dock, at, window, cx);
                let t = o.landing.unwrap().0;
                assert!((t - from - by * per).abs() < per / 10., "{from} {by}: {t}");
                o.prefs.snap = true;
            }
            assert_eq!(o.stops(|_| false), [0., 60., 0., 20.]);
            o.t = 60. - 1. / 30.;
            assert_eq!(o.stops(|_| false), [0., 60., 0.]);
            assert_eq!(o.stops(|c| c.z == 0), [0., o.t]);
        });
    }

    // sound, video and caption files dropped on the timeline start at the time they were dropped, a picture after the video,
    // and a file that cannot be used is skipped and named
    #[gpui::test]
    fn dropped_files_play_where_dropped(cx: &mut gpui::TestAppContext) {
        let (dir, away) = (scratch("land"), scratch("land-away"));
        film(&dir.join("beat.wav"), "sine=d=2", &[]);
        film(&dir.join("shot.mp4"), "color=red:s=64x36:r=30:d=2", &[]);
        film(&away.join("logo.png"), "color=blue:s=32x32", &["-frames:v", "1"]);
        fs::write(dir.join("subs.srt"), "1\n00:00:00,000 --> 00:00:01,000\nhi\n").unwrap();
        fs::write(dir.join("notes.pdf"), "").unwrap();
        let (view, cx) = crate::tests::window(cx, "land", "stack(color(\"#203040\").for(4))");
        let script = dir.join("edit.js");
        fs::write(&script, "stack(color(\"#203040\").for(4))").unwrap();
        let files = [
            dir.join("beat.wav"),
            dir.join("shot.mp4"),
            away.join("logo.png"),
            dir.join("subs.srt"),
            dir.join("notes.pdf"),
        ];
        view.update(cx, |o, cx| {
            (o.script, o.prefs.text) = (script.clone(), 1.5);
            o.approach(&files[4..], None, Some(0.5), cx);
            assert_eq!(o.landing, Some((0.5, false)));
            o.approach(&files, None, Some(1.25), cx);
        });
        cx.run_until_parked();
        let held = view.update(cx, |o, _| {
            let long = |k: Kind| o.arrivals.1.iter().find(|c| c.kind == k).map(|c| (c.start, c.end - c.start));
            (o.landing, long(Kind::Sound), long(Kind::Video), long(Kind::Image), long(Kind::Text))
        });
        let (two, one) = (Some((0., 2.)), Some((0., 1.)));
        assert_eq!(held, (Some((1.25, true)), two, two, Some((2., 1.5)), one));
        view.update(cx, |o, cx| o.alight(&files, None, cx));
        let lines = view.update(cx, |o, _| o.lines.clone());
        let logo = format!(
            "const logo = image({}).for(1.5)",
            serde_json::to_string(&away.join("logo.png")).unwrap()
        );
        assert!(
            lines.contains(&"const beat = sound(\"beat.wav\")".into()) && lines.contains(&logo),
            "{lines:?}"
        );
        assert!(view.update(cx, |o, _| {
            o.note.ends_with("skipped notes.pdf: not a video, sound, picture or .srt")
        }));
        let tl = origami_lang::eval(&script, false, origami_engine::footprint).unwrap();
        let at = |k: Kind| tl.clips.iter().find(|c| c.kind == k).map(|c| (c.start * 100.).round() / 100.);
        assert_eq!(
            (at(Kind::Sound), at(Kind::Video), at(Kind::Image), at(Kind::Text)),
            (Some(1.25), Some(1.25), Some(3.25), Some(1.25))
        );
        let logo = tl.clips.iter().find(|c| c.kind == Kind::Image).unwrap();
        assert_eq!(((logo.end - logo.start) * 100.).round() / 100., 1.5);
    }

    // a dropped file, a paste, a title from the toolbar or the type tool, a caption, a drawn shape and a rectangle are each added to a
    // script whose later lines are indented, that ends in a function, that names clips over several lines, or that has
    // several statements on a line; a script with no safe place for them is left as it was, with a reason
    #[gpui::test]
    fn any_layout_takes_a_clip(cx: &mut gpui::TestAppContext) {
        let dir = scratch("land-any");
        film(&dir.join("shot.mp4"), "color=red:s=64x36:r=30:d=2", &[]);
        let script = dir.join("edit.js");
        let split = "if (true) {\n  stack(text(\"a\"), text(\"b\"))\n} else {\n  text(\"c\")\n}";
        let layouts = [
            "settings({ size: [640, 360] })\nconst title = text(\"yosemite\", { size: 72 }).for(4)\n  .pos(keys([0, 0.05], [4, 0.4, \"slowInSlowOut\"]), 0.2)\n  const tag = text(\"follows\", { size: 32 })\n    .pos(title.pos.x, add(title.pos.y, 0.3))\n    .opacity(title.opacity)\n    stack(title, tag)",
            "const a = text(\"a\"); const b = text(\"b\"); stack(a, b)",
            "const a = video(\"shot.mp4\"); stack(a, text(\"b\"))",
            "const a = video(\"shot.mp4\") /* one\n two */\n  const b = text(\"b\")\n  stack(\n    a,\n    b // last\n  )",
            "const a = text(\n  \"a\"\n)\ncat(a, text(\"b\"))",
            "stack(made(1), made(2))\nfunction made(n) {\n  return text(\n    `${n}`,\n  )\n}",
            "const list = [\n  text(\"a\"),\n]; stack(...list, text(\"b\"))",
            split,
        ];
        type Add = fn(&mut Origami, &Path, &mut Context<Origami>);
        let adds: [Add; 7] = [
            |o, file, cx| {
                o.landing = Some((0.5, true));
                o.alight(&[file.to_path_buf()], None, cx);
            },
            |o, _, cx| {
                o.copied = vec![(0., "text(\"new\").for(1)".into())];
                o.lay(cx);
            },
            |o, _, _| o.write("text"),
            |o, _, _| o.write("caption"),
            |o, _, cx| o.print(o.sheet().center(), cx),
            |o, _, _| {
                o.trace = Some(vec![(0.2, 0.2), (0.8, 0.2), (0.5, 0.8)]);
                o.ink(false);
            },
            |o, _, _| {
                o.oblong = Some(vec![(0.2, 0.2), (0.8, 0.8)]);
                o.lay_oblong();
            },
        ];
        fs::write(&script, "stack()").unwrap();
        let (view, cx) = crate::tests::shown(cx, true, |o, cx| o.open(script.clone(), cx));
        for src in layouts {
            for (n, add) in adds.iter().enumerate() {
                fs::write(&script, src).unwrap();
                view.update(cx, |o, cx| o.open(script.clone(), cx));
                (0..2).for_each(|_| crate::tests::settle(&view, cx));
                view.update(cx, |o, cx| {
                    assert_eq!((o.tl.clips.len(), o.err.as_str()), (2, ""), "{src}");
                    add(o, &dir.join("shot.mp4"), cx)
                });
                (0..2).for_each(|_| crate::tests::settle(&view, cx));
                view.update(cx, |o, _| {
                    let now = o.lines.join("\n");
                    match src == split {
                        true => assert!(now == src && o.note.contains("no safe place"), "{n} {}\n{now}", o.note),
                        false => assert_eq!((o.tl.clips.len(), o.err.as_str()), (3, ""), "{n}\n{now}"),
                    }
                    o.seal(false);
                });
            }
        }
    }

    // several files dropped together play one after another from where they were dropped, in the order given, with sounds in
    // a run of their own beneath the pictures, and one undo takes them all back
    #[gpui::test]
    fn dropped_files_line_up(cx: &mut gpui::TestAppContext) {
        let dir = scratch("line-up");
        for (name, src) in [
            ("b.mp4", "color=red:s=64x36:r=30:d=2"),
            ("a.mp4", "color=blue:s=64x36:r=30:d=1"),
            ("c.mp4", "color=green:s=64x36:r=30:d=3"),
            ("x.wav", "sine=d=4"),
            ("y.wav", "sine=d=1"),
        ] {
            film(&dir.join(name), src, &[]);
        }
        let src = "stack(color(\"#203040\").for(4))";
        let (view, cx) = crate::tests::window(cx, "line-up", src);
        let script = dir.join("edit.js");
        fs::write(&script, src).unwrap();
        let files = ["b.mp4", "x.wav", "a.mp4", "y.wav", "c.mp4"].map(|n| dir.join(n));
        view.update(cx, |o, cx| {
            (o.script, o.landing) = (script.clone(), Some((1.254, true)));
            o.alight(&files, None, cx);
        });
        cx.run_until_parked();
        let tl = origami_lang::eval(&script, false, origami_engine::footprint).unwrap();
        let near = |t: f64| (t * 1000.).round() / 1000.;
        let at = |name: &str| {
            let c = tl.clips.iter().find(|c| c.src.ends_with(name)).unwrap();
            (near(c.start), near(c.end))
        };
        assert_eq!(
            ["b.mp4", "a.mp4", "c.mp4"].map(at),
            [(1.254, 3.254), (3.254, 4.254), (4.254, 7.254)]
        );
        assert_eq!(["x.wav", "y.wav"].map(at), [(1.254, 5.254), (5.254, 6.254)]);
        view.update(cx, |o, _| {
            assert_eq!(o.past.len(), 1);
            o.undo();
            assert_eq!(o.lines, [src]);
        });
    }

    // a file from elsewhere that is already in the project is used from there, and another file with the same name is kept
    #[gpui::test]
    fn dropped_copies_are_reused(cx: &mut gpui::TestAppContext) {
        let (dir, away, other) = (scratch("reuse"), scratch("reuse-away"), scratch("reuse-other"));
        film(&away.join("a.mp4"), "color=red:s=64x36:r=30:d=1", &[]);
        film(&other.join("a.mp4"), "testsrc2=s=64x36:r=30:d=2", &[]);
        let (view, cx) = crate::tests::window(cx, "reuse", "stack(color(\"#203040\").for(4))");
        view.update(cx, |o, cx| {
            o.script = dir.join("edit.js");
            o.ingest(vec![away.join("a.mp4")], None, cx);
        });
        cx.run_until_parked();
        assert!(dir.join("a.mp4").is_file());
        for (from, call) in [
            (&away, "const a = video(\"a.mp4\")".to_string()),
            (
                &other,
                format!("const a_2 = video({})", serde_json::to_string(&other.join("a.mp4")).unwrap()),
            ),
        ] {
            view.update(cx, |o, cx| {
                o.landing = Some((0., true));
                o.alight(&[from.join("a.mp4")], None, cx);
            });
            cx.run_until_parked();
            view.update(cx, |o, _| assert!(o.lines.contains(&call), "{:?}", o.lines));
        }
        assert_eq!(
            fs::read_dir(&dir)
                .unwrap()
                .filter(|e| crate::land::kind(&e.as_ref().unwrap().path()).is_some())
                .count(),
            1
        );
    }

    fn late<'a>(cx: &'a mut gpui::TestAppContext, name: &str) -> (gpui::Entity<Origami>, &'a mut gpui::VisualTestContext, [PathBuf; 2]) {
        let dir = scratch(name);
        let files = ["a.mp4", "b.mp4"].map(|n| dir.join(n));
        for f in &files {
            film(f, "color=red:s=64x36:r=30:d=1", &[]);
        }
        fs::write(dir.join("edit.js"), "stack(\n  text(\"hi\").for(2),\n  text(\"yo\").for(4),\n)").unwrap();
        let (view, cx) = crate::tests::shown(cx, true, |o, cx| o.open(dir.join("edit.js"), cx));
        crate::tests::settle(&view, cx);
        (view, cx, files)
    }

    fn drop(view: &gpui::Entity<Origami>, cx: &mut gpui::VisualTestContext, files: &[PathBuf]) {
        view.update(cx, |o, cx| {
            o.landing = Some((1., true));
            o.alight(files, None, cx);
        });
    }

    // one or several files still being read when the user starts dragging a clip land beside the dragged clip as an undo
    // step of their own, and the rest of the drag does not take them away
    #[gpui::test]
    fn a_late_drop_survives_a_drag(cx: &mut gpui::TestAppContext) {
        let (view, cx, files) = late(cx, "late-drag");
        for (files, last) in [(&files[..1], "a.at(1)"), (&files[..], "b.at(2)")] {
            drop(&view, cx, files);
            let before = view.update(cx, |o, _| o.lines.clone());
            let x = view.update_in(cx, |o, window, _| {
                let (c, x) = (o.tl.clips[0].clone(), o.lead() + (1. / o.per_px(window)) as f32);
                o.grab(&c, px(x), window);
                o.drag_to(px(x + 60.), window);
                x
            });
            let dragged = view.update(cx, |o, _| o.lines.clone());
            assert_ne!(dragged, before);
            cx.run_until_parked();
            view.update_in(cx, |o, window, _| {
                o.drag_to(px(x + 90.), window);
                o.release();
                let all = o.lines.join("\n");
                assert!(all.contains("a.at(1)") && all.contains(last), "{all}");
                o.undo();
                assert_eq!(o.lines, dragged);
                o.undo();
                assert_eq!(o.lines, before);
            });
            crate::tests::settle(&view, cx);
        }
    }

    // undo while dropped files are being read calls the drop off and nothing else, a change on disk in that time is kept,
    // and the text cursor and words being typed stay on their line when the files land above them
    #[gpui::test]
    fn a_late_drop_meets_other_changes(cx: &mut gpui::TestAppContext) {
        let (view, cx, files) = late(cx, "late-change");
        view.update(cx, |o, _| o.change(|o| o.lines[1] = "  text(\"hi\").for(3),".into()));
        let edited = view.update(cx, |o, _| o.lines.clone());
        drop(&view, cx, &files);
        cx.simulate_keystrokes("cmd-z");
        cx.run_until_parked();
        view.update(cx, |o, _| {
            assert_eq!((&o.lines, o.past.len()), (&edited, 1));
            assert_eq!(o.note, "the dropped files were not added");
        });
        drop(&view, cx, &files);
        view.update(cx, |o, cx| {
            fs::write(&o.script, o.lines.join("\n") + "\n// theirs").unwrap();
            o.watch(cx);
            (o.cursor, o.anchor) = (Some((2, 3)), None);
        });
        cx.run_until_parked();
        view.update(cx, |o, _| {
            let all = o.lines.join("\n");
            assert!(all.contains("// theirs") && all.contains("b.at(2)"), "{all}");
            let (row, col) = o.cursor.unwrap();
            assert_eq!((o.lines[row].as_str(), col), ("  text(\"yo\").for(4),", 3));
            o.cursor = None;
        });
        crate::tests::settle(&view, cx);
        drop(&view, cx, &files);
        view.update(cx, |o, _| {
            let row = o.lines.iter().position(|l| l.contains("yo")).unwrap();
            let z = o.tl.clips.iter().find(|c| c.src == "yo").unwrap().z;
            o.spell(z, (row, 0), "yo", false);
        });
        cx.run_until_parked();
        view.update(cx, |o, _| {
            o.seal(true);
            assert_eq!(o.note, "", "the words lost their line");
        });
    }

    // a title typed while a dropped file is being read keeps its words when the file lands, and the words, the file and
    // the title are undone one by one
    #[gpui::test]
    fn a_late_drop_leaves_typing_alone(cx: &mut gpui::TestAppContext) {
        let (view, cx, files) = late(cx, "late-title");
        let before = view.update(cx, |o, _| o.lines.clone());
        drop(&view, cx, &files[..1]);
        view.update(cx, |o, cx| o.print(o.sheet().center(), cx));
        cx.simulate_keystrokes("b e");
        cx.run_until_parked();
        cx.simulate_keystrokes("s t enter");
        view.update(cx, |o, _| {
            let shows = |o: &Origami, said: &str| o.lines.join("\n").contains(said);
            assert!(shows(o, "text(\"best\"") && shows(o, "a.at(1)"), "{} {:?}", o.note, o.lines);
            o.undo();
            assert!(shows(o, "text(\"text\"") && shows(o, "a.at(1)"), "{:?}", o.lines);
            o.undo();
            assert!(shows(o, "text(\"text\"") && !shows(o, "a.at(1)"), "{:?}", o.lines);
            o.undo();
            assert_eq!(o.lines, before);
        });
    }

    // when another program changes the line of a title being typed, a file dropped then stays in the script whichever side of
    // the conflict is kept, also when it is still being read as the conflict opens
    #[gpui::test]
    fn a_drop_survives_a_conflict_over_a_title(cx: &mut gpui::TestAppContext) {
        for landed in [true, false] {
            for mine in [true, false] {
                let (view, cx, files) = late(cx, "late-conflict");
                view.update(cx, |o, cx| {
                    let z = o.tl.clips.iter().find(|c| c.src == "yo").unwrap().z;
                    o.spell(z, (2, 0), "yo", false);
                    let theirs = o.lines.join("\n").replace("text(\"yo\").for(4)", "text(\"yo\").for(3)");
                    fs::write(&o.script, theirs).unwrap();
                    o.watch(cx);
                });
                cx.simulate_keystrokes("b e");
                cx.run_until_parked();
                drop(&view, cx, &files[..1]);
                if landed {
                    cx.run_until_parked();
                }
                view.update(cx, |o, _| {
                    o.seal(true);
                    assert_eq!(o.rifts.len(), 1, "{:?}", o.lines);
                });
                cx.run_until_parked();
                view.update(cx, |o, _| o.accept(mine, !mine));
                cx.executor().advance_clock(Duration::from_secs(1));
                cx.run_until_parked();
                view.update(cx, |o, _| {
                    let all = o.lines.join("\n");
                    let title = if mine { "text(\"be\").for(4)" } else { "text(\"yo\").for(3)" };
                    assert!(all.contains(title) && all.contains("a.at(1)"), "{landed} {mine}: {all}");
                });
            }
        }
    }

    // a file dropped while a title on the only line of the script is typed goes in beside it, and both are kept
    #[gpui::test]
    fn a_drop_beside_a_title_is_no_conflict(cx: &mut gpui::TestAppContext) {
        let (view, cx, files) = late(cx, "late-line");
        view.update(cx, |o, _| o.change(|o| o.lines = vec!["stack(text(\"yo\").for(4))".into()]));
        crate::tests::settle(&view, cx);
        view.update(cx, |o, _| o.spell(o.tl.clips[0].z, (0, 0), "yo", false));
        cx.simulate_keystrokes("b e");
        drop(&view, cx, &files[..1]);
        cx.run_until_parked();
        view.update(cx, |o, _| {
            o.seal(true);
            assert!(o.rifts.is_empty(), "{:?}", o.lines);
            assert_eq!(o.lines.last().unwrap(), "stack(text(\"be\").for(4), a.at(1))");
        });
    }

    // undo while a file is being read calls that drop off and keeps what redo would bring back, and a second file held over
    // the timeline meanwhile still lands where it is let go
    #[gpui::test]
    fn a_late_drop_keeps_redo_and_the_next_file(cx: &mut gpui::TestAppContext) {
        let (view, cx, [a, b]) = late(cx, "late-next");
        let before = view.update(cx, |o, _| o.lines.clone());
        view.update(cx, |o, _| o.change(|o| o.lines.push("// more".into())));
        view.update(cx, |o, _| o.undo());
        drop(&view, cx, std::slice::from_ref(&a));
        view.update(cx, |o, _| o.undo());
        cx.run_until_parked();
        view.update(cx, |o, _| {
            assert_eq!((&o.lines, o.future.len()), (&before, 1));
            o.redo();
            assert_eq!(o.lines.last().unwrap(), "// more");
        });
        drop(&view, cx, &[a]);
        let next = [b];
        view.update(cx, |o, cx| o.approach(&next, None, Some(3.), cx));
        cx.run_until_parked();
        view.update(cx, |o, cx| o.alight(&next, None, cx));
        cx.run_until_parked();
        view.update(cx, |o, _| {
            let all = o.lines.join("\n");
            assert!(all.contains("a.at(1)") && all.contains("b.at(3)"), "{all}");
        });
    }

    // files that cannot be read are left out of the drop and named, the others still line up, and a drop with none that can
    // be read leaves the script as it was
    #[gpui::test]
    fn unreadable_files_are_left_out(cx: &mut gpui::TestAppContext) {
        let (view, cx, [a, b]) = late(cx, "late-bad");
        let (empty, half) = (a.with_file_name("empty.mov"), a.with_file_name("half.mp4"));
        let whole = fs::read(&a).unwrap();
        fs::write(&empty, "").unwrap();
        fs::write(&half, &whole[..whole.len() / 2]).unwrap();
        let before = view.update(cx, |o, _| o.lines.clone());
        for bad in [&empty, &half] {
            drop(&view, cx, std::slice::from_ref(bad));
            cx.run_until_parked();
            view.update(cx, |o, _| {
                assert_eq!((&o.lines, o.past.len()), (&before, 0));
                let name = bad.file_name().unwrap().to_string_lossy();
                assert!(o.note.starts_with(&format!("{name} was not added: ")), "{}", o.note);
            });
        }
        drop(&view, cx, &[empty.clone(), half.clone()]);
        cx.run_until_parked();
        view.update(cx, |o, _| {
            assert_eq!((&o.lines, o.past.len()), (&before, 0));
            assert!(
                o.note.contains("empty.mov was not added: ") && o.note.contains("half.mp4 was not added: "),
                "{}",
                o.note
            );
        });
        drop(&view, cx, &[empty, a, half, b]);
        cx.run_until_parked();
        view.update(cx, |o, _| {
            let all = o.lines.join("\n");
            assert!(all.contains("a.at(1)") && all.contains("b.at(2)"), "{all}");
            assert!(!all.contains("empty") && !all.contains("half"), "{all}");
            assert!(
                o.note.contains("half.mp4 was not added: ") && o.note.contains("added a, b"),
                "{}",
                o.note
            );
        });
    }
}
