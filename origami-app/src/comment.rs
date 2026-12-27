use crate::{
    Origami, crash,
    edit::pasted,
    feel::{ENTER, enter, lit, press},
    keys::stamp,
    menu::place,
    shelf::now,
    stage::share,
    view::{BAR, BLUE, DIM, GREEN, MUTED, ORANGE, TEXT, card},
};
use gpui::{
    App, Bounds, Context, Div, Keystroke, MouseButton, MouseExitEvent, PathBuilder, PathPromptOptions, Pixels, Point, Stateful, Window,
    canvas, deferred, div, point, prelude::*, px, rgb,
};
pub use origami_engine::notes::Note as Comment;
use origami_engine::{
    marks,
    notes::{self, State},
};
use std::{
    fs,
    path::{Path, PathBuf},
};

pub fn read(script: &Path) -> Vec<Comment> {
    notes::read(&crash::kept(script, "comments"))
}

fn bubble(color: u32) -> Div {
    let draw = move |b: Bounds<Pixels>, _, window: &mut Window, _: &mut App| {
        let at = |x: f32, y: f32| b.origin + point(px(x), px(y));
        let mut line = PathBuilder::stroke(px(1.2));
        line.add_polygon(
            &[
                at(2.5, 1.5),
                at(11.5, 1.5),
                at(13., 3.),
                at(13., 8.5),
                at(11.5, 10.),
                at(6.5, 10.),
                at(3.5, 12.8),
                at(3.8, 10.),
                at(2.5, 10.),
                at(1., 8.5),
                at(1., 3.),
            ],
            true,
        );
        if let Ok(line) = line.build() {
            window.paint_path(line, rgb(color));
        }
    };
    div().size(px(14.)).child(canvas(|_, _, _| (), draw).size_full())
}

fn tear(fill: u32) -> Div {
    let draw = move |b: Bounds<Pixels>, _, window: &mut Window, _: &mut App| {
        let at = |x: f32, y: f32| b.origin + point(px(x), px(y));
        let shape = |mut path: PathBuilder| {
            path.move_to(at(3., 21.));
            path.line_to(at(3., 12.));
            path.arc_to(point(px(9.), px(9.)), px(0.), true, true, at(12., 21.));
            path.close();
            path.build()
        };
        if let (Ok(body), Ok(rim)) = (shape(PathBuilder::fill()), shape(PathBuilder::stroke(px(1.6)))) {
            window.paint_path(body, rgb(fill));
            window.paint_path(rim, rgb(0xffffff));
        }
    };
    div().size(px(24.)).child(canvas(|_, _, _| (), draw).size_full())
}

unsafe extern "C" {
    fn CGDisplayHideCursor(display: u32) -> i32;
    fn CGDisplayShowCursor(display: u32) -> i32;
}

impl Origami {
    fn remember(&self) {
        let _ = notes::write(&crash::kept(&self.script, "comments"), &self.comments);
    }

    fn pull(&mut self) {
        let mine: Vec<u32> = self.comments.iter().map(|c| c.id).collect();
        self.comments
            .extend(read(&self.script).into_iter().filter(|c| !mine.contains(&c.id)));
        self.comments.sort_by(|a, b| a.t.total_cmp(&b.t));
    }

    pub fn trail(&mut self) {
        self.pull();
        let file = crash::kept(&self.script, "placed");
        let old = origami_lang::load(&file).map_or_else(|_| self.agreed.clone(), |t| notes::lines(&t));
        let was = self.comments.clone();
        self.lost = notes::follow(&mut self.comments, &old, &self.agreed, &self.tl);
        if old != self.agreed || !file.exists() {
            let _ = file.parent().map(fs::create_dir_all);
            let _ = origami_lang::save(&file, self.agreed.join("\n"));
        }
        if was != self.comments {
            self.comments.sort_by(|a, b| a.t.total_cmp(&b.t));
            self.remember();
        }
    }

    pub fn comment(&mut self) {
        (self.commenting, self.pen, self.menu) = (!self.commenting, false, "");
        if self.commenting {
            self.note = "click the picture where the change goes \u{b7} esc cancels".into();
        }
    }

    pub fn commenter(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let tool = self.tool(bubble(if self.commenting { TEXT } else { MUTED }), cx, |t, _, _| t.comment());
        lit(tool.debug_selector(|| "comment-tool".into()), self.commenting)
    }

