use crate::{
    Origami,
    feel::{DIALOG, enter},
    ship::{button, frame},
    view::RED,
};
use gpui::{AnyElement, Context, Keystroke, MouseButton, MouseDownEvent, div, prelude::*, rgb};

type Act = Box<dyn FnOnce(&mut Origami, &'static str, &mut Context<Origami>)>;

pub struct Doubt {
    pub line: String,
    pub cost: String,
    picks: &'static [&'static str],
    soft: bool,
    act: Act,
}

impl Origami {
    pub fn mull(
        &mut self,
        line: &str,
        cost: &str,
        picks: &'static [&'static str],
        act: impl FnOnce(&mut Self, &'static str, &mut Context<Self>) + 'static,
    ) {
        self.menu = "";
        self.doubt = Some(Doubt {
            line: line.into(),
            cost: cost.into(),
            picks,
            soft: !self.keyed,
            act: Box::new(act),
        });
    }

    pub fn waver(&mut self, key: &Keystroke, cx: &mut Context<Self>) {
        if matches!(key.key.as_str(), "escape" | "enter") {
            self.doubt = None;
        }
        cx.notify();
    }

    pub fn doubter(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let d = self.doubt.as_ref()?;
        let picks = d.picks.iter().map(|&label| {
            button(label, false)
                .when(["Remove", "Replace"].contains(&label), |d| d.text_color(rgb(RED)))
                .debug_selector(move || format!("doubt-{label}"))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                        if let Some(d) = this.doubt.take_if(|_| e.click_count < 2) {
                            (d.act)(this, label, cx);
                        }
                        cx.stop_propagation();
                        cx.notify();
                    }),
                )
        });
        let shut = |this: &mut Self, _: &MouseDownEvent, _: &mut gpui::Window, cx: &mut Context<Self>| {
            this.doubt = None;
            cx.stop_propagation();
            cx.notify();
        };
        let no = button("Cancel", true)
            .debug_selector(|| "doubt-Cancel".into())
            .on_mouse_down(MouseButton::Left, cx.listener(shut));
        let foot = div().child(div().flex_1()).children(picks).child(no);
        let panel = frame(&d.line, d.cost.clone(), None, foot, cx.listener(shut));
        Some(enter(panel, "doubt", DIALOG, d.soft))
    }
}

#[cfg(test)]
pub mod tests {
    use crate::Origami;
    use gpui::{Entity, Modifiers, TestAppContext, VisualTestContext};

    pub fn asked(view: &Entity<Origami>, cx: &mut VisualTestContext) -> Option<(String, String)> {
        view.update(cx, |o, _| o.doubt.as_ref().map(|d| (d.line.clone(), d.cost.clone())))
    }

    pub fn answer(view: &Entity<Origami>, cx: &mut VisualTestContext, pick: &'static str) {
        view.update(cx, |_, cx| cx.notify());
        cx.run_until_parked();
        let at = cx.debug_bounds(pick).unwrap().center();
        cx.simulate_click(at, Modifiers::default());
        cx.run_until_parked();
    }

    // return, escape and space never pick the button that removes or replaces, and a click on it does
    #[gpui::test]
    fn keys_never_remove(cx: &mut TestAppContext) {
        let (view, cx) = crate::tests::window(cx, "doubt", "color('#203040').for(1)");
        view.update_in(cx, |o, window, _| window.focus(&o.focus));
        let ask = |cx: &mut VisualTestContext| {
            view.update(cx, |o, cx| {
                o.note.clear();
                o.mull("Remove it?", "", &["Remove"], |o, pick, _| o.note = pick.into());
                cx.notify();
            });
            cx.run_until_parked();
        };
        for (key, open) in [("enter", false), ("escape", false), ("space", true)] {
            ask(cx);
            cx.simulate_keystrokes(key);
            assert_eq!(
                view.update(cx, |o, _| (o.doubt.is_some(), o.note.is_empty())),
                (open, true),
                "{key}"
            );
        }
        ask(cx);
        answer(&view, cx, "doubt-Remove");
        assert_eq!(view.update(cx, |o, _| (o.doubt.is_none(), o.note.clone())), (true, "Remove".into()));
    }
}
