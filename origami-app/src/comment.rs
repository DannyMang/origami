use crate::{
    Origami, crash,
    feel::{ENTER, enter},
    keys::stamp,
    stage::share,
    view::{BAR, BLUE, DIM, GREEN, INK, MUTED, TEXT, card},
};
use gpui::{
    App, Bounds, Context, Div, Keystroke, MouseButton, PathBuilder, Pixels, Point, Window, canvas, deferred, div, point, prelude::*, px,
    rgb, rgba,
};
use serde::{Deserialize, Serialize};
use std::{fs, path::Path};

#[derive(Clone, Serialize, Deserialize)]
pub struct Comment {
    pub id: u32,
    pub t: f64,
    pub x: f64,
    pub y: f64,
    pub text: String,
    pub done: bool,
}

pub fn read(script: &Path) -> Vec<Comment> {
    let text = origami_lang::load(&crash::kept(script, "comments"));
    text.ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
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

impl Origami {
    fn remember(&self) {
        let file = crash::kept(&self.script, "comments");
        let _ = file.parent().map(fs::create_dir_all);
        let _ = origami_lang::save(&file, serde_json::to_string(&self.comments).unwrap_or_default());
    }

    pub fn comment(&mut self) {
        (self.commenting, self.pen, self.menu) = (!self.commenting, false, "");
        if self.commenting {
            self.note = "click the picture where the change goes \u{b7} esc cancels".into();
        }
    }

    pub fn commenter(&self, cx: &mut Context<Self>) -> Div {
        self.tool(bubble(if self.commenting { TEXT } else { MUTED }), cx, |t, _, _| t.comment())
            .debug_selector(|| "comment-tool".into())
            .when(self.commenting, |d| d.bg(rgba(BLUE << 8 | 0x40)))
    }

    pub fn post(&mut self, at: Point<Pixels>) {
        let (x, y) = share(self.sheet(), at);
        if !(0. ..=1.).contains(&x) || !(0. ..=1.).contains(&y) {
            return self.note = "click inside the picture to place the comment".into();
        }
        let round = |v: f64| (v * 1e3).round() / 1e3;
        let id = self.comments.iter().map(|c| c.id).max().unwrap_or(0) + 1;
        (self.commenting, self.player) = (false, None);
        self.writing = Some(Comment {
            id,
            t: round(self.t),
            x: round(x),
            y: round(y),
            text: String::new(),
            done: false,
        });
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
            "v" if cmd => cx.read_from_clipboard().and_then(|i| i.text()).unwrap_or_default(),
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
        let Some(c) = self.writing.take() else { return };
        self.note.clear();
        if c.text.trim().is_empty() {
            return;
        }
        self.comments.push(c);
        self.comments.sort_by(|a, b| a.t.total_cmp(&b.t));
        self.remember();
    }

    pub fn resolve(&mut self, id: u32, done: Option<bool>) {
        if let Some(c) = self.comments.iter_mut().find(|c| c.id == id) {
            c.done = done.unwrap_or(!c.done);
            self.remember();
        }
    }

    fn forget(&mut self, id: u32) {
        self.comments.retain(|c| c.id != id);
        self.remember();
    }

    pub fn pins(&self) -> Vec<Div> {
        if self.player.is_some() || self.look.is_some() || self.full {
            return vec![];
        }
        let (sheet, room, frame) = (self.sheet(), self.stage, |t: f64| (t * self.fps()).round() as i64);
        let here = self.comments.iter().filter(|c| frame(c.t) == frame(self.t)).map(|c| (c, false));
        let shown = here.chain(self.writing.iter().map(|c| (c, true)));
        shown
            .flat_map(|(c, writing)| {
                let spot = sheet.origin - room.origin + point(sheet.size.width * c.x as f32, sheet.size.height * c.y as f32);
                let dot = div()
                    .absolute()
                    .left(spot.x - px(6.))
                    .top(spot.y - px(6.))
                    .size(px(12.))
                    .rounded(px(6.))
                    .border_2()
                    .border_color(rgb(INK))
                    .bg(rgb(if c.done { GREEN } else { BLUE }));
                let words = card()
                    .absolute()
                    .top(spot.y - px(11.))
                    .max_w(px(260.))
                    .px(px(8.))
                    .py(px(3.))
                    .flex()
                    .items_center()
                    .text_size(px(12.))
                    .text_color(rgb(if c.done { DIM } else { TEXT }))
                    .child(c.text.clone())
                    .when(writing, |d| d.child(div().flex_none().w(px(1.)).h(px(13.)).bg(rgb(TEXT))));
                let words = match c.x < 0.6 {
                    true => words.left(spot.x + px(12.)),
                    false => words.right(room.size.width - spot.x + px(12.)),
                };
                [dot, words]
            })
            .collect()
    }

    fn thread(&self, cx: &mut Context<Self>) -> Div {
        let side = |label: &'static str, color: u32, id: u32, f: fn(&mut Self, u32)| {
            div()
                .w(px(16.))
                .flex_none()
                .flex()
                .justify_center()
                .text_color(rgb(color))
                .hover(|s| s.text_color(rgb(TEXT)))
                .on_mouse_down(MouseButton::Left, Self::touch(cx, move |this, _, _, _| f(this, id)))
                .child(label)
        };
        let row = |c: &Comment| {
            let (id, t) = (c.id, c.t);
            let (mark, tone) = if c.done { ("\u{2713}", GREEN) } else { ("\u{25cb}", DIM) };
            div()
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
                        (this.player, this.menu) = (None, "");
                        this.seek(t);
                    }),
                )
                .child(side(mark, tone, id, |this, id| this.resolve(id, None)))
                .child(div().flex_none().text_color(rgb(DIM)).child(stamp(c.t)))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_color(rgb(if c.done { DIM } else { TEXT }))
                        .child(c.text.clone()),
                )
                .child(side("\u{2715}", DIM, id, Self::forget))
        };
        let rows: Vec<Div> = self.comments.iter().map(row).collect();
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

    pub fn inbox(&self, cx: &mut Context<Self>) -> Div {
        let list = (self.menu == "comments").then(|| deferred(enter(self.thread(cx), "comments", ENTER, true)));
        let open = self.comments.iter().filter(|c| !c.done).count();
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
    use gpui::{Modifiers, TestAppContext, VisualTestContext, point, px};
    use std::{env, fs, sync::Arc};

    // The speech bubble opens the list, its first row arms a comment at the playhead and a click in the
    // picture pins it there, as the bubble beside T and the pen does, typed words with enter keep it on disk, a click on its row goes back to its
    // frame and shows the pin, the circle checks it off and the cross deletes it while the list stays open,
    // and esc drops a comment being typed.
    #[gpui::test]
    fn comments_pin_to_the_picture(cx: &mut TestAppContext) {
        let path = env::temp_dir().join("origami-comment-test.js");
        let _ = fs::remove_file(crate::crash::kept(&path, "comments"));
        fs::write(&path, "color(\"#203040\").for(4)").unwrap();
        let tl = origami_lang::eval(&path, false, origami_engine::footprint).unwrap();
        let (view, cx) = cx.add_window_view(|window, cx| {
            let mut app = crate::fresh(cx.focus_handle(), vec![]);
            (app.script, app.lines, app.tl, app.t) = (path.clone(), vec!["color(\"#203040\").for(4)".into()], Arc::new(tl), 1.5);
            window.focus(&app.focus);
            app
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
            (kept.len(), kept[0].t, kept[0].x, kept[0].y, kept[0].text.as_str(), kept[0].done),
            (1, 1.5, 0.25, 0.75, "more blue", false)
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
        assert!(super::read(&path)[0].done && view.update(cx, |o, _| o.menu) == "comments");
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
}
