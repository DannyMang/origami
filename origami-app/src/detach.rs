use crate::{
    Origami,
    adjust::{fold, last},
    clip::{short, split},
    land::{call, unused, worded},
    site::Page,
    tracks::heard,
    voice::{define, placed},
};
use gpui::Context;
use origami_engine::{footprint, sounding};
use origami_lang::{Clip, Kind, Timeline, Veil, peek};
use std::{
    fs, iter,
    path::{Path, PathBuf},
};

const NEAR: f64 = 1e-6;
const SOFT: f64 = 0.66;
const MOST: usize = 200;

pub fn base(label: &str) -> String {
    let part = |c: char| c.is_ascii_alphanumeric() || "_$".contains(c);
    match label.chars().all(part) && !label.starts_with(|c: char| c.is_ascii_digit()) {
        true => label.into(),
        false => worded(label, "video"),
    }
}

pub fn owner(sound: &str) -> Option<&str> {
    let numbered = || sound.trim_end_matches(|c: char| c.is_ascii_digit()).strip_suffix("_sound_");
    sound.strip_suffix("_sound").or_else(numbered)
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < NEAR
}

fn window(c: &Clip) -> (f64, f64) {
    let len = c.end - c.start;
    if c.dissolves.is_empty() {
        return (0., len);
    }
    let (first, last) = (-c.src_in / c.speed, (c.total - c.src_in) / c.speed);
    let last = if c.total > 0. { last } else { f64::MAX };
    match c.reverse {
        true => ((len - last).max(0.), (len - first).min(len)),
        false => (first.max(0.), last.min(len)),
    }
}

fn faded(c: &Clip, (lo, hi): (f64, f64)) -> Option<String> {
    let own = (c.handles.0, c.end - c.start - c.handles.1, c.fade.0, c.fade.1, c.bend.0, c.bend.1);
    let veils = c.veils.iter().map(|v| (v.0, v.1, v.2, v.3, v.5.0, v.5.1));
    let mixes = sounding(c).map(|v| (v.0, v.1, v.2, v.3, SOFT, SOFT));
    let mut ends = [(0., 0.5); 2];
    for v in iter::once(own).chain(veils).chain(mixes) {
        let opens = (v.2, v.0 + v.2 > lo + NEAR, near(v.0, lo), v.4);
        let shuts = (v.3, v.1 - v.3 < hi - NEAR, near(v.1, hi), v.5);
        for (end, (by, met, flush, mid)) in ends.iter_mut().zip([opens, shuts]) {
            if by <= 0. || !met {
                continue;
            }
            if !flush || end.0 > 0. || by > hi - lo + NEAR {
                return None;
            }
            *end = (by, mid);
        }
    }
    Some(fade(ends))
}

fn fade([(a, m), (b, n)]: [(f64, f64); 2]) -> String {
    match (a, b) {
        (0., 0.) => String::new(),
        _ if (m, n) != (0.5, 0.5) => format!(".fade({}, {}, {}, {})", short(a), short(b), short(m), short(n)),
        _ if a == b => format!(".fade({})", short(a)),
        _ => format!(".fade({}, {})", short(a), short(b)),
    }
}

fn chain(c: &Clip) -> Result<String, String> {
    let (lo, hi) = window(c);
    let from = c.src_in + c.speed * if c.reverse { c.end - c.start - hi } else { lo };
    let to = from + (hi - lo) * c.speed;
    let mut out = match () {
        _ if c.total > 0. && to > c.total + NEAR => format!(".for({})", short(hi - lo)),
        _ if !near(to, c.total) => format!(".trim({}, {})", short(from), short(to)),
        _ if !near(from, 0.) => format!(".trim({})", short(from)),
        _ => String::new(),
    };
    if c.speed != 1. {
        out += &format!(".speed({})", short(c.speed));
    }
    if c.reverse {
        out += ".reverse()";
    }
    if c.gain != 1. {
        out += &format!(".volume({})", short(c.gain));
    }
    let fade = faded(c, (lo, hi)).ok_or_else(|| {
        format!(
            "the sound of {} has fades that one clip cannot hold, so it was not detached: take one of them out first",
            c.name()
        )
    })?;
    Ok(out + &fade)
}

