use crate::{Mode, Origami};
use gpui::{Bounds, Context, EntityInputHandler, KeyDownEvent, Keystroke, Modifiers, Pixels, Point, UTF16Selection, Window};
use std::{iter, ops::Range};

pub fn text(key: &Keystroke) -> bool {
    let (m, named) = (key.modifiers, ["enter", "escape", "backspace", "delete", "space", "tab"]);
    key.key_char.is_some() && !(named.contains(&key.key.as_str()) || m.platform || m.control || m.function)
}

fn units(s: &str) -> usize {
    s.encode_utf16().count()
}

impl Origami {
    pub fn sifting(&self) -> bool {
        ["font", "control", "face"].contains(&self.menu)
    }

    pub fn field(&self) -> bool {
        if let Some(page) = &self.desk {
            return page.hearing.is_none() && page.clash.is_none();
        }
        if self.begin.is_some() {
            return true;
        }
        if self.script.as_os_str().is_empty() || self.ship.is_some() {
            return false;
        }
        let line = matches!(self.mode, Mode::Command(_) | Mode::Search(_));
        let code = self.sifting() || self.finding.is_some() && !self.away || self.cursor.is_some() || line;
        self.words.is_some() || self.writing.is_some() || !self.full && code
    }

    pub fn poised(&self) -> bool {
        let busy = self.desk.is_some() || self.posed() || self.entry.is_some() || self.modal();
        self.pen && !(self.full || busy || self.field())
    }

    pub fn hears(&self) -> bool {
        self.field() || self.poised()
    }

    fn written(&self) -> String {
        if let Some(page) = &self.desk {
            return page.port.clone().unwrap_or(page.query.clone());
        }
        if let Some(b) = &self.begin {
            return b.name.clone();
        }
        if let Some(w) = &self.words {
            return w.now[..w.at].iter().collect();
        }
        if let Some(w) = &self.writing {
            return w.text.clone();
        }
        if self.sifting() {
            return self.sift.0.clone();
        }
        if let Some(q) = self.finding.as_ref().filter(|_| !self.away) {
            return q.clone();
        }
        match (self.cursor, &self.mode) {
            (Some((r, c)), _) => self.lines.get(r).map(|l| l.chars().take(c).collect()).unwrap_or_default(),
            (_, Mode::Command(s) | Mode::Search(s)) => s.clone(),
            _ => String::new(),
        }
    }

    fn composing(&self) -> Option<Range<usize>> {
        let (all, held) = (self.written(), units(&self.marked));
        (held > 0 && all.ends_with(&self.marked)).then(|| units(&all) - held..units(&all))
    }

    fn feed(&mut self, range: Option<Range<usize>>, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        if !self.hears() {
            return;
        }
        let all: Vec<u16> = self.written().encode_utf16().collect();
        let from = range.map(|r| r.start).or(self.composing().map(|r| r.start));
        let back = from.map_or(0, |a| String::from_utf16_lossy(&all[a.min(all.len())..]).chars().count());
        let struck = self.struck.take().filter(|k| back == 0 && k.key_char.as_deref() == Some(text));
        let fresh = |c: char| Keystroke {
            modifiers: Modifiers::default(),
            key: c.to_string(),
            key_char: Some(c.to_string()),
        };
        let keys = struck.map_or_else(|| text.chars().map(fresh).collect(), |k| vec![k]);
        let wipe = Keystroke::parse("backspace").unwrap();
        for keystroke in iter::repeat_n(wipe, back).chain(keys) {
            self.key(&KeyDownEvent { keystroke, is_held: false }, window, cx);
        }
    }
}

impl EntityInputHandler for Origami {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        _: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let all: Vec<u16> = self.written().encode_utf16().collect();
        Some(String::from_utf16_lossy(all.get(range)?))
    }

    fn selected_text_range(&mut self, _: bool, _: &mut Window, _: &mut Context<Self>) -> Option<UTF16Selection> {
        let at = units(&self.written());
        Some(UTF16Selection {
            range: at..at,
            reversed: false,
        })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.composing()
    }

    fn unmark_text(&mut self, _: &mut Window, _: &mut Context<Self>) {
        self.marked.clear();
    }

    fn replace_text_in_range(&mut self, range: Option<Range<usize>>, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.feed(range, text, window, cx);
        self.marked.clear();
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        _: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.feed(range, text, window, cx);
        self.marked = text.into();
    }

    fn bounds_for_range(&mut self, _: Range<usize>, near: Bounds<Pixels>, _: &mut Window, _: &mut Context<Self>) -> Option<Bounds<Pixels>> {
        Some(near)
    }

    fn character_index_for_point(&mut self, _: Point<Pixels>, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        None
    }
}

#[cfg(test)]
mod tests {
    use crate::{Origami, tests::window};
    use gpui::{Entity, EntityInputHandler, TestAppContext, VisualTestContext};

