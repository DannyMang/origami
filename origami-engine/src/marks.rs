use crate::{
    Opts, footprint,
    notes::{self, Note, State, anchor, follow, lines},
    sized,
};
use anyhow::{Context, Result, anyhow, bail};
use origami_lang::{Timeline, load, save, sha};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{fs, io, path::Path};

#[derive(Serialize, Deserialize)]
pub struct Side {
    pub script: String,
    pub round: Option<u32>,
    pub fps: f64,
    pub duration: f64,
    pub size: (usize, usize),
    #[serde(default)]
    pub start: f64,
}

pub struct Taken {
    pub added: usize,
    pub known: usize,
    pub adrift: usize,
    pub round: Option<u32>,
    pub blind: bool,
}

impl Taken {
    pub fn told(&self, from: &str) -> String {
        let s = |n: usize| if n == 1 { "" } else { "s" };
        let round = self.round.map(|n| format!(" into round {n}")).unwrap_or_default();
        let known = (self.known > 0).then(|| format!("{} already here", self.known));
        let adrift = (self.adrift > 0).then(|| format!("{} unplaced: the clip is gone from the script", self.adrift));
        let blind = self
            .blind
            .then(|| "kept by time only: the script of that export is not kept".to_string());
        let more: Vec<String> = [known, adrift, blind].into_iter().flatten().collect();
        let head = format!("imported {} note{} from {from}{round}", self.added, s(self.added));
        [head].into_iter().chain(more).collect::<Vec<_>>().join(" \u{b7} ")
    }
}

fn beside(out: &Path) -> String {
    format!("{}.origami.json", out.display())
}

pub fn stamp(out: &str, text: &str, round: Option<u32>, tl: &Timeline, o: &Opts) -> io::Result<()> {
    let (a, b) = o.range.unwrap_or((0., tl.duration));
    let side = Side {
        script: sha(text.as_bytes()),
        round,
        fps: tl.fps as f64,
        duration: b.min(tl.duration) - a.max(0.),
        size: sized(tl, o).1,
        start: a.max(0.),
    };
    save(beside(out.as_ref()).as_ref(), serde_json::to_string_pretty(&side)?)
}