fn pieces(run: &[&Clip]) -> Result<Vec<(f64, String)>, String> {
    let (first, last) = (run[0], run[run.len() - 1]);
    let (from, to) = (first.start + window(first).0, last.start + window(last).1);
    let around = |c: &Clip, v: &Veil| near(c.start + v.0, from) && near(c.start + v.1, to);
    let mut veils = run
        .iter()
        .flat_map(|c| c.veils.iter().filter(|v| around(c, v)).map(|v| (v.2, v.3, v.5)));
    let whole = veils.next().unwrap_or((0., 0., (0.5, 0.5, 0)));
    if run.len() > 1 && veils.all(|v| v == whole) {
        let bare = |c: &&Clip| {
            let mut c = (*c).clone();
            c.veils = c.veils.iter().filter(|v| !around(&c, v)).cloned().collect();
            chain(&c)
        };
        let chains: Vec<_> = run.iter().map(bare).collect();
        if let Ok(one) = &chains[0]
            && chains.iter().all(|c| c == &chains[0])
        {
            let (a, b, (m, n, _)) = whole;
            return Ok(vec![(from, format!("{one}.loop({}){}", run.len(), fade([(a, m), (b, n)])))]);
        }
    }
    run.iter().map(|c| Ok((c.start + window(c).0, chain(c)?))).collect()
}

type Parted = (Vec<String>, Vec<Clip>, usize);

fn parted(script: &Path, was: &[String], old: &Timeline, mut lines: Vec<String>) -> Result<Parted, String> {
    let read =
        |lines: &[String]| peek(script, &lines.join("\n"), footprint).map_err(|e| format!("nothing changed, the script would stop: {e}"));
    let stays = || "the sound cannot be detached without changing other clips, so nothing changed".to_string();
    let muted = read(&lines)?;
    if muted.clips.len() != old.clips.len() {
        return Err(stays());
    }
    let pairs = old.clips.iter().zip(&muted.clips);
    let silenced: Vec<&Clip> = pairs.filter(|(o, n)| o.gain > 0. && n.gain == 0.).map(|p| p.0).collect();
    let dir = script.parent().unwrap_or(Path::new(""));
    let dir = fs::canonicalize(dir).unwrap_or(dir.into());
    let next = |a: &&Clip, b: &&Clip| {
        let mut rows = was.iter().take(a.line as usize).skip((a.home as usize).saturating_sub(1));
        let met = near(a.start + window(a).1, b.start + window(b).0);
        (a.id, a.line) == (b.id, b.line) && met && rows.any(|l| l.contains(".loop("))
    };
    let runs: Vec<_> = silenced
        .chunk_by(next)
        .map(|run| Ok((run[0], pieces(run)?)))
        .collect::<Result<_, String>>()?;
    let many: usize = runs.iter().map(|r| r.1.len()).sum();
    if many > MOST {
        return Err(format!(
            "line {} plays {many} pieces of sound, too many to detach at once",
            runs[0].0.line
        ));
    }
    let mut names: Vec<(&Clip, String)> = vec![];
    for (c, pieces) in &runs {
        let known = names.iter().find(|(o, _)| (&o.src, &o.label) == (&c.src, &c.label));
        let name = match known {
            Some((_, name)) => name.clone(),
            None => {
                let (name, call) = (format!("{}_sound", base(&c.label)), call(Path::new(&c.src), "sound", &dir, 0.));
                let made = lines.contains(&format!("const {name} = {call}"));
                let name = if made { name } else { unused(name, &lines) };
                if !made {
                    define(&mut lines, &name, &call);
                }
                names.push((c, name.clone()));
                name
            }
        };
        for (start, chain) in pieces {
            let at = if near(*start, 0.) {
                String::new()
            } else {
                format!(".at({})", short(*start))
            };
            placed(&mut lines, &format!("{name}{chain}{at}"), &["stack("]);
        }
    }
    let lines = split(&lines.join("\n"));
    let new = read(&lines)?;
    let kept = |((o, m), n): ((&Clip, &Clip), &Clip)| {
        let place = near(o.start, n.start) && near(o.end, n.end) && near(o.src_in, n.src_in);
        o.kind == n.kind && n.gain == m.gain && place
    };
    let sounds: Vec<Clip> = new.clips.iter().skip(old.clips.len()).cloned().collect();
    let heard = |(c, s): (&&Clip, &Clip)| {
        let (lo, hi) = window(c);
        let same = s.kind == Kind::Sound && s.reverse == c.reverse && near(s.gain, c.gain) && near(s.speed, c.speed);
        same && near(s.start, c.start + lo) && near(s.end, c.start + hi)
    };
    let steady = (old.size, sounds.len()) == (new.size, silenced.len()) && near(old.duration, new.duration);
    let fine = steady && old.clips.iter().zip(&muted.clips).zip(&new.clips).all(kept) && silenced.iter().zip(&sounds).all(heard);
    if fine { Ok((lines, sounds, runs.len())) } else { Err(stays()) }
}