    fn editing<'a>(cx: &'a mut TestAppContext, name: &str) -> (Entity<Origami>, &'a mut VisualTestContext) {
        let (view, cx) = window(cx, name, "stack()");
        view.update_in(cx, |o, window, cx| {
            o.cursor = Some((0, 6));
            window.focus(&o.focus);
            cx.notify();
        });
        cx.run_until_parked();
        assert!(view.update(cx, |o, _| o.heard));
        (view, cx)
    }

    fn insert(view: &Entity<Origami>, cx: &mut VisualTestContext, text: &str) {
        view.update_in(cx, |o, window, cx| o.replace_text_in_range(None, text, window, cx));
    }

    // an emoji from the picker, or a whole word sent at once, lands in the script at the caret
    #[gpui::test]
    fn inserted_text_lands_in_the_script(cx: &mut TestAppContext) {
        let (view, cx) = editing(cx, "inserted");
        insert(&view, cx, "\u{1f600}");
        insert(&view, cx, "hello");
        assert_eq!(view.update(cx, |o, _| o.lines.clone()), ["stack(\u{1f600}hello)"]);
        cx.simulate_input("\u{e9}\u{65e5}");
        assert_eq!(view.update(cx, |o, _| o.lines.clone()), ["stack(\u{1f600}hello\u{e9}\u{65e5})"]);
    }

    // while a japanese word is being composed its letters show in the script, and the chosen word replaces them
    #[gpui::test]
    fn composing_text_shows_then_is_replaced(cx: &mut TestAppContext) {
        let (view, cx) = editing(cx, "composing");
        let mark = |cx: &mut VisualTestContext, text: &str| {
            view.update_in(cx, |o, window, cx| {
                o.replace_and_mark_text_in_range(None, text, None, window, cx);
                (o.lines[0].clone(), o.marked_text_range(window, cx))
            })
        };
        assert_eq!(mark(cx, "\u{306b}"), ("stack(\u{306b})".into(), Some(6..7)));
        assert_eq!(
            mark(cx, "\u{306b}\u{307b}\u{3093}"),
            ("stack(\u{306b}\u{307b}\u{3093})".into(), Some(6..9))
        );
        insert(&view, cx, "\u{65e5}\u{672c}");
        let seen = view.update_in(cx, |o, window, cx| (o.lines[0].clone(), o.marked_text_range(window, cx)));
        assert_eq!(seen, ("stack(\u{65e5}\u{672c})".into(), None));
    }

    // an accent picked from the press-and-hold menu replaces the letter that was held
    #[gpui::test]
    fn an_accent_replaces_the_held_letter(cx: &mut TestAppContext) {
        let (view, cx) = editing(cx, "accent");
        cx.simulate_keystrokes("e");
        view.update_in(cx, |o, window, cx| o.replace_text_in_range(Some(6..7), "\u{e9}", window, cx));
        assert_eq!(view.update(cx, |o, _| o.lines.clone()), ["stack(\u{e9})"]);
    }

    // each key typed in the script, a comment or the find bar adds its letter once, capitals included
    #[gpui::test]
    fn plain_typing_is_not_doubled(cx: &mut TestAppContext) {
        let (view, cx) = editing(cx, "doubled");
        cx.simulate_keystrokes("a shift-b space c backspace");
        assert_eq!(view.update(cx, |o, _| o.lines.clone()), ["stack(aB )"]);
        view.update(cx, |o, cx| {
            (o.cursor, o.finding) = (None, Some(String::new()));
            cx.notify();
        });
        cx.simulate_keystrokes("a c");
        insert(&view, cx, "\u{e9}");
        assert_eq!(view.update(cx, |o, _| o.finding.clone()), Some("ac\u{e9}".into()));
    }

    // undo takes back the word just typed instead of one letter, and a space, a pause or moving the
    // caret starts a new step
    #[gpui::test]
    fn undo_takes_back_a_word(cx: &mut TestAppContext) {
        let (view, cx) = editing(cx, "undo-word");
        let typed = |cx: &mut VisualTestContext, keys: &str| {
            cx.simulate_keystrokes(keys);
            view.update(cx, |o, _| o.lines[0].clone())
        };
        assert_eq!(typed(cx, "a b space c d"), "stack(ab cd)");
        assert_eq!(typed(cx, "cmd-z"), "stack(ab)");
        assert_eq!(typed(cx, "cmd-z"), "stack()");
        assert_eq!(typed(cx, "cmd-shift-z cmd-shift-z"), "stack(ab cd)");
        assert_eq!(typed(cx, "end left e f"), "stack(ab cdef)");
        assert_eq!(typed(cx, "cmd-z"), "stack(ab cd)");
        typed(cx, "end left g h");
        view.update(cx, |o, _| o.run.as_mut().unwrap().2 -= std::time::Duration::from_secs(2));
        assert_eq!(typed(cx, "i"), "stack(ab cdghi)");
        assert_eq!(typed(cx, "cmd-z"), "stack(ab cdgh)");
        assert_eq!(typed(cx, "cmd-z"), "stack(ab cd)");
    }

    // with no text field open, the one-key shortcuts still act and nothing is typed into the script
    #[gpui::test]
    fn shortcuts_work_without_a_text_field(cx: &mut TestAppContext) {
        let src = "stack(color(\"#203040\").for(4))";
        let (view, cx) = window(cx, "shortcuts", src);
        view.update_in(cx, |o, window, _| window.focus(&o.focus));
        cx.run_until_parked();
        insert(&view, cx, "x");
        cx.simulate_keystrokes("c");
        let seen = view.update(cx, |o, _| (o.field(), o.commenting, o.lines.clone()));
        assert_eq!(seen, (false, true, vec![src.to_string()]));
    }
}
