use crate::{
    Origami,
    adjust::{Dye, Held, Hold, Sets},
    clip::uneven,
    edit::same,
    keys::pressed,
    land::Part,
    mouse::{Edge, Grab},
};
use gpui::{Context, KeyDownEvent, Window};
use origami_engine::footprint;
use origami_lang::{Clip, peek};
use std::{future::Future, mem, path::PathBuf, rc::Rc};

pub type Verdict = Box<dyn FnOnce(&mut Origami, &mut Context<Origami>)>;

pub enum Act {
    Delete,
    Excise,
    Copy(bool),
    Split,
    Trim(bool),
    Cut(Option<bool>, Box<Clip>, f64),
    Twin,
    Mix,
    Every,
    Lay,
    Dress,
    Detach,
    Shift(f64),
    Put(PathBuf, Part),
    Undo,
    Adjust(Hold, Sets),
    Length(Hold, f64),
    Dye(Hold, usize, Dye),
    Face(Hold, String),
    Frame(&'static str, usize),
    Key(KeyDownEvent),
}

impl Act {
    pub fn firm(&self) -> bool {
        matches!(
            self,
            Act::Adjust(..) | Act::Length(..) | Act::Dye(..) | Act::Face(..) | Act::Frame(..)
        )
    }
}

fn alike(c: &Clip, (was, old): (&[Clip], &[String]), (now, new): (&[Clip], &[String])) -> Option<Clip> {
    let (head, tail) = same(old, new);
    let row = |line: u32| match line as usize > head && line as usize > old.len() - tail {
        true => line as usize + new.len() - old.len(),
        false => line as usize,
    };
    let near = |a: f64, b: f64| (a - b).abs() < 1e-6;
    let like = |o: &&Clip| {
        let times = near(o.start, c.start) && near(o.end, c.end) && near(o.src_in, c.src_in) && near(o.speed, c.speed);
        times && (o.kind, o.reverse, &o.src, &o.label) == (c.kind, c.reverse, &c.src, &c.label)
    };
    let place = (row(c.home), row(c.line));
    let before: Vec<&Clip> = was.iter().filter(|o| (o.home, o.line) == (c.home, c.line)).filter(like).collect();
    let after = now.iter().filter(|o| (o.home as usize, o.line as usize) == place);
    let after: Vec<&Clip> = after.filter(like).collect();
    let nth = before.iter().position(|o| o.z == c.z).filter(|_| before.len() == after.len())?;
    let made = |all: &[Clip], c: &Clip| all.iter().filter(|o| (o.home, o.line, o.col) == (c.home, c.line, c.col)).count();
    (made(was, c) == made(now, after[nth])).then(|| after[nth].clone())
}

impl Origami {
    fn weigh<T: Send + 'static>(
        &mut self,
        cx: &mut Context<Self>,
        work: impl Future<Output = T> + Send + 'static,
        done: impl FnOnce(&mut Self, T, &mut Context<Self>) + 'static,
    ) {
        self.checks += 1;
        let spurned = self.spurned;
        Self::job(cx, work, move |this, found, cx| {
            let verdict = move |this: &mut Self, cx: &mut Context<Self>| {
                if this.spurned == spurned {
                    done(this, found, cx);
                }
            };
            this.verdicts.push(Box::new(verdict));
            if !this.parting {
                this.answered(true, cx);
            }
        });
    }

    pub fn answered(&mut self, stays: bool, cx: &mut Context<Self>) {
        self.parting = false;
        if !stays {
            self.spurned += 1;
            self.later.clear();
            (self.drag, self.edging) = (None, None);
        }
        for verdict in mem::take(&mut self.verdicts) {
            self.checks -= 1;
            self.tried(true, |this| verdict(this, cx));
        }
        cx.notify();
    }

    fn tried(&mut self, counts: bool, act: impl FnOnce(&mut Self)) {
        let (lines, note) = (self.lines.clone(), self.note.clone());
        act(self);
        let stuck = counts && self.lines == lines && self.note != note && !self.note.is_empty();
        if let Some(why) = self.refused.as_mut().filter(|_| stuck) {
            why.clone_from(&self.note);
        }
    }

    pub fn queued(&self) -> bool {
        !self.later.is_empty() || self.checks > 0
    }

    pub fn pending(&self) -> bool {
        self.queued() && !self.adding()
    }

