use crate::{between, corners, diff, footprint, place, place::nth, seat};
use anyhow::Result;
use origami_lang::{Clip, Kind, Timeline, load, save, sha};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::{
    env, fs, io,
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
};

type Quad = ((f64, f64), (f64, f64), f64);

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    #[default]
    Open,
    Changed,
    Verified,
}

fn app() -> String {
    "app".into()
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Note {
    pub id: u32,
    pub t: f64,
    pub x: f64,
    pub y: f64,
    pub text: String,
    #[serde(default)]
    done: bool,
    #[serde(default)]
    pub state: State,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub by: String,
    #[serde(default)]
    pub round: Option<u32>,
    #[serde(default)]
    pub home: Option<u32>,
    #[serde(default)]
    pub col: Option<u32>,
    #[serde(default)]
    pub kind: Option<Kind>,
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub within: Option<f64>,
    #[serde(default = "app")]
    pub via: String,
    #[serde(default)]
    pub from: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answer: Option<String>,
    #[serde(flatten)]
    pub rest: Map<String, Value>,
}

impl Note {
    pub fn new(id: u32, t: f64, (x, y): (f64, f64), text: String) -> Self {
        Note {
            id,
            t: milli(t),
            x: milli(x),
            y: milli(y),
            text,
            done: false,
            state: State::Open,
            by: String::new(),
            round: None,
            home: None,
            col: None,
            kind: None,
            label: None,
            within: None,
            via: app(),
            from: None,
            answer: None,
            rest: Map::new(),
        }
    }
}

fn milli(v: f64) -> f64 {
    (v * 1e3).round() / 1e3
}

pub fn kept(script: &Path, what: &str) -> PathBuf {
    let key = script
        .as_os_str()
        .as_bytes()
        .iter()
        .fold(0xcbf29ce484222325, |h: u64, b| (h ^ *b as u64).wrapping_mul(0x100000001b3));
    let usual = || crate::memo::home().join("Library/Application Support/Origami");
    let all = env::var_os("ORIGAMI_HOME").map_or_else(usual, PathBuf::from);
    all.join(what).join(format!("{key:016x}"))
}

pub fn read(file: &Path) -> Vec<Note> {
    let Ok(text) = load(file) else { return vec![] };
    let Ok(all) = serde_json::from_str::<Vec<Note>>(&text) else {
        let _ = fs::rename(file, file.with_extension("unread"));
        return vec![];
    };
    let state = |n: &Note| {
        if n.done && n.state == State::Open {
            State::Verified
        } else {
            n.state
        }
    };
    all.into_iter().map(|n| Note { state: state(&n), ..n }).collect()
}

pub fn write(file: &Path, notes: &[Note]) -> io::Result<()> {
    let done = |n: &Note| Note {
        done: n.state == State::Verified,
        ..n.clone()
    };
    let all: Vec<Note> = notes.iter().map(done).collect();
    file.parent().map(fs::create_dir_all).transpose()?;
    save(file, serde_json::to_string(&all)?)
}

pub fn lines(text: &str) -> Vec<String> {
    text.lines().map(String::from).collect()
}

pub fn inside(((cx, cy), (w, h), deg): Quad, (x, y): (f64, f64)) -> bool {
    let ((sin, cos), (dx, dy)) = (deg.to_radians().sin_cos(), (x - cx, y - cy));
    (dx * cos + dy * sin).abs() <= w / 2. && (dy * cos - dx * sin).abs() <= h / 2.
}

pub fn within(q: [(f64, f64); 4], (x, y): (f64, f64)) -> bool {
    let side = |i: usize| {
        let (a, b) = (q[i], q[(i + 1) % 4]);
        (b.0 - a.0) * (y - a.1) - (b.1 - a.1) * (x - a.0) >= 0.
    };
    (1..4).all(|i| side(i) == side(0))
}

pub fn under(tl: &Timeline, t: f64, (x, y): (f64, f64)) -> Vec<&Clip> {
    let size = (tl.size.0 as f64, tl.size.1 as f64);
    let at = (x * size.0, y * size.1);
    let flat = |c: &Clip| {
        let i = nth(c, t, tl.fps as f64) as usize;
        let ((tw, th, ..), q) = (place(c, size, 1.), c.scale.at(i) / c.scale.max());
        inside((seat(c, size, (tw, th), i as f64), (tw * q, th * q), c.rotate.at(i)), at)
    };
    let hit = |c: &&Clip| {
        c.video
            && c.start <= t
            && t < c.end
            && match c.depth {
                Some(_) => corners(tl, c, t, size, 1., None).is_some_and(|q| within(q, at)),
                None => flat(c),
            }
    };
    tl.clips.iter().rev().filter(hit).collect()
}

pub fn anchor(n: &mut Note, tl: &Timeline, base: bool) {
    let mut made = under(tl, n.t, (n.x, n.y)).into_iter().filter(|c| c.home > 0);
    let Some(c) = (if base { made.last() } else { made.next() }) else {
        return;
    };
    (n.home, n.col, n.kind, n.label) = (Some(c.home), Some(c.col), Some(c.kind), Some(c.label.clone()));
    let c = between(c);
    let since = if c.reverse { c.end - n.t } else { n.t - c.start };
    n.within = Some(milli(c.src_in + since * c.speed));
}

pub fn find<'a>(n: &Note, tl: &'a Timeline) -> Option<(&'a Clip, f64)> {
    let (home, col, within) = (n.home?, n.col?, n.within?);
    let made = tl
        .clips
        .iter()
        .filter(|c| c.home == home && c.col == col && Some(c.kind) == n.kind && c.speed != 0.);
    let last = 1. / tl.fps.max(1) as f64;
    let seat = |c: &'a Clip| {
        let own = between(c);
        let since = (within - own.src_in) / c.speed;
        let raw = if c.reverse { own.end - since } else { own.start + since };
        let t = raw.clamp(c.start, (c.end - last).max(c.start));
        (c, t, (t - raw).abs(), (t - n.t).abs())
    };
    made.map(seat)
        .min_by(|a, b| a.2.total_cmp(&b.2).then(a.3.total_cmp(&b.3)))
        .map(|s| (s.0, s.1))
}

