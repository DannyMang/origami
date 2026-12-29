use crate::{Origami, shelf::diff};
use std::mem;

type Edit = (usize, usize, Vec<String>);
pub type Rift = (usize, usize, usize);

fn edits(base: &[String], new: &[String]) -> Vec<Edit> {
    let (mut out, mut at, mut open): (Vec<Edit>, _, _) = (vec![], 0, false);
    for (i, j) in diff(base, new) {
        if i.is_some() && j.is_some() {
            (at, open) = (at + 1, false);
            continue;
        }
        if !mem::replace(&mut open, true) {
            out.push((at, at, vec![]));
        }
        let edit = out.last_mut().unwrap();
        at += i.is_some() as usize;
        edit.1 = at;
        edit.2.extend(j.map(|j| new[j].clone()));
    }
    out
}

pub fn merge(base: &[String], mine: &[String], theirs: &[String]) -> (Vec<String>, Vec<Rift>) {
    let (a, b) = (edits(base, mine), edits(base, theirs));
    let (mut out, mut rifts, mut at, mut i, mut j) = (vec![], vec![], 0, 0, 0);
    let side = |edits: &[Edit], lo: usize, hi: usize| {
        let (mut text, mut from) = (vec![], lo);
        for e in edits {
            text.extend_from_slice(&base[from..e.0]);
            text.extend_from_slice(&e.2);
            from = e.1;
        }
        text.extend_from_slice(&base[from..hi]);
        text
    };
    while i < a.len() || j < b.len() {
        let lo = a.get(i).map_or(usize::MAX, |e| e.0).min(b.get(j).map_or(usize::MAX, |e| e.0));
        let (i0, j0, mut hi) = (i, j, lo);
        loop {
            let was = (i, j);
            while let Some(e) = a.get(i).filter(|e| e.0 <= hi) {
                (hi, i) = (hi.max(e.1), i + 1);
            }
            while let Some(e) = b.get(j).filter(|e| e.0 <= hi) {
                (hi, j) = (hi.max(e.1), j + 1);
            }
            if was == (i, j) {
                break;
            }
        }
        out.extend_from_slice(&base[at..lo]);
        let (m, t) = (side(&a[i0..i], lo, hi), side(&b[j0..j], lo, hi));
        if j0 == j || m == t {
            out.extend(m);
        } else if i0 == i {
            out.extend(t);
        } else {
            rifts.push((out.len(), m.len(), t.len()));
            out.extend(m);
            out.extend(t);
        }
        at = hi;
    }
    out.extend_from_slice(&base[at..]);
    (out, rifts)
}

impl Origami {
    pub fn mine(&self) -> impl Iterator<Item = &String> {
        let theirs = |row: usize| self.rifts.iter().any(|r| (r.0 + r.1..r.0 + r.1 + r.2).contains(&row));
        self.lines.iter().enumerate().filter(move |l| !theirs(l.0)).map(|l| l.1)
    }

    pub fn reconcile(&mut self, base: Vec<String>, mine: Vec<String>, theirs: Vec<String>) {
        let (lines, rifts) = merge(&base, &mine, &theirs);
        (self.clash, self.dirty, self.rifted) = (!rifts.is_empty(), lines != theirs || !rifts.is_empty(), rifts.len());
        if self.rifts.is_empty() && lines != mine {
            self.past.push(mine.clone());
            self.future.clear();
        }
        (self.agreed, self.origin) = if rifts.is_empty() { (theirs, vec![]) } else { (base, mine) };
        (self.lines, self.rifts) = (lines, rifts);
        if let Some(first) = self.rifts.first().copied() {
            self.reveal(first.0);
        }
    }

    pub fn disk(&self) -> Vec<String> {
        let text = origami_lang::load(&self.script).unwrap_or_default();
        text.lines().map(String::from).collect()
    }

    pub fn stay(&mut self) {
        self.lines = self.mine().cloned().collect();
        if !self.rifts.is_empty() {
            self.agreed = self.disk();
        }
        self.rifts.clear();
        self.clash = false;
    }