pub fn import(script: &Path, file: &Path, export: Option<&Path>, rate: Option<f64>, [kept, placed, cuts]: [&Path; 3]) -> Result<Taken> {
    let read = |p: &Path| load(p).with_context(|| format!("{} was not read", p.display()));
    let (now, marked, rounds) = (read(script)?, read(file)?, notes::rounds(cuts));
    let side = |out: &Path| load(beside(out).as_ref()).ok().and_then(|t| serde_json::from_str::<Side>(&t).ok());
    let side = match export {
        Some(out) => {
            Some(side(out).ok_or_else(|| anyhow!("{} has no .origami.json beside it: export it from Origami again", out.display()))?)
        }
        None => rounds.iter().rev().find_map(|r| side(r.out.as_ref())),
    };
    let tl = origami_lang::eval(script, false, footprint).unwrap_or_default();
    let round = side
        .as_ref()
        .and_then(|s| rounds.iter().find(|r| Some(r.n) == s.round || r.script == s.script));
    let fps = rate.or(side.as_ref().map(|s| s.fps)).unwrap_or(tl.fps as f64);
    let (long, start) = side.as_ref().map_or((tl.duration, 0.), |s| (s.duration, s.start));
    let marks = parse(&marked, if fps > 0. { fps } else { 30. }, long)?;
    let text = match (&side, round) {
        (Some(s), _) if s.script == sha(now.as_bytes()) => Some(now.clone()),
        (_, Some(r)) => Some(r.text.clone()),
        (None, None) => Some(now.clone()),
        _ => None,
    };
    let was = match &text {
        Some(t) if *t == now => Some(tl.clone()),
        Some(t) => origami_lang::peek(script, t, footprint).ok(),
        None => None,
    };
    let (rows, from) = (lines(&now), file.file_name().unwrap_or_default().to_string_lossy().to_string());
    let (mut all, based) = (notes::read(kept), load(placed).map_or_else(|_| rows.clone(), |t| lines(&t)));
    follow(&mut all, &based, &rows, &tl);
    let (mut new, mut known, mut id) = (vec![], 0, all.iter().map(|n| n.id).max().unwrap_or(0));
    for m in marks {
        let mut n = Note::new(id + 1, m.t + start, (0.5, 0.5), m.text);
        let at = Value::from(n.t);
        if all
            .iter()
            .any(|o| o.via == "import" && o.from.as_ref() == Some(&from) && o.text == n.text && o.rest.get("at") == Some(&at))
        {
            known += 1;
            continue;
        }
        (n.by, n.via, n.from, n.round) = (m.by, "import".into(), Some(from.clone()), round.map(|r| r.n));
        n.rest.insert("at".into(), at);
        if let Some(was) = &was {
            anchor(&mut n, was, true);
        }
        id += 1;
        new.push(n);
    }
    let adrift = match text.filter(|t| *t != now && was.is_some()) {
        Some(t) => follow(&mut new, &lines(&t), &rows, &tl).len(),
        None => 0,
    };
    let taken = Taken {
        added: new.len(),
        known,
        adrift,
        round: round.map(|r| r.n),
        blind: was.is_none(),
    };
    all.extend(new);
    all.sort_by(|a, b| a.t.total_cmp(&b.t));
    notes::write(kept, &all)?;
    placed.parent().map(fs::create_dir_all).transpose()?;
    save(placed, rows.join("\n"))?;
    Ok(taken)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Mark {
    pub t: f64,
    pub text: String,
    pub by: String,
}

fn clock(s: &str, fps: f64, drop: bool) -> Result<f64> {
    let s = s.trim();
    if let Ok(secs) = s.parse::<f64>() {
        return Ok(secs);
    }
    let odd = || anyhow!("{s} is not a time: write 00:00:12:05, 0:12.5 or seconds");
    let parts: Vec<&str> = s.split([':', ';']).collect();
    let whole = |p: &str| p.trim().parse::<u32>().map(f64::from).map_err(|_| odd());
    let t = match parts[..] {
        [h, m, sec, f] => {
            let (h, m, sec, f, base) = (whole(h)?, whole(m)?, whole(sec)?, whole(f)?, fps.round());
            if f >= base {
                bail!("{s} counts {f} frames in a second but the video has {base}: pass --fps with the rate the timecode was written at");
            }
            let (mins, skip) = (h * 60. + m, if drop || s.contains(';') { (base / 15.).round() } else { 0. });
            ((mins * 60. + sec) * base + f - skip * (mins - (mins / 10.).floor())) / base
        }
        [h, m, sec] => (whole(h)? * 60. + whole(m)?) * 60. + sec.trim().parse::<f64>().map_err(|_| odd())?,
        [m, sec] => whole(m)? * 60. + sec.trim().parse::<f64>().map_err(|_| odd())?,
        _ => return Err(odd()),
    };
    Ok(t)
}

fn cells(text: &str, by: char) -> Vec<Vec<String>> {
    let (mut rows, mut row, mut cell, mut quoted) = (vec![], vec![], String::new(), false);
    let mut all = text.chars().peekable();
    while let Some(c) = all.next() {
        match c {
            '"' if quoted && all.peek() == Some(&'"') => cell.extend(all.next()),
            '"' => quoted = !quoted,
            c if c == by && !quoted => row.push(std::mem::take(&mut cell)),
            '\n' | '\r' if !quoted => {
                row.push(std::mem::take(&mut cell));
                if row.iter().any(|c: &String| !c.trim().is_empty()) {
                    rows.push(std::mem::take(&mut row));
                }
                row.clear();
            }
            c => cell.push(c),
        }
    }
    row.push(cell);
    if row.iter().any(|c| !c.trim().is_empty()) {
        rows.push(row);
    }
    rows
}

fn csv(text: &str, fps: f64) -> Result<Vec<Mark>> {
    let head = text.lines().next().unwrap_or_default();
    let by = [',', ';', '\t'].into_iter().max_by_key(|c| head.matches(*c).count()).unwrap_or(',');
    let mut rows = cells(text, by).into_iter();
    let names: Vec<String> = rows.next().unwrap_or_default().iter().map(|n| n.trim().to_lowercase()).collect();
    let named = |want: &[&str]| want.iter().find_map(|w| names.iter().position(|n| n == w));
    let holds = |part: &str| names.iter().position(|n| n.contains(part));
    let words = named(&["comment", "text", "note", "notes", "description", "message"]).or_else(|| holds("comment"));
    let code = named(&["timecode", "timecode in", "time", "timestamp", "start", "seconds"]).or_else(|| holds("timecode"));
    let frame = named(&["frame", "frame number", "frame in"]);
    let who = named(&["commenter", "author", "name", "user", "reviewer", "by"]).or_else(|| holds("commenter"));
    let (Some(words), true) = (words, code.is_some() || frame.is_some()) else {
        bail!(
            "this CSV needs a column named comment (or text, note) and one named timecode (or time, frame): it has {}",
            names.join(", ")
        );
    };
    let get = |row: &[String], i: Option<usize>| i.and_then(|i| row.get(i)).map(|c| c.trim().to_string()).filter(|c| !c.is_empty());
    rows.map(|row| {
        let t = match (get(&row, code), get(&row, frame)) {
            (Some(code), _) => clock(code.split(" - ").next().unwrap_or_default(), fps, false)?,
            (None, Some(n)) => clock(&n, fps, false)? / fps,
            (None, None) => 0.,
        };
        Ok(Mark {
            t,
            text: get(&row, Some(words)).unwrap_or_default(),
            by: get(&row, who).unwrap_or_default(),
        })
    })
    .collect()
}

fn edl(text: &str, fps: f64) -> Result<Vec<Mark>> {
    let (mut out, mut drop, mut at): (Vec<Mark>, bool, Option<f64>) = (vec![], false, None);
    for line in text.lines() {
        let words: Vec<&str> = line.split_whitespace().collect();
        let timed = |w: &&str| w.matches([':', ';']).count() == 3;
        if let Some(mode) = line.trim().strip_prefix("FCM:") {
            drop = !mode.contains("NON");
        } else if words.len() >= 6 && words[words.len() - 4..].iter().all(timed) {
            at = Some(clock(words[words.len() - 2], fps, drop)?);
        } else if let (Some(t), Some((note, rest))) = (at, line.split_once("|C:")) {
            let name = rest
                .split_once("|M:")
                .map_or("", |m| m.1.split('|').next().unwrap_or_default().trim());
            let text = if note.trim().is_empty() { name } else { note.trim() };
            out.push(Mark {
                t,
                text: text.into(),
                by: String::new(),
            });
            at = None;
        }
    }
    Ok(out)
}

fn plain(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out += &rest[..i];
        let end = rest[i..].find(';').filter(|e| *e < 10).map_or(i, |e| i + e);
        let coded = |n: &str, radix| u32::from_str_radix(n, radix).ok().and_then(char::from_u32);
        let c = match &rest[i + 1..end.max(i + 1)] {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            n if n.starts_with("#x") => coded(&n[2..], 16),
            n if n.starts_with('#') => coded(&n[1..], 10),
            _ => None,
        };
        match c {
            Some(c) => out.push(c),
            None => out += &rest[i..=end],
        }
        rest = &rest[end + 1..];
    }
    out + rest
}