fn name(line: &str) -> Option<&str> {
    let mut words = line.split_once('=')?.0.split_whitespace();
    match (words.next(), words.next()) {
        (Some("const" | "let" | "var"), name) => name,
        _ => None,
    }
}

fn carry(old: &[String], new: &[String]) -> Vec<Option<u32>> {
    let (rows, mut to, mut i) = (diff(old, new), vec![None; old.len()], 0);
    while i < rows.len() {
        let end = rows[i..]
            .iter()
            .position(|r| r.0.is_some() && r.1.is_some())
            .map_or(rows.len(), |n| i + n);
        let dels: Vec<usize> = rows[i..end].iter().filter_map(|r| r.0).collect();
        let adds: Vec<usize> = rows[i..end].iter().filter_map(|r| r.1).collect();
        for (k, a) in dels.iter().enumerate() {
            let twin = || {
                adds.iter()
                    .copied()
                    .find(|b| name(&old[*a]).is_some() && name(&old[*a]) == name(&new[*b]))
            };
            let b = if dels.len() == adds.len() { Some(adds[k]) } else { twin() };
            to[*a] = b.map(|b| b as u32 + 1);
        }
        if let Some((Some(a), Some(b))) = rows.get(end) {
            to[*a] = Some(*b as u32 + 1);
        }
        i = end + 1;
    }
    to
}

fn slid(old: &str, new: &str, col: u32) -> Option<u32> {
    let (o, n): (Vec<char>, Vec<char>) = (old.chars().collect(), new.chars().collect());
    let kept = |r: &(Option<usize>, Option<usize>)| r.1.filter(|_| r.0 == (col as usize).checked_sub(1));
    diff(&o, &n).iter().find_map(kept).map(|j| j as u32 + 1)
}