    pub fn waits(&self) -> bool {
        self.queued() || self.adding() || self.behind() && self.err.is_empty()
    }

    pub fn unread(&self, verb: &str) -> String {
        match self.err.is_empty() {
            true => format!("the script is still being read, {verb} again in a moment"),
            false => self.err.clone(),
        }
    }

    pub fn park(&mut self, act: Act) {
        let types = |a: &Act| match a {
            Act::Key(e) if !e.keystroke.modifiers.platform => match pressed(&e.keystroke) {
                k if self.mouse => self.prefs.plain(&k) == "t",
                k => k == "t",
            },
            _ => false,
        };
        let room = if types(&act) || self.later.iter().any(types) { 512 } else { 16 };
        if self.later.len() < room {
            self.later.push(act);
        }
    }

    pub fn act(&mut self, act: Act, cx: &mut Context<Self>) {
        if self.waits() {
            return self.park(act);
        }
        match act {
            Act::Split | Act::Trim(_) if self.dirty => self.unless_typed(act, cx),
            Act::Delete => self.delete(cx),
            Act::Excise => self.excise(cx),
            Act::Copy(cut) => self.copy(cut, cx),
            Act::Split => self.split(),
            Act::Trim(head) => self.trim(head, cx),
            Act::Cut(head, ..) if self.dirty => self.uncut(head),
            Act::Cut(head, c, t) => self.cut_at(head, &c, t, cx),
            Act::Twin => self.twin(),
            Act::Mix => self.mix(cx),
            Act::Every => self.every(),
            Act::Lay => self.lay(cx),
            Act::Dress => self.dress(cx),
            Act::Detach => self.detach(cx),
            Act::Shift(dt) => self.shift(dt),
            Act::Put(path, part) => self.put_down(path, part, cx),
            Act::Undo => self.undo(),
            Act::Adjust(held, sets) => self.obey(held, sets),
            Act::Length(held, secs) => self.measured(held, secs, cx),
            Act::Dye(held, i, dye) => self.infuse(held, i, dye),
            Act::Face(held, name) => self.reface(held, name),
            Act::Frame(what, n) => self.reframe(what, n),
            Act::Key(_) => {}
        }
    }

    fn unless_typed(&mut self, act: Act, cx: &mut Context<Self>) {
        self.note.clear();
        let (head, c) = match act {
            Act::Trim(head) => (Some(head), self.holder().cloned()),
            _ => (None, self.struck().cloned()),
        };
        let Some(c) = c else {
            return self.slice(head, None, cx);
        };
        let (script, was, old, t) = (self.script.clone(), self.lines.clone(), self.agreed.clone(), self.t);
        let (file, text, tl, new) = (script.clone(), was.join("\n"), self.tl.clone(), was.clone());
        self.unpicked = false;
        let work = async move { peek(&file, &text, footprint).map(|now| (alike(&c, (&tl.clips, &old), (&now.clips, &new)), c)) };
        self.weigh(cx, work, move |this, found, cx| {
            match found {
                _ if this.script != script || this.lines != was => this.uncut(head),
                Ok((Some(_), c)) if this.dirty => this.cut_at(head, &c, t, cx),
                Ok((Some(c), _)) => this.later.insert(0, Act::Cut(head, c.into(), t)),
                Ok((None, c)) => this.note = this.typed_over(&c, if head.is_some() { "trim" } else { "split" }),
                Err(e) => this.note = format!("nothing changed, the script would stop: {e}"),
            }
            cx.notify();
        });
    }

    fn typed_over(&self, c: &Clip, verb: &str) -> String {
        match self.sure() < usize::MAX {
            true => uneven(c, verb),
            false => "save the script first: this clip has unsaved changes".into(),
        }
    }

