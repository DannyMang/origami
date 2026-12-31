use crate::{clip::plain, shelf::diff, tune::blank};
use origami_lang::Clip;
use std::collections::{HashMap, HashSet};

pub struct Page<'a> {
    pub lines: &'a [String],
    pub clips: &'a [Clip],
}

fn parts(line: &str) -> [Vec<u8>; 2] {
    let (line, mut said) = (plain(line), false);
    let (code, mut parts) = (blank(line), [vec![], vec![]]);
    for (l, c) in line.bytes().zip(code.bytes()) {
        let quote = b"\"'`".contains(&c);
        said ^= quote;
        parts[(said && !quote) as usize].push(l);
        if quote && !said {
            parts[1].push(0);
        }
    }
    parts
}

fn bare(line: &str) -> Vec<u8> {
    let [code, _] = parts(line);
    code
}

fn tweaked(a: &[u8], b: &[u8]) -> bool {
    let head = a.iter().zip(b).take_while(|(a, b)| a == b).count();
    let tail = a[head..]
        .iter()
        .rev()
        .zip(b[head..].iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    let (a, b) = (&a[head..a.len() - tail], &b[head..b.len() - tail]);
    let any = |set: &[u8]| a.iter().chain(b).any(|c| set.contains(c));
    !any(b"/") && (a.is_empty() || b.is_empty() || !any(b"()[]{},"))
}

pub fn rows(old: &[String], new: &[String]) -> Vec<Option<usize>> {
    let (a, b): (Vec<&str>, Vec<&str>) = (old.iter().map(|l| plain(l)).collect(), new.iter().map(|l| plain(l)).collect());
    if a.len() == b.len() && a.iter().zip(&b).filter(|(a, b)| a != b).count() < 2 {
        return (0..a.len()).map(Some).collect();
    }
    let mut seen: HashMap<&str, [Vec<usize>; 2]> = HashMap::new();
    a.iter().enumerate().for_each(|(i, l)| seen.entry(l).or_default()[0].push(i));
    b.iter().enumerate().for_each(|(i, l)| seen.entry(l).or_default()[1].push(i));
    let (mut to, mut gap, mut gaps) = (vec![None; a.len()], 0, HashMap::<usize, [Vec<usize>; 2]>::new());
    for pair in diff(&a, &b) {
        match pair {
            (Some(i), Some(j)) => (to[i], gap) = (Some(j), gap + 1),
            (Some(i), None) if seen[a[i]][1].is_empty() => gaps.entry(gap).or_default()[0].push(i),
            (None, Some(j)) if seen[b[j]][0].is_empty() => gaps.entry(gap).or_default()[1].push(j),
            _ => {}
        }
    }
    for [from, on] in seen.values() {
        match (&from[..], &on[..]) {
            ([i], [j]) => to[*i] = Some(*j),
            _ if from.len() == on.len() && from.iter().all(|i| to[*i].is_some()) => {}
            _ => from.iter().for_each(|i| to[*i] = None),
        }
    }
    let lone = gaps.values().map(|g| g[0].len().max(g[1].len())).sum::<usize>() == 1;
    let mut said: HashMap<Vec<u8>, [Vec<(usize, usize)>; 2]> = HashMap::new();
    let mut told: HashMap<usize, Vec<Vec<u8>>> = HashMap::new();
    for (gap, sides) in &gaps {
        for (side, lines) in [&a, &b].into_iter().enumerate() {
            for i in &sides[side] {
                let [_, words] = parts(lines[*i]);
                if words.iter().any(|c| *c != 0) {
                    told.entry(*gap).or_default().push(words.clone());
                    said.entry(words).or_default()[side].push((*gap, *i));
                }
            }
        }
    }
    let uneven = said.iter().filter(|(_, [from, on])| from.len() != on.len());
    let mut odd: Vec<Vec<u8>> = uneven.map(|(words, _)| words.clone()).collect();
    while let Some(words) = odd.pop() {
        for (gap, _) in said.remove(&words).into_iter().flatten().flatten() {
            odd.extend(told.remove(&gap).unwrap_or_default());
        }
    }
    let mut done = HashSet::new();
    for all in said.values() {
        if let ([(from, i)], [(on, j)]) = (&all[0][..], &all[1][..]) {
            to[*i] = Some(*j).filter(|_| lone || from == on && tweaked(&bare(a[*i]), &bare(b[*j])));
            done.extend([(0, *i), (1, *j)]);
        }
    }
    for (side, lines) in gaps.values_mut().flat_map(|g| g.iter_mut().enumerate()) {
        lines.retain(|l| !done.contains(&(side, *l)));
    }
    for [from, on] in gaps.values().filter(|g| g[0].len() * g[1].len() < 1 << 16) {
        let same = |(i, j): (&usize, &usize)| tweaked(a[*i].as_bytes(), b[*j].as_bytes());
        let [was, now] = [(from, &a), (on, &b)].map(|(all, l)| all.iter().map(|i| bare(l[*i])).collect::<Vec<_>>());
        if from.len() == on.len() && from.iter().zip(on).all(same) {
            from.iter().zip(on).for_each(|(i, j)| to[*i] = Some(*j));
            continue;
        }
        for (i, a) in from.iter().zip(&was) {
            let mut fits = on.iter().zip(&now).filter(|(_, b)| lone || tweaked(a, b));
            if let (Some((j, b)), None) = (fits.next(), fits.next())
                && was.iter().filter(|a| lone || tweaked(a, b)).count() == 1
            {
                to[*i] = Some(*j);
            }
        }
    }
    to
}

pub fn steady(old: &Page, new: &Page, rows: &[Option<usize>]) -> bool {
    let (a, b) = (old.lines, new.lines);
    let more = |l: &String| l.trim_start().starts_with('.');
    let kept: Vec<(usize, usize)> = rows.iter().enumerate().filter_map(|(i, j)| Some((i, (*j)?))).collect();
    let whole = (0..a.len()).all(|i| rows[i].is_some() || more(&a[i]))
        && (0..b.len()).all(|j| more(&b[j]) || kept.iter().any(|k| k.1 == j))
        && kept.windows(2).all(|k| k[0].1 < k[1].1)
        && kept.iter().all(|(i, j)| tweaked(&bare(&a[*i]), &bare(&b[*j])));
    let home = |(o, n): (&Clip, &Clip)| {
        let to = (o.home as usize).checked_sub(1).and_then(|i| rows.get(i).copied().flatten());
        o.kind == n.kind && to.is_some_and(|j| j + 1 == n.home as usize)
    };
    whole && old.clips.len() == new.clips.len() && old.clips.iter().zip(new.clips).all(home)
}

pub fn carried(old: &[String], new: &[String], (row, at): (usize, usize)) -> Option<(usize, usize)> {
    let (to, (head, item)) = (rows(old, new)[row]?, old[row].split_at(at));
    let (now, call) = (&new[to], &item[..=item.find('(')?]);
    let at = match now.starts_with(head) {
        true => at,
        false => now.strip_suffix(item)?.len(),
    };
    now[at..].starts_with(call).then_some((to, at))
}

fn alike(a: &Clip, b: &Clip) -> bool {
    let bare = |c: &Clip| Clip {
        start: 0.,
        end: ((c.end - c.start) * 1e6).round(),
        z: 0,
        line: 0,
        home: 0,
        col: 0,
        id: 0,
        ..c.clone()
    };
    (a.kind, &a.label) == (b.kind, &b.label) && bare(a) == bare(b)
}

fn paired(old: &[&Clip], new: &[&Clip], was: &Clip) -> Option<u32> {
    let still = |c: &&&Clip| (c.start - was.start).abs() < 1e-6 && alike(c, was);
    let looks = |c: &&&Clip| alike(c, was);
    let one = |all: &[&Clip], fit: &dyn Fn(&&&Clip) -> bool| {
        let mut all = all.iter().filter(fit);
        all.next().map(|c| c.z).filter(|_| all.next().is_none())
    };
    let both = |fit: &dyn Fn(&&&Clip) -> bool| one(old, fit).and_then(|_| one(new, fit));
    both(&still).or_else(|| both(&looks))
}

pub fn regain(old: &Page, new: &Page, rows: &[Option<usize>], z: u32) -> Option<u32> {
    let was = old.clips.iter().find(|c| c.z == z)?;
    let row = |line: u32| (line as usize).checked_sub(1);
    let to = |line: u32| rows.get(row(line)?).copied().flatten();
    let same = |line: u32| Some(plain(&old.lines[row(line)?]) == plain(&new.lines[to(line)?]));
    let (home, own) = (to(was.home)?, same(was.home)?);
    let kin = |c: &&Clip| c.kind == was.kind && c.home == was.home;
    let olds: Vec<&Clip> = old.clips.iter().filter(kin).collect();
    let on = |c: &&Clip| c.kind == was.kind && row(c.home) == Some(home);
    let news: Vec<&Clip> = new.clips.iter().filter(on).collect();
    if let ([_], [one]) = (&olds[..], &news[..]) {
        let edited = own || one.name() == was.name() || tweaked(&bare(&old.lines[row(was.home)?]), &bare(&new.lines[home]));
        return edited.then_some(one.z);
    }
    let line = to(was.line)?;
    let olds: Vec<&Clip> = olds.into_iter().filter(|c| c.line == was.line).collect();
    let news: Vec<&Clip> = news.into_iter().filter(|c| row(c.line) == Some(line)).collect();
    match (&olds[..], &news[..]) {
        ([_], [one]) => Some(one.z),
        _ if olds.len() == news.len() && own && same(was.line)? => news.get(olds.iter().position(|c| c.z == z)?).map(|c| c.z),
        _ => paired(&olds, &news, was),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{film, scratch, settle, window};
    use gpui::TestAppContext;
    use origami_lang::Timeline;

    fn roll(seed: &mut u64, n: usize) -> usize {
        *seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (*seed >> 33) as usize % n
    }

    fn found(old: &(Vec<String>, Timeline), new: &(Vec<String>, Timeline)) -> Vec<Option<u32>> {
        let [old, new] = [old, new].map(|(lines, tl)| Page { lines, clips: &tl.clips });
        let rows = rows(old.lines, new.lines);
        let steady = steady(&old, &new, &rows);
        let find = |z: u32| if steady { Some(z) } else { regain(&old, &new, &rows, z) };
        (0..old.clips.len() as u32).map(find).collect()
    }

    // among clips that look alike, one edit of the script (a clip removed, added, moved, retimed or cut) leaves the picked
    // clip picked or picks nothing, and never picks another one
    #[test]
    fn never_takes_a_look_alike() {
        let script = scratch("regain").join("edit.js");
        std::fs::write(&script, "").unwrap();
        let seed = &mut 11;
        let make = |seed: &mut u64| {
            let made = [
                "text(\"a\")",
                "rect(300, 200)",
                "rect(300, 200, { color: \"#ff0000\" })",
                "color(\"#112233\")",
            ];
            (made[roll(seed, 4)], 1 + roll(seed, 2), roll(seed, 3) * 2)
        };
        let (mut kept, mut all) = (0, 0);
        for case in 0..1500 {
            let wide = case % 3 > 0;
            let read = |v: &[(usize, (&str, usize, usize))]| {
                let list: Vec<String> = v.iter().map(|(_, (m, f, a))| format!("{m}.for({f}).at({a})")).collect();
                let src = if wide {
                    format!("stack(\n  {},\n)", list.join(",\n  "))
                } else {
                    format!("stack({})", list.join(", "))
                };
                let tl = origami_lang::peek(&script, &src, origami_engine::footprint).unwrap();
                (src.lines().map(String::from).collect::<Vec<_>>(), tl, list)
            };
            let old: Vec<_> = (0..2 + roll(seed, 4)).map(|i| (i, make(seed))).collect();
            let (mut new, i) = (old.clone(), roll(seed, old.len()));
            match roll(seed, 5) {
                0 => drop(new.remove(i)),
                1 => new.insert(i, (9, make(seed))),
                2 => {
                    let one = new.remove(i);
                    new.insert(roll(seed, old.len()), one);
                }
                3 => new[i].1.2 = 7,
                _ => new[i].1.1 = 5,
            }
            let ((a, was, _), (b, now, list)) = (read(&old), read(&new));
            for (z, hit) in found(&(a.clone(), was), &(b.clone(), now)).into_iter().enumerate() {
                let own = new.iter().position(|n| n.0 == z);
                all += own.is_some() as usize;
                let Some(hit) = hit.map(|h| h as usize) else { continue };
                let same = a == b || own.is_some_and(|o| list[o] == list[hit]);
                assert!(own == Some(hit) || same, "clip {z}: {a:#?} {b:#?} {hit}");
                kept += 1;
            }
        }
        assert!(kept * 10 > all * 8, "{kept} of {all}");
    }

    // two captions in a row that swap their words are followed by the words; with a line between them, or when the words
    // changed as well, neither is taken for the other
    #[test]
    fn swapped_words_are_followed() {
        let script = scratch("regain-swap").join("edit.js");
        std::fs::write(&script, "").unwrap();
        let read = |first: &str, between: &str, second: &str| {
            let src =
                format!("stack(\n  caption(\"{first}\").for(1),\n{between}  caption(\"{second}\").for(1).at(1),\n  rect(9, 9).for(2),\n)");
            let tl = origami_lang::peek(&script, &src, origami_engine::footprint).unwrap();
            (src.lines().map(String::from).collect::<Vec<_>>(), tl)
        };
        let far = "  color(\"#111\").for(2),\n";
        for (a, b) in [("it (is) a", "b, or"), ("one", "two")] {
            let got = found(&read(a, "", b), &read(b, "", a));
            assert_eq!((got[0], got[1]), (Some(1), Some(0)), "{a}");
            let got = found(&read(a, far, b), &read(b, far, a));
            assert_eq!((got[0], got[2]), (None, None), "{a}");
        }
        let got = found(&read("it (is) a", "", "b, or"), &read("b, or (so)", "", "it [is] a, b"));
        assert_eq!((got[0], got[1]), (None, None));
    }

    // two shapes or captions that are all given new colours or words in one read keep their places, also when one now has what
    // the other had, and also when other lines swap theirs in the same read
    #[test]
    fn handed_on_words_keep_their_places() {
        let script = scratch("regain-shift").join("edit.js");
        std::fs::write(&script, "").unwrap();
        let rect = |c: &str| format!("rect(9, 9, {{ color: \"{c}\" }}).for(2)");
        let caption = |c: &str| format!("caption(\"{c}\").for(1)");
        let read = |rows: &[String]| {
            let rows: Vec<String> = rows.iter().enumerate().map(|(i, r)| format!("  {r}.at({i}),")).collect();
            let src = format!("stack(\n{}\n)", rows.join("\n"));
            let tl = origami_lang::peek(&script, &src, origami_engine::footprint).unwrap();
            (src.lines().map(String::from).collect::<Vec<_>>(), tl)
        };
        let still = "color(\"#111\").for(3)".to_string();
        for [a, b, c] in [["#f00", "#00f", "#0f0"].map(rect), ["a", "b", "c"].map(caption)] {
            let got = found(&read(&[a.clone(), b.clone()]), &read(&[b.clone(), c.clone()]));
            assert_eq!(got, [Some(0), Some(1)], "{a}");
            let got = found(&read(&[a.clone(), still.clone(), b.clone()]), &read(&[b.clone(), still.clone(), c]));
            assert_eq!(got, [Some(0), Some(1), Some(2)], "{a}");
            let (x, y) = (caption("x"), caption("y"));
            let old = read(&[a.clone(), b.clone(), still.clone(), x]);
            let got = found(&old, &read(&[b, a.clone(), still.clone(), y]));
            assert_eq!(got, [Some(1), Some(0), Some(2), Some(3)], "{a}");
        }
    }

    // a clip picked beside its look-alike is the one delete takes after its move is undone, after its own code is typed over,
    // and after the script changed outside; when it is gone delete takes nothing
    #[gpui::test]
    fn delete_takes_the_edited_clip(cx: &mut TestAppContext) {
        let (view, cx) = window(cx, "regain-delete", "stack(\n  text(\"a\").for(1),\n)");
        let dir = view.update(cx, |o, _| o.script.parent().unwrap().to_path_buf());
        film(&dir.join("v.mp4"), "color=red:s=64x36:r=30:d=3", &[]);
        let red = "  rect(300, 200, { color: \"#ff0000\" }).for(2),";
        let blue = "  rect(300, 200, { color: \"#0000ff\" }).for(2),";
        let (film, moved, plain) = (
            "  video(\"v.mp4\").at(4).scale(0.5),",
            "  video(\"v.mp4\").at(0).scale(0.5),",
            "  video(\"v.mp4\"),",
        );
        let (a, far, b, c) = (
            "  text(\"a\").for(2),",
            "  text(\"a\").for(2).at(5),",
            "  text(\"b\").for(1),",
            "  text(\"c\").for(1),",
        );
        let src = |rows: &[&str]| format!("stack(\n{}\n)", rows.join("\n"));
        for (how, old, new, left) in [
            ("undo", vec![film, plain], vec![moved, plain], vec![plain]),
            (
                "undo",
                vec![red, blue],
                vec!["  rect(300, 200, { color: \"#ff0000\" }).for(3),", blue],
                vec![blue],
            ),
            (
                "typed",
                vec![red, blue],
                vec!["  rect(300, 200, { color: \"#ff0000\" }).for(3),", blue],
                vec![blue],
            ),
            (
                "typed",
                vec![red, blue],
                vec!["  rect(300, 200, { color: \"#ff0000\" }).for(2).at(1),", blue],
                vec![blue],
            ),
            ("outside", vec![red, blue], vec![blue, red], vec![blue]),
            ("outside", vec![a, far, b], vec![far, b, c], vec![far, b, c]),
        ] {
            let lines = |rows: &[&str]| src(rows).lines().map(String::from).collect::<Vec<_>>();
            view.update(cx, |o, _| {
                (o.lines, o.many, o.sel) = (lines(&old), vec![], None);
                o.store();
            });
            settle(&view, cx);
            view.update(cx, |o, _| {
                (o.sel, o.unpicked) = (Some(0), false);
                match how {
                    "undo" => o.change(|o| o.lines = lines(&new)),
                    "typed" => {
                        o.draft(|o| o.lines = lines(&new));
                        o.store();
                    }
                    _ => std::fs::write(&o.script, src(&new)).unwrap(),
                }
            });
            settle(&view, cx);
            if how == "undo" {
                view.update(cx, |o, _| o.undo());
                settle(&view, cx);
            }
            view.update(cx, |o, cx| o.delete(cx));
            settle(&view, cx);
            view.update(cx, |o, _| assert_eq!(o.lines.join("\n"), src(&left), "{how} {old:?} {}", o.note));
        }
    }
}
