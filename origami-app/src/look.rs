use crate::{
    Origami,
    adjust::{fold, last},
    carry::packed,
    clip::{Held, short},
    knob::close,
    site::{Page, every},
    tune::blank,
    uses::{Step, end},
};
use gpui::Context;
use origami_engine::footprint;
use origami_lang::{Clip, Fx, Grade, Kind, Timeline, Val, methods, peek};
use serde::Serialize;
use serde_json::{Map, Value, json};
use std::{
    collections::{BTreeSet, HashSet},
    fs, mem,
    ops::Range,
    path::Path,
};

const EFFECTS: [&str; 7] = ["lens", "blur", "levels", "noise", "fractal", "roughen", "displace"];

pub type Style = (Grade, Vec<(bool, String)>);
type Homes = (Vec<Range<usize>>, Option<String>);

fn js(v: &Value) -> String {
    let list = |all: Vec<String>| all.join(", ");
    match v {
        Value::Number(n) => short(n.as_f64().unwrap_or(0.)),
        Value::Array(all) => format!("[{}]", list(all.iter().map(js).collect())),
        Value::Object(all) => format!("{{ {} }}", list(all.iter().map(|(k, v)| format!("{k}: {}", js(v))).collect())),
        v => v.to_string(),
    }
}

fn tones(grade: &Grade) -> Map<String, Value> {
    let mut all = match serde_json::to_value(grade) {
        Ok(Value::Object(all)) => all,
        _ => Map::new(),
    };
    all.insert("saturation".into(), json!(grade.saturation.unwrap_or(100.)));
    all
}

fn tone(name: &str, v: &Value, was: &Value, dir: &Path) -> Option<String> {
    let args = match (name, v) {
        (_, Value::Null) => return None,
        ("curve" | "wheel", Value::Object(all)) => {
            let part = |(k, v): (&String, &Value)| match name {
                "wheel" => format!(".wheel(\"{k}\", {})", js(&json!({ "hue": v[0], "amount": v[1], "luma": v[2] }))),
                _ => format!(".curve(\"{k}\", {})", js(v)),
            };
            return Some(all.iter().filter(|(k, v)| js(v) != js(&was[k.as_str()])).map(part).collect());
        }
        ("look" | "inputLut", _) => {
            let (file, by) = if name == "look" {
                (&v[0], format!(", {}", js(&v[1])))
            } else {
                (v, String::new())
            };
            let file = Path::new(file.as_str()?);
            json!(file.strip_prefix(dir).unwrap_or(file)).to_string() + &by
        }
        ("duotone", _) => format!("{}, {}", js(&v[0]), js(&v[1])),
        ("shadowTint" | "highlightTint", _) => js(&json!({ "hue": v[0], "amount": v[1] })),
        ("hslSecondary", Value::Object(all)) => {
            let mut fix = all.clone();
            let key: Map<String, Value> = ["color", "range", "soft"].iter().filter_map(|k| fix.remove_entry(*k)).collect();
            js(&json!({ "key": key, "correction": fix }))
        }
        _ => js(v),
    };
    Some(format!(".{name}({args})"))
}

fn effect(f: &Fx) -> Result<String, &'static str> {
    let still = |v: &Val, name| if let Val::Fixed(v) = v { Ok(short(*v)) } else { Err(name) };
    Ok(match f {
        Fx::Lens(v) => format!("lens({})", still(v, "lens")?),
        Fx::Blur(v) => format!("blur({})", still(v, "blur")?),
        Fx::Levels(a, b, alpha) => format!("levels({}, {}{})", short(*a), short(*b), if *alpha { ", \"alpha\"" } else { "" }),
        Fx::Noise(by, seed) => format!("noise({}, {})", short(*by), still(seed, "noise")?),
        Fx::Fractal { scale, seed } => format!("fractal({{ scale: {}, seed: {} }})", short(*scale), still(seed, "fractal")?),
        Fx::Roughen {
            border,
            scale,
            sharp,
            seed,
        } => format!(
            "roughen({{ border: {}, scale: {}, sharpness: {}, seed: {} }})",
            short(*border),
            short(*scale),
            short(*sharp),
            still(seed, "roughen")?
        ),
        Fx::Displace { amount, size, seed } => format!(
            "displace({{ amount: {}, size: {}, seed: {} }})",
            still(amount, "displace")?,
            short(*size),
            still(seed, "displace")?
        ),
    })
}

fn moved(name: &str) -> String {
    format!("{name}(~)")
}

fn effects(c: &Clip) -> Vec<String> {
    c.fx.iter().map(|f| effect(f).unwrap_or_else(moved)).collect()
}

