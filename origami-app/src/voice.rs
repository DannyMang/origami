use crate::{
    Origami,
    clip::{short, split},
    edit::links,
    feel::{ENTER, enter},
    knob::close,
    pulse,
    tune::blank,
    view::{BG, BORDER, DIM, GREEN, RED, TEXT, wave},
};
use gpui::{Context, Div, Stateful, deferred, div, prelude::*, px, relative, rgb, rgba};
use origami_engine::{Mic, inputs};
use std::{fs, ops::Range, path::Path};

pub struct Take {
    n: usize,
    from: f64,
    start: Option<f64>,
    mic: Option<Mic>,
}

impl Take {
    pub fn about(&self) -> String {
        format!(
            "recording voice/take-{}.wav \u{b7} space or click stop to finish \u{b7} esc discards",
            self.n
        )
    }
}

fn slot(dir: &Path, lines: &[String]) -> usize {
    let used = |n: &usize| {
        let name = format!("const voice_{n} ");
        fs::symlink_metadata(dir.join(format!("take-{n}.wav"))).is_ok() || lines.iter().any(|l| l.starts_with(&name))
    };
    (1..).find(|n| !used(n)).unwrap_or(1)
}

pub fn top(l: &String) -> bool {
    !l.starts_with([' ', '\t', ')', ']', '}', '.'])
}

pub fn defined(l: &str) -> Option<&str> {
    ["const ", "let ", "var "].iter().find_map(|k| l.strip_prefix(k))
}

pub fn bare(l: &str) -> usize {
    let (mut quote, mut skip) = (None, false);
    for (i, c) in l.char_indices() {
        match (quote, c) {
            _ if std::mem::take(&mut skip) => {}
            (Some(_), '\\') => skip = true,
            (Some(q), _) if c == q => quote = None,
            (Some(_), _) => {}
            (_, '"' | '\'' | '`') => quote = Some(c),
            (_, '/') if l[i..].starts_with("//") => return l[..i].trim_end().len(),
            _ => {}
        }
    }
    l.trim_end().len()
}

fn ended(code: &str, end: usize, at: usize) -> bool {
    let (was, next) = (&code[..end], &code[at..]);
    let word = next.split(|c: char| !(c.is_alphanumeric() || "_$".contains(c))).next();
    let joins = ["else", "catch", "finally", "in", "instanceof"].iter().any(|w| word == Some(*w));
    let asks = was.ends_with(|c: char| ".,=+-*%<>&|^?:!~".contains(c)) && !was.ends_with("++") && !was.ends_with("--");
    !joins
        && match code[end..at].contains('\n') {
            true => !asks && !next.starts_with(|c: char| ".,([{`+-*/%<>=&|^?:".contains(c)),
            false => was.ends_with('}') && word != Some(""),
        }
}

fn statements(code: &str) -> Vec<Range<usize>> {
    let (mut all, mut depth, mut open): (Vec<Range<usize>>, i32, bool) = (vec![], 0, false);
    for (i, c) in code.char_indices().filter(|c| !c.1.is_whitespace()) {
        if depth == 0 && c == ';' {
            open = false;
            continue;
        }
        if !open || depth == 0 && all.last().is_some_and(|s| ended(code, s.end, i)) {
            all.push(i..i);
        }
        open = true;
        depth = (depth + "([{".contains(c) as i32 - ")]}".contains(c) as i32).max(0);
        all.last_mut().unwrap().end = i + c.len_utf8();
    }
    all
}

fn tail(code: &str) -> Option<Range<usize>> {
    let made = |s: &str| {
        defined(s).is_some()
            || ["function ", "function*", "async function", "class ", "settings("]
                .iter()
                .any(|k| s.starts_with(k))
    };
    statements(code).into_iter().rfind(|s| !made(&code[s.clone()]))
}

fn row(code: &str, at: usize) -> usize {
    code[..at].matches('\n').count()
}

pub fn last(lines: &[String]) -> Option<usize> {
    let code = blank(&lines.join("\n"));
    tail(&code).map(|s| row(&code, s.start))
}

fn clear(text: &str) -> bool {
    blank(&format!("{text}x")).ends_with('x')
}