    pub fn veil(&mut self, window: &Window) {
        let at = window.mouse_position();
        let covered = self.desk.is_some() || self.posed() || self.help;
        let open = !covered && self.menu.is_empty() && window.is_window_active();
        let aim = self.commenting && open && !self.full && !self.outside && self.sheet().contains(&at);
        if aim != self.veiled && !cfg!(test) {
            unsafe {
                match aim {
                    true => CGDisplayHideCursor(0),
                    false => CGDisplayShowCursor(0),
                };
            }
        }
        self.veiled = aim;
    }

    pub fn marker(&self, window: &Window, cx: &mut Context<Self>) -> Option<Div> {
        let me = cx.weak_entity();
        let leave = move |_: Bounds<Pixels>, _, window: &mut Window, _: &mut App| {
            window.on_mouse_event(move |_: &MouseExitEvent, _, _, cx| {
                let _ = me.update(cx, |this, cx| {
                    this.outside = true;
                    cx.notify();
                });
            })
        };
        self.veiled.then(|| {
            let at = window.mouse_position() - self.stage.origin;
            let tip = tear(BLUE).absolute().left(at.x - px(3.)).top(at.y - px(21.));
            tip.child(canvas(|_, _, _| (), leave))
        })
    }

    pub fn post(&mut self, at: Point<Pixels>) {
        let (x, y) = share(self.sheet(), at);
        if !(0. ..=1.).contains(&x) || !(0. ..=1.).contains(&y) {
            return self.note = "click inside the picture to place the comment".into();
        }
        self.pull();
        let id = self.comments.iter().map(|c| c.id).max().unwrap_or(0) + 1;
        (self.commenting, self.player) = (false, None);
        self.writing = Some(Comment::new(id, self.t, (x, y), String::new()));
        self.note = "type the comment \u{b7} enter keeps it \u{b7} esc drops it".into();
    }

    pub fn jot(&mut self, key: &Keystroke, cx: &mut Context<Self>) {
        let (cmd, typed) = (
            key.modifiers.platform || key.modifiers.control,
            key.key_char.clone().unwrap_or(key.key.clone()),
        );
        let put = match key.key.as_str() {
            "escape" => return (self.writing, self.note) = (None, String::new()),
            "enter" => return self.file(),
            "space" => " ".into(),
            "v" if cmd => pasted(cx),
            _ if cmd || typed.chars().count() > 1 => String::new(),
            _ => typed,
        };
        let Some(w) = self.writing.as_mut() else { return };
        match key.key.as_str() {
            "backspace" => drop(w.text.pop()),
            _ => w.text.extend(put.chars().filter(|c| !c.is_control())),
        }
    }

    pub fn file(&mut self) {
        let Some(mut c) = self.writing.take() else { return };
        self.note.clear();
        if c.text.trim().is_empty() {
            return;
        }
        self.pull();
        c.id = c.id.max(self.comments.iter().map(|c| c.id).max().unwrap_or(0) + 1);
        notes::anchor(&mut c, &self.tl, false);
        c.round = notes::rounds(&crash::kept(&self.script, "rounds")).last().map(|r| r.n);
        self.comments.push(c);
        self.comments.sort_by(|a, b| a.t.total_cmp(&b.t));
        self.remember();
    }

    pub fn resolve(&mut self, id: u32, done: Option<bool>) {
        self.pull();
        if let Some(c) = self.comments.iter_mut().find(|c| c.id == id) {
            c.state = match done.unwrap_or(c.state != State::Verified) {
                true => State::Verified,
                false => State::Open,
            };
            self.remember();
        }
    }

    fn reopen(&mut self, id: u32) {
        self.resolve(id, Some(false));
    }

    pub fn reply(&mut self, id: u32, words: String) {
        self.pull();
        if let Some(c) = self.comments.iter_mut().find(|c| c.id == id) {
            c.answer = Some(words);
            self.remember();
        }
    }

    pub fn round(&mut self, out: &str) -> (u32, String) {
        let (file, text, name) = (crash::kept(&self.script, "rounds"), self.agreed.join("\n"), place(Path::new(out)).0);
        let mut rounds = notes::rounds(&file);
        self.pull();
        let (had, was) = (rounds.len(), self.comments.clone());
        let n = notes::cut(&mut rounds, &mut self.comments, &text, &self.tl, &name, out, now());
        let _ = file.parent().map(fs::create_dir_all);
        let _ = origami_lang::save(&file, serde_json::to_string(&rounds).unwrap_or_default());
        if was != self.comments {
            self.remember();
        }
        if let Some(shelf) = self.shelf.as_ref().filter(|_| rounds.len() > had) {
            shelf.put(text.clone(), Some(format!("round {n} \u{b7} {name}")));
        }
        (n, text)
    }