fn attr(tag: &str, name: &str) -> Option<String> {
    let mut rest = tag;
    while let Some(i) = rest.find(name) {
        let (before, after) = (rest[..i].chars().next_back(), rest[i + name.len()..].trim_start());
        if before.is_some_and(char::is_whitespace)
            && let Some(v) = after.strip_prefix('=').map(str::trim_start)
            && let Some(q) = v.chars().next().filter(|q| ['"', '\''].contains(q))
        {
            return v[1..].split(q).next().map(plain);
        }
        rest = &rest[i + name.len()..];
    }
    None
}

fn secs(v: Option<String>) -> f64 {
    let v = v.unwrap_or_default();
    let mut parts = v.trim().trim_end_matches('s').split('/').map(|p| p.parse::<f64>().unwrap_or(0.));
    match (parts.next(), parts.next()) {
        (Some(a), Some(b)) if b != 0. => a / b,
        (Some(a), _) => a,
        _ => 0.,
    }
}

fn fcpxml(text: &str) -> Result<Vec<Mark>> {
    if !text.contains("<fcpxml") {
        bail!("this XML is not FCPXML: export the markers as FCPXML, EDL or CSV");
    }
    let (mut out, mut open): (Vec<Mark>, Vec<f64>) = (vec![], vec![0.]);
    for tag in text.split('<').skip(1).filter_map(|t| t.split_once('>').map(|t| t.0)) {
        let name = tag.split(|c: char| c.is_whitespace() || c == '/').next().unwrap_or_default();
        let base = open.last().copied().unwrap_or(0.);
        if tag.starts_with(['?', '!']) {
            continue;
        } else if tag.starts_with('/') {
            open.pop();
        } else if name == "marker" || name == "chapter-marker" {
            let note = attr(tag, "note").filter(|n| !n.trim().is_empty());
            out.push(Mark {
                t: secs(attr(tag, "start")) + base,
                text: note.or(attr(tag, "value")).unwrap_or_default(),
                by: String::new(),
            });
        }
        if !tag.starts_with('/') && !tag.ends_with('/') {
            open.push(match name {
                "sequence" => -secs(attr(tag, "tcStart")),
                _ if attr(tag, "offset").is_some() => base + secs(attr(tag, "offset")) - secs(attr(tag, "start")),
                _ => base,
            });
        }
    }
    out.sort_by(|a, b| a.t.total_cmp(&b.t));
    Ok(out)
}