pub fn follow(notes: &mut [Note], old: &[String], new: &[String], tl: &Timeline) -> Vec<u32> {
    if old != new {
        let to = carry(old, new);
        for n in notes.iter_mut() {
            let was = n.home.and_then(|h| (h as usize).checked_sub(1));
            n.home = was.and_then(|h| *to.get(h)?);
            if let (Some(h), Some(l)) = (was, n.home) {
                n.col = n.col.and_then(|c| slid(&old[h], &new[l as usize - 1], c));
            }
        }
    }
    let lost = |n: &mut Note| match find(n, tl) {
        Some((c, t)) => {
            (n.t, n.col) = (milli(t), Some(c.col));
            None
        }
        None => Some(n.id),
    };
    notes.iter_mut().filter(|n| n.label.is_some()).filter_map(lost).collect()
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Round {
    pub n: u32,
    pub name: String,
    pub at: u64,
    pub script: String,
    pub text: String,
    #[serde(default)]
    pub out: String,
}

pub fn rounds(file: &Path) -> Vec<Round> {
    load(file).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

fn touched(old: &[String], new: &[String], (from, to): (u32, u32)) -> Vec<u32> {
    let (mut out, mut next) = (vec![], 1);
    for (a, b) in diff(old, new) {
        let at = b.map_or(next, |b| b as u32 + 1);
        if a.is_none() && (from..=to).contains(&at) || b.is_none() && from < at && at <= to {
            out.push(at);
        }
        next = b.map_or(next, |b| b as u32 + 2);
    }
    out.dedup();
    out
}

pub fn changed(n: &Note, old: &str, now: &[String], tl: &Timeline) -> Vec<u32> {
    find(n, tl).map_or(vec![], |(c, _)| touched(&lines(old), now, (c.home, c.line.max(c.home))))
}

impl State {
    pub fn name(self) -> &'static str {
        match self {
            State::Open => "open",
            State::Changed => "changed",
            State::Verified => "verified",
        }
    }
}

pub fn cut(rounds: &mut Vec<Round>, notes: &mut [Note], text: &str, tl: &Timeline, name: &str, out: &str, at: u64) -> u32 {
    if let Some(last) = rounds.last_mut().filter(|r| r.text == text) {
        last.out = out.into();
        return last.n;
    }
    if let Some(last) = rounds.last() {
        let now = lines(text);
        let moved = |n: &Note| find(n, tl).is_none() || !changed(n, &last.text, &now, tl).is_empty();
        for n in notes.iter_mut().filter(|n| n.state == State::Open && n.label.is_some()) {
            if moved(n) {
                n.state = State::Changed;
            }
        }
    }
    let n = rounds.last().map_or(1, |r| r.n + 1);
    rounds.push(Round {
        n,
        name: name.into(),
        at,
        script: sha(text.as_bytes()),
        text: text.into(),
        out: out.into(),
    });
    n
}

pub fn summary<'a>(rounds: &[Round], notes: &'a [Note], now: &[String], tl: &Timeline) -> Vec<(u32, Vec<(&'a Note, Vec<u32>)>)> {
    let per = |r: &Round| {
        let rows = |n: &'a Note| (n, changed(n, &r.text, now, tl));
        (r.n, notes.iter().filter(|n| n.round == Some(r.n)).map(rows).collect())
    };
    rounds.iter().map(per).collect()
}

pub fn before(n: &Note, round: &Round, now: &[String], script: &Path) -> Result<(Timeline, f64)> {
    let tl = origami_lang::peek(script, &round.text, footprint)?;
    let mut probe = [n.clone()];
    follow(&mut probe, now, &lines(&round.text), &tl);
    let last = (tl.duration - 1. / tl.fps.max(1) as f64).max(0.);
    Ok((tl, probe[0].t.clamp(0., last)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{film, scratch, script};

    const EDIT: &str = "const sky = color(\"#203040\").for(4)\nconst a = text(\"one\").pos(0.2, 0.2).for(2), b = text(\"two\").pos(0.2, 0.2).at(2).for(2)\nstack(sky, a, b,\n  rect(200, 100).pos(0.6, 0.6).rotate(45).for(4))";

    fn at(tl: &Timeline, t: f64, x: f64, y: f64) -> Note {
        let mut n = Note::new(1, t, (x, y), "fix".into());
        anchor(&mut n, tl, false);
        n
    }

    // a note keeps the topmost clip under its point, a turned box by its own corners, the background when nothing else is there
    #[test]
    fn notes_anchor_to_the_clip_under_the_point() {
        let tl = script(&scratch("notes-anchor"), EDIT);
        let on = |t, x, y| {
            let n = at(&tl, t, x, y);
            (n.home, n.col, n.label, n.within)
        };
        let (cx, cy) = (1252. / 1920., 698. / 1080.);
        assert_eq!(on(0.5, 0.21, 0.21), (Some(2), Some(11), Some("a".into()), Some(0.5)));
        assert_eq!(on(2.5, 0.21, 0.21), (Some(2), Some(49), Some("a".into()), Some(0.5)));
        assert_eq!(
            (on(1., cx, cy).0, on(1., cx + 63.6 / 1920., cy + 63.6 / 1080.).0),
            (Some(4), Some(4))
        );
        assert_eq!(on(1., 0.6, 0.6).0, Some(1));
        assert_eq!(on(1., 0.9, 0.1), (Some(1), Some(13), Some("sky".into()), Some(1.)));
        assert_eq!(on(9., 0.5, 0.5), (None, None, None, None));
    }

    // a note moves with its clip through added lines, retiming and renaming, and is unplaced but kept once the clip is deleted
    #[test]
    fn notes_follow_their_clip() {
        let dir = scratch("notes-follow");
        let tl = script(&dir, EDIT);
        let mut notes = vec![at(&tl, 2.5, 0.21, 0.21), Note::new(2, 3., (0.5, 0.5), "time only".into())];
        let later = EDIT
            .replace("const sky", "// a new first line\n\nconst sky")
            .replace(".at(2).for(2)", ".at(1).for(3)");
        let now = script(&dir, &later);
        assert!(follow(&mut notes, &lines(EDIT), &lines(&later), &now).is_empty());
        assert_eq!((notes[0].home, notes[0].col, notes[0].t, notes[1].t), (Some(4), Some(49), 1.5, 3.));
        let named = later
            .replace("const a = text(\"one\")", "const first = text(\"1\")")
            .replace("sky, a, b,", "sky, first, b,");
        let now = script(&dir, &named);
        assert!(follow(&mut notes, &lines(&later), &lines(&named), &now).is_empty());
        assert_eq!((notes[0].home, notes[0].col, notes[0].t), (Some(4), Some(51), 1.5));
        let gone = named
            .replace(", b = text(\"two\").pos(0.2, 0.2).at(1).for(3)", "")
            .replace("first, b,", "first,");
        let now = script(&dir, &gone);
        assert_eq!(follow(&mut notes, &lines(&named), &lines(&gone), &now), [1]);
        assert_eq!(
            (notes[0].home, notes[0].col, notes[0].t, notes[0].label.as_deref()),
            (Some(4), None, 1.5, Some("a"))
        );
        let cut = gone
            .replace("const first = text(\"1\").pos(0.2, 0.2).for(2)\n", "")
            .replace(" first,", "");
        let now = script(&dir, &cut);
        assert_eq!(follow(&mut notes, &lines(&gone), &lines(&cut), &now), [1]);
        assert_eq!((notes[0].home, notes[0].t, notes.len()), (None, 1.5, 2));
    }

    // a note stays on its moment of a reversed video when either end is trimmed, and stays put when a dissolve is added
    // before its clip, also when it sits inside the dissolve
    #[test]
    fn notes_keep_to_reversed_and_dissolved_clips() {
        let dir = scratch("notes-turned");
        film(&dir.join("v.mp4"), "color=red:s=64x36:r=30:d=4", &["-c:v", "mpeg4"]);
        let moved = |old: &str, new: &str, t: f64| {
            let mut notes = vec![at(&script(&dir, old), t, 0.5, 0.5)];
            assert!(follow(&mut notes, &lines(old), &lines(new), &script(&dir, new)).is_empty());
            (notes[0].within, notes[0].t)
        };
        let played = |from: &str, to: &str| format!("video('v.mp4').trim({from}, {to}).reverse()");
        assert_eq!(moved(&played("1", "3"), &played("1", "2.8"), 0.5), (Some(2.5), 0.3));
        assert_eq!(moved(&played("1", "3"), &played("1.5", "3"), 0.5), (Some(2.5), 0.5));
        let (cut, mixed) = (
            "cat(text('a').for(2), text('b').for(2))",
            "cat(text('a').for(2), dissolve(), text('b').for(2))",
        );
        assert_eq!(moved(cut, mixed, 3.), (Some(1.), 3.));
        assert_eq!(moved(mixed, mixed, 1.7), (Some(-0.3), 1.7));
        assert_eq!(moved(mixed, cut, 3.), (Some(1.), 3.));
    }

    // of several changed lines the one that keeps its name is followed, and only while it makes the same kind of clip
    #[test]
    fn notes_are_never_guessed() {
        let dir = scratch("notes-guess");
        let old = "const t = text(\"hi\").for(2)\nstack(color(\"#000\").for(2), t)";
        let mut notes = vec![at(&script(&dir, old), 1., 0.5, 0.5)];
        assert_eq!((notes[0].home, notes[0].kind), (Some(1), Some(Kind::Text)));
        let moved = "const mark = rect(9, 9).for(2)\nconst t = text(\"hello\").for(2)\nstack(color(\"#000\").for(2), t, mark)";
        assert!(follow(&mut notes, &lines(old), &lines(moved), &script(&dir, moved)).is_empty());
        assert_eq!(notes[0].home, Some(2));
        let swapped = moved.replace("const t = text(\"hello\")", "const t = rect(4, 4)");
        assert_eq!(follow(&mut notes, &lines(moved), &lines(&swapped), &script(&dir, &swapped)), [1]);
        assert_eq!((notes[0].home, notes[0].text.as_str()), (Some(2), "fix"));
    }

    // cutting a round marks an open note changed only when its clip's lines changed, and the earlier frame is found in the earlier script
    #[test]
    fn rounds_mark_what_changed() {
        let dir = scratch("notes-rounds");
        let (tl, mut rounds) = (script(&dir, EDIT), vec![]);
        let mut notes = vec![
            at(&tl, 2.5, 0.21, 0.21),
            at(&tl, 1., 0.9, 0.1),
            Note::new(3, 1., (0.5, 0.5), "sound".into()),
        ];
        (notes[1].id, notes[1].state) = (2, State::Open);
        assert_eq!(cut(&mut rounds, &mut notes, EDIT, &tl, "v1.mp4", "/tmp/v1.mp4", 5), 1);
        assert_eq!(cut(&mut rounds, &mut notes, EDIT, &tl, "v1.mp4", "/tmp/v1b.mp4", 6), 1);
        assert_eq!(
            (rounds.len(), rounds[0].out.as_str(), rounds[0].script.len()),
            (1, "/tmp/v1b.mp4", 64)
        );
        for n in notes.iter_mut() {
            n.round = Some(1);
        }
        let later = EDIT
            .replace("const sky", "// more\nconst sky")
            .replace(".at(2).for(2)", "\n  .at(1).for(3)");
        let now = script(&dir, &later);
        assert!(follow(&mut notes, &lines(EDIT), &lines(&later), &now).is_empty());
        let states = |notes: &[Note]| notes.iter().map(|n| n.state).collect::<Vec<_>>();
        assert_eq!(cut(&mut rounds, &mut notes, &later, &now, "v2.mp4", "/tmp/v2.mp4", 7), 2);
        assert_eq!(states(&notes), [State::Changed, State::Open, State::Open]);
        let told = summary(&rounds, &notes, &lines(&later), &now);
        let rows: Vec<_> = told[0].1.iter().map(|(n, rows)| (n.id, rows.clone())).collect();
        assert_eq!((rows, told[1].1.len()), (vec![(1, vec![3, 4]), (2, vec![]), (3, vec![])], 0));
        let (was, t) = before(&notes[0], &rounds[0], &lines(&later), &dir.join("edit.js")).unwrap();
        assert_eq!((notes[0].t, t, was.clips.len()), (1.5, 2.5, tl.clips.len()));
        notes[0].state = State::Verified;
        let gone = later.replace("stack(sky, a, b,", "stack(sky,");
        cut(&mut rounds, &mut notes, &gone, &script(&dir, &gone), "v3.mp4", "", 8);
        assert_eq!((states(&notes), rounds.len()), (vec![State::Verified, State::Open, State::Open], 3));
    }

    // a 0.3.0 comment file loads as it was, ticked means verified, unknown fields stay, and a file that cannot be read is set aside
    #[test]
    fn old_comment_files_load_unchanged() {
        let file = scratch("notes-old").join("comments");
        let old = r#"[{"id":1,"t":1.5,"x":0.25,"y":0.75,"text":"more blue","done":false},{"id":4,"t":2,"x":0.5,"y":0.5,"text":"ok","done":true,"pinned":[1,2]}]"#;
        fs::write(&file, old).unwrap();
        let notes = read(&file);
        let seen: Vec<_> = notes
            .iter()
            .map(|n| (n.id, n.t, n.x, n.y, n.text.as_str(), n.state, n.via.as_str()))
            .collect();
        assert_eq!(
            seen,
            [
                (1, 1.5, 0.25, 0.75, "more blue", State::Open, "app"),
                (4, 2., 0.5, 0.5, "ok", State::Verified, "app")
            ]
        );
        write(&file, &notes).unwrap();
        let kept: Vec<Value> = serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!(
            (&kept[0]["done"], &kept[1]["done"], &kept[1]["pinned"][1]),
            (&Value::Bool(false), &Value::Bool(true), &Value::from(2))
        );
        assert_eq!(read(&file), notes);
        fs::write(&file, "{\"not\":\"a list\"}").unwrap();
        assert!(read(&file).is_empty() && fs::read_to_string(file.with_extension("unread")).unwrap().contains("a list"));
    }
}