    pub fn gather(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Import".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(mut paths))) = picked.await
                && let Some(file) = paths.pop()
            {
                let _ = this.update(cx, |this, cx| this.take(file, cx));
            }
        })
        .detach();
    }

    pub fn take(&mut self, file: PathBuf, cx: &mut Context<Self>) {
        let (script, job, name) = (self.script.clone(), self.script.clone(), place(&file).0);
        let files = ["comments", "placed", "rounds"].map(|w| crash::kept(&script, w));
        let read = async move { marks::import(&job, &file, None, None, [&files[0], &files[1], &files[2]]) };
        let read = cx.background_executor().spawn(read);
        cx.spawn(async move |this, cx| {
            let took = read.await;
            this.update(cx, |this, cx| {
                if this.script != script {
                    return;
                }
                this.note = match took {
                    Ok(took) => {
                        this.comments = self::read(&script);
                        this.trail();
                        took.told(&name)
                    }
                    Err(e) => format!("{name} was not imported: {e:#}"),
                };
                cx.notify();
            })
        })
        .detach();
    }

    pub fn tally(&self) -> Vec<(String, String)> {
        let rounds = notes::rounds(&crash::kept(&self.script, "rounds"));
        let told = notes::summary(&rounds, &self.comments, &self.agreed, &self.tl);
        let one = |(n, rows): &(&Comment, Vec<u32>)| {
            let rows: Vec<String> = rows.iter().map(|r| r.to_string()).collect();
            let touched = if rows.is_empty() {
                String::new()
            } else {
                format!(" line {}", rows.join(", "))
            };
            format!("#{} {}{touched}", n.id, n.state.name())
        };
        let line = |(r, (_, notes)): (&notes::Round, &(u32, Vec<(&Comment, Vec<u32>)>))| {
            let each: Vec<String> = notes.iter().map(one).collect();
            let count = match notes.len() {
                0 => "no notes".to_string(),
                1 => "1 note".to_string(),
                n => format!("{n} notes"),
            };
            (
                format!("round {} \u{b7} {}", r.n, r.name),
                [count].into_iter().chain(each).collect::<Vec<_>>().join(" \u{b7} "),
            )
        };
        rounds.iter().zip(&told).map(line).collect()
    }

    fn forget(&mut self, id: u32) {
        self.pull();
        self.comments.retain(|c| c.id != id);
        self.remember();
    }

    pub fn pins(&self) -> Vec<Div> {
        if self.player.is_some() || self.look.is_some() || self.full {
            return vec![];
        }
        let (sheet, room, frame) = (self.sheet(), self.stage, |t: f64| (t * self.fps()).round() as i64);
        let away = |c: &Comment| c.state == State::Verified || self.lost.contains(&c.id);
        let due = |c: &&Comment| frame(c.t) == frame(self.t) && (!away(c) || self.recalled == Some(c.id));
        let here = self.comments.iter().filter(due).map(|c| (c, false));
        let shown = here.chain(self.writing.iter().map(|c| (c, true)));
        shown
            .flat_map(|(c, writing)| {
                let spot = sheet.origin - room.origin + point(sheet.size.width * c.x as f32, sheet.size.height * c.y as f32);
                let done = c.state == State::Verified;
                let tip = tear(if done { GREEN } else { BLUE })
                    .absolute()
                    .left(spot.x - px(3.))
                    .top(spot.y - px(21.));
                let words = card()
                    .absolute()
                    .max_w(px(260.))
                    .px(px(8.))
                    .py(px(3.))
                    .text_size(px(12.))
                    .text_color(rgb(if done { DIM } else { TEXT }))
                    .when(writing, |d| d.debug_selector(|| "comment-words".into()))
                    .child(if writing { format!("{}\u{258f}", c.text) } else { c.text.clone() });
                let words = match c.x < 0.6 {
                    true => words.left(spot.x + px(24.)),
                    false => words.right(room.size.width - spot.x + px(6.)),
                };
                let words = match c.y < 0.6 {
                    true => words.top(spot.y - px(20.)),
                    false => words.bottom(room.size.height - spot.y - px(2.)),
                };
                [tip, words]
            })
            .collect()
    }

    fn thread(&self, cx: &mut Context<Self>) -> Div {
        let side = |label: &'static str, color: u32, id: u32, f: fn(&mut Self, u32)| {
            press(div(), (label, id as usize))
                .w(px(28.))
                .h(px(26.))
                .mx(px(-6.))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .text_color(rgb(color))
                .hover(|s| s.text_color(rgb(TEXT)))
                .on_mouse_down(MouseButton::Left, Self::touch(cx, move |this, _, _, _| f(this, id)))
                .child(label)
        };
        let row = |c: &Comment| {
            let (id, t, done) = (c.id, c.t, c.state == State::Verified);
            let (mark, tone) = match c.state {
                State::Verified => ("\u{2713}", GREEN),
                State::Changed => ("\u{25d0}", ORANGE),
                State::Open => ("\u{25cb}", DIM),
            };
            let said = c.answer.as_ref().map(|a| {
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(rgb(DIM))
                    .child(format!("\u{21b3} {a}"))
            });
            let back = (c.state == State::Changed).then(|| side("\u{21ba}", DIM, id, Self::reopen));
            let adrift = self
                .lost
                .contains(&id)
                .then(|| div().flex_none().text_color(rgb(DIM)).child("unplaced"));
            press(div(), ("note", id as usize))
                .h(px(26.))
                .px(px(6.))
                .flex()
                .flex_none()
                .items_center()
                .gap(px(8.))
                .rounded(px(4.))
                .cursor_pointer()
                .hover(|s| s.bg(rgb(BAR)))
                .on_mouse_down(
                    MouseButton::Left,
                    Self::touch(cx, move |this, _, _, _| {
                        (this.player, this.menu, this.recalled) = (None, "", Some(id));
                        this.seek(t);
                    }),
                )
                .child(side(mark, tone, id, |this, id| this.resolve(id, None)))
                .child(div().flex_none().text_color(rgb(DIM)).child(stamp(c.t)))
                .children(adrift)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_color(rgb(if done { DIM } else { TEXT }))
                        .child(c.text.clone()),
                )
                .children(said)
                .children(back)
                .child(side("\u{2715}", DIM, id, Self::forget))
        };
        let rows: Vec<_> = self.comments.iter().map(row).collect();
        let add = self.tool(format!("+ comment at {}", stamp(self.t)), cx, |t, _, _| t.comment());
        let list = card()
            .id("comment-list")
            .max_h(px(360.))
            .overflow_y_scroll()
            .p_1()
            .flex()
            .flex_col()
            .text_size(px(13.))
            .child(add.flex_none().debug_selector(|| "add-comment".into()))
            .children(rows);
        div().absolute().top(px(30.)).right_0().w(px(340.)).occlude().child(list)
    }

    pub fn inbox(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let list = (self.menu == "comments").then(|| deferred(enter(self.thread(cx), "comments", ENTER, true)));
        let open = self.comments.iter().filter(|c| c.state != State::Verified).count();
        let label = div()
            .flex()
            .items_center()
            .gap(px(5.))
            .child(bubble(MUTED))
            .children((open > 0).then(|| div().text_size(px(12.)).child(open.to_string())));
        self.tool(label, cx, |t, _, _| t.menu = if t.shut == "comments" { "" } else { "comments" })
            .relative()
            .debug_selector(|| "comments".into())
            .children(list)
    }
}