pub fn parse(text: &str, fps: f64, duration: f64) -> Result<Vec<Mark>> {
    let text = text.trim_start_matches('\u{feff}');
    let listed = |l: &str| l.starts_with("TITLE:") || l.starts_with("FCM:");
    let mut marks = match text.trim_start() {
        t if t.starts_with('<') => fcpxml(t)?,
        t if t.lines().take(5).any(listed) => edl(t, fps)?,
        t => csv(t, fps)?,
    };
    if marks.iter().any(|m| !m.t.is_finite()) {
        bail!("a time in this file is not a number");
    }
    let hour = marks.iter().all(|m| m.t >= 3600.) && marks.iter().any(|m| m.t > duration);
    for m in marks.iter_mut() {
        m.t = (m.t - if hour { 3600. } else { 0. }).max(0.);
    }
    Ok(marks)
}

fn code(t: f64, fps: u32) -> String {
    let (fps, n) = (fps.max(1) as u64, (t.max(0.) * fps.max(1) as f64).round() as u64);
    let s = n / fps;
    format!("{:02}:{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60, n % fps)
}

pub fn write(notes: &[Note], tl: &Timeline, format: &str) -> Result<String> {
    let (fps, one) = (tl.fps.max(1), |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" "));
    let quote = |s: &str| format!("\"{}\"", s.replace('"', "\"\""));
    let safe = |s: &str| {
        s.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
    };
    let frames = |t: f64| (t.max(0.) * fps as f64).round() as u64;
    Ok(match format {
        "csv" => {
            let row = |n: &Note| {
                let (round, line) = (n.round.map(|r| r.to_string()), n.home.map(|h| h.to_string()));
                let clip = n.label.clone().unwrap_or_default();
                let tail = [
                    n.state.name().into(),
                    round.unwrap_or_default(),
                    line.unwrap_or_default(),
                    quote(&clip),
                ]
                .join(",");
                format!("{},{},{},{},{},{tail}\n", n.id, n.t, code(n.t, fps), quote(&n.text), quote(&n.by))
            };
            let rows: String = notes.iter().map(row).collect();
            format!("id,time,timecode,comment,author,state,round,line,clip\n{rows}")
        }
        "edl" => {
            let row = |(i, n): (usize, &Note)| {
                let (a, z) = (code(n.t, fps), code(n.t + 1. / fps as f64, fps));
                let color = match n.state {
                    State::Open => "Blue",
                    State::Changed => "Yellow",
                    State::Verified => "Green",
                };
                let name = if n.by.is_empty() {
                    format!("note {}", n.id)
                } else {
                    one(&n.by).replace('|', "/")
                };
                let words = one(&n.text).replace('|', "/");
                format!(
                    "{:03}  001      V     C        {a} {z} {a} {z}  \n{words} |C:ResolveColor{color} |M:{name} |D:1\n\n",
                    i + 1
                )
            };
            let rows: String = notes.iter().enumerate().map(row).collect();
            format!("TITLE: notes\nFCM: NON-DROP FRAME\n\n{rows}")
        }
        "fcpxml" => {
            let mark = |n: &Note| {
                format!(
                    "            <marker start=\"{}/{fps}s\" duration=\"1/{fps}s\" value=\"{}\"/>\n",
                    frames(n.t),
                    safe(&one(&n.text))
                )
            };
            let (marks, long): (String, u64) = (notes.iter().map(mark).collect(), frames(tl.duration).max(1));
            format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE fcpxml>\n<fcpxml version=\"1.9\">\n  <resources>\n    <format id=\"r1\" frameDuration=\"1/{fps}s\" width=\"{}\" height=\"{}\"/>\n  </resources>\n  <library>\n    <event name=\"notes\">\n      <project name=\"notes\">\n        <sequence format=\"r1\" duration=\"{long}/{fps}s\" tcStart=\"0s\" tcFormat=\"NDF\">\n          <spine>\n          <gap name=\"notes\" offset=\"0s\" start=\"0s\" duration=\"{long}/{fps}s\">\n{marks}          </gap>\n          </spine>\n        </sequence>\n      </project>\n    </event>\n  </library>\n</fcpxml>\n",
                tl.size.0, tl.size.1
            )
        }
        other => bail!("{other} is not a format: use csv, edl or fcpxml"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{scratch, script};

    // timecodes read as seconds of the video: frames, drop-frame, clock times, and a frame count the video cannot have is refused
    #[test]
    fn timecodes_become_seconds() {
        let at = |s, fps, drop| clock(s, fps, drop).unwrap();
        assert_eq!(
            [
                at("00:00:02:15", 30., false),
                at("0:02.5", 30., false),
                at("1:00:02.5", 30., false),
                at(" 2.5 ", 30., false)
            ],
            [2.5, 2.5, 3602.5, 2.5]
        );
        assert_eq!(
            [
                at("00:01:00;02", 30., false),
                at("00:10:00:00", 30., true),
                at("00:01:00:04", 60., true)
            ],
            [60., 599.4, 60.]
        );
        assert!(clock("00:00:01:28", 24., false).unwrap_err().to_string().contains("--fps"));
        assert!(clock("soon", 24., false).is_err() && clock("1:2:3:4:5", 24., false).is_err());
    }

    // comment files from review tools are read by column name or marker line, with quotes, an hour start and nested clips handled
    #[test]
    fn marker_files_are_read() {
        let seen = |text: &str| {
            let marks = parse(text, 30., 4.).unwrap();
            marks.into_iter().map(|m| (m.t, m.text, m.by)).collect::<Vec<_>>()
        };
        let own = |t: f64, text: &str, by: &str| (t, text.to_string(), by.to_string());
        let frameio = "\u{feff}Asset Name,Comment,Commenter,Timecode,Frame,Created At\r\nv1.mp4,\"more blue, please\",Ada,01:00:02:15,75,2026-12-01\r\nv1.mp4,\"line one\nline two \"\"quoted\"\"\",Grace,01:00:00:00 - 01:00:01:00,0,2026-12-01\r\n";
        assert_eq!(
            seen(frameio),
            [
                own(2.5, "more blue, please", "Ada"),
                own(0., "line one\nline two \"quoted\"", "Grace")
            ]
        );
        assert_eq!(
            seen("time;text;author\n0:01.5;cut here;Bo\n\n3;end;\n"),
            [own(1.5, "cut here", "Bo"), own(3., "end", "")]
        );
        assert_eq!(seen("Frame\tNote\n45\tlate\n"), [own(1.5, "late", "")]);
        assert!(parse("a,b\n1,2\n", 30., 4.).unwrap_err().to_string().contains("it has a, b"));
        let edl = "TITLE: Timeline 1\nFCM: NON-DROP FRAME\n\n001  001      V     C        01:00:02:15 01:00:02:16 01:00:02:15 01:00:02:16  \ntighten this |C:ResolveColorBlue |M:Marker 1 |D:1\n\n002  001      V     C        01:00:03:00 01:00:03:01 01:00:03:00 01:00:03:01  \n |C:ResolveColorRed |M:only a name |D:1\n";
        assert_eq!(seen(edl), [own(2.5, "tighten this", ""), own(3., "only a name", "")]);
        let xml = "<?xml version=\"1.0\"?>\n<!DOCTYPE fcpxml>\n<fcpxml version=\"1.9\"><resources><format id=\"r1\" frameDuration=\"1/30s\"/></resources>\n<library><event><project><sequence format=\"r1\" tcStart=\"3600s\"><spine>\n<asset-clip name=\"v1\" offset=\"3600s\" start=\"10s\" duration=\"4s\">\n<marker start=\"12500/1000s\" duration=\"1/30s\" value=\"Marker 2\" note=\"fix &amp; trim &#34;it&#34;\"/>\n<clip offset=\"11s\" start='5s'><chapter-marker start=\"5500/1000s\" value=\"chapter\"/></clip>\n</asset-clip>\n</spine></sequence></project></event></library></fcpxml>";
        assert_eq!(seen(xml), [own(1.5, "chapter", ""), own(2.5, "fix & trim \"it\"", "")]);
        assert!(parse("<xmeml/>", 30., 4.).is_err() && parse("time,text\ninf,x\n", 30., 4.).is_err());
        assert_eq!(seen("time,text\n-2,early\n"), [own(0., "early", "")]);
    }

    // notes written out as csv, edl and fcpxml read back at the same frames with the same words
    #[test]
    fn notes_round_trip() {
        let tl = script(&scratch("marks-out"), "color(\"#203040\").for(4)");
        let mut notes = vec![
            Note::new(1, 0., (0.5, 0.5), "start".into()),
            Note::new(2, 2.5, (0.5, 0.5), "more \"blue\", <now> & then".into()),
        ];
        (notes[1].by, notes[1].state, notes[1].round) = ("Ada".into(), State::Changed, Some(2));
        for format in ["csv", "edl", "fcpxml"] {
            let text = write(&notes, &tl, format).unwrap();
            let back = parse(&text, 30., 4.).unwrap();
            let same: Vec<_> = back.iter().map(|m| (m.t, m.text.as_str())).collect();
            assert_eq!(same, [(0., "start"), (2.5, "more \"blue\", <now> & then")], "{format}");
            assert_eq!(back[1].by, if format == "csv" { "Ada" } else { "" });
        }
        assert!(write(&notes, &tl, "csv").unwrap().contains("2,2.5,00:00:02:15,"));
        assert!(write(&notes, &tl, "edl").unwrap().contains("|C:ResolveColorYellow |M:Ada |D:1"));
        assert!(write(&notes, &tl, "pdf").unwrap_err().to_string().contains("csv, edl or fcpxml"));
    }

    // notes on an earlier export land on the shots they were about and follow them into the script as it is now, once
    #[test]
    fn imports_follow_the_round() {
        let dir = scratch("marks-import");
        let v1 = "const a = color(\"#200000\").for(2)\nconst b = color(\"#000020\").for(2)\nstack(cat(a, b), text(\"hi\").at(1).for(2))";
        let (tl, files) = (script(&dir, v1), ["comments", "placed", "rounds"].map(|f| dir.join(f)));
        let at = [files[0].as_path(), files[1].as_path(), files[2].as_path()];
        let (out, mut rounds) = (dir.join("v1.mp4").to_string_lossy().to_string(), vec![]);
        notes::cut(&mut rounds, &mut [], v1, &tl, "v1.mp4", &out, 1);
        fs::write(at[2], serde_json::to_string(&rounds).unwrap()).unwrap();
        stamp(&out, v1, Some(1), &tl, &Opts::default()).unwrap();
        let side: Side = serde_json::from_str(&fs::read_to_string(format!("{out}.origami.json")).unwrap()).unwrap();
        assert_eq!(
            (side.script.len(), side.round, side.fps, side.duration, side.size, side.start),
            (64, Some(1), 30., 4., (1920, 1080), 0.)
        );
        script(
            &dir,
            &format!("// later\n{}", v1.replace("\").for(2)\nconst b", "\").for(3)\nconst b")),
        );
        let csv = dir.join("frameio.csv");
        fs::write(
            &csv,
            "Comment,Commenter,Timecode\nbigger,Ada,01:00:02:15\nwhole thing,Bo,01:00:00:10\n",
        )
        .unwrap();
        let took = import(&dir.join("edit.js"), &csv, None, None, at).unwrap();
        assert_eq!(
            (took.added, took.known, took.adrift, took.round, took.blind),
            (2, 0, 0, Some(1), false)
        );
        let kept = notes::read(at[0]);
        let seen: Vec<_> = kept
            .iter()
            .map(|n| (n.t, n.home, n.text.as_str(), n.by.as_str(), n.round, n.via.as_str()))
            .collect();
        assert_eq!(
            seen,
            [
                (0.333, Some(2), "whole thing", "Bo", Some(1), "import"),
                (3.5, Some(3), "bigger", "Ada", Some(1), "import")
            ]
        );
        assert_eq!((kept[0].from.as_deref(), kept[0].id, kept[1].id), (Some("frameio.csv"), 2, 1));
        let again = import(&dir.join("edit.js"), &csv, None, None, at).unwrap();
        assert_eq!((again.added, again.known, notes::read(at[0]).len()), (0, 2, 2));
        let lost = dir.join("lost.mp4");
        let bare = import(&dir.join("edit.js"), &csv, Some(&lost), None, at).err().unwrap();
        assert!(bare.to_string().contains(".origami.json"));
        stamp(&lost.to_string_lossy(), "color(\"#fff\").for(9)", None, &tl, &Opts::default()).unwrap();
        fs::write(&csv, "Comment,Timecode\nfrom nowhere,00:00:01:00\n").unwrap();
        let blind = import(&dir.join("edit.js"), &csv, Some(&lost), None, at).unwrap();
        let kept = notes::read(at[0]);
        assert_eq!(
            (blind.added, blind.blind, kept.len(), kept[1].home, kept[1].t),
            (1, true, 3, None, 1.)
        );
    }
}