    pub fn vouch(&mut self, cx: &mut Context<Self>) {
        if !self.dirty || !self.rifts.is_empty() || !matches!(self.drag, Some((Grab::Left | Grab::Right, ..))) {
            return;
        }
        self.edging = Some(Edge::Waits);
        let (script, was, old, tl) = (self.script.clone(), self.lines.clone(), self.agreed.clone(), self.tl.clone());
        let (file, text) = (script.clone(), was.join("\n"));
        self.weigh(cx, async move { peek(&file, &text, footprint) }, move |this, now, cx| {
            let held = matches!(this.edging, Some(Edge::Waits));
            let (free, (grab, c, t0, dt)) = match (this.edging.take(), this.drag.take()) {
                (Some(Edge::Waits), Some(drag)) => (true, drag),
                (Some(Edge::LetGo(grab, c, dt)), None) => (this.slip.is_none(), (grab, c, 0., dt)),
                (Some(Edge::LetGo(grab, c, dt)), other) => {
                    this.drag = other;
                    (false, (grab, c, 0., dt))
                }
                kept => return (this.edging, this.drag) = kept,
            };
            let own = tl.clips.iter().find(|o| o.z == c.z);
            let why = match now {
                _ if !free || this.script != script || this.lines != was => {
                    Some("the script changed meanwhile, so nothing was trimmed".into())
                }
                Err(e) => Some(format!("nothing changed, the script would stop: {e}")),
                Ok(now) => match own.and_then(|c| alike(c, (&tl.clips, &old), (&now.clips, &was))) {
                    Some(_) => None,
                    None => Some(this.typed_over(&c, "trim")),
                },
            };
            match why {
                Some(why) => {
                    if dt != 0. {
                        this.note.clone_from(&why);
                    }
                    this.edging = Some(Edge::Barred(why)).filter(|_| held);
                }
                None if dt != 0. && !this.locked() => {
                    this.base.clone_from(&was);
                    this.reshape(&grab, &c, dt);
                    this.store();
                    if !held && this.lines != was {
                        this.log(was);
                    }
                }
                None => {}
            }
            if held {
                this.drag = Some((grab, c, t0, dt));
            }
            cx.notify();
        });
    }

    fn measured(&mut self, held: Hold, secs: f64, cx: &mut Context<Self>) {
        if !self.dirty {
            return self.relength(held, secs);
        }
        let Some(c) = self.grasped(held).and_then(|all| all.into_iter().next()) else {
            return;
        };
        let (script, was, old, held) = (
            self.script.clone(),
            self.lines.clone(),
            self.agreed.clone(),
            Rc::new(Held {
                tl: self.tl.clone(),
                all: vec![c.clone()],
            }),
        );
        let (file, text, tl, new) = (script.clone(), was.join("\n"), self.tl.clone(), was.clone());
        let work = async move { peek(&file, &text, footprint).map(|now| (alike(&c, (&tl.clips, &old), (&now.clips, &new)), c)) };
        self.weigh(cx, work, move |this, found, cx| {
            match found {
                _ if this.script != script || this.lines != was => {
                    this.note = "the script changed meanwhile, so the length stays as it was".into();
                }
                _ if !this.dirty => this.later.insert(0, Act::Length(Some(held), secs)),
                Ok((Some(now), c)) => {
                    this.strange &= now.z != c.z;
                    this.relength(Some(held), secs);
                }
                Ok((None, c)) => this.note = this.typed_over(&c, "trim"),
                Err(e) => this.note = format!("nothing changed, the script would stop: {e}"),
            }
            cx.notify();
        });
    }

    fn uncut(&mut self, head: Option<bool>) {
        let done = if head.is_some() { "trimmed" } else { "split" };
        self.note = format!("the script changed meanwhile, so nothing was {done}");
    }

    fn slice(&mut self, head: Option<bool>, c: Option<Clip>, cx: &mut Context<Self>) {
        match head {
            Some(head) => self.crop(head, c, cx),
            None => self.cleave(c),
        }
    }

    fn cut_at(&mut self, head: Option<bool>, c: &Clip, t: f64, cx: &mut Context<Self>) {
        let same =
            |o: &&Clip| (o.z, o.home, o.line, o.start, o.end, &o.src, &o.label) == (c.z, c.home, c.line, c.start, c.end, &c.src, &c.label);
        let Some(c) = self.tl.clips.iter().find(same).cloned() else {
            return self.uncut(head);
        };
        let (now, loose) = (mem::replace(&mut self.t, t), self.unpicked);
        self.slice(head, Some(c), cx);
        (self.t, self.unpicked) = (now, loose);
        self.follow = self.follow.take().filter(|_| !loose);
    }