impl Origami {
    pub fn detach(&mut self, cx: &mut Context<Self>) {
        if self.locked() {
            return;
        }
        if self.behind() {
            return self.note = self.unread("detach");
        }
        let mut all = self.outlined();
        all.retain(|c| c.video && heard(c));
        let Some(main) = all.last().cloned() else {
            return self.note = "click a video that has sound to detach it".into();
        };
        all.retain(|c| c.gain > 0.);
        if all.is_empty() {
            return self.note = format!("{} is silent, so there is no sound to detach", main.name());
        }
        let text = self.lines.join("\n");
        let page = Page::new(&text);
        let quiet = |c: &Clip| {
            let at = last(&text, &self.homes(c, &page)?.0[0]);
            Ok::<_, String>((at, at, Some(".mute()".to_string())))
        };
        let edits: Result<Vec<_>, String> = all.iter().map(quiet).collect();
        let lines = match edits.and_then(|edits| fold(text.clone(), edits)) {
            Ok(lines) => lines,
            Err(why) => return self.note = why,
        };
        let (script, was, old): (PathBuf, _, _) = (self.script.clone(), self.lines.clone(), self.tl.clone());
        let (kept, many) = (was.clone(), all.len());
        let work = async move { parted(&script, &kept, &old, lines) };
        self.checks += 1;
        Self::job(cx, work, move |this, made, cx| {
            this.checks -= 1;
            match made {
                _ if this.lines != was => this.note = "the script changed meanwhile, so nothing was detached".into(),
                Err(why) => this.note = why,
                Ok((lines, sounds, n)) => {
                    this.change(|this| this.lines = lines);
                    if this.lines != was {
                        let first = this.tl.clips.len() as u32;
                        this.many = (first..first + sounds.len() as u32).collect();
                        (this.sel, this.unpicked, this.lent) = (this.many.last().copied(), false, false);
                        this.note = match n {
                            1 => format!("detached {}", sounds[0].name()),
                            _ if n > many => format!("detached the sounds of {n} clips, because the script makes them together"),
                            _ => format!("detached {n} sounds"),
                        };
                        if let [one] = &sounds[..] {
                            this.cuts.push(([(was, main), (this.lines.clone(), one.clone())], false));
                        }
                    }
                }
            }
            cx.notify();
        });
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        Origami,
        tests::{film, scratch, settle, shown},
    };
    use gpui::{Entity, Modifiers, TestAppContext, VisualTestContext, point, px};
    use origami_engine::Opts;
    use std::{fs, path::Path, process::Command};