fn keyed(c: &Clip) -> Vec<(&[f32], &[f64])> {
    let vals = c.fx.iter().flat_map(|f| match f {
        Fx::Levels(..) => vec![],
        Fx::Lens(v) | Fx::Blur(v) | Fx::Noise(_, v) | Fx::Fractal { seed: v, .. } | Fx::Roughen { seed: v, .. } => vec![v],
        Fx::Displace { amount, seed, .. } => vec![amount, seed],
    });
    vals.filter_map(|v| {
        if let Val::Frames(_, run, jumps) = v {
            Some((&run[..], &jumps[..]))
        } else {
            None
        }
    })
    .collect()
}

fn apart<T: Serialize + PartialEq>(a: &T, b: &T) -> Vec<String> {
    if a == b {
        return vec![];
    }
    let parts = |v| json!(v).as_object().cloned().unwrap_or_default();
    let (a, b): (Map<_, _>, Map<_, _>) = (parts(a), parts(b));
    let odd = a.keys().chain(b.keys()).filter(|k| a.get(*k) != b.get(*k)).cloned();
    odd.chain([String::new()]).collect()
}

fn sealed(c: &Clip) -> (String, Vec<String>) {
    (js(&Value::Object(tones(&c.grade.clone().unwrap_or_default()))), effects(c))
}

fn wanted((grade, fx): &Style) -> (String, Vec<String>) {
    let seal = |(moves, code): &(bool, String)| match code.split_once('(').filter(|_| *moves) {
        Some((name, _)) => moved(name),
        None => code.clone(),
    };
    (js(&Value::Object(tones(grade))), fx.iter().map(seal).collect())
}

fn set(c: &Clip) -> String {
    format!("the look of {} is also set somewhere else in the script, change it there", c.name())
}

fn added(c: &Clip, look: &Style, dir: &Path) -> Result<String, String> {
    let (old, want) = (tones(&c.grade.clone().unwrap_or_default()), tones(&look.0));
    let mut out = String::new();
    for (name, v) in want.iter().filter(|(k, v)| js(v) != js(&old[k.as_str()])) {
        out += &tone(name, v, &old[name], dir).ok_or_else(|| set(c))?;
    }
    let (had, fx) = (effects(c), wanted(look).1);
    if !fx.starts_with(&had) || !keyed(c).is_empty() {
        return Err(set(c));
    }
    look.1[had.len()..].iter().for_each(|(_, code)| out += &format!(".{code}"));
    Ok(out)
}

struct Paste {
    text: String,
    gone: Vec<(usize, usize, Option<String>)>,
    on: Vec<(u32, usize)>,
    with: HashSet<u32>,
    why: Option<String>,
}

fn dressed(script: &Path, old: &Timeline, look: &Style, p: Paste) -> Result<Vec<String>, String> {
    let codes: Vec<&str> = look.1.iter().map(|f| f.1.as_str()).collect();
    if !methods(&codes).is_some_and(|all| all.iter().all(|m| EFFECTS.contains(&m.as_str()))) {
        return Err("the copied look is over 64 KB or not made of effects only, so nothing was pasted".into());
    }
    let read = |lines: &[String]| {
        let mut tl = peek(script, &lines.join("\n"), footprint).map_err(|e| format!("nothing changed, the script would stop: {e}"))?;
        let clips = mem::take(&mut tl.clips);
        (tl.note, tl.files) = Default::default();
        let same = clips.len() == old.clips.len();
        same.then_some((tl, clips))
            .ok_or("other clips would change too, so nothing changed".to_string())
    };
    let dir = script.parent().unwrap_or(Path::new(""));
    let dir = fs::canonicalize(dir).unwrap_or(dir.into());
    let ((head, bare), mut edits) = (read(&fold(p.text.clone(), p.gone.clone())?)?, p.gone);
    for (z, at) in &p.on {
        let code = added(&bare[*z as usize], look, &dir)?;
        edits.extend((!code.is_empty()).then_some((*at, *at, Some(code))));
    }
    let lines = fold(p.text.clone(), edits)?;
    let (new, want) = (read(&lines)?, wanted(look));
    if let Some((z, _)) = p.on.iter().find(|(z, _)| sealed(&new.1[*z as usize]) != want) {
        return Err(set(&old.clips[*z as usize]));
    }
    let changed = |(top, clips): &(Timeline, Vec<Clip>)| -> BTreeSet<(usize, String)> {
        let part = |c: &Clip, z: usize| match p.with.contains(&(z as u32)) {
            true => Clip {
                grade: None,
                fx: vec![],
                ..c.unplaced()
            },
            false => c.unplaced(),
        };
        let pairs = old.clips.iter().zip(clips).enumerate();
        let odd = pairs.flat_map(|(z, (a, b))| apart(&part(a, z), &part(b, z)).into_iter().map(move |k| (z, k)));
        odd.chain(apart(&head, top).into_iter().map(|k| (usize::MAX, k))).collect()
    };
    let mut odd = changed(&new);
    if !odd.is_empty() {
        odd = &odd - &changed(&read(&[p.text])?);
    }
    let Some((z, _)) = odd.first() else { return Ok(lines) };
    let look = odd
        .iter()
        .filter(|(o, _)| o == z)
        .all(|(_, k)| ["", "fx", "grade"].contains(&k.as_str()));
    let name = old.clips.get(*z).unwrap_or(&old.clips[p.on[0].0 as usize]).name();
    Err(match p.why {
        Some(why) if look => why,
        _ if look => format!("{name} would change too, so nothing changed"),
        _ => format!("more than the look of {name} would change, so nothing changed"),
    })
}