pub fn seam(lines: &[String], from: usize) -> usize {
    let text = lines.join("\n") + "\n";
    let (all, low) = (statements(&blank(&text)), text.starts_with("#!") as usize);
    let free = |row: &usize| {
        let at = lines[..*row].iter().map(|l| l.len() + 1).sum();
        clear(&text[..at]) && !all.iter().any(|s| s.start < at && at < s.end)
    };
    (low..=from).rev().find(free).unwrap_or(low)
}

pub fn placed(lines: &mut Vec<String>, item: &str, groups: &[&str]) -> usize {
    let mut text = lines.join("\n");
    let code = blank(&text);
    let Some(own) = tail(&code) else {
        lines.push(item.into());
        return lines.len() - 1;
    };
    let body = &code[own.clone()];
    let group = groups.iter().find(|k| body.starts_with(**k));
    let chained = |end: &usize| {
        links(&body[end + 1..])
            .iter()
            .map(|l| l.trim())
            .any(|l| l.starts_with('.') && !l.starts_with(".at(") && !l.starts_with(".shift("))
    };
    let Some(end) = group.and_then(|k| close(body.as_bytes(), k.len() - 1)).filter(|e| !chained(e)) else {
        let rest = code[own.end..].split('\n').next().unwrap_or_default().trim_end();
        let cut = if rest.trim() == ";" { rest.len() } else { 0 };
        text.replace_range(own.end..own.end + cut, &format!(", {item})"));
        text.insert_str(own.start, "stack(");
        *lines = split(&text);
        return row(&code, own.end);
    };
    let end = own.start + end;
    let (row, from) = (row(&code, end), code[..end].rfind('\n').map_or(0, |i| i + 1));
    let open = |l: &str| l.trim_end().ends_with([',', '(']);
    if !code[from..end].trim().is_empty() || !clear(&text[..from]) {
        let item = if open(&code[..end]) { item.into() } else { format!(", {item}") };
        lines[row].insert_str(end - from, &item);
        return row;
    }
    let above = split(&code[..from]);
    if let Some(i) = above.iter().rposition(|l| !l.trim().is_empty()).filter(|i| !open(&above[*i])) {
        lines[i].insert(above[i].trim_end().len(), ',');
    }
    lines.insert(row, format!("{}{item},", " ".repeat(end - from + 2)));
    row
}

pub fn cents(t: f64) -> f64 {
    (t * 100.).round() / 100.
}

pub fn define(lines: &mut Vec<String>, name: &str, call: &str) {
    let text = lines.join("\n");
    let code = blank(&text);
    let media = |s: &Range<usize>| {
        let head = text[s.clone()].split('\n').next().and_then(defined);
        head.is_some_and(|l| ["video(", "sound(", "image("].iter().any(|k| l.contains(k)))
    };
    let after = statements(&code).into_iter().rfind(media).map_or(0, |s| row(&code, s.end) + 1);
    let def = seam(lines, after.min(last(lines).unwrap_or(lines.len())));
    lines.insert(def, format!("const {name} = {call}"));
}

pub fn added(lines: &mut Vec<String>, name: &str, call: &str, at: f64) -> usize {
    define(lines, name, call);
    let item = if at > 0. {
        format!("{name}.at({})", short(at))
    } else {
        name.to_string()
    };
    placed(lines, &item, &["stack(", "cat("])
}

impl Origami {
    pub fn record(&mut self) {
        if self.take.is_some() {
            return self.finish(true, false);
        }
        if self.locked() {
            return;
        }
        let dir = self.script.parent().unwrap().join("voice");
        if fs::symlink_metadata(&dir).is_ok_and(|m| m.is_symlink()) {
            return self.note = "cannot record: voice is a link to another folder".into();
        }
        let n = slot(&dir, &self.lines);
        let path = dir.join(format!("take-{n}.wav"));
        let _ = fs::create_dir_all(&dir);
        match Mic::new(&path, Some(self.prefs.mic.as_str()).filter(|m| !m.is_empty())) {
            Ok(mic) => {
                self.play();
                self.take = Some(Take {
                    n,
                    from: self.t,
                    start: None,
                    mic: Some(mic),
                });
            }
            Err(e) => {
                let _ = fs::remove_file(path);
                let _ = fs::remove_dir(dir);
                self.note = format!("cannot record: {e}");
            }
        }
    }