#[cfg(test)]
mod tests {
    use super::State;
    use crate::Origami;
    use gpui::{Modifiers, MouseExitEvent, TestAppContext, VisualTestContext, point, px};
    use std::{env, fs, sync::Arc};

    // a comment can be pinned to a spot on the picture at the playhead, typed and saved,
    // then jumped to, checked off or deleted from the comment list
    #[gpui::test]
    fn comments_pin_to_the_picture(cx: &mut TestAppContext) {
        let path = env::temp_dir().join("origami-comment-test.js");
        let _ = fs::remove_file(crate::crash::kept(&path, "comments"));
        fs::write(&path, "color(\"#203040\").for(4)").unwrap();
        let tl = origami_lang::eval(&path, false, origami_engine::footprint).unwrap();
        let (view, cx) = crate::tests::shown(cx, true, |app, _| {
            (app.script, app.lines, app.tl, app.t) = (path.clone(), vec!["color(\"#203040\").for(4)".into()], Arc::new(tl), 1.5)
        });
        cx.run_until_parked();
        let press = |cx: &mut VisualTestContext, name: &'static str| {
            let at = cx.debug_bounds(name).unwrap().center();
            cx.simulate_click(at, Modifiers::default());
            cx.run_until_parked();
        };
        let spot = |cx: &mut VisualTestContext, x: f32, y: f32| {
            let sheet = view.update(cx, |o, _| o.sheet());
            cx.simulate_click(
                sheet.origin + point(sheet.size.width * x, sheet.size.height * y),
                Modifiers::default(),
            );
            cx.run_until_parked();
        };
        press(cx, "comments");
        assert_eq!(view.update(cx, |o, _| o.menu), "comments");
        press(cx, "add-comment");
        assert_eq!(view.update(cx, |o, _| (o.menu, o.commenting)), ("", true));
        spot(cx, 0.25, 0.75);
        cx.simulate_keystrokes("m o r e space b l u e");
        assert!(view.update(cx, |o, _| o.pins().len()) == 2 && cx.debug_bounds("comments").is_some());
        cx.simulate_keystrokes("enter");
        let kept = super::read(&path);
        assert_eq!(
            (
                kept.len(),
                kept[0].t,
                kept[0].x,
                kept[0].y,
                kept[0].text.as_str(),
                kept[0].state,
                kept[0].home
            ),
            (1, 1.5, 0.25, 0.75, "more blue", super::State::Open, Some(1))
        );