fn seen(c: &Clip) -> bool {
    c.video && !matches!(c.kind, Kind::Camera | Kind::Light)
}

impl Origami {
    pub fn homes(&self, c: &Clip, page: &Page) -> Result<Homes, String> {
        let seats = self.seats(c, page);
        if let Some((maker, calls)) = self.made(c, page.text, &page.code).filter(|_| self.sure() == usize::MAX) {
            let ways = self.ways(&page.code, maker);
            let path = self.route(c, page.text, calls, &ways, "change");
            if let Ok(path) = path
                && (!ways.is_empty() || seats.is_err())
            {
                let uses = |s: &Step| ways.iter().flatten().filter(|o| o.calls[0].0 == s.calls[0].0).count();
                let own = path
                    .iter()
                    .rev()
                    .filter(|s| s.own)
                    .enumerate()
                    .filter(|(i, s)| *i == 0 || uses(s) < 2);
                let all = own.map(|(_, s)| s.calls[0].0..end(&s.calls));
                return Ok((all.collect(), seats.err()));
            }
        }
        let pushed = |item: &Range<usize>| {
            let name = page.code[item.clone()].find(|c: char| !c.is_alphanumeric() && !"_$".contains(c))?;
            let open = item.start + name + 5;
            page.code[item.start + name..].starts_with(".push(").then_some(())?;
            Some(open + 1..close(page.code.as_bytes(), open)?)
        };
        seats.map(|(item, made)| ([pushed(&item).unwrap_or(item)].into_iter().chain(made).collect(), None))
    }

    pub fn look_of(&self, c: &Clip) -> Result<Style, String> {
        let bare = c.fx.is_empty() && sealed(c) == wanted(&Style::default());
        if !seen(c) || bare {
            return Err(format!("{} has no colour, blur or effects to paste", c.name()));
        }
        let text = self.lines.join("\n");
        let mut written = vec![];
        if c.fx.iter().any(|f| effect(f).is_err()) {
            let code = blank(&text);
            if let Some((maker, calls)) = self.made(c, &text, &code) {
                let path = self.route(c, &text, calls, &self.ways(&code, maker), "copy the look of")?;
                let calls = path.iter().filter(|s| s.own).flat_map(|s| &s.calls[1..]);
                let calls = calls.filter(|k| EFFECTS.contains(&&text[k.0..k.1]));
                written.extend(calls.map(|k| text[k.0..=k.2].to_string()));
            }
        }
        let odd = |name| {
            format!(
                "the {name} of {} moves and is not written on the clip itself, so its look cannot be pasted",
                c.name()
            )
        };
        let whole = written.len() == c.fx.len();
        let code = |(i, f): (usize, &Fx)| match effect(f) {
            Ok(code) => Ok((false, code)),
            Err(name) => written
                .get(i)
                .filter(|w| whole && w.starts_with(name))
                .map(|w| (true, w.clone()))
                .ok_or_else(|| odd(name)),
        };
        let fx: Result<Vec<_>, String> = c.fx.iter().enumerate().map(code).collect();
        Ok((c.grade.clone().unwrap_or_default(), fx?))
    }

    pub fn portable(&self, look: Result<Style, String>, dir: &Path) -> Result<Style, String> {
        let (grade, fx) = look?;
        let whole = |(moves, code): (bool, String)| match moves {
            true => {
                let code = packed(&self.lines, &format!("empty().{code}"), dir)?;
                Ok((true, code.strip_prefix("empty().").unwrap_or(&code).to_string()))
            }
            false => Ok::<_, String>((false, code)),
        };
        Ok((grade, fx.into_iter().map(whole).collect::<Result<_, _>>()?))
    }