    pub fn sync(&mut self, t: f64) {
        if let Some(take) = self.take.as_mut().filter(|k| k.start.is_none() && t > k.from + 0.25)
            && let Some(mic) = &take.mic
        {
            take.start = Some((t - mic.secs() * self.rate).max(0.));
        }
    }

    pub fn heed(&mut self) {
        if self.take.as_ref().and_then(|k| k.mic.as_ref()).is_some_and(Mic::cut) {
            self.finish(true, true);
        }
    }

    pub fn finish(&mut self, keep: bool, cut: bool) {
        let Some(take) = self.take.take() else { return };
        self.player = None;
        let dir = self.script.parent().unwrap().join("voice");
        let silent = take.mic.as_ref().is_some_and(|m| m.peaks().iter().all(|p| *p == 0.));
        drop(take.mic);
        if silent || !keep {
            let _ = fs::remove_file(dir.join(format!("take-{}.wav", take.n)));
            let _ = fs::remove_dir(dir);
            return self.note = match (keep, cut) {
                (true, true) => format!("recording stopped: could not write to voice/take-{}.wav, nothing added", take.n),
                (true, false) => "heard only silence, nothing added: allow the microphone in System Settings, Privacy & Security".into(),
                (false, _) => "discarded the take".into(),
            };
        }
        if self.locked() {
            return self.note = format!(
                "voice/take-{0}.wav is recorded but not added: settle the conflict above the code, then add sound(\"voice/take-{0}.wav\")",
                take.n
            );
        }
        let mut row = 0;
        let (name, call) = (format!("voice_{}", take.n), format!("sound(\"voice/take-{}.wav\")", take.n));
        if !self.graft(|this| row = added(&mut this.lines, &name, &call, cents(take.start.unwrap_or(take.from)))) {
            return self.note = format!("voice/take-{}.wav is recorded but not added: add {call} in the code", take.n);
        }
        (self.sel, self.lent) = (Some(self.tl.clips.len() as u32), false);
        self.reveal(row);
        pulse::beat("voiceover recorded");
        self.note = match cut {
            true => format!(
                "recording stopped: could not write to voice/take-{0}.wav \u{b7} kept what was recorded as voice_{0} \u{b7} cmd+z removes it",
                take.n
            ),
            false => format!("added voice_{0} \u{b7} voice/take-{0}.wav \u{b7} cmd+z removes it", take.n),
        };
    }

    pub fn recorder(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let on = self.take.is_some();
        let dot = div().size(px(8.)).rounded(px(if on { 1. } else { 4. })).bg(rgb(RED));
        let ring = div()
            .size(px(18.))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .border_1()
            .border_color(rgb(if on { RED } else { DIM }))
            .when(on, |d| d.bg(rgba(RED << 8 | 0x40)))
            .child(dot);
        self.tool(ring, cx, |t, _, _| t.record())
    }