    const HEAD: &str = "settings({ size: [64, 36], fps: 30 })\nconst v = video(\"v.mp4\")\n";

    fn open<'a>(cx: &'a mut TestAppContext, name: &str) -> (Entity<Origami>, &'a mut VisualTestContext) {
        let dir = scratch(&format!("detach-{name}"));
        let hum = ["-f", "lavfi", "-i", "aevalsrc='0.3*sin(400*t*t+900*t)':d=4", "-shortest"];
        film(&dir.join("v.mp4"), "testsrc2=s=64x36:r=30:d=4", &hum);
        film(&dir.join("w.mp4"), "testsrc2=s=64x36:r=30:d=4", &hum);
        film(&dir.join("mute.mp4"), "testsrc2=s=64x36:r=30:d=4", &[]);
        fs::write(dir.join("edit.js"), format!("{HEAD}v")).unwrap();
        let (view, cx) = shown(cx, true, |o, cx| o.open(dir.join("edit.js"), cx));
        settle(&view, cx);
        (view, cx)
    }

    fn reset(view: &Entity<Origami>, cx: &mut VisualTestContext, src: &str, picked: &[u32]) {
        view.update(cx, |o, _| {
            (o.lines, o.past) = (src.lines().map(String::from).collect(), Default::default());
            o.store();
        });
        settle(view, cx);
        view.update(cx, |o, _| {
            assert_eq!(o.err, "", "{src}");
            (o.many, o.sel, o.unpicked) = (picked.to_vec(), picked.last().copied(), false);
        });
    }

    fn detached(view: &Entity<Origami>, cx: &mut VisualTestContext) -> (String, String) {
        view.update(cx, |o, cx| {
            o.note.clear();
            o.detach(cx)
        });
        settle(view, cx);
        settle(view, cx);
        view.update(cx, |o, _| (o.lines.join("\n"), o.note.clone()))
    }

    fn played(view: &Entity<Origami>, cx: &mut VisualTestContext) -> Vec<f32> {
        let (tl, out) = view.update(cx, |o, _| (o.tl.clone(), o.script.with_file_name("out.mp4")));
        let render = || origami_engine::render(&tl, &out.to_string_lossy(), &Opts::default(), |_| {});
        render().or_else(|_| render()).unwrap();
        samples(&out)
    }

    fn samples(out: &Path) -> Vec<f32> {
        let mut read = Command::new("ffmpeg");
        read.args(["-v", "error", "-i"])
            .arg(out)
            .args(["-f", "f32le", "-ac", "1", "-ar", "16000", "-"]);
        let bytes = read.output().unwrap().stdout;
        bytes.chunks_exact(4).map(|b| f32::from_le_bytes(b.try_into().unwrap())).collect()
    }

    // detach sound writes the sound of a video as its own clip that plays exactly as before, however the script is laid
    // out, hides the quiet video's sound bar, selects the sound, and one undo takes it back; an export that
    // another test's quit stops is made again
    #[gpui::test]
    fn sounds_are_detached(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "all");
        for (body, picked, want, bars) in [
            ("v", &[0][..], "stack(v.mute(), v_sound)", &[][..]),
            (
                "stack(\n  v.trim(1, 3).speed(2).volume(0.5).at(0.5),\n  text('hi').for(2),\n)",
                &[0],
                "stack(\n  v.trim(1, 3).speed(2).volume(0.5).at(0.5).mute(),\n  text('hi').for(2),\n  v_sound.trim(1, 3).speed(2).volume(0.5).at(0.5),\n)",
                &[],
            ),
            (
                "stack(\n  v.trim(1, 3).reverse().fade(0.5, 0, 0.8),\n)",
                &[0],
                "stack(\n  v.trim(1, 3).reverse().fade(0.5, 0, 0.8).mute(),\n  v_sound.trim(1, 3).reverse().fade(0.5, 0, 0.8, 0.5),\n)",
                &[],
            ),
            (
                "const a = v.trim(0, 2)\ncat(\n  a,\n  a.volume(0.5),\n)",
                &[1],
                "const a = v.trim(0, 2)\nstack(cat(\n  a,\n  a.volume(0.5).mute(),\n), v_sound.trim(0, 2).volume(0.5).at(2))",
                &[0],
            ),
            (
                "cat(v.trim(0, 2), v.trim(2, 4))",
                &[0, 1],
                "stack(cat(v.trim(0, 2).mute(), v.trim(2, 4).mute()), v_sound.trim(0, 2), v_sound.trim(2).at(2))",
                &[],
            ),
            (
                "stack(\n  v.trim(0, 0.5).loop(4),\n)",
                &[0],
                "stack(\n  v.trim(0, 0.5).loop(4).mute(),\n  v_sound.trim(0, 0.5).loop(4),\n)",
                &[],
            ),
            (
                "stack(\n  v.trim(0, 0.5).fade(0.1).loop(4).fade(0, 1.2),\n)",
                &[2],
                "stack(\n  v.trim(0, 0.5).fade(0.1).loop(4).fade(0, 1.2).mute(),\n  v_sound.trim(0, 0.5).fade(0.1).loop(4).fade(0, 1.2),\n)",
                &[],
            ),
            (
                "stack(\n  v.trim(1, 2).speed(3).at(1 / 3),\n)",
                &[0],
                "stack(\n  v.trim(1, 2).speed(3).at(1 / 3).mute(),\n  v_sound.trim(1, 2).speed(3).at(0.333333333),\n)",
                &[],
            ),
            (
                "stack(\n  stack(v).volume(0.5),\n)",
                &[0],
                "stack(\n  stack(v.mute()).volume(0.5),\n  v_sound.volume(0.5),\n)",
                &[],
            ),
            (
                "const all = []\nall.push(v.trim(0, 1))\nall.push(v.trim(1, 3))\nstack(...all)",
                &[1],
                "const all = []\nall.push(v.trim(0, 1))\nall.push(v.trim(1, 3).mute())\nstack(...all, v_sound.trim(1, 3))",
                &[0],
            ),
            (
                "const w = video('w.mp4')\nstack(...[0, 1].map((i) => w.trim(i, i + 1).at(i)))",
                &[1],
                "const w = video('w.mp4').mute()\nstack(...[0, 1].map((i) => w.trim(i, i + 1).at(i)), w_sound.trim(0, 1), w_sound.trim(1, 2).at(1))",
                &[],
            ),
            (
                "const cut = (a, b) => v.trim(a, b)\ncat(cut(0, 1), cut(2, 3))",
                &[1],
                "const cut = (a, b) => v.trim(a, b)\nstack(cat(cut(0, 1), cut(2, 3).mute()), v_sound.trim(2, 3).at(1))",
                &[0],
            ),
            (
                "stack(\n  stack(v.trim(0, 3).at(1), text('x').for(2)).fade(0.5).at(0.5),\n)",
                &[0],
                "stack(\n  stack(v.trim(0, 3).at(1).mute(), text('x').for(2)).fade(0.5).at(0.5),\n  v_sound.trim(0, 3).fade(0.5).at(1.5),\n)",
                &[],
            ),
            (
                "stack(\n  v.for(6),\n)",
                &[0],
                "stack(\n  v.for(6).mute(),\n  v_sound.for(6),\n)",
                &[],
            ),
        ] {
            let src = format!("{HEAD}{body}");
            reset(&view, cx, &src, picked);
            let before = played(&view, cx);
            let (text, note) = detached(&view, cx);
            let rest: Vec<&str> = text.lines().filter(|l| !l.contains("_sound = sound(")).collect();
            assert_eq!(rest.join("\n"), format!("{HEAD}{want}"), "{note}");
            let said = match (body.contains("map"), picked.len()) {
                (true, _) => "detached the sounds of 2 clips, because the script makes them together".into(),
                (_, 1) => format!("detached {}", view.update(cx, |o, _| o.opened().unwrap().name())),
                (_, n) => format!("detached {n} sounds"),
            };
            assert_eq!(note, said);
            assert_eq!(played(&view, cx), before, "{text}");
            view.update(cx, |o, _| {
                assert_eq!((crate::tracks::bars(&o.tl.clips), o.past.len()), (bars.to_vec(), 1), "{text}");
                assert!(o.opened().is_some_and(|c| c.label.ends_with("_sound")), "{text}");
                o.undo();
                assert_eq!(o.lines.join("\n"), src);
            });
        }
    }

    // the sound of a video in a dissolve runs on under it as it did, faded over the same time at nearly the same loudness
    #[gpui::test]
    fn dissolved_sounds_are_detached(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "dissolve");
        let src = format!("{HEAD}cat(\n  v.trim(0, 2),\n  dissolve(0.5),\n  video('w.mp4').trim(1, 3),\n)");
        reset(&view, cx, &src, &[0, 1]);
        let before = played(&view, cx);
        let (text, note) = detached(&view, cx);
        assert!(text.contains("v_sound.trim(0, 2.25).fade(0, 0.5, 0.5, 0.66)"), "{note}\n{text}");
        assert!(text.contains("w_sound.trim(0.75, 3).fade(0.5, 0, 0.66, 0.5).at(1.75)"), "{text}");
        let after = played(&view, cx);
        let loud = |all: &[f32]| (all.iter().map(|s| s * s).sum::<f32>() / all.len() as f32).sqrt();
        let same = |(a, b): (&[f32], &[f32])| (loud(a) - loud(b)).abs() < 0.03;
        assert_eq!(before.len(), after.len());
        assert!(before.chunks(800).zip(after.chunks(800)).all(same));
        assert_eq!(before[..24000], after[..24000]);
    }

    // what cannot be detached stays as it is, and the status bar says why
    #[gpui::test]
    fn refused_sounds_stay(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "refused");
        for (body, why) in [
            ("stack(\n  v.mute(),\n)", "v is silent, so there is no sound to detach"),
            ("stack(\n  video('mute.mp4'),\n)", "click a video that has sound to detach it"),
            (
                "stack(\n  stack(v.trim(0, 2), color('#000').for(3)).loop(2).fade(2.5),\n)",
                "the sound of v has fades that one clip cannot hold, so it was not detached: take one of them out first",
            ),
            (
                "stack(...Array.from({ length: 201 }, (_, i) => v.trim(0, 0.1).at(i / 10)))",
                "line 3 plays 201 pieces of sound, too many to detach at once",
            ),
        ] {
            let src = format!("{HEAD}{body}");
            reset(&view, cx, &src, &[0]);
            assert_eq!(detached(&view, cx), (src, why.into()));
        }
    }

    // a video muted by hand keeps its sound bar, and a detached sound hides the bars of the videos
    // whose part of the file it plays, wherever it is moved and also when the video is split afterwards
    #[gpui::test]
    fn only_detached_bars_hide(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "bars");
        for (body, bars) in [
            ("stack(v.mute(), sound('w.mp4'))", &[0][..]),
            ("stack(v.mute(), v_sound)", &[]),
            ("stack(v, v_sound)", &[0]),
            ("stack(v.mute())", &[0]),
            ("cat(v.trim(0, 2).mute(), v.trim(2, 4).mute(), v_sound.trim(0, 2))", &[1]),
            ("cat(v.trim(0, 2).mute(), v.trim(2, 4).mute(), v_sound.trim(2, 4).at(9))", &[0]),
            ("cat(v.trim(0, 2).mute(), v.trim(2, 4).mute(), v_sound)", &[]),
            (
                "cat(v.trim(0, 2).mute(), v.trim(2, 4).mute(), v_sound.trim(2.5, 4).speed(2).at(1))",
                &[0],
            ),
            (
                "cat(v.trim(0, 2).mute(), v.trim(2, 4).mute(), v_sound.trim(2, 4), v_sound.trim(1, 2).at(7))",
                &[],
            ),
            ("stack(v.trim(0, 1).loop(3).mute(), v_sound.trim(0, 0.8).loop(3).at(5))", &[]),
        ] {
            reset(&view, cx, &format!("{HEAD}const v_sound = sound('v.mp4')\n{body}"), &[0]);
            assert_eq!(view.update(cx, |o, _| crate::tracks::bars(&o.tl.clips)), bars, "{body}");
        }
    }

    // undoing a detach selects the video again, and nothing is detached while the script is still being read
    #[gpui::test]
    fn undo_selects_the_video(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "undo");
        let src = format!("{HEAD}stack(\n  text('x').for(4),\n  v,\n  text('y').for(4),\n)");
        reset(&view, cx, &src, &[1]);
        detached(&view, cx);
        assert_eq!(view.update(cx, |o, _| o.opened().unwrap().label.clone()), "v_sound");
        view.update(cx, |o, _| o.undo());
        settle(&view, cx);
        view.update(cx, |o, cx| {
            assert_eq!((o.lines.join("\n"), o.sel, o.unpicked), (src, Some(1), false));
            o.lines.push("// late".into());
            assert!(o.behind());
            o.detach(cx);
            assert_eq!(o.note, "the script is still being read, detach again in a moment");
            o.dress(cx);
            assert_eq!(o.note, "the script is still being read, paste again in a moment");
        });
    }

    // the left end of a detached sound can be dragged out so that it starts before the picture
    #[gpui::test]
    fn detached_sounds_start_earlier(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "earlier");
        reset(&view, cx, &format!("{HEAD}stack(\n  v.trim(2, 4).at(2),\n)"), &[0]);
        detached(&view, cx);
        view.update_in(cx, |o, window, cx| {
            let c = o.opened().unwrap().clone();
            let at = |t: f64| px(o.lead() + (t / o.per_px(window)) as f32);
            let (from, to) = (at(2.), at(1.));
            o.grab(&c, from, window);
            o.drag_to(to, window);
            o.release();
            cx.notify();
        });
        settle(&view, cx);
        view.update(cx, |o, _| {
            let (video, sound) = (&o.tl.clips[0], &o.tl.clips[1]);
            assert_eq!((video.start, video.end, sound.end), (2., 4., 4.), "{}", o.lines.join("\n"));
            assert!((sound.start - 1.).abs() < 0.05 && (sound.src_in - 1.).abs() < 0.05);
        });
    }

    // the clip menu offers to detach only where a video has sound that is not detached yet
    #[gpui::test]
    fn the_menu_detaches(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "menu");
        let row = |cx: &mut VisualTestContext, z: u32| {
            view.update(cx, |o, cx| {
                (o.sel, o.menu, o.pin) = (Some(z), "clip", point(px(300.), px(500.)));
                cx.notify();
            });
            cx.run_until_parked();
            (cx.debug_bounds("menu-look").unwrap().top(), cx.debug_bounds("menu-detach"))
        };
        reset(&view, cx, &format!("{HEAD}stack(\n  v,\n  video('mute.mp4'),\n)"), &[]);
        let (short, none) = row(cx, 1);
        let (tall, some) = row(cx, 0);
        assert!(none.is_none() && tall < short);
        let at = some.unwrap().center();
        cx.simulate_click(at, Modifiers::default());
        settle(&view, cx);
        settle(&view, cx);
        assert!(view.update(cx, |o, _| o.lines.join("\n")).contains("  v.mute(),"));
        assert_eq!(row(cx, 0).0, short);
    }
}