    pub fn dress(&mut self, cx: &mut Context<Self>) {
        if self.locked() {
            return;
        }
        if self.behind() {
            return self.note = self.unread("paste");
        }
        let look = match self.elsewhere(cx) {
            Some(Held(_, _, look)) => Some(look),
            None => self.style.clone(),
        };
        let look = match look {
            None => return self.note = "nothing copied yet: select a clip and press cmd+c".into(),
            Some(Err(why)) => return self.note = why,
            Some(Ok(look)) => look,
        };
        let mut all = self.outlined();
        let some = !all.is_empty();
        all.retain(seen);
        let Some(main) = all.last().map(Clip::name) else {
            return self.note = match some {
                true => "a sound has no picture to give a look",
                false => "click a clip to paste the look on it",
            }
            .into();
        };
        let text = self.lines.join("\n");
        let page = Page::new(&text);
        let (mut gone, mut on, mut why) = (vec![], vec![], None);
        let known = tones(&Grade::default());
        let names = known.keys().map(String::as_str).chain(EFFECTS);
        let names: Vec<&str> = names.filter(|name| text.contains(&format!(".{name}("))).collect();
        for c in &all {
            let (homes, shared) = match self.homes(c, &page) {
                Ok(homes) => homes,
                Err(why) => return self.note = why,
            };
            why = why.or(shared);
            on.push((c.z, last(&text, &homes[0])));
            for (r, name) in homes.iter().flat_map(|r| names.iter().map(move |n| (r, n))) {
                let old = every(&text[r.clone()], name).into_iter();
                gone.extend(old.map(|a| (r.start + a.start - name.len() - 2, r.start + a.end + 1, None)));
            }
        }
        let with = all
            .iter()
            .flat_map(|c| self.copies(c).into_iter().map(|o| o.z).chain([c.z]))
            .collect();
        let (script, was, old, many) = (self.script.clone(), self.lines.clone(), self.tl.clone(), all.len());
        let paste = Paste {
            text: text.clone(),
            gone,
            on,
            with,
            why,
        };
        let work = async move { dressed(&script, &old, &look, paste) };
        self.checks += 1;
        Self::job(cx, work, move |this, made, cx| {
            this.checks -= 1;
            match made {
                _ if this.lines != was => this.note = "the script changed meanwhile, so no look was pasted".into(),
                Err(why) => this.note = why,
                Ok(lines) => {
                    this.change(|this| this.lines = lines);
                    this.note = match many {
                        _ if this.lines == was => "the look is the same already".into(),
                        1 => format!("pasted the look on {main}"),
                        n => format!("pasted the look on {n} clips"),
                    };
                }
            }
            cx.notify();
        });
    }
}

#[cfg(test)]
mod tests {
    use super::sealed;
    use crate::{
        Origami,
        tests::{film, scratch, settle, shown},
    };
    use gpui::{Entity, TestAppContext, VisualTestContext};
    use std::fs;

    const HEAD: &str = "settings({ size: [64, 36], fps: 30 })\nconst v = video(\"v.mp4\")\n";