        view.update(cx, |o, _| o.seek(3.));
        assert_eq!(view.update(cx, |o, _| o.pins().len()), 0);
        press(cx, "comments");
        let row = cx.debug_bounds("add-comment").unwrap();
        let below = |x: f32| point(row.left() + px(x), row.bottom() + px(13.));
        cx.simulate_click(below(60.), Modifiers::default());
        assert_eq!(view.update(cx, |o, _| (o.t, o.menu, o.pins().len())), (1.5, "", 2));
        press(cx, "comments");
        cx.simulate_click(below(14.), Modifiers::default());
        assert!(super::read(&path)[0].state == super::State::Verified && view.update(cx, |o, _| o.menu) == "comments");
        let right = f32::from(row.size.width) - 14.;
        cx.simulate_click(below(right), Modifiers::default());
        assert!(super::read(&path).is_empty() && view.update(cx, |o, _| o.comments.is_empty() && o.menu == "comments"));

        press(cx, "comment-tool");
        press(cx, "comment-tool");
        assert!(!view.update(cx, |o, _| o.commenting));
        press(cx, "comment-tool");
        spot(cx, 0.5, 0.5);
        cx.simulate_keystrokes("x escape");
        assert!(view.update(cx, |o, _| o.writing.is_none() && o.comments.is_empty()));
        spot(cx, 1.2, 0.5);
        assert!(view.update(cx, |o, _| o.writing.is_none()));
    }

    // a comment written on a clip moves with it when the saved script changes, and is listed as unplaced once the clip is gone
    #[gpui::test]
    fn comments_follow_their_clip(cx: &mut TestAppContext) {
        let src = "const sky = color(\"#203040\").for(4)\nstack(sky, text(\"hi\").at(1).for(2))";
        let (view, cx) = crate::tests::window(cx, "comment-follow", src);
        let path = env::temp_dir().join("origami-comment-follow-test.js");
        for what in ["comments", "placed"] {
            let _ = fs::remove_file(crate::crash::kept(&path, what));
        }
        view.update_in(cx, |o, window, _| {
            (o.agreed, o.t) = (o.lines.clone(), 1.5);
            o.trail();
            window.focus(&o.focus);
        });
        cx.run_until_parked();
        let sheet = view.update(cx, |o, _| o.sheet());
        cx.simulate_keystrokes("c");
        cx.simulate_click(sheet.center(), Modifiers::default());
        cx.simulate_keystrokes("b i g enter");
        let held = |cx: &mut VisualTestContext| {
            view.update(cx, |o, _| {
                let c = &o.comments[0];
                (c.home, c.col, c.within, c.t, o.lost.clone(), o.pins().len())
            })
        };
        assert_eq!(held(cx), (Some(2), Some(12), Some(0.5), 1.5, vec![], 2));
        let edit = |cx: &mut VisualTestContext, src: &str, t: f64| {
            view.update(cx, |o, _| {
                fs::write(&o.script, src).unwrap();
                let tl = origami_lang::eval(&o.script, false, origami_engine::footprint).unwrap();
                (o.agreed, o.tl, o.t) = (src.lines().map(String::from).collect(), Arc::new(tl), t);
                o.trail();
            });
        };
        edit(
            cx,
            &format!("// a title card\n{}", src.replace(".at(1).for(2)", ".at(2.5).for(1)")),
            3.,
        );
        assert_eq!(held(cx), (Some(3), Some(12), Some(0.5), 3., vec![], 2));
        assert_eq!(super::read(&path)[0].t, 3.);
        edit(cx, "// a title card\nconst sky = color(\"#203040\").for(4)\nstack(sky)", 3.);
        assert_eq!(held(cx), (Some(3), None, Some(0.5), 3., vec![1], 0));
        assert_eq!(super::read(&path).len(), 1);
    }

    // an export cuts a round, a note whose clip changed since turns changed, an agent's answer never verifies it, a click does
    #[gpui::test]
    fn rounds_close_notes_only_by_hand(cx: &mut TestAppContext) {
        let src = "const sky = color(\"#203040\").for(4)\nstack(sky, text(\"hi\").at(1).for(2))";
        let (view, cx) = crate::tests::window(cx, "comment-round", src);
        let path = env::temp_dir().join("origami-comment-round-test.js");
        for what in ["comments", "placed", "rounds"] {
            let _ = fs::remove_file(crate::crash::kept(&path, what));
        }
        let cut = |cx: &mut VisualTestContext, out: &str| view.update(cx, |o, _| o.round(out).0);
        view.update_in(cx, |o, window, _| {
            (o.agreed, o.t) = (o.lines.clone(), 1.5);
            o.trail();
            window.focus(&o.focus);
        });
        cx.run_until_parked();
        assert_eq!([cut(cx, "/tmp/v1.mp4"), cut(cx, "/tmp/v1 again.mp4")], [1, 1]);
        let sheet = view.update(cx, |o, _| o.sheet());
        for at in [sheet.center(), sheet.origin + point(px(9.), px(9.))] {
            cx.simulate_keystrokes("c");
            cx.simulate_click(at, Modifiers::default());
            cx.simulate_keystrokes("b i g enter");
        }
        view.update(cx, |o, _| o.reply(1, "made it bigger".into()));
        let states = |cx: &mut VisualTestContext| view.update(cx, |o, _| o.comments.iter().map(|c| c.state).collect::<Vec<_>>());
        let kept = super::read(&path);
        assert_eq!(
            (kept[0].round, kept[0].answer.as_deref(), states(cx)),
            (Some(1), Some("made it bigger"), vec![State::Open; 2])
        );
        view.update(cx, |o, _| {
            let src = src.replace("text(\"hi\")", "text(\"HI\")");
            fs::write(&o.script, &src).unwrap();
            let tl = origami_lang::eval(&o.script, false, origami_engine::footprint).unwrap();
            (o.agreed, o.tl) = (src.lines().map(String::from).collect(), Arc::new(tl));
            o.trail();
        });
        assert_eq!((cut(cx, "/tmp/v2.mp4"), states(cx)), (2, vec![State::Changed, State::Open]));
        let told = view.update(cx, |o, _| o.tally());
        let want = [
            ("round 1 \u{b7} v1.mp4", "2 notes \u{b7} #1 changed line 2 \u{b7} #2 open"),
            ("round 2 \u{b7} v2.mp4", "no notes"),
        ];
        assert_eq!(told, want.map(|w| (w.0.to_string(), w.1.to_string())));
        let list = cx.debug_bounds("comments").unwrap().center();
        cx.simulate_click(list, Modifiers::default());
        let row = cx.debug_bounds("add-comment").unwrap();
        let below = |x: f32| point(row.left() + px(x), row.bottom() + px(13.));
        cx.simulate_click(below(f32::from(row.size.width) - 38.), Modifiers::default());
        assert_eq!(states(cx), [State::Open; 2]);
        cx.simulate_click(below(14.), Modifiers::default());
        assert_eq!(
            (states(cx), super::read(&path)[0].state),
            (vec![State::Verified, State::Open], State::Verified)
        );
        assert_eq!(cut(cx, "/tmp/v2.mp4"), 2);
    }

    // notes imported from a review tool's file land on their clips and show in the list, and a file that is not one says why
    #[gpui::test]
    fn imports_notes_from_a_file(cx: &mut TestAppContext) {
        cx.update(crate::menu::install);
        let src = "const sky = color(\"#203040\").for(4)\nstack(sky, text(\"hi\").at(1).for(2))";
        let (view, cx) = crate::tests::window(cx, "comment-import", src);
        let path = env::temp_dir().join("origami-comment-import-test.js");
        for what in ["comments", "placed", "rounds"] {
            let _ = fs::remove_file(crate::crash::kept(&path, what));
        }
        view.update_in(cx, |o, window, _| {
            o.agreed = o.lines.clone();
            o.trail();
            window.focus(&o.focus);
            window.activate_window();
        });
        cx.run_until_parked();
        assert!(cx.cx.update(|cx| cx.is_action_available(&crate::menu::ImportNotes)));
        let file = env::temp_dir().join("origami-comment-import-test.csv");
        fs::write(&file, "Comment,Commenter,Timecode\nlouder,Ada,00:00:01:15\n").unwrap();
        let take = |cx: &mut VisualTestContext| {
            view.update(cx, |o, cx| o.take(file.clone(), cx));
            cx.run_until_parked();
            view.update(cx, |o, _| (o.note.clone(), o.comments.len()))
        };
        assert_eq!(take(cx), ("imported 1 note from origami-comment-import-test.csv".into(), 1));
        let kept = view.update(cx, |o, _| o.comments[0].clone());
        assert_eq!(
            (kept.t, kept.home, kept.by.as_str(), kept.via.as_str(), kept.state),
            (1.5, Some(1), "Ada", "import", State::Open)
        );
        assert_eq!(
            take(cx).0,
            "imported 0 notes from origami-comment-import-test.csv \u{b7} 1 already here"
        );
        fs::write(&file, "nothing,useful\n1,2\n").unwrap();
        let (said, n) = take(cx);
        assert!(
            said.starts_with("origami-comment-import-test.csv was not imported: this CSV needs a column named comment") && n == 1,
            "{said}"
        );
    }

    // notes another program adds while the project is open are kept when the app next writes its own
    #[gpui::test]
    fn notes_added_outside_are_kept(cx: &mut TestAppContext) {
        let (view, cx) = crate::tests::window(cx, "comment-outside", "color(\"#203040\").for(4)");
        let path = env::temp_dir().join("origami-comment-outside-test.js");
        let file = crate::crash::kept(&path, "comments");
        let _ = fs::remove_file(&file);
        view.update_in(cx, |o, window, _| window.focus(&o.focus));
        cx.run_until_parked();
        let sheet = view.update(cx, |o, _| o.sheet());
        let write = |cx: &mut VisualTestContext, keys: &str| {
            cx.simulate_keystrokes("c");
            cx.simulate_click(sheet.center(), Modifiers::default());
            cx.simulate_keystrokes(keys);
        };
        write(cx, "o n e enter");
        let outside = |id, text: &str| {
            let mut all = super::read(&path);
            all.push(super::Comment::new(id, 2., (0.5, 0.5), text.into()));
            origami_engine::notes::write(&file, &all).unwrap();
        };
        outside(2, "from a file");
        write(cx, "t w o");
        outside(3, "while typing");
        cx.simulate_keystrokes("enter");
        let ids = |all: Vec<super::Comment>| all.iter().map(|c| (c.id, c.text.clone())).collect::<Vec<_>>();
        let want = [(1, "one"), (4, "two"), (2, "from a file"), (3, "while typing")].map(|(id, text)| (id, text.to_string()));
        assert_eq!(
            (ids(super::read(&path)), ids(view.update(cx, |o, _| o.comments.clone()))),
            (want.to_vec(), want.to_vec())
        );
        outside(9, "later");
        view.update(cx, |o, _| o.forget(2));
        assert_eq!(super::read(&path).iter().map(|c| c.id).collect::<Vec<_>>(), [1, 4, 3, 9]);
    }

    // the c key turns comment mode on and off, the pointer changes only over the picture,
    // and a c typed inside a comment is just a letter
    #[gpui::test]
    fn c_key_arms_the_comment_cursor(cx: &mut TestAppContext) {
        let (view, cx) = crate::tests::window(cx, "comment-key", "color(\"#203040\").for(4)");
        let _ = fs::remove_file(crate::crash::kept(&env::temp_dir().join("origami-comment-key-test.js"), "comments"));
        view.update_in(cx, |o, window, _| {
            window.focus(&o.focus);
            window.activate_window();
        });
        cx.run_until_parked();
        let marked = |cx: &mut VisualTestContext| view.update_in(cx, |o, window, cx| (o.commenting, o.marker(window, cx).is_some()));
        let sheet = view.update(cx, |o, _| o.sheet());
        cx.simulate_keystrokes("c");
        cx.simulate_mouse_move(sheet.center(), None, Modifiers::default());
        assert_eq!(marked(cx), (true, true));
        cx.simulate_event(MouseExitEvent::default());
        assert_eq!(marked(cx), (true, false));
        cx.simulate_mouse_move(sheet.center() + point(px(2.), px(2.)), None, Modifiers::default());
        assert_eq!(marked(cx), (true, true));
        cx.deactivate_window();
        assert_eq!(marked(cx), (true, false));
        view.update_in(cx, |_, window, _| window.activate_window());
        cx.simulate_mouse_move(point(px(1.), px(1.)), None, Modifiers::default());
        assert_eq!(marked(cx), (true, false));
        cx.simulate_keystrokes("c");
        cx.simulate_mouse_move(sheet.center(), None, Modifiers::default());
        assert_eq!(marked(cx), (false, false));
        view.update(cx, |o, _| o.mouse = false);
        cx.simulate_keystrokes("c");
        cx.simulate_click(sheet.center(), Modifiers::default());
        cx.simulate_keystrokes("c u t enter");
        assert_eq!(view.update(cx, |o, _| o.comments[0].text.clone()), "cut");
    }

    // while comment mode is on, a dialog opened over the picture shows the normal pointer until it closes
    #[gpui::test]
    fn dialogs_give_the_pointer_back(cx: &mut TestAppContext) {
        let (view, cx) = crate::tests::window(cx, "comment-dialog", "color(\"#203040\").for(4)");
        view.update_in(cx, |o, window, _| {
            window.focus(&o.focus);
            window.activate_window();
        });
        cx.run_until_parked();
        let sheet = view.update(cx, |o, _| o.sheet());
        cx.simulate_keystrokes("c");
        cx.simulate_mouse_move(sheet.center(), None, Modifiers::default());
        let marked = |cx: &mut VisualTestContext, flip: fn(&mut Origami)| {
            view.update(cx, |o, cx| {
                flip(o);
                cx.notify();
            });
            cx.run_until_parked();
            view.update_in(cx, |o, window, cx| o.marker(window, cx).is_some())
        };
        let flips: [(fn(&mut Origami), fn(&mut Origami)); 3] = [
            (|o| o.ask(), |o| o.ship = None),
            (|o| o.create(), |o| o.begin = None),
            (|o| o.help = true, |o| o.help = false),
        ];
        assert!(marked(cx, |_| ()));
        for (open, shut) in flips {
            assert_eq!((marked(cx, open), marked(cx, shut)), (false, true));
        }
    }

    // a checked-off comment leaves the picture and shows again only while it is picked in the list
    #[gpui::test]
    fn done_comments_show_only_when_picked(cx: &mut TestAppContext) {
        let (view, cx) = crate::tests::window(cx, "comment-done", "color(\"#203040\").for(4)");
        let kept = crate::crash::kept(&env::temp_dir().join("origami-comment-done-test.js"), "comments");
        let _ = fs::remove_file(kept);
        view.update_in(cx, |o, window, _| window.focus(&o.focus));
        cx.run_until_parked();
        let sheet = view.update(cx, |o, _| o.sheet());
        let pins = |cx: &mut VisualTestContext| view.update(cx, |o, _| (o.pins().len(), o.player.is_none()));
        cx.simulate_keystrokes("c");
        cx.simulate_click(sheet.center(), Modifiers::default());
        cx.simulate_keystrokes("o k enter");
        assert_eq!(pins(cx), (2, true));
        view.update(cx, |o, _| o.resolve(1, Some(true)));
        assert_eq!(pins(cx), (0, true));
        let list = cx.debug_bounds("comments").unwrap().center();
        cx.simulate_click(list, Modifiers::default());
        let row = cx.debug_bounds("add-comment").unwrap();
        cx.simulate_click(point(row.left() + px(60.), row.bottom() + px(13.)), Modifiers::default());
        assert_eq!(pins(cx), (2, true));
        cx.simulate_click(point(px(1.), px(1.)), Modifiers::default());
        assert_eq!(pins(cx), (0, true));
    }

    // a long comment wraps and grows taller instead of wider, growing upward near the bottom of the picture
    #[gpui::test]
    fn long_comments_wrap(cx: &mut TestAppContext) {
        let (view, cx) = crate::tests::window(cx, "comment-long", "color(\"#203040\").for(4)");
        view.update_in(cx, |o, window, _| window.focus(&o.focus));
        cx.run_until_parked();
        let sheet = view.update(cx, |o, _| o.sheet());
        let at = |x: f32, y: f32| sheet.origin + point(sheet.size.width * x, sheet.size.height * y);
        for y in [0.2, 0.9] {
            cx.simulate_keystrokes("c");
            cx.simulate_click(at(0.1, y), Modifiers::default());
            cx.simulate_keystrokes("x");
            let one = cx.debug_bounds("comment-words").unwrap();
            cx.simulate_keystrokes(&["m o r e space b l u e"; 6].join(" space "));
            let all = cx.debug_bounds("comment-words").unwrap();
            assert!(all.size.height > one.size.height + px(15.) && all.size.width <= px(260.));
            let level = if y < 0.6 {
                all.top() == one.top()
            } else {
                all.bottom() == one.bottom()
            };
            assert!(level);
            cx.simulate_keystrokes("escape");
        }
    }
}
