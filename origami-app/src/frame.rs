use crate::{Origami, tune::tuned, voice::placed};
use gpui::Context;
use origami_engine::footprint;
use origami_lang::Timeline;
use std::{mem, sync::Arc};

impl Origami {
    pub fn heard(&mut self, tl: anyhow::Result<Timeline>, ours: Option<(bool, Vec<String>)>, step: usize, cx: &mut Context<Self>) {
        match (&tl, ours) {
            (Ok(new), Some((true, read))) if self.framed(new, &read) => {
                self.reading = false;
                self.watch(cx);
                return cx.notify();
            }
            (Err(_), Some((ours, _))) => self.ours = Some(ours && self.ours != Some(false)),
            _ => {}
        }
        if tl.is_ok() {
            self.known = step;
        }
        self.took(tl, cx);
    }

    pub fn frame_empty(&mut self, cx: &mut Context<Self>) {
        let (script, mut lines) = (self.script.clone(), self.pages[1].clone());
        placed(&mut lines, "stack()", &[]);
        let path = script.clone();
        let read = async move { origami_lang::peek(&path, &lines.join("\n"), footprint) };
        Self::job(cx, read, move |this, tl, cx| {
            if let (true, Ok(tl)) = (this.script == script && this.tl.size.0 == 0, tl) {
                this.tl = Arc::new(tl);
                cx.notify();
            }
        });
    }

    pub fn drop_drag(&mut self) {
        if (self.drag.is_some() || self.slip.is_some()) && !self.fresh && self.lines != self.base {
            self.past.push(mem::take(&mut self.base));
            self.tracks.fork(self.past.len());
        }
        (self.drag, self.slip, self.turning, self.hand, self.edging) = (None, None, None, None, None);
    }

    pub fn owe(&mut self, lines: Vec<String>) {
        if self.tl.clips.iter().any(|c| c.video) && !self.loose.iter().any(|l| l.1 == lines) {
            self.loose.push((self.tl.size, lines));
        }
    }

    fn framed(&mut self, new: &Timeline, read: &[String]) -> bool {
        if self.lines != read {
            self.owe(read.to_vec());
        }
        let owed = self.loose.iter().rfind(|l| l.1 == read).map(|l| l.0);
        let ((w, h), now) = (owed.unwrap_or(self.tl.size), new.size);
        if (w, h) == now || w == 0 || new.clips.is_empty() || !self.rifts.is_empty() {
            return false;
        }
        let first = owed.is_none() && !self.tl.clips.iter().any(|c| c.video);
        if !self.dirty && self.lines != read {
            self.ours = Some(self.ours != Some(false));
            return true;
        }
        let gap = if self.note.is_empty() { "" } else { " \u{b7} " };
        let text = self.lines.join("\n");
        let Some(kept) = Some(format!("[{w}, {h}]"))
            .filter(|_| !first && !self.dirty)
            .and_then(|size| tuned(&text, "size", Some(&size)))
        else {
            let why = if first { ", the size of its first video" } else { "" };
            self.note += &format!("{gap}the project is now {} \u{d7} {}{why}", now.0, now.1);
            return false;
        };
        self.drop_drag();
        let mut unread = vec![];
        while self.past.len() > self.known + 1 {
            unread.extend(self.past.pop());
        }
        for lines in unread.into_iter().rev() {
            self.past.push(lines.clone());
            self.loose.push(((w, h), lines));
        }
        let lines: Vec<String> = kept.split('\n').map(String::from).collect();
        let old = mem::replace(&mut self.lines, lines);
        self.follow(&old);
        self.note += &format!("{gap}the project stays {w} \u{d7} {h}, now written in the script");
        self.store();
        true
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        Origami,
        tests::{film, scratch, settle, shown},
    };
    use gpui::{Entity, TestAppContext, VisualTestContext, px};
    use origami_lang::Kind;
    use std::fs;

    const SRC: &str = "const big = video(\"big.mp4\")\nconst small = video(\"small.mp4\")\n\
                       stack(\n  big,\n  small.at(1),\n  text(\"hi\").for(1).at(1),\n)";