    pub fn mic(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let heard = self.take.as_ref().and_then(|t| t.mic.as_ref());
        let level = heard.and_then(|m| m.peaks().last().copied()).unwrap_or(0.);
        let ink = rgb(if self.take.is_some() { RED } else { DIM });
        let icon = div()
            .flex()
            .flex_col()
            .items_center()
            .child(div().w(px(5.)).h(px(8.)).rounded_full().bg(ink))
            .child(
                div()
                    .mt(px(-4.))
                    .w(px(9.))
                    .h(px(6.))
                    .rounded_b(px(5.))
                    .border_1()
                    .border_t_0()
                    .border_color(ink),
            )
            .child(div().w(px(1.)).h(px(2.)).bg(ink))
            .child(div().w(px(5.)).h(px(1.)).bg(ink));
        let bar = |i: usize| {
            let lit = level > [0.005, 0.06, 0.25][i];
            div().w(px(2.)).h(px(4. + 3. * i as f32)).bg(rgb(if lit { GREEN } else { BORDER }))
        };
        let meter = div().flex().items_end().gap(px(1.)).children((0..3).map(bar));
        let pick = |(i, name): (usize, &String)| {
            let (name, on) = (
                name.clone(),
                if self.prefs.mic.is_empty() {
                    i == 0
                } else {
                    self.prefs.mic == *name
                },
            );
            self.tool(name.clone(), cx, move |t, _, _| {
                t.prefs.mic.clone_from(&name);
                t.prefs.save();
            })
            .when(on, |d| d.text_color(rgb(TEXT)))
        };
        let mut items: Vec<Stateful<Div>> = self.mics.iter().enumerate().map(pick).collect();
        if items.is_empty() {
            items.push(div().id("none").px(px(8.)).text_color(rgb(DIM)).child("no microphone found"));
        }
        let open = |t: &mut Self| (t.mics, t.menu) = (inputs(), if t.shut == "mic" { "" } else { "mic" });
        self.tool(
            div().flex().items_center().gap(px(4.)).child(icon).child(meter),
            cx,
            move |t, _, _| open(t),
        )
        .children((self.menu == "mic").then(|| deferred(enter(Self::list(items).left_0(), "mic", ENTER, true))))
    }