    pub fn accept(&mut self, mine: bool, theirs: bool) {
        if self.rifts.is_empty() {
            return;
        }
        let (at, m, t) = self.rifts.remove(0);
        let gone = match (mine, theirs) {
            (true, true) => 0..0,
            (true, false) => at + m..at + m + t,
            _ => at..at + m,
        };
        for r in &mut self.rifts {
            r.0 -= gone.len();
        }
        self.lines.drain(gone);
        match self.rifts.first() {
            Some(next) => self.reveal(next.0),
            None => {
                self.agreed = self.disk();
                (self.clash, self.dirty) = (false, self.lines != self.agreed);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::merge;
    use crate::tests::window;
    use gpui::{TestAppContext, VisualTestContext};
    use std::fs;

    fn lines(s: &str) -> Vec<String> {
        s.split(' ').filter(|l| !l.is_empty()).map(String::from).collect()
    }

    // changes to different lines merge silently; changes to the same lines keep both sides, mine first, for review
    #[test]
    fn merges_three_ways() {
        let run = |base, mine, theirs| {
            let (out, rifts) = merge(&lines(base), &lines(mine), &lines(theirs));
            (out.join(" "), rifts)
        };
        assert_eq!(run("a b c d e", "a B c d e", "a b c D e"), ("a B c D e".into(), vec![]));
        assert_eq!(run("a b c", "a b c", "a x c y"), ("a x c y".into(), vec![]));
        assert_eq!(run("a b c", "a x c", "a x c"), ("a x c".into(), vec![]));
        assert_eq!(run("a b c", "a M c", "a T c"), ("a M T c".into(), vec![(1, 1, 1)]));
        assert_eq!(run("a b c d", "a M c d", "a b T d"), ("a M c b T d".into(), vec![(1, 2, 2)]));
        assert_eq!(run("a b c", "a c", "a T1 T2 c"), ("a T1 T2 c".into(), vec![(1, 0, 2)]));
        assert_eq!(run("a c", "a m c", "a t c"), ("a m t c".into(), vec![(1, 1, 1)]));
        assert_eq!(
            run("a b c d e f g", "a M c d e N g", "a T c X e U g"),
            ("a M T c X e N U g".into(), vec![(1, 1, 1), (6, 1, 1)])
        );
        assert_eq!(run("", "m", "t"), ("m t".into(), vec![(0, 1, 1)]));
        assert_eq!(run("a b", "", "a b c"), ("a b c".into(), vec![(0, 0, 3)]));
    }

    // a script changed on disk while you have unsaved edits merges in its other lines,
    // shows both sides where the same line changed, and ends on the side you accept
    #[gpui::test]
    fn disk_changes_merge_into_unsaved_code(cx: &mut TestAppContext) {
        let (view, cx) = window(cx, "merge", "color(\"#000\").for(1)\n// b\n// c\n// d\n");
        let path = view.update(cx, |o, _| o.script.clone());
        let put = |cx: &mut VisualTestContext, tail: &str| {
            fs::write(&path, format!("color(\"#000\").for(1)\n{}\n", tail.replace(' ', "\n"))).unwrap();
            cx.run_until_parked();
            view.update(cx, |o, cx| o.watch(cx));
            cx.run_until_parked();
            view.update(cx, |o, _| (o.lines[1..].join(" "), o.rifts.clone(), o.clash, o.dirty))
        };
        put(cx, "//b //c //d");
        view.update(cx, |o, _| o.draft(|o| o.lines[1] = "//B".into()));
        assert_eq!(put(cx, "//b //c //D"), ("//B //c //D".into(), vec![], false, true));
        assert_eq!(put(cx, "//X //c //D"), ("//B //X //c //D".into(), vec![(1, 1, 1)], true, true));
        view.update(cx, |o, _| {
            o.draft(|o| o.lines.clear());
            o.undo();
            assert_eq!((o.lines.len(), o.text().lines().count()), (5, 4));
        });
        assert_eq!(put(cx, "//X //c //E"), ("//B //X //c //E".into(), vec![(1, 1, 1)], true, true));
        view.update(cx, |o, _| {
            o.accept(false, true);
            assert_eq!(
                (o.lines[1..].join(" "), o.rifts.len(), o.clash, o.dirty),
                ("//X //c //E".into(), 0, false, false)
            );
            o.undo();
            assert_eq!(o.lines[1..].join(" "), "//B //c //D");
        });
    }

    // saving twice and typing on, before the script has run again, is not a conflict with your own save
    #[gpui::test]
    fn your_own_save_is_no_conflict(cx: &mut TestAppContext) {
        let (view, cx) = window(cx, "merge-own", "color(\"#000\").for(1)\n// b\n");
        view.update(cx, |o, cx| o.watch(cx));
        cx.run_until_parked();
        view.update(cx, |o, cx| {
            for text in ["// bc", "// bcd"] {
                o.draft(|o| o.lines[1] = text.into());
                o.store();
            }
            o.draft(|o| o.lines[1] = "// bcde".into());
            o.watch(cx);
        });
        cx.run_until_parked();
        let shown = view.update(cx, |o, _| (o.lines[1..].join(" "), o.rifts.clone(), o.clash, o.dirty));
        assert_eq!(shown, ("// bcde".into(), vec![], false, true));
    }

    // a save never overwrites a change another program made while the script was still running:
    // it waits, and the two are merged once the run ends, or shown as a conflict
    #[gpui::test]
    fn saves_wait_for_unseen_changes(cx: &mut TestAppContext) {
        for (mine, theirs, want) in [
            ("// B", "// b\n// c\n// D", ("// B // c // D", 0, true)),
            ("// B", "// X\n// c\n// d", ("// B // X // c // d", 1, true)),
        ] {
            let (view, cx) = window(cx, "merge-unseen", "color(\"#000\").for(1)\n// b\n// c\n// d\n");
            let path = view.update(cx, |o, _| o.script.clone());
            view.update(cx, |o, cx| o.watch(cx));
            cx.run_until_parked();
            let disk = format!("color(\"#000\").for(1)\n{theirs}\n");
            view.update(cx, |o, cx| {
                o.reading = true;
                fs::write(&path, &disk).unwrap();
                o.watch(cx);
                for _ in 0..2 {
                    o.change(|o| o.lines[1] = mine.into());
                    o.store();
                    assert_eq!((fs::read_to_string(&path).unwrap(), o.dirty), (disk.clone(), true));
                }
                o.reading = false;
                o.watch(cx);
            });
            cx.run_until_parked();
            view.update(cx, |o, _| {
                assert_eq!((o.lines[1..].join(" ").as_str(), o.rifts.len(), o.dirty), want);
                o.stay();
                o.store();
                assert!(!o.dirty);
                assert_eq!(fs::read_to_string(&path).unwrap(), o.text());
            });
        }
    }

    // with reloading turned off, a change on disk while you have unsaved code asks which to keep and changes nothing,
    // and your own save is still no conflict
    #[gpui::test]
    fn changes_ask_when_reloading_is_off(cx: &mut TestAppContext) {
        let (view, cx) = window(cx, "merge-ask", "color(\"#000\").for(1)\n// b\n// c\n");
        let path = view.update(cx, |o, _| o.script.clone());
        view.update(cx, |o, cx| o.watch(cx));
        cx.run_until_parked();
        view.update(cx, |o, cx| {
            o.prefs.reload = false;
            o.draft(|o| o.lines[1] = "// bc".into());
            o.store();
            o.draft(|o| o.lines[1] = "// bcd".into());
            o.watch(cx);
        });
        cx.run_until_parked();
        let shown = |cx: &mut VisualTestContext| view.update(cx, |o, _| (o.lines[1..].join(" "), o.rifts.len(), o.clash, o.dirty));
        assert_eq!(shown(cx), ("// bcd // c".into(), 0, false, true));
        fs::write(&path, "color(\"#000\").for(1)\n// bc\n// theirs\n").unwrap();
        view.update(cx, |o, cx| o.watch(cx));
        cx.run_until_parked();
        assert_eq!(shown(cx), ("// bcd // c".into(), 0, true, true));
    }

    // a conflict where you deleted a line that changed on disk stays open, and keeping yours saves the deletion
    #[gpui::test]
    fn conflicts_stay_unsaved(cx: &mut TestAppContext) {
        let (view, cx) = window(cx, "merge-gone", "color(\"#000\").for(1)\n// b\n// c\n");
        let path = view.update(cx, |o, _| o.script.clone());
        let put = |cx: &mut VisualTestContext, tail: &str| {
            fs::write(&path, format!("color(\"#000\").for(1)\n{}\n", tail.replace(' ', "\n"))).unwrap();
            cx.run_until_parked();
            view.update(cx, |o, cx| o.watch(cx));
            cx.run_until_parked();
            view.update(cx, |o, _| (o.lines[1..].join(" "), o.rifts.clone(), o.clash, o.dirty))
        };
        put(cx, "//b //c");
        view.update(cx, |o, _| o.draft(|o| drop(o.lines.remove(1))));
        assert_eq!(put(cx, "//X //c"), ("//X //c".into(), vec![(1, 0, 1)], true, true));
        assert_eq!(put(cx, "//Y //c"), ("//Y //c".into(), vec![(1, 0, 1)], true, true));
        view.update(cx, |o, _| {
            o.accept(true, false);
            o.store();
        });
        assert_eq!(fs::read_to_string(&path).unwrap(), "color(\"#000\").for(1)\n//c\n");
    }
}