    fn open<'a>(cx: &'a mut TestAppContext, name: &str, src: &str) -> (Entity<Origami>, &'a mut VisualTestContext) {
        let dir = scratch(&format!("frame-{name}"));
        film(&dir.join("big.mp4"), "color=red:s=128x72:r=30:d=1", &[]);
        film(&dir.join("small.mp4"), "color=blue:s=36x64:r=30:d=1", &[]);
        film(&dir.join("tone.wav"), "sine=d=1", &[]);
        fs::write(dir.join("edit.js"), src).unwrap();
        let (view, cx) = shown(cx, true, |o, cx| o.open(dir.join("edit.js"), cx));
        rest(&view, cx);
        (view, cx)
    }

    fn rest(view: &Entity<Origami>, cx: &mut VisualTestContext) {
        for _ in 0..3 {
            settle(view, cx);
        }
    }

    fn seen(view: &Entity<Origami>, cx: &mut VisualTestContext) -> ((u32, u32), String, usize) {
        rest(view, cx);
        view.update(cx, |o, _| {
            assert_eq!(fs::read_to_string(&o.script).unwrap().trim_end(), o.lines.join("\n"));
            (o.tl.size, o.lines.join("\n"), o.past.len())
        })
    }

    // deleting the last clip leaves an empty timeline and no picture, and writes no size, so the next first video sets it
    #[gpui::test]
    fn the_last_clip_can_go(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "bare", "const small = video(\"small.mp4\")\nstack(\n  small,\n)");
        assert!(view.update(cx, |o, _| o.image.is_some()));
        view.update(cx, |o, cx| o.delete(cx));
        rest(&view, cx);
        view.update(cx, |o, _| {
            assert_eq!(o.lines.join("\n"), "const small = video(\"small.mp4\")\nstack(\n)");
            assert!(o.tl.clips.is_empty() && o.err.is_empty() && o.image.is_none());
        });
        cx.simulate_keystrokes("cmd-z");
        rest(&view, cx);
        assert!(view.update(cx, |o, _| o.tl.size == (36, 64) && o.image.is_some()));
    }

    // deleting or cutting the clip the project takes its size from keeps that size by writing it into the script, as part of
    // the same undo step, and opening the script writes nothing
    #[gpui::test]
    fn edits_keep_the_frame(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "keep", SRC);
        assert_eq!(seen(&view, cx), ((128, 72), SRC.into(), 0));
        let gone = format!("settings({{ size: [128, 72] }})\n{}", SRC.replace("  big,\n", ""));
        for cut in [false, true] {
            view.update(cx, |o, cx| {
                o.sel = Some(0);
                if cut { o.copy(true, cx) } else { o.delete(cx) }
            });
            assert_eq!(seen(&view, cx), ((128, 72), gone.clone(), 1));
            assert!(view.update(cx, |o, _| {
                o.note.ends_with("the project stays 128 \u{d7} 72, now written in the script")
            }));
            view.update(cx, |o, _| o.undo());
            assert_eq!(seen(&view, cx), ((128, 72), SRC.into(), 0));
        }
        view.update(cx, |o, _| {
            o.sel = Some(2);
            o.shift(0.5);
        });
        let (size, lines, _) = seen(&view, cx);
        assert_eq!((size, lines.contains("settings")), ((128, 72), false));
    }

    // when the script changes before the read after a delete is back, an undone delete writes nothing, typed code is left
    // alone and stays unsaved, and a second edit in the app still keeps the size
    #[gpui::test]
    fn a_late_read_leaves_newer_code_alone(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "late", SRC);
        let gone = SRC.replace("  big,\n", "");
        let delete = |cx: &mut VisualTestContext| {
            view.update(cx, |o, cx| {
                o.sel = Some(0);
                o.delete(cx);
                o.watch(cx);
                assert!(o.reading);
            })
        };
        delete(cx);
        view.update(cx, |o, _| o.undo());
        assert_eq!(seen(&view, cx), ((128, 72), SRC.into(), 0));
        delete(cx);
        view.update(cx, |o, _| o.change(|o| o.lines.push("// more".into())));
        let kept = format!("settings({{ size: [128, 72] }})\n{gone}\n// more");
        assert_eq!(seen(&view, cx), ((128, 72), kept, 2));
        view.update(cx, |o, _| (0..2).for_each(|_| o.undo()));
        assert_eq!(seen(&view, cx), ((128, 72), SRC.into(), 0));
        delete(cx);
        view.update(cx, |o, _| o.draft(|o| o.lines.push("// typed".into())));
        rest(&view, cx);
        view.update(cx, |o, _| {
            assert_eq!((o.lines.join("\n"), o.dirty), (format!("{gone}\n// typed"), true));
            assert_eq!(fs::read_to_string(&o.script).unwrap().trim_end(), gone);
            assert!(o.note.ends_with("the project is now 36 \u{d7} 64"), "{}", o.note);
        });
    }

    // deleting the clip that sets the size and changing the script again before the first read is back keeps the size at every
    // step of undo and redo, also when the delete was never read on its own or was undone first
    #[gpui::test]
    fn a_second_edit_keeps_the_frame_on_undo(cx: &mut TestAppContext) {
        let pinned = |lines: &str| format!("settings({{ size: [128, 72] }})\n{lines}");
        let gone = SRC.replace("  big,\n", "");
        let edits: [(fn(&mut Origami), String); 2] = [
            (|o| o.lines.push("// more".into()), format!("{gone}\n// more")),
            (|o| o.lines.retain(|l| l != "  small.at(1),"), gone.replace("  small.at(1),\n", "")),
        ];
        for (edit, more) in edits {
            for watched in [true, false] {
                let (view, cx) = open(cx, "steps", SRC);
                view.update(cx, |o, cx| {
                    o.sel = Some(0);
                    o.delete(cx);
                    if watched {
                        o.watch(cx);
                    }
                    o.change(edit);
                });
                assert_eq!(seen(&view, cx), ((128, 72), pinned(&more), 2));
                view.update(cx, |o, _| o.undo());
                assert_eq!(seen(&view, cx), ((128, 72), pinned(&gone), 1));
                view.update(cx, |o, _| o.redo());
                assert_eq!(seen(&view, cx), ((128, 72), pinned(&more), 2));
                view.update(cx, |o, _| (0..2).for_each(|_| o.undo()));
                assert_eq!(seen(&view, cx), ((128, 72), SRC.into(), 0));
            }
        }
        for watched in [true, false] {
            let (view, cx) = open(cx, "steps", SRC);
            view.update(cx, |o, cx| {
                o.sel = Some(0);
                o.delete(cx);
                if watched {
                    o.watch(cx);
                }
                o.undo();
            });
            assert_eq!(seen(&view, cx), ((128, 72), SRC.into(), 0));
            view.update(cx, |o, _| o.redo());
            assert_eq!(seen(&view, cx), ((128, 72), pinned(&gone), 1));
        }
    }

    // dragging another clip before the read after a delete is back keeps the size, whether or not the drag has ended by then,
    // and the drag and the delete are undone one by one
    #[gpui::test]
    fn a_drag_keeps_the_frame(cx: &mut TestAppContext) {
        let src = "const big = video(\"big.mp4\")\nconst small = video(\"small.mp4\")\n\
                   stack(\n  text(\"hi\").for(1),\n  big,\n  small.at(1),\n)";
        let pinned = |lines: &str| format!("settings({{ size: [128, 72] }})\n{lines}");
        for released in [true, false] {
            let (view, cx) = open(cx, "drag", src);
            let dragged = view.update_in(cx, |o, window, cx| {
                o.sel = o.tl.clips.iter().find(|c| c.src.ends_with("big.mp4")).map(|c| c.z);
                o.delete(cx);
                o.watch(cx);
                assert!(o.reading);
                let c = o.tl.clips.iter().find(|c| c.kind == Kind::Text).unwrap().clone();
                let x = o.lead() + (0.5 / o.per_px(window)) as f32;
                o.grab(&c, px(x), window);
                o.drag_to(px(x + 60.), window);
                assert_ne!(o.lines, o.base);
                if released {
                    o.release();
                }
                o.lines.join("\n")
            });
            assert_eq!(seen(&view, cx), ((128, 72), pinned(&dragged), 2));
            view.update(cx, |o, _| o.undo());
            assert_eq!(seen(&view, cx), ((128, 72), pinned(&src.replace("  big,\n", "")), 1));
            view.update(cx, |o, _| o.undo());
            assert_eq!(seen(&view, cx), ((128, 72), src.into(), 0));
        }
    }

    // a script typed by hand takes its size from its first video as before, also when undone and redone
    #[gpui::test]
    fn typing_moves_the_frame(cx: &mut TestAppContext) {
        let (view, cx) = open(cx, "typed", SRC);
        let typed = SRC.replace("  big,\n", "");
        view.update(cx, |o, _| {
            o.draft(|o| drop(o.lines.remove(3)));
            o.store();
        });
        assert_eq!(seen(&view, cx), ((36, 64), typed.clone(), 1));
        view.update(cx, |o, _| o.undo());
        assert_eq!(seen(&view, cx), ((128, 72), SRC.into(), 0));
        view.update(cx, |o, _| o.redo());
        assert_eq!(seen(&view, cx), ((36, 64), typed, 1));
    }

    fn drop_small(view: &Entity<Origami>, cx: &mut VisualTestContext) {
        view.update(cx, |o, cx| {
            let film = o.script.with_file_name("small.mp4");
            o.landing = Some((0., true));
            o.alight(&[film], None, cx);
        });
        cx.run_until_parked();
    }

    // a video added after a title or another clip keeps the project's size by writing it into the script, in the same undo
    // step, also when the script is changed again before the read is back
    #[gpui::test]
    fn a_later_video_keeps_the_frame(cx: &mut TestAppContext) {
        for src in [
            "stack(\n  text(\"hi\").for(1),\n)",
            "cat(text(\"hi\").for(1), color(\"#fff\").for(1))",
            "const hi = text(\"hi\")\n  .for(1)\nstack(stack(\n  hi.at(1),\n))",
        ] {
            let (view, cx) = open(cx, "later", src);
            drop_small(&view, cx);
            let (size, lines, past) = seen(&view, cx);
            assert_eq!((size, past), ((1920, 1080), 1));
            assert!(
                lines.starts_with("settings({ size: [1920, 1080] })\n") && lines.contains("video(\"small.mp4\")"),
                "{lines}"
            );
            view.update(cx, |o, _| o.undo());
            assert_eq!(seen(&view, cx), ((1920, 1080), src.into(), 0));
            view.update(cx, |o, _| o.redo());
            assert_eq!(seen(&view, cx), ((1920, 1080), lines, 1));
        }
        let (view, cx) = open(cx, "later", "settings({ fps: 24 })\nstack(\n  text(\"hi\").for(1),\n)");
        drop_small(&view, cx);
        view.update(cx, |o, cx| {
            o.watch(cx);
            o.change(|o| o.lines.push("// more".into()));
        });
        let (size, lines, past) = seen(&view, cx);
        assert_eq!((size, past), ((1920, 1080), 2));
        assert!(lines.contains("settings({ fps: 24, size: [1920, 1080] })\n"), "{lines}");
        view.update(cx, |o, _| o.undo());
        let (size, before, past) = seen(&view, cx);
        assert_eq!((size, before, past), ((1920, 1080), lines.replace("\n// more", ""), 1));
    }

    // the first video put into a project with nothing to see sets its size, also beside a sound, and the status bar says so
    #[gpui::test]
    fn the_first_video_sets_the_frame(cx: &mut TestAppContext) {
        for src in ["stack(\n)", "stack(\n  sound(\"tone.wav\"),\n)"] {
            let (view, cx) = open(cx, "first", src);
            drop_small(&view, cx);
            let (size, lines, past) = seen(&view, cx);
            assert_eq!((size, lines.contains("settings"), past), ((36, 64), false, 1));
            let note = view.update(cx, |o, _| o.note.clone());
            assert!(
                note.ends_with("the project is now 36 \u{d7} 64, the size of its first video"),
                "{note}"
            );
        }
    }
}