    pub fn growing(&self) -> Option<Div> {
        let take = self.take.as_ref()?;
        let (d, heard) = (self.span(), take.mic.as_ref());
        let wide = match self.tl.clips.is_empty() {
            true => 1.,
            false => ((self.t - take.from).max(0.) / d) as f32,
        };
        let (peaks, secs) = (heard.map(Mic::peaks).unwrap_or_default(), heard.map_or(0., Mic::secs));
        let top = peaks.iter().fold(0.05, |m: f32, &p| m.max(p));
        let bars = peaks
            .chunks((peaks.len() / 160).max(1))
            .map(|c| c.iter().fold(0., |m: f32, &p| m.max(p)) / top)
            .collect();
        let label = div()
            .absolute()
            .top(px(3.))
            .left(px(4.))
            .px_1()
            .rounded(px(3.))
            .bg(rgba(BG << 8 | 0xd9))
            .text_size(px(11.))
            .whitespace_nowrap()
            .child(format!("voice  take {} \u{b7} {}:{:04.1}", take.n, (secs / 60.) as u32, secs % 60.));
        Some(
            div()
                .absolute()
                .top(px(3.))
                .bottom(px(3.))
                .left(relative(((take.from - self.pan) / d) as f32))
                .w(relative(wide))
                .min_w(px(2.))
                .rounded(px(3.))
                .border_1()
                .border_color(rgb(RED))
                .bg(rgba(RED << 8 | 0x40))
                .overflow_hidden()
                .child(wave(bars, RED))
                .child(label),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{Modifiers, MouseButton, point};

    fn after(src: &str, at: f64) -> String {
        let mut lines: Vec<String> = src.lines().map(String::from).collect();
        let row = added(&mut lines, "voice_1", "sound(\"voice/take-1.wav\")", cents(at));
        assert!(lines[row].contains("voice_1"), "{row} {lines:?}");
        lines.join("\n").replace("const voice_1 = sound(\"voice/take-1.wav\")", "DEF")
    }

    // a recorded voice take is added to the script as a named sound at the time recording started,
    // whatever shape the script has
    #[test]
    fn places() {
        assert_eq!(after("stack(shot, title)", 0.), "DEF\nstack(shot, title, voice_1)");
        assert_eq!(after("stack()", 1.), "DEF\nstack(voice_1.at(1))");
        assert_eq!(
            after("const body = cat(\n  a,\n)\n\nbody\n// end", 2.004),
            "DEF\nconst body = cat(\n  a,\n)\n\nstack(body, voice_1.at(2))\n// end"
        );
        assert_eq!(
            after("let m = video(\"m.mp4\")\n  .trim(0, 5)\n\ncat(m, m)\n  .volume(0.5);", 0.333),
            "let m = video(\"m.mp4\")\n  .trim(0, 5)\nDEF\n\nstack(cat(m, m)\n  .volume(0.5), voice_1.at(0.33))"
        );
        assert_eq!(
            after("cat(\n  a,\n  b,\n).mute() // quiet", 1.5),
            "DEF\nstack(cat(\n  a,\n  b,\n).mute(), voice_1.at(1.5)) // quiet"
        );
        assert_eq!(
            after("stack(\n  a,\n)\n  .fade(1)\n  .speed(2)", 1.),
            "DEF\nstack(stack(\n  a,\n)\n  .fade(1)\n  .speed(2), voice_1.at(1))"
        );
        assert_eq!(
            after("stack(\n  a,\n).shift(1)", 1.),
            "DEF\nstack(\n  a,\n  voice_1.at(1),\n).shift(1)"
        );
        assert_eq!(
            after("const v = video(\n\"v.mp4\"\n)\nstack(\n  v,\n)", 1.),
            "const v = video(\n\"v.mp4\"\n)\nDEF\nstack(\n  v,\n  voice_1.at(1),\n)"
        );
        assert_eq!(
            after("stack(\n  cat(a, b),\n  text(\"it's\")\n  // note\n)", 4.27),
            "DEF\nstack(\n  cat(a, b),\n  text(\"it's\"),\n  // note\n  voice_1.at(4.27),\n)"
        );
        assert_eq!(after("stack(a,\n  b)", 1.5), "DEF\nstack(a,\n  b, voice_1.at(1.5))");
        assert_eq!(
            after("video(\"a.mp4\").trim(0, 5);", 1.),
            "DEF\nstack(video(\"a.mp4\").trim(0, 5), voice_1.at(1))"
        );
        assert_eq!(after("", 1.), "DEF\nvoice_1.at(1)");
        for (src, want) in [
            (
                "stack(a)\n/* old\nstack(b)\n*/",
                "DEF\nstack(a, voice_1.at(1))\n/* old\nstack(b)\n*/",
            ),
            ("out\n/*\nold\n*/", "DEF\nstack(out, voice_1.at(1))\n/*\nold\n*/"),
            ("v.trim(1, 5) // the clip", "DEF\nstack(v.trim(1, 5), voice_1.at(1)) // the clip"),
            ("v.trim(1, 5); // the clip", "DEF\nstack(v.trim(1, 5), voice_1.at(1)) // the clip"),
            ("text('it\\'s // here')", "DEF\nstack(text('it\\'s // here'), voice_1.at(1))"),
            (
                "stack(\n  a.trim(0, 2), // first\n  b.trim(0, 2) // second\n) // end",
                "DEF\nstack(\n  a.trim(0, 2), // first\n  b.trim(0, 2), // second\n  voice_1.at(1),\n) // end",
            ),
            (
                "const out = stack(a)\nout // result",
                "DEF\nconst out = stack(a)\nstack(out, voice_1.at(1)) // result",
            ),
            (
                "stack(\n  v.trim(0, 2), // don't\n  cat(\n    v.trim(2, 4), /* won't ) */\n    v.trim(4, 5),\n  ),\n)",
                "DEF\nstack(\n  v.trim(0, 2), // don't\n  cat(\n    v.trim(2, 4), /* won't ) */\n    v.trim(4, 5),\n  ),\n  voice_1.at(1),\n)",
            ),
            (
                "stack(\n  a,\n  text(`two\nlines`),\n)",
                "DEF\nstack(\n  a,\n  text(`two\nlines`),\n  voice_1.at(1),\n)",
            ),
            (
                "const title = \"it's here\".replace(/'/g, \"\u{2019}\")\nstack(\n  text(title).for(4),\n)",
                "DEF\nconst title = \"it's here\".replace(/'/g, \"\u{2019}\")\nstack(\n  text(title).for(4),\n  voice_1.at(1),\n)",
            ),
            (
                "const n = 2\nconst t = `Go ${n > 1 ? `don't (` : \"now\"}`\nstack(text(t))",
                "DEF\nconst n = 2\nconst t = `Go ${n > 1 ? `don't (` : \"now\"}`\nstack(text(t), voice_1.at(1))",
            ),
            ("out /* note\n   more */", "DEF\nstack(out, voice_1.at(1)) /* note\n   more */"),
        ] {
            assert_eq!(after(src, 1.), want);
        }
        let mut lines = vec!["cat(a, b); // x".to_string()];
        placed(&mut lines, "c.at(2)", &["stack("]);
        assert_eq!(lines, ["stack(cat(a, b), c.at(2)) // x"]);
    }

    // a sound or title added to a script of any layout is one more clip and keeps the others: statements on one line or
    // several, with and without semicolons, indented, with comments in every place a comment can stand
    #[test]
    fn random_layouts_take_a_clip() {
        let dir = crate::tests::scratch("voice-random");
        crate::tests::film(&dir.join("v.mp4"), "color=red:s=64x36:r=30:d=2", &[]);
        let path = dir.join("edit.js");
        fs::write(&path, "stack()").unwrap();
        let mut seed = 11u64;
        let mut pick = |all: &[&'static str]| {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            all[(seed >> 33) as usize % all.len()]
        };
        for n in 0..100 {
            let mut src = pick(&[
                "",
                "// top\n",
                "/* top\n */ ",
                "settings({ size: [64, 36] })\n",
                "settings({ size: [64, 36] }); ",
            ])
            .to_string();
            for def in [
                pick(&[
                    "const v = video('v.mp4')",
                    "const v = video(\n  'v.mp4',\n)",
                    "const v = video('v.mp4')\n    .trim(0, 1)",
                ]),
                pick(&[
                    "const t = text('(a')\n  .for(1)",
                    "let t = color('#111')\n\n  .for(1)",
                    "function t2() { return 1 }\nvar t = text(`a\n)`)",
                ]),
            ] {
                src += pick(&["", "", "  ", "\t"]);
                src += def;
                src += pick(&["\n", "\n", "; ", ";\n", " // it's )\n", " /* a\n ( b */\n", "\n\n\n"]);
            }
            src += pick(&["", "", "    "]);
            src += pick(&[
                "stack(v, t)",
                "stack(\n  v,\n  t\n)",
                "stack(\n    v,\n    t, // last\n  )",
                "stack(\n  v,\n  t // last\n)",
                "stack(v, t, /* last */)",
                "stack(\n  v,\n  t,\n  /* old\n  a */)",
                "cat(v, t)",
                "cat(\n  v,\n  t,\n)\n  .speed(2)",
                "stack(v, t)\n  .fade(0.1)",
                "stack(\n  v, t)\n  .at(1)",
            ]);
            src += pick(&[
                "",
                "\n",
                ";",
                "; // end",
                " // end",
                "\n/* end\n */",
                "\nfunction late() {\n  return 1\n}",
                "; const end = 1",
                "\nconst end = [\n  1,\n]",
            ]);
            let count = |src: &str| origami_lang::peek(&path, src, origami_engine::footprint).map(|tl| tl.clips.len());
            assert_eq!(count(&src).ok(), Some(2), "{src}");
            for sound in [true, false] {
                let mut lines: Vec<String> = src.lines().map(String::from).collect();
                match sound {
                    true => added(&mut lines, "w", "video(\"v.mp4\")", 1.),
                    false => placed(&mut lines, "text(\"new\").at(1)", &["stack("]),
                };
                let now = lines.join("\n");
                match count(&now) {
                    Ok(clips) => assert_eq!(clips, 3, "{n}\n{src}\n--\n{now}"),
                    Err(e) => panic!("{n} {e}\n{src}\n--\n{now}"),
                }
            }
        }
    }

    // stopping a recording adds the take and saves, undo removes it,
    // and cancelling deletes the unused sound file without touching earlier takes
    #[gpui::test]
    fn takes(cx: &mut gpui::TestAppContext) {
        let dir = std::env::temp_dir().join("origami-voice-test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("voice")).unwrap();
        fs::write(dir.join("voice/take-1.wav"), "old").unwrap();
        let script = "const a = sound(\"a.mp3\")\n  .volume(0.5)\n\nstack(\n  color(\"#203040\").for(4),\n  a\n)";
        let lines: Vec<String> = script.lines().map(String::from).collect();
        let (view, cx) = crate::tests::shown(cx, false, |app, _| (app.script, app.lines) = (dir.join("edit.js"), lines.clone()));
        let start = |cx: &mut gpui::VisualTestContext| {
            view.update_in(cx, |o, window, cx| {
                let n = slot(&dir.join("voice"), &o.lines);
                fs::write(dir.join(format!("voice/take-{n}.wav")), "new").unwrap();
                o.take = Some(Take {
                    n,
                    from: 1.5,
                    start: None,
                    mic: None,
                });
                window.focus(&o.focus);
                cx.notify();
                let (w, h) = (f32::from(window.viewport_size().width), f32::from(window.viewport_size().height));
                point(px((w - o.side) / 2. + 48.), px(h - 28. - o.dock - 17.))
            })
        };
        let files = || {
            let mut names: Vec<_> = fs::read_dir(dir.join("voice")).unwrap().map(|e| e.unwrap().file_name()).collect();
            names.sort();
            names
        };
        let stop = start(cx);
        cx.run_until_parked();
        cx.simulate_mouse_move(stop, None, Modifiers::default());
        cx.simulate_mouse_down(stop, MouseButton::Left, Modifiers::default());
        cx.simulate_mouse_up(stop, MouseButton::Left, Modifiers::default());
        let (got, past, note, on) = view.update(cx, |o, _| (o.lines.join("\n"), o.past.len(), o.note.clone(), o.take.is_some()));
        let want = "const a = sound(\"a.mp3\")\n  .volume(0.5)\nconst voice_2 = sound(\"voice/take-2.wav\")\n\nstack(\n  color(\"#203040\").for(4),\n  a,\n  voice_2.at(1.5),\n)";
        assert_eq!((got.as_str(), past, on), (want, 1, false));
        assert_eq!(note, "added voice_2 \u{b7} voice/take-2.wav \u{b7} cmd+z removes it");
        assert_eq!(fs::read_to_string(dir.join("edit.js")).unwrap(), format!("{want}\n"));
        assert_eq!(fs::read_to_string(dir.join("voice/take-1.wav")).unwrap(), "old");
        cx.simulate_keystrokes("cmd-z");
        assert_eq!(view.update(cx, |o, _| o.lines.clone()), lines);
        start(cx);
        assert_eq!(files(), ["take-1.wav", "take-2.wav", "take-3.wav"]);
        cx.simulate_keystrokes("escape");
        assert_eq!(
            view.update(cx, |o, _| (o.lines.clone(), o.past.len(), o.take.is_some())),
            (lines.clone(), 0, false)
        );
        assert_eq!(files(), ["take-1.wav", "take-2.wav"]);
        fs::remove_dir_all(dir.join("voice")).unwrap();
        fs::create_dir(dir.join("voice")).unwrap();
        start(cx);
        cx.simulate_keystrokes("space");
        let got = view.update(cx, |o, _| o.lines.join("\n"));
        assert!(
            got.contains("const voice_1 = sound(\"voice/take-1.wav\")") && got.contains("  voice_1.at(1.5),"),
            "{got}"
        );
        cx.simulate_keystrokes("cmd-z");
        start(cx);
        cx.simulate_keystrokes("escape");
        assert_eq!(files(), ["take-1.wav"]);
        fs::remove_file(dir.join("voice/take-1.wav")).unwrap();
        start(cx);
        cx.simulate_keystrokes("escape");
        assert!(!dir.join("voice").exists());
        assert_eq!(view.update(cx, |o, _| o.lines.clone()), lines);
        fs::create_dir(dir.join("voice")).unwrap();
        start(cx);
        let (got, note) = view.update(cx, |o, _| {
            o.finish(true, true);
            (o.lines.join("\n"), o.note.clone())
        });
        assert!(
            got.contains("const voice_1 = sound(\"voice/take-1.wav\")") && got.contains("  voice_1.at(1.5),"),
            "{got}"
        );
        assert_eq!(
            note,
            "recording stopped: could not write to voice/take-1.wav \u{b7} kept what was recorded as voice_1 \u{b7} cmd+z removes it"
        );
        assert_eq!(files(), ["take-1.wav"]);
    }

    // a voiceover does not start while a conflict is open, and one finished while a conflict is open is kept on disk,
    // with a message that it is not in the script yet
    #[gpui::test]
    fn conflicts_keep_the_take(cx: &mut gpui::TestAppContext) {
        let (view, cx) = crate::tests::window(cx, "voice-rift", "color(\"#000\").for(1)");
        view.update(cx, |o, _| {
            (o.rifts, o.clash) = (vec![(0, 1, 0)], true);
            o.record();
            assert!(o.take.is_none() && o.note.starts_with("the file changed on disk"), "{}", o.note);
            o.take = Some(Take {
                n: 1,
                from: 0.,
                start: None,
                mic: None,
            });
            o.finish(true, false);
            assert_eq!((o.lines.len(), o.sel, o.take.is_some()), (1, None, false));
            assert!(o.note.starts_with("voice/take-1.wav is recorded but not added"), "{}", o.note);
        });
    }

    // a new project cannot be created while a voiceover is recording, so the take stays with the script it was made for
    #[gpui::test]
    fn recording_blocks_a_new_project(cx: &mut gpui::TestAppContext) {
        let dir = crate::tests::scratch("voice-new");
        let (view, cx) = crate::tests::shown(cx, true, |app, _| {
            app.script = dir.join("edit.js");
            app.prefs.folder = dir.to_string_lossy().into();
            app.take = Some(Take {
                n: 1,
                from: 0.,
                start: None,
                mic: None,
            });
            app.create();
        });
        cx.simulate_input("next");
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert!(!dir.join("next").exists());
        let kept = view.update(cx, |o, _| (o.script.clone(), o.take.take().is_some(), o.begin.is_some()));
        assert_eq!(kept, (dir.join("edit.js"), true, true));
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert!(dir.join("next/edit.js").exists());
    }

    // the keys that move the playhead or change the speed are off while a voiceover records, so the take stays in step
    #[gpui::test]
    fn recording_ignores_transport_keys(cx: &mut gpui::TestAppContext) {
        let (view, cx) = crate::tests::window(cx, "voice-keys", "stack(color(\"#203040\").for(4))");
        view.update_in(cx, |o, window, _| {
            window.focus(&o.focus);
            o.t = 2.;
            o.play();
            o.take = Some(Take {
                n: 1,
                from: 2.,
                start: None,
                mic: None,
            });
        });
        for key in ["home", "end", "up", "down", "j", "k", "l"] {
            cx.simulate_keystrokes(key);
            let now = view.update(cx, |o, _| (o.t, o.rate, o.player.is_some(), o.take.is_some()));
            assert_eq!(now, (2., 1., true, true), "{key}");
        }
    }

    // a voiceover recorded in a new project, which has no clips to play, goes on the timeline from the start
    #[gpui::test]
    fn records_into_an_empty_project(cx: &mut gpui::TestAppContext) {
        let dir = crate::tests::scratch("voice-empty");
        fs::create_dir(dir.join("voice")).unwrap();
        crate::tests::film(&dir.join("voice/take-1.wav"), "sine=d=2", &[]);
        fs::write(dir.join("edit.js"), crate::menu::STARTER).unwrap();
        let (view, cx) = crate::tests::shown(cx, true, |o, cx| o.open(dir.join("edit.js"), cx));
        crate::tests::settle(&view, cx);
        view.update(cx, |o, cx| {
            o.play();
            o.take = Some(Take {
                n: 1,
                from: o.t,
                start: None,
                mic: None,
            });
            cx.notify();
        });
        view.update_in(cx, |o, window, cx| o.tick(window, cx));
        cx.simulate_keystrokes("space");
        crate::tests::settle(&view, cx);
        view.update(cx, |o, _| {
            let want = "const voice_1 = sound(\"voice/take-1.wav\")\nstack(\n  voice_1,\n)";
            assert_eq!((o.lines.join("\n").as_str(), o.err.as_str(), o.tl.duration), (want, "", 2.));
        });
    }

    // a take file name that is already a link is skipped, so a failed recording never deletes the link
    #[test]
    fn skips_linked_takes() {
        let dir = crate::tests::scratch("voice-link");
        std::os::unix::fs::symlink(dir.join("gone.wav"), dir.join("take-1.wav")).unwrap();
        assert_eq!(slot(&dir, &[]), 2);
    }
}