    fn open<'a>(cx: &'a mut TestAppContext, name: &str) -> (Entity<Origami>, &'a mut VisualTestContext) {
        let dir = scratch(&format!("look-{name}"));
        let hum = ["-f", "lavfi", "-i", "sine=d=4", "-shortest"];
        film(&dir.join("v.mp4"), "testsrc2=s=64x36:r=30:d=4", &hum);
        fs::write(
            dir.join("a.cube"),
            "LUT_3D_SIZE 2\n0 0 0\n1 0 0\n0 1 0\n1 1 0\n0 0 1\n1 0 1\n0 1 1\n1 1 1\n",
        )
        .unwrap();
        fs::write(dir.join("edit.js"), format!("{HEAD}v")).unwrap();
        let (view, cx) = shown(cx, true, |o, cx| o.open(dir.join("edit.js"), cx));
        settle(&view, cx);
        (view, cx)
    }

    fn reset(view: &Entity<Origami>, cx: &mut VisualTestContext, src: &str) {
        view.update(cx, |o, _| {
            (o.lines, o.past) = (src.lines().map(String::from).collect(), Default::default());
            o.store();
        });
        settle(view, cx);
        view.update(cx, |o, _| assert_eq!(o.err, "", "{src}"));
    }

    fn pick(view: &Entity<Origami>, cx: &mut VisualTestContext, picked: &[u32]) {
        view.update(cx, |o, _| {
            (o.many, o.sel, o.unpicked) = (picked.to_vec(), picked.last().copied(), false)
        });
    }

    fn pasted(view: &Entity<Origami>, cx: &mut VisualTestContext, from: u32, onto: &[u32]) -> (String, String) {
        pick(view, cx, &[from]);
        cx.simulate_keystrokes("cmd-c");
        pick(view, cx, onto);
        view.update(cx, |o, _| o.note.clear());
        cx.simulate_keystrokes("alt-cmd-v");
        settle(view, cx);
        settle(view, cx);
        view.update(cx, |o, _| (o.lines.join("\n"), o.note.clone()))
    }

    // paste look gives every selected clip the colour, blur and effects of the copied clip in one undo step, however the
    // script is laid out, and leaves the rest of the clip and every other clip as they were
    #[gpui::test]
    fn looks_are_pasted(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "pasted");
        for (body, onto, want) in [
            (
                "cat(\n  v.trim(0, 1).exposure(0.5).saturation(50).blur(4).scale(2).volume(0.5),\n  v.trim(1, 2).contrast(20).at(3).lens(0.2).scale(3),\n  text('hi').for(2),\n)",
                &[1, 2][..],
                "cat(\n  v.trim(0, 1).exposure(0.5).saturation(50).blur(4).scale(2).volume(0.5),\n  v.trim(1, 2).at(3).scale(3).exposure(0.5).saturation(50).blur(4),\n  text('hi').for(2).exposure(0.5).saturation(50).blur(4),\n)",
            ),
            (
                "cat(v.trim(0, 1).exposure(1), v.trim(1, 2), v.trim(2, 3))",
                &[2],
                "cat(v.trim(0, 1).exposure(1), v.trim(1, 2), v.trim(2, 3).exposure(1))",
            ),
            (
                "const k = 12\ncat(\n  v.trim(0, 1).blur(keys([0, 0], [1, k])),\n  v.trim(1, 2),\n)",
                &[1],
                "const k = 12\ncat(\n  v.trim(0, 1).blur(keys([0, 0], [1, k])),\n  v.trim(1, 2).blur(keys([0, 0], [1, k])),\n)",
            ),
            (
                "const b = v.trim(1, 2).contrast(10)\ncat(\n  v.trim(0, 1).exposure(1),\n  b,\n  b,\n)",
                &[1],
                "const b = v.trim(1, 2).contrast(10)\ncat(\n  v.trim(0, 1).exposure(1),\n  b.exposure(1).contrast(0),\n  b,\n)",
            ),
            (
                "const b = v.trim(1, 2).blur(3)\nstack(\n  v.trim(0, 1).exposure(1),\n  b.loop(2),\n)",
                &[1],
                "const b = v.trim(1, 2)\nstack(\n  v.trim(0, 1).exposure(1),\n  b.loop(2).exposure(1),\n)",
            ),
            (
                "const cut = (a, b) => v.trim(a, b)\ncat(\n  cut(0, 1).exposure(1),\n  cut(1, 2),\n  cut(2, 3),\n)",
                &[1],
                "const cut = (a, b) => v.trim(a, b)\ncat(\n  cut(0, 1).exposure(1),\n  cut(1, 2).exposure(1),\n  cut(2, 3),\n)",
            ),
            (
                "stack(\n  v.trim(0, 1).exposure(1),\n  stack(v.trim(1, 2)).scale(2),\n)",
                &[1],
                "stack(\n  v.trim(0, 1).exposure(1),\n  stack(v.trim(1, 2).exposure(1)).scale(2),\n)",
            ),
            (
                "const shadows = video('v.mp4')\ncat(v.trim(0, 1).exposure(1), shadows.trim(1, 2))",
                &[1],
                "const shadows = video('v.mp4')\ncat(v.trim(0, 1).exposure(1), shadows.trim(1, 2).exposure(1))",
            ),
            (
                "const wrap = (...c) => cat(...c)\nwrap(\n  v.trim(0, 1).exposure(1),\n  v.trim(1, 2).contrast(3).blur(3),\n)",
                &[1],
                "const wrap = (...c) => cat(...c)\nwrap(\n  v.trim(0, 1).exposure(1),\n  v.trim(1, 2).exposure(1),\n)",
            ),
            (
                "const seen = []\nconst wrap = (...c) => cat(...c)\nwrap(\n  v.trim(0, 1).exposure(1),\n  text('ab').for(1).each('char', (i) => { seen.push(i); return { y: 0 } }),\n)",
                &[1],
                "const seen = []\nconst wrap = (...c) => cat(...c)\nwrap(\n  v.trim(0, 1).exposure(1),\n  text('ab').for(1).each('char', (i) => { seen.push(i); return { y: 0 } }).exposure(1),\n)",
            ),
            (
                "const all = []\nall.push(v.trim(0, 1).exposure(1))\nall.push(v.trim(1, 2).blur(3))\nstack(...all)",
                &[1],
                "const all = []\nall.push(v.trim(0, 1).exposure(1))\nall.push(v.trim(1, 2).exposure(1))\nstack(...all)",
            ),
        ] {
            let src = format!("{HEAD}{body}");
            reset(&view, cx, &src);
            let (text, note) = pasted(&view, cx, 0, onto);
            assert_eq!(text, format!("{HEAD}{want}"), "{note}");
            view.update(cx, |o, _| {
                assert_eq!((o.err.as_str(), o.past.len()), ("", 1));
                let look = |z: u32| sealed(&o.tl.clips[z as usize]);
                assert!(onto.iter().all(|z| look(*z) == look(0)));
                o.undo();
                assert_eq!(o.lines.join("\n"), src);
            });
        }
    }

    // every colour method and effect reads back the same on the clip it is pasted on, and pasting it again changes nothing
    #[gpui::test]
    fn whole_looks_are_pasted(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "whole");
        let look = ".look('a.cube', 40).inputLut('a.cube').temperature(10).tint(-5).exposure(0.3).contrast(12).highlights(-20)\
                    .shadows(15).whites(4).blacks(-6).fadedFilm(10).vibrance(20).saturation(80).tintBalance(3)\
                    .curve('luma', [[0, 0], [0.5, 0.6], [1, 1]]).curve('red', [[0, 0.1], [1, 1]])\
                    .wheel('shadows', { hue: 200, amount: 0.5, luma: 0.1 }).vignette({ amount: -2 }).duotone('#112233', '#ffeedd')\
                    .shadowTint({ hue: 20, amount: 0.3 }).highlightTint({ hue: 40, amount: 0.2 }).hueVsSat([[0.2, 0], [0.33, -1]])\
                    .hueVsHue([[0.2, 0], [0.33, 0.3]]).hueVsLuma([[0.2, 0], [0.33, -0.4]]).lumaVsSat([[0, 0.5], [1, 0]])\
                    .satVsSat([[0, 0], [1, 0.4]]).hslSecondary({ key: { color: '#ff0000' }, correction: { exposure: 1 } })\
                    .noise(0.2, 4).fractal({ scale: 3 }).roughen({ border: 4 }).displace({ amount: 5 }).levels(0.1, 0.8, 'alpha').lens(0.2).blur(3)";
        reset(&view, cx, &format!("{HEAD}cat(\n  v.trim(0, 1){look},\n  v.trim(1, 2),\n)"));
        let (text, note) = pasted(&view, cx, 0, &[1]);
        assert_eq!(note, "pasted the look on v");
        view.update(cx, |o, _| assert_eq!(sealed(&o.tl.clips[1]), sealed(&o.tl.clips[0])));
        assert_eq!(pasted(&view, cx, 0, &[1]), (text, "the look is the same already".into()));
    }

    // a look that cannot be copied or pasted changes nothing, and the status bar says why
    #[gpui::test]
    fn refused_looks_change_nothing(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "refused");
        let around = "the look of v is also set somewhere else in the script, change it there";
        for (body, from, onto, why) in [
            ("stack(v.trim(0, 1).exposure(1), stack(v.trim(1, 2)).contrast(20))", 0, 1, around),
            ("stack(v.trim(0, 1).exposure(1), stack(v.trim(1, 2)).blur(20))", 0, 1, around),
            (
                "stack(\n  v.trim(0, 1).exposure(1),\n  ...[0, 1].map((i) => v.trim(i, i + 1).at(i)),\n)",
                0,
                1,
                "video is one of 3 clips that line 2 makes, and a change there would change them all: write it out on its own to change it",
            ),
            (
                "cat(v.trim(0, 1), v.trim(1, 2).blur(2))",
                0,
                1,
                "v has no colour, blur or effects to paste",
            ),
            (
                "stack(\n  v.blur(2),\n  sound('v.mp4'),\n)",
                1,
                0,
                "v has no colour, blur or effects to paste",
            ),
            (
                "stack(\n  v.blur(2),\n  sound('v.mp4'),\n)",
                0,
                1,
                "a sound has no picture to give a look",
            ),
            (
                "const b = v.trim(1, 2).blur(keys([0, 0], [1, 5]))\ncat(\n  v.trim(0, 1).blur(keys([0, 0], [1, 60])),\n  b,\n  b,\n)",
                0,
                1,
                around,
            ),
            (
                "stack(\n  stack(v.trim(0, 1)).blur(keys([0, 0], [1, 9])),\n  v.trim(1, 2),\n)",
                0,
                1,
                "the blur of v moves and is not written on the clip itself, so its look cannot be pasted",
            ),
        ] {
            let src = format!("{HEAD}{body}");
            reset(&view, cx, &src);
            assert_eq!(pasted(&view, cx, from, &[onto]), (src, why.into()));
        }
    }

    // a clip that starts the script and is named like an effect takes a look, and a clip made in a loop, whose code
    // cannot be copied, still gives its look, and not one copied earlier in another window
    #[gpui::test]
    fn odd_clips_give_and_take(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "odd");
        let tail = "\nfunction noise() { return video('v.mp4') }";
        view.update(cx, |o, _| {
            o.style = Some(Ok((origami_lang::Grade::default(), vec![(false, "blur(2)".into())])))
        });
        reset(&view, cx, &format!("noise().trim(0, 1){tail}"));
        pick(&view, cx, &[0]);
        view.update(cx, |o, cx| o.dress(cx));
        settle(&view, cx);
        settle(&view, cx);
        view.update(cx, |o, _| {
            assert_eq!(o.lines.join("\n"), format!("noise().trim(0, 1).blur(2){tail}"), "{}", o.note)
        });
        let body = "stack(\n  ...[0, 1].map((i) => v.trim(i, i + 1).exposure(1)),\n  v.trim(2, 3)";
        reset(&view, cx, &format!("{HEAD}{body},\n)"));
        let old = Ok((origami_lang::Grade::default(), vec![(false, "blur(9)".into())]));
        let old = crate::clip::Held("/other/edit.js".into(), Err("old".into()), old);
        cx.write_to_clipboard(gpui::ClipboardItem::new_string_with_json_metadata("old".into(), old));
        assert_eq!(pasted(&view, cx, 0, &[2]).0, format!("{HEAD}{body}.exposure(1),\n)"));
    }

    // a look on the clipboard that holds anything but calls to effects is refused before it is run, and so is an effect
    // that changes more than looks
    #[gpui::test]
    fn planted_looks_are_refused(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "planted");
        let src = format!(
            "{HEAD}let k = 1, c = '#ffffff', n = 9\nstack(\n  stack(v.trim(1, 2)).volume(k),\n  v.trim(2, 3).volume(k),\n  text('a', {{ color: c }}).for(1),\n  text('b', {{ size: n }}).for(1),\n)"
        );
        reset(&view, cx, &src);
        let paste = |cx: &mut VisualTestContext, code: &str| {
            let look = Ok((origami_lang::Grade::default(), vec![(true, code.to_string())]));
            let held = crate::clip::Held("/elsewhere.js".into(), Ok(vec![]), look);
            cx.write_to_clipboard(gpui::ClipboardItem::new_string_with_json_metadata("v".into(), held));
            pick(&view, cx, &[0]);
            view.update(cx, |o, cx| o.dress(cx));
            settle(&view, cx);
            settle(&view, cx);
            view.update(cx, |o, _| (o.lines.join("\n"), o.note.clone()))
        };
        for code in [
            "blur(t => t * 5).volume(0).speed(2)",
            "blur(t => t),\n)\nconst planted = 1\nstack(\n  v.trim(1, 2).blur(t => t)",
            "blur(t => t)) ; (v.blur(1)",
            "blur(t => t), v",
            "blur(t => t) // )",
            "blur(`${`(`}`, t => t).volume(0).speed(`${`)`}`)",
            "blur(t => t <!-- (\n).volume(0).speed((2))",
            "volume(t => t)",
            "blur",
            "",
            &format!("blur({}1{})", "[".repeat(20_000), "]".repeat(20_000)),
            &format!("blur({}1)", "a=>".repeat(60_000)),
        ] {
            let why = "the copied look is over 64 KB or not made of effects only, so nothing was pasted";
            assert_eq!(paste(cx, code), (src.clone(), why.into()), "{code}");
        }
        for (code, name) in [
            ("blur((k = 0, t => t))", "v"),
            ("blur((c = '#ff0000', t => t))", "a"),
            ("blur((n = 30, t => t))", "b"),
            ("blur((settings({ size: [64, 36], fps: 10 }), t => t))", "v"),
            ("blur((settings({ size: [64, 36], fps: 30, shutter: 180 }), t => t))", "v"),
        ] {
            let why = format!("more than the look of {name} would change, so nothing changed");
            assert_eq!(paste(cx, code), (src.clone(), why), "{code}");
        }
        let fine = "blur(\n    t => (t + 1) * 2 / 3, // slowly )\n  )";
        assert_eq!(
            paste(cx, fine),
            (
                src.replace("v.trim(1, 2)", &format!("v.trim(1, 2).{fine}")),
                "pasted the look on v".into()
            )
        );
    }

    // a look that takes out or adds lines is pasted however other clips move, and the line numbers they keep do not count
    #[gpui::test]
    fn looks_move_lines(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "lines");
        for look in [
            "blur(3)",
            "blur(keys(\n    [0, 0], // slow\n    [1, 6, 'slowOut'],\n  ))",
            "displace({\n    amount: t => Math.sin(t * 3) * 4, /* sway */\n    size: 9,\n  })",
        ] {
            let src = format!(
                "settings({{ size: [64, 36], fps: 30, shutter: 180 }})\nconst v = video(\"v.mp4\")\nstack(\n  v.trim(0, 1).{look},\n  \
                 v.trim(1, 2)\n    .blur(3)\n    .scale(2),\n  v.trim(2, 3).fade(0.5).speed(2).opacity(t => t),\n  \
                 cat(\n    v.trim(0, 1.5),\n    dissolve(0.4),\n    v.trim(2, 4).blur(t => t),\n  ).fade(0.2, 0.3),\n  \
                 stack(stack(text('ab').for(2).each('char', i => ({{ y: t => t * i }}))).fade(0.1)).rotate(t => t),\n  \
                 path([[0.1, 0.1], [t => t / 9, 0.5]], {{ width: 3, dash: [3, 4], dashOffset: t => t }}).for(2).shown(t => t / 2),\n  \
                 rect(9, 9).pos(t => 20 + t, 0.5).for(2).matte(rect(5, 5).scale(t => 1 + t)),\n  \
                 rect(9, 9).depth(t => t).rotateX(t => t).rotateY(t => t).parent(empty().pos(t => t, 0).depth(t => t).rotateX(t => t).for(2)).for(2),\n  \
                 camera({{ focus: t => 1 + t, aperture: 2 }}).aim(t => t / 9, 0.5, 0).for(2),\n)"
            );
            reset(&view, cx, &src);
            let clips = view.update(cx, |o, _| o.tl.clips.clone());
            let (text, note) = pasted(&view, cx, 0, &[1]);
            assert_eq!(note, "pasted the look on v", "{look}");
            assert!(
                text.contains(&format!("v.trim(1, 2)\n    .scale(2).{look}")) || look == "blur(3)",
                "{text}"
            );
            view.update(cx, |o, _| {
                assert_eq!(o.err, "");
                assert_eq!(sealed(&o.tl.clips[1]), sealed(&clips[0]));
                assert!(look == "blur(3)" || o.tl.clips[2..] != clips[2..]);
            });
        }
    }

    // a script whose values are different on every read takes a look, and one that changes anything else is still refused
    #[gpui::test]
    fn random_scripts_take_looks(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "random");
        let src = format!(
            "{HEAD}stack(\n  v.trim(0, 1).blur(t => t),\n  v.trim(1, 2),\n  \
             text('a').for(1 + Math.random()).at(5).blur(Math.random()).exposure(Math.random()).rotate(t => Math.random()),\n)"
        );
        reset(&view, cx, &src);
        let want = src.replace("v.trim(1, 2)", "v.trim(1, 2).blur(t => t)");
        assert_eq!(pasted(&view, cx, 0, &[1]), (want, "pasted the look on v".into()));
        reset(&view, cx, &src);
        let look = Ok((
            origami_lang::Grade::default(),
            vec![(true, "blur((settings({ size: [64, 36], fps: 10 }), t => t))".into())],
        ));
        let held = crate::clip::Held("/elsewhere.js".into(), Ok(vec![]), look);
        cx.write_to_clipboard(gpui::ClipboardItem::new_string_with_json_metadata("v".into(), held));
        pick(&view, cx, &[1]);
        view.update(cx, |o, cx| o.dress(cx));
        settle(&view, cx);
        settle(&view, cx);
        let why = "v would change too, so nothing changed";
        view.update(cx, |o, _| assert_eq!((o.lines.join("\n"), o.note.as_str()), (src, why)));
    }

    // opt+cmd+v does not paste the clip as cmd+v does, and does nothing while the caret is in the code
    #[gpui::test]
    fn the_key_pastes_only_a_look(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "key");
        let src = format!("{HEAD}cat(\n  v.trim(0, 1).blur(2),\n  v.trim(1, 2).blur(2),\n)");
        reset(&view, cx, &src);
        assert_eq!(pasted(&view, cx, 0, &[1]).0, src);
        view.update(cx, |o, _| (o.mouse, o.cursor) = (true, Some((3, 2))));
        cx.simulate_keystrokes("alt-cmd-v");
        assert_eq!(view.update(cx, |o, _| o.lines.join("\n")), src);
    }

    // a look copied in one window can be pasted in another, with the files it uses and the names in its keys written out
    #[gpui::test]
    fn looks_cross_windows(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "from");
        let look = "blur(keys([0, 0], [1, k])).look('a.cube', 40)";
        reset(&view, cx, &format!("{HEAD}const k = 7\nstack(\n  v.trim(0, 1).{look},\n)"));
        pick(&view, cx, &[0]);
        cx.simulate_keystrokes("cmd-c");
        let other = scratch("look-to");
        fs::copy(view.update(cx, |o, _| o.script.with_file_name("v.mp4")), other.join("v.mp4")).unwrap();
        let src = format!("{HEAD}stack(\n  v.trim(1, 2),\n)");
        fs::write(other.join("edit.js"), &src).unwrap();
        view.update(cx, |o, cx| o.open(other.join("edit.js"), cx));
        settle(&view, cx);
        pick(&view, cx, &[0]);
        view.update(cx, |o, cx| o.dress(cx));
        settle(&view, cx);
        settle(&view, cx);
        let text = view.update(cx, |o, _| o.lines.join("\n"));
        assert!(
            text.contains("blur(keys([0, 0], [1, 7]))") && text.contains("look-from-test/a.cube\", 40)"),
            "{text}"
        );
    }
}