    pub fn resume(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.reading || self.checks > 0 || self.parting {
            return;
        }
        let mut rest = mem::take(&mut self.later).into_iter().peekable();
        while let Some(act) = rest.next_if(|a| !self.waits() || self.words.is_some() && matches!(a, Act::Key(_))) {
            self.tried(!matches!(act, Act::Copy(false)), |this| match act {
                Act::Key(e) if !this.posed() => this.key(&e, window, cx),
                Act::Cut(..) => this.act(act, cx),
                Act::Undo => this.undo(),
                Act::Adjust(held, sets) => this.obey(held, sets),
                Act::Length(held, secs) => this.measured(held, secs, cx),
                Act::Dye(held, i, dye) => this.infuse(held, i, dye),
                Act::Face(held, name) => this.reface(held, name),
                Act::Frame(what, n) => this.reframe(what, n),
                act if !this.full && !this.field() && !this.posed() => this.act(act, cx),
                _ => {}
            });
        }
        self.later.extend(rest);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::settle;
    use gpui::{Entity, KeyDownEvent, TestAppContext, VisualTestContext};

    const SRC: &str = "stack(\n  text(\"a\").for(2),\n  text(\"b\").for(2).at(3),\n)";

    fn reset(view: &Entity<Origami>, cx: &mut VisualTestContext, src: &str) {
        settle(view, cx);
        view.update(cx, |o, _| {
            (o.lines, o.past, o.t) = (src.lines().map(String::from).collect(), Default::default(), 0.5);
            o.store();
        });
        settle(view, cx);
        view.update(cx, |o, _| (o.sel, o.many, o.unpicked) = (Some(0), vec![], false));
    }

    fn done(view: &Entity<Origami>, cx: &mut VisualTestContext) -> Vec<String> {
        for _ in 0..18 {
            settle(view, cx);
        }
        view.update(cx, |o, _| {
            assert!(o.later.is_empty(), "{} waiting: {} {} {:?}", o.later.len(), o.note, o.err, o.lines);
            o.lines.clone()
        })
    }

    // a press that comes while the timeline is behind the code is kept and done once the script is read, in order
    // and on what is then selected: three duplicates line up, a split, two steps and a split cut twice, held nudges all
    // count, and an undo takes back the last press still waiting; Escape forgets them, and at most 16 are kept
    #[gpui::test]
    fn presses_wait_their_turn(cx: &mut TestAppContext) {
        let script = crate::tests::scratch("later-order").join("edit.js");
        std::fs::write(&script, SRC).unwrap();
        let (view, cx) = crate::tests::shown(cx, true, |o, cx| o.open(script, cx));
        let copies = |lines: &[String]| lines.iter().filter(|l| l.contains("text(\"a\")")).count();
        reset(&view, cx, SRC);
        cx.simulate_keystrokes("cmd-d cmd-d cmd-d");
        assert_eq!(
            view.update(cx, |o, _| (copies(&o.lines), o.later.len(), o.note.clone())),
            (2, 2, "duplicated \u{b7} dissolve is \u{2318}T".into())
        );
        let lines = done(&view, cx);
        assert_eq!(
            lines[1..5],
            [
                "  text(\"a\").for(2),",
                "  text(\"a\").for(2).at(2),",
                "  text(\"a\").for(2).at(4),",
                "  text(\"a\").for(2).at(6),"
            ]
        );
        assert_eq!(view.update(cx, |o, _| o.past.len()), 3);
        reset(&view, cx, SRC);
        cx.simulate_keystrokes("s right right s");
        let lines = done(&view, cx);
        assert!(copies(&lines) == 3 && lines[2].contains(".for(0.06"), "{lines:?}");
        reset(&view, cx, SRC);
        cx.simulate_keystrokes("cmd-d cmd-d cmd-d cmd-z");
        assert_eq!(copies(&done(&view, cx)), 3);
        reset(&view, cx, SRC);
        cx.simulate_keystrokes("cmd-d cmd-d escape");
        assert_eq!(copies(&done(&view, cx)), 2);
        reset(&view, cx, SRC);
        view.update(cx, |o, cx| {
            for _ in 0..40 {
                o.act(Act::Shift(1. / 30.), cx);
            }
            assert_eq!(o.later.len(), 16);
        });
        done(&view, cx);
        assert_eq!(
            view.update(cx, |o, _| (o.past.len(), (o.tl.clips[0].start * 30.).round())),
            (17, 17.)
        );
    }

    // the three presses that once changed a clip that was not selected: duplicate, undo, duplicate copies the
    // first clip again; paste, duplicate copies the pasted clip; delete, delete on pieces with one name removes
    // only the selected ones; and with an error in the script nothing waits and the note is the error
    #[gpui::test]
    fn waiting_presses_keep_to_the_selection(cx: &mut TestAppContext) {
        let script = crate::tests::scratch("later-safe").join("edit.js");
        std::fs::write(&script, SRC).unwrap();
        let (view, cx) = crate::tests::shown(cx, true, |o, cx| o.open(script, cx));
        reset(&view, cx, SRC);
        view.update(cx, |o, cx| o.act(Act::Twin, cx));
        settle(&view, cx);
        view.update(cx, |o, cx| {
            o.undo();
            o.act(Act::Twin, cx);
            assert_eq!(o.later.len(), 1);
        });
        assert_eq!(
            done(&view, cx)[1..4],
            [
                "  text(\"a\").for(2),",
                "  text(\"a\").for(2).at(2),",
                "  text(\"b\").for(2).at(3),"
            ]
        );
        reset(&view, cx, SRC);
        view.update(cx, |o, cx| {
            o.act(Act::Copy(false), cx);
            o.t = 3.5;
            o.act(Act::Lay, cx);
            o.act(Act::Twin, cx);
        });
        assert_eq!(
            done(&view, cx)[3..5],
            ["  text(\"a\").for(2).at(3.5),", "  text(\"a\").for(2).at(5.5),"]
        );
        let pieces = "cat(\n  text(\"p\").for(1),\n  text(\"p\").for(2),\n  text(\"p\").for(3),\n  text(\"p\").for(4),\n  text(\"p\").for(5),\n  text(\"p\").for(6),\n)";
        reset(&view, cx, pieces);
        view.update(cx, |o, cx| {
            (o.many, o.sel) = (vec![1, 2], Some(2));
            o.act(Act::Delete, cx);
            o.act(Act::Delete, cx);
        });
        let left = pieces.replace("  text(\"p\").for(2),\n  text(\"p\").for(3),\n", "");
        assert_eq!(done(&view, cx).join("\n"), left);
        reset(&view, cx, SRC);
        view.update(cx, |o, _| {
            o.lines[1] = "  text(\"a\").for(2,".into();
            o.store();
        });
        settle(&view, cx);
        view.update(cx, |o, cx| {
            o.act(Act::Twin, cx);
            assert!(o.later.is_empty() && !o.err.is_empty() && o.note == o.err, "{} / {}", o.note, o.err);
        });
    }

    type End = (Vec<String>, Option<u32>, Vec<u32>, bool, bool);

    fn run(view: &Entity<Origami>, cx: &mut VisualTestContext, src: &str, pick: &[u32], keys: &str, slow: bool) -> End {
        reset(view, cx, src);
        view.update(cx, |o, _| {
            (o.sel, o.full, o.mode, o.player) = (pick.last().copied(), false, crate::Mode::Normal, None);
            o.many = pick.iter().copied().filter(|_| pick.len() > 1).collect();
        });
        let calm = |cx: &mut VisualTestContext| {
            for _ in 0..40 {
                settle(view, cx);
                if view.update(cx, |o, _| !o.waits()) {
                    break;
                }
            }
        };
        let key = |k: &str| KeyDownEvent {
            keystroke: gpui::Keystroke::parse(k).unwrap(),
            is_held: false,
        };
        match slow {
            true => keys.split(' ').for_each(|k| {
                view.update_in(cx, |o, window, cx| o.key(&key(k), window, cx));
                calm(cx);
            }),
            false => view.update_in(cx, |o, window, cx| keys.split(' ').for_each(|k| o.key(&key(k), window, cx))),
        }
        calm(cx);
        view.update(cx, |o, _| {
            assert!(
                o.later.is_empty() && o.checks == 0 && o.err.is_empty(),
                "{keys}: {} {}",
                o.later.len(),
                o.err
            );
            (o.lines.clone(), o.sel, o.many.clone(), o.full, o.mode == crate::Mode::Normal)
        })
    }

    // keys pressed faster than the script is read end in the same script, selection and mode as the same keys
    // pressed one by one with a wait after each, also when a delete is still being checked in the background and
    // when a key ahead in the line opens full screen or the command line
    #[gpui::test]
    fn quick_keys_match_slow_ones(cx: &mut TestAppContext) {
        let script = crate::tests::scratch("later-table").join("edit.js");
        std::fs::write(&script, SRC).unwrap();
        let (view, cx) = crate::tests::shown(cx, true, |o, cx| o.open(script, cx));
        let texts: String = (0..9).map(|i| format!("  text(\"c{i}\").for(1).at({i}),\n")).collect();
        let nine = format!("stack(\n{texts})");
        let mixed = "stack(\n  cat(\n    color('#111').for(2),\n    dissolve(1),\n    color('#222').for(2),\n    color('#333').for(2),\n  ),\n  text(\"t\").for(1).at(6),\n)";
        let table: [(&str, &[u32], &[&str]); 3] = [
            (
                &nine,
                &[0],
                &[
                    "shift-backspace cmd-d",
                    "shift-backspace shift-backspace",
                    "shift-backspace backspace",
                    "cmd-d shift-backspace cmd-d",
                    "cmd-d cmd-d f backspace",
                    "cmd-d cmd-d : backspace",
                    "cmd-d cmd-d cmd-z",
                    "cmd-d cmd-d cmd-z cmd-shift-z",
                    "shift-backspace cmd-z",
                    "shift-backspace cmd-z cmd-d",
                    "shift-backspace cmd-z cmd-z",
                    "s right right s",
                    "s right right s cmd-z backspace",
                    "cmd-c cmd-v cmd-d",
                    "cmd-x cmd-v cmd-v",
                    "cmd-d end cmd-v",
                    "cmd-d f f backspace",
                    "backspace cmd-z shift-backspace",
                ],
            ),
            (
                &nine,
                &[1, 2],
                &[
                    "backspace backspace",
                    "shift-backspace cmd-d",
                    "cmd-d shift-backspace",
                    "shift-backspace cmd-z cmd-d",
                    "cmd-x cmd-v backspace",
                ],
            ),
            (
                mixed,
                &[3],
                &[
                    "backspace cmd-d",
                    "backspace backspace",
                    "backspace cmd-z cmd-d",
                    "shift-backspace cmd-d",
                    "cmd-d backspace cmd-d",
                ],
            ),
        ];
        for (src, pick, all) in table {
            for keys in all {
                let quick = run(&view, cx, src, pick, keys, false);
                assert_eq!(quick, run(&view, cx, src, pick, keys, true), "{keys}");
            }
        }
        let gone = run(&view, cx, &nine, &[0], "shift-backspace cmd-d", false).0;
        assert!(!gone.iter().any(|l| l.contains("\"c0\"")) && gone.len() == 11, "{gone:?}");
    }

    // a clip clicked after a delete, duplicate, split, paste or move is the one Delete takes after undo and redo, or Delete
    // takes nothing, among clips that look alike, with and without a wait after each step and with a click before the
    // delete is read; redo of a duplicate or split picks the new half of the clip as before; without a click the deleted
    // clip is picked again by undo, and nothing is after redo
    #[gpui::test]
    fn undo_keeps_the_pick(cx: &mut TestAppContext) {
        let script = crate::tests::scratch("later-undo").join("edit.js");
        std::fs::write(&script, SRC).unwrap();
        let (view, cx) = crate::tests::shown(cx, true, |o, cx| o.open(script, cx));
        let rows = [
            "  text(\"a\").for(2),",
            "  text(\"b\").for(2),",
            "  text(\"a\").for(2).at(5),",
            "  text(\"b\").for(2),",
            "  text(\"c\").for(2).at(8),",
        ];
        let src = format!("stack(\n{}\n)", rows.join("\n"));
        let make = |cx: &mut VisualTestContext, how: &str, on: usize| {
            view.update(cx, |o, cx| {
                o.single(on as u32);
                o.t = o.tl.clips[on].start + 1.;
                match how {
                    "delete" => o.act(Act::Delete, cx),
                    "close" => o.act(Act::Excise, cx),
                    "duplicate" => o.act(Act::Twin, cx),
                    "split" => o.act(Act::Split, cx),
                    "move" => o.act(Act::Shift(1.), cx),
                    _ => {
                        o.act(Act::Copy(false), cx);
                        o.act(Act::Lay, cx);
                    }
                }
            })
        };
        let (mut kept, mut all) = (0, 0);
        for how in ["delete", "close", "duplicate", "split", "paste", "move"] {
            for (on, back, slow, soon) in (0..24).map(|i| ([0, 1, 3][i / 8], i & 1 > 0, i & 2 > 0, i & 4 > 0)) {
                if soon && !(back && matches!(how, "delete" | "close")) {
                    continue;
                }
                for pick in 0..rows.len() + 1 {
                    reset(&view, cx, &src);
                    make(cx, how, on);
                    if !soon {
                        done(&view, cx);
                    }
                    if !back {
                        view.update(cx, |o, _| o.undo());
                        done(&view, cx);
                    }
                    let Some(own) = view.update(cx, |o, _| {
                        let c = o.tl.clips.get(pick)?.clone();
                        o.single(c.z);
                        let line = &o.pages[0][c.line as usize - 1];
                        Some(rows.iter().find(|r| *r == line).unwrap_or(&rows[on]).to_string())
                    }) else {
                        continue;
                    };
                    if soon && (own == rows[on] || slow) {
                        done(&view, cx);
                    }
                    if soon && own == rows[on] {
                        continue;
                    }
                    let before = view.update(cx, |o, _| {
                        if back {
                            o.undo()
                        } else {
                            o.redo()
                        }
                        o.lines.clone()
                    });
                    if slow {
                        done(&view, cx);
                    }
                    view.update(cx, |o, cx| o.act(Act::Delete, cx));
                    let after = done(&view, cx);
                    let case = format!("{how} {on}, pick {pick}, undo {back}, slow {slow}, soon {soon}");
                    all += 1;
                    if after == before {
                        continue;
                    }
                    kept += 1;
                    let gone = (0..before.len()).find(|i| before.get(*i) != after.get(*i)).unwrap();
                    if how == "close" {
                        let row = pick + (back && !soon && pick >= on) as usize;
                        let mut left = before.clone();
                        left.remove(1 + row - (!back && row > on) as usize);
                        assert_eq!(after, left, "{case}: {before:#?}");
                        continue;
                    }
                    let moved = own == rows[on];
                    assert!(
                        before[gone] == own || moved && !rows.contains(&&*before[gone]),
                        "{case}: {before:#?} {after:#?}"
                    );
                }
            }
        }
        assert!(kept * 10 > all * 7, "{kept} of {all}");
        for slow in [false, true] {
            reset(&view, cx, &src);
            make(cx, "delete", 0);
            for want in [Some(0), None] {
                if slow {
                    done(&view, cx);
                }
                view.update(cx, |o, _| if want.is_some() { o.undo() } else { o.redo() });
                if slow || want.is_none() {
                    done(&view, cx);
                }
                assert_eq!(view.update(cx, |o, _| o.sel), want, "slow {slow}");
            }
        }
    }

    // a key still waiting when a dialog opens is dropped, not typed into it; a held Delete does nothing more once it is
    // let go; and with the search line open keys edit it at once, even while a gap is being closed
    #[gpui::test]
    fn waiting_keys_stay_out_of_fields(cx: &mut TestAppContext) {
        let script = crate::tests::scratch("later-fields").join("edit.js");
        std::fs::write(&script, SRC).unwrap();
        let (view, cx) = crate::tests::shown(cx, true, |o, cx| o.open(script, cx));
        let key = |k: &str, is_held: bool| KeyDownEvent {
            keystroke: gpui::Keystroke::parse(k).unwrap(),
            is_held,
        };
        reset(&view, cx, SRC);
        view.update_in(cx, |o, window, cx| {
            ["cmd-d", "cmd-d", "s"].iter().for_each(|k| o.key(&key(k, false), window, cx));
            assert_eq!(o.later.len(), 2);
            o.create();
        });
        let named = |o: &Origami| o.begin.as_ref().unwrap().name.clone();
        done(&view, cx);
        assert_eq!(view.update(cx, |o, _| named(o)), "");
        view.update(cx, |o, _| o.begin = None);
        let nine: String = (0..9).map(|i| format!("  text(\"c{i}\").for(1).at({i}),\n")).collect();
        reset(&view, cx, &format!("stack(\n{nine})"));
        view.update_in(cx, |o, window, cx| {
            o.key(&key("shift-backspace", false), window, cx);
            (0..20).for_each(|_| o.key(&key("shift-backspace", true), window, cx));
            assert!(o.later.is_empty() && o.checks == 1);
        });
        assert_eq!(done(&view, cx).len(), 10);
        reset(&view, cx, &format!("stack(\n{nine})"));
        view.update_in(cx, |o, window, cx| {
            o.key(&key("shift-backspace", false), window, cx);
            o.mode = crate::Mode::Search("ab".into());
            o.key(&key("backspace", false), window, cx);
            assert!(matches!(&o.mode, crate::Mode::Search(s) if s == "a") && o.later.is_empty());
        });
        done(&view, cx);
    }
}
