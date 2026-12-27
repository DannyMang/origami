use crate::{
    Origami,
    complete::DEFS,
    keys::stamp,
    view::{BAR, BG, BORDER, MUTED, TEXT, tint},
    voice::added,
};
use gpui::{Bounds, Context, Div, Pixels, Point, Window, div, prelude::*, px, relative, rgb, rgba};
use origami_engine::footprint;
use origami_lang::Clip;
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

const RESERVED: &str = "await break case catch class const continue debugger default delete do else enum eval export extends \
false finally for function if implements import in instanceof interface let new null package private protected public return \
static super switch this throw true try typeof undefined var void while with yield arguments";

pub struct Carry(pub PathBuf);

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

fn named(path: &Path, kind: &str, lines: &[String]) -> String {
    let stem = path.file_stem().unwrap_or_default().to_string_lossy().to_ascii_lowercase();
    let words: Vec<&str> = stem.split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let base = match words.first() {
        Some(w) if !w.starts_with(|c: char| c.is_ascii_digit()) => words.join("_"),
        _ => [kind].into_iter().chain(words).collect::<Vec<_>>().join("_"),
    };
    let used: HashSet<&str> = lines
        .iter()
        .flat_map(|l| l.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')))
        .collect();
    let taken = |n: &str| used.contains(n) || RESERVED.split_whitespace().any(|r| r == n) || DEFS.iter().any(|d| d.name == n);
    let name = |i: usize| if i == 1 { base.clone() } else { format!("{base}_{i}") };
    (1..).map(name).find(|n| !taken(n)).unwrap_or(base)
}

pub fn call(p: &Path, kind: &str, dir: &Path, secs: f64) -> String {
    let src = p.strip_prefix(dir).unwrap_or(p).to_string_lossy().to_string();
    let call = format!("{kind}({})", serde_json::to_string(&src).unwrap_or_default());
    if kind == "image" { format!("{call}.for({secs})") } else { call }
}

impl Origami {
    pub fn hover(&mut self, paths: &[PathBuf], dock: Bounds<Pixels>, at: Point<Pixels>, window: &Window, cx: &mut Context<Self>) {
        let over = dock.contains(&at) && !self.motion && !self.web && !self.posed();
        self.approach(paths, over.then(|| self.at(at.x, window).max(0.)), cx);
    }

    pub fn alight(&mut self, paths: &[PathBuf], cx: &mut Context<Self>) {
        if let Some((t, ..)) = self.landing.take() {
            self.land(paths, t);
            cx.notify();
        }
    }

    pub fn approach(&mut self, paths: &[PathBuf], t: Option<f64>, cx: &mut Context<Self>) {
        let (dir, secs) = (self.script.parent().unwrap_or(Path::new("")).to_path_buf(), self.prefs.text);
        let calls: Vec<String> = paths.iter().filter_map(|p| Some(call(p, kind(p)?, &dir, secs))).collect();
        let landing = t.map(|t| (t, !calls.is_empty()));
        if landing != self.landing {
            self.landing = landing;
            cx.notify();
        }
        if self.arrivals.0 == paths {
            return;
        }
        self.arrivals = (paths.to_vec(), vec![]);
        let (script, src, want) = (self.script.clone(), format!("stack({})", calls.join(", ")), paths.to_vec());
        cx.spawn(async move |this, cx| {
            let tl = cx
                .background_executor()
                .spawn(async move { origami_lang::peek(&script, &src, footprint) })
                .await;
            this.update(cx, |this, cx| {
                if let Some(tl) = tl.ok().filter(|_| this.arrivals.0 == want) {
                    this.arrivals.1 = tl.clips;
                    cx.notify();
                }
            })
        })
        .detach();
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

    pub fn land(&mut self, paths: &[impl AsRef<Path>], t: f64) {
        if self.locked() {
            return;
        }
        let dir = self.script.parent().unwrap_or(Path::new("")).to_path_buf();
        let all: Vec<&Path> = paths.iter().map(AsRef::as_ref).collect();
        let fit: Vec<(&Path, &str)> = all.iter().filter_map(|p| Some((*p, kind(p)?))).collect();
        let (mut row, mut names, secs) = (0, vec![], self.prefs.text);
        if !fit.is_empty() {
            self.change(|this| {
                for &(p, kind) in &fit {
                    let name = named(p, kind, &this.lines);
                    row = added(&mut this.lines, &name, &call(p, kind, &dir, secs), t);
                    names.push(name);
                }
            });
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
    use origami_lang::Kind;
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

    // sound, video, picture and caption files dropped on the timeline start at the time they were dropped,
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
            o.approach(&files[4..], Some(0.5), cx);
            assert_eq!(o.landing, Some((0.5, false)));
            o.approach(&files, Some(1.25), cx);
        });
        cx.run_until_parked();
        let held = view.update(cx, |o, _| {
            let long = |k: Kind| o.arrivals.1.iter().find(|c| c.kind == k).map(|c| (c.start, c.end - c.start));
            (o.landing, long(Kind::Sound), long(Kind::Video), long(Kind::Image), long(Kind::Text))
        });
        let (two, one) = (Some((0., 2.)), Some((0., 1.)));
        assert_eq!(held, (Some((1.25, true)), two, two, Some((0., 1.5)), one));
        view.update(cx, |o, _| o.land(&files, 1.25));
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
            (Some(1.25), Some(1.25), Some(1.25), Some(1.25))
        );
        let logo = tl.clips.iter().find(|c| c.kind == Kind::Image).unwrap();
        assert_eq!(((logo.end - logo.start) * 100.).round() / 100., 1.5);
    }
}
