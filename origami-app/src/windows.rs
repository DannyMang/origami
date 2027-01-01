use crate::{
    Origami,
    feel::press,
    journal, menu, mouse,
    prefs::Prefs,
    pulse, release,
    ship::hint,
    view::{BORDER, TEXT, card},
};
use gpui::{
    AnyWindowHandle, App, AppContext, Bounds, Context, Div, MouseButton, MouseDownEvent, Pixels, Stateful, TitlebarOptions, Window,
    WindowBounds, WindowOptions, deferred, div, point, prelude::*, px, rgb, size,
};
use std::{
    future::{Future, poll_fn},
    path::{Path, PathBuf},
    pin::pin,
    task::Poll,
    time::{Duration, Instant},
};

pub const PACE: Duration = Duration::from_millis(16);
const NAP: Duration = Duration::from_millis(50);
const REST: Duration = Duration::from_secs(3);

pub fn label(p: &Path) -> (String, String) {
    let name = |p: Option<&Path>| p.and_then(Path::file_name).unwrap_or_default().to_string_lossy().to_string();
    let (stem, dir) = (p.file_stem().unwrap_or_default().to_string_lossy().to_string(), name(p.parent()));
    let title = if stem == "edit" { dir.clone() } else { stem };
    let held = if title == dir {
        name(p.parent().and_then(Path::parent))
    } else {
        dir
    };
    (title, held)
}

pub fn front(cx: &App) -> Option<AnyWindowHandle> {
    let mine = |all: Vec<AnyWindowHandle>| all.into_iter().find(|w| w.downcast::<Origami>().is_some());
    cx.window_stack().and_then(mine).or_else(|| mine(cx.windows()))
}

pub fn ahead(window: &Window, cx: &App) -> bool {
    front(cx) == Some(window.window_handle())
}

pub fn lift(path: &Path, window: &Window, cx: &mut App) -> bool {
    let me = window.window_handle();
    let mut all = cx
        .windows()
        .into_iter()
        .filter(|w| *w != me)
        .filter_map(|w| w.downcast::<Origami>());
    let Some(held) = all.find(|w| w.read(cx).is_ok_and(|o| o.script == path)) else {
        return false;
    };
    cx.defer(move |cx| drop(held.update(cx, |_, window, _| window.activate_window())));
    true
}

pub fn raise(cx: &mut App, prefs: Prefs, frame: Bounds<Pixels>, script: PathBuf, first: bool) -> anyhow::Result<()> {
    let options = WindowOptions {
        titlebar: Some(TitlebarOptions {
            title: Some("origami".into()),
            appears_transparent: true,
            traffic_light_position: None,
        }),
        window_bounds: Some(WindowBounds::Windowed(frame)),
        window_min_size: Some(size(px(680.), px(330.))),
        ..Default::default()
    };
    cx.open_window(options, |window, cx| {
        cx.new(|cx: &mut Context<Origami>| {
            let focus = cx.focus_handle();
            window.focus(&focus);
            cx.on_app_quit(Origami::keep).detach();
            let weak = cx.weak_entity();
            window.on_window_should_close(cx, move |window, cx| {
                let ask = |this: &mut Origami, cx: &mut Context<Origami>| {
                    this.seal(false);
                    let busy = this.dirty || this.pending() || this.export.is_some();
                    match busy {
                        true => this.leave(window, cx),
                        false => drop(this.keep(cx)),
                    }
                    !busy
                };
                weak.update(cx, ask).unwrap_or(true)
            });
            cx.observe_window_activation(window, |this, window, cx| {
                if window.is_window_active() {
                    this.woke(cx);
                }
            })
            .detach();
            cx.observe_self(|this, _| this.rouse()).detach();
            cx.spawn_in(window, async move |this, cx| {
                let turn = |this: &mut Origami, window: &mut Window, cx: &mut Context<Origami>| {
                    let seen = this.stirs;
                    this.tick(window, cx);
                    this.resting().then_some(seen)
                };
                while let Ok(rest) = this.update_in(cx, turn) {
                    let Some(seen) = rest else {
                        cx.background_executor().timer(PACE).await;
                        continue;
                    };
                    let mut nap = pin!(cx.background_executor().timer(NAP));
                    poll_fn(|task| {
                        let stirred = this.update(cx, |this, _| {
                            this.waker = Some(task.waker().clone());
                            this.stirs != seen
                        });
                        match stirred.unwrap_or(true) {
                            true => Poll::Ready(()),
                            false => nap.as_mut().poll(task),
                        }
                    })
                    .await;
                }
            })
            .detach();
            if first {
                let check = prefs.updates;
                cx.spawn_in(window, async move |this, cx| {
                    let seen = cx
                        .background_executor()
                        .spawn(async move { (pulse::launch(), release::latest(check)) });
                    let (crashed, latest) = seen.await;
                    this.update_in(cx, |this, window, cx| {
                        this.crashed = crashed;
                        cx.notify();
                        this.offer(latest, false, window, cx)
                    })
                })
                .detach();
            }
            let mut app = crate::fresh(focus, mouse::opened());
            if prefs.layout {
                (app.side, app.dock) = (prefs.side, prefs.dock);
            }
            (app.prefs, app.prior) = (prefs.clone(), prefs);
            app.prefs.panel |= !app.prefs.layout;
            match script.as_os_str().is_empty() {
                true => app.hoist(cx),
                false => app.open(script, cx),
            }
            app
        })
    })?;
    share(cx);
    Ok(())
}

pub fn closing(cx: &mut App) {
    cx.on_window_closed(|cx| match cx.windows().is_empty() {
        true => cx.quit(),
        false => share(cx),
    })
    .detach();
}

fn share(cx: &mut App) {
    for window in cx.windows().into_iter().filter_map(|w| w.downcast::<Origami>()) {
        let _ = window.update(cx, |o, _, cx| o.room(cx));
    }
}

impl Origami {
    fn rouse(&mut self) {
        (self.stirs, self.lively) = (self.stirs + 1, Instant::now());
        if let Some(waker) = self.waker.take() {
            waker.wake();
        }
    }

    fn resting(&mut self) -> bool {
        if self.player.is_some() || self.busy || self.export.is_some() || self.filming() {
            self.lively = Instant::now();
        }
        self.lively.elapsed() > REST
    }

    pub fn travel(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = menu::readable(&path, window, cx) else { return };
        if path == self.script || lift(&path, window, cx) {
            return;
        }
        let (prefs, at) = (self.prefs.clone(), window.bounds());
        let frame = Bounds::new(at.origin + point(px(24.), px(24.)), at.size);
        cx.defer(move |cx| {
            if let Err(e) = raise(cx, prefs, frame, path, false) {
                journal::log(&format!("the window could not be opened: {e}"));
            }
        });
    }

    pub fn projects(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let heading = |s: &str| hint(s).px(px(8.)).pt(px(6.)).pb(px(2.));
        let line = |p: &Path| {
            let (name, held) = label(p);
            let held = hint(&held).flex_none().max_w(px(120.)).truncate().debug_selector(|| "held".into());
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .justify_between()
                .gap_4()
                .child(div().min_w_0().truncate().text_color(rgb(TEXT)).child(name))
                .child(held)
        };
        let here = div().h(px(26.)).px(px(8.)).flex().items_center().child(line(&self.script));
        let others: Vec<_> = self
            .recent
            .iter()
            .filter(|p| **p != self.script && p.exists())
            .enumerate()
            .map(|(n, p)| {
                let path = p.clone();
                self.tool(line(p), cx, move |t, window, cx| t.travel(path.clone(), window, cx))
                    .id(("recent", n))
            })
            .collect();
        let list = card()
            .absolute()
            .top(px(30.))
            .left_0()
            .w(px(320.))
            .p_1()
            .flex()
            .flex_col()
            .text_size(px(13.))
            .occlude()
            .capture_any_mouse_down(cx.listener(|t, _, _, cx| {
                t.menu = "";
                cx.notify();
            }))
            .debug_selector(|| "project list".into())
            .child(heading("This Window"))
            .child(here)
            .children((!others.is_empty()).then(|| heading("Recent Projects")))
            .children(others)
            .child(div().h(px(1.)).my_1().bg(rgb(BORDER)))
            .child(self.tool("Open\u{2026}", cx, |t, window, cx| t.browse(false, None, window, cx, Self::travel)));
        let shown = (self.menu == "projects").then(|| deferred(self.unroll(list, "projects")));
        let flip = |t: &mut Self, _: &MouseDownEvent, _: &mut Window, _: &mut Context<Self>| {
            t.menu = if t.shut == "projects" { "" } else { "projects" }
        };
        press(div(), "projects")
            .h(px(26.))
            .px(px(8.))
            .flex()
            .items_center()
            .rounded(px(4.))
            .text_color(rgb(TEXT))
            .whitespace_nowrap()
            .cursor_pointer()
            .hover(|s| s.bg(rgb(BORDER)))
            .when(self.menu == "projects", |d| d.bg(rgb(BORDER)))
            .on_mouse_down(MouseButton::Left, Self::touch(cx, flip))
            .min_w_0()
            .child(div().min_w_0().truncate().child(label(&self.script).0))
            .relative()
            .debug_selector(|| "projects".into())
            .children(shown)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{TestAppContext, WindowHandle};
    use origami_engine::Preview;
    use std::fs;

    // a project is named after its script, or its folder for an edit.js, beside the folder that holds it
    #[test]
    fn names_projects() {
        let named = |p: &str| label(Path::new(p));
        assert_eq!(named("/m/Origami/agi/edit.js"), ("agi".into(), "Origami".into()));
        assert_eq!(named("/m/Desktop/test.js"), ("test".into(), "Desktop".into()));
    }

    // a long project name is cut short so it and the folder beside it stay inside the project list, which closes on a click
    #[gpui::test]
    fn long_names_stay_in_the_list(cx: &mut TestAppContext) {
        let (view, cx) = crate::tests::window(cx, "windows-long", "color(\"#000\").for(1)");
        view.update(cx, |o, cx| {
            o.script = Path::new("/m").join("folder".repeat(20)).join("n".repeat(80)).join("edit.js");
            o.menu = "projects";
            cx.notify();
        });
        cx.run_until_parked();
        let (list, held) = (cx.debug_bounds("project list").unwrap(), cx.debug_bounds("held").unwrap());
        assert!(held.right() <= list.right() && held.left() > list.left(), "{held:?} {list:?}");
        cx.simulate_click(held.center(), gpui::Modifiers::default());
        assert_eq!(view.update(cx, |o, _| o.menu), "");
    }

    // a window opens with the code panel hidden when the last one was closed that way, and showing it brings back its
    // width, while with remembering the layout switched off it opens with the panel
    #[gpui::test]
    fn windows_remember_a_hidden_panel(cx: &mut TestAppContext) {
        let path = crate::tests::scratch("windows-panel").join("edit.js");
        fs::write(&path, "text(\"a\").for(1)\n").unwrap();
        for layout in [true, false] {
            let mut prefs = Prefs::default();
            (prefs.layout, prefs.panel, prefs.side) = (layout, false, 400.);
            let frame = Bounds::new(point(px(0.), px(0.)), size(px(1200.), px(700.)));
            cx.update(|cx| raise(cx, prefs, frame, path.clone(), false)).unwrap();
            cx.run_until_parked();
            let window = cx.update(|cx| cx.windows().last().unwrap().downcast::<Origami>().unwrap());
            let seen = window.update(cx, |o, _, _| {
                let was = (o.prefs.panel, o.side);
                o.untuck();
                (was, o.side)
            });
            let want = if layout { ((false, 0.), 400.) } else { ((true, 520.), 520.) };
            assert_eq!(seen.unwrap(), want);
            window.update(cx, |_, window, _| window.remove_window()).unwrap();
        }
    }

    // a project opens in its own window, an open one comes to the front instead, windows share the frame memory, closing one keeps the other
    #[gpui::test]
    fn projects_open_in_their_own_windows(cx: &mut TestAppContext) {
        let dir = fs::canonicalize(crate::tests::scratch("windows")).unwrap();
        let (a, b) = (dir.join("a/a.js"), dir.join("b/b.js"));
        for p in [&a, &b] {
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, "text(\"a\").for(1)\n").unwrap();
        }
        cx.update(menu::install);
        cx.update(closing);
        let frame = Bounds::new(point(px(0.), px(0.)), size(px(800.), px(500.)));
        cx.update(|cx| raise(cx, Prefs::default(), frame, a.clone(), false)).unwrap();
        cx.run_until_parked();
        let all = |cx: &mut TestAppContext| -> Vec<WindowHandle<Origami>> {
            cx.update(|cx| cx.windows().into_iter().filter_map(|w| w.downcast::<Origami>()).collect())
        };
        let scripts = |cx: &mut TestAppContext| -> Vec<PathBuf> {
            all(cx).iter().map(|w| w.update(cx, |o, _, _| o.script.clone()).unwrap()).collect()
        };
        let first = all(cx)[0];
        let go = |cx: &mut TestAppContext| {
            first.update(cx, |o, window, cx| o.travel(b.clone(), window, cx)).unwrap();
            cx.run_until_parked();
        };
        let rooms = |cx: &mut TestAppContext| -> Vec<usize> {
            all(cx)
                .iter()
                .map(|w| w.update(cx, |o, _, _| o.preview.lock().unwrap().room).unwrap())
                .collect()
        };
        let room = Preview::default().room;
        assert_eq!(rooms(cx), [room]);
        go(cx);
        assert_eq!(scripts(cx), [a.clone(), b.clone()]);
        assert_eq!(rooms(cx), [room / 2, room / 2]);
        let second = all(cx)[1];
        for f in [Origami::travel, Origami::switch] {
            first.update(cx, |_, window, _| window.activate_window()).unwrap();
            first.update(cx, |o, window, cx| f(o, b.clone(), window, cx)).unwrap();
            cx.run_until_parked();
            assert_eq!(scripts(cx), [a.clone(), b.clone()]);
            assert!(cx.update(|cx| cx.active_window()) == Some(second.into()));
        }
        first.update(cx, |o, window, cx| o.leave(window, cx)).unwrap();
        cx.run_until_parked();
        assert_eq!(scripts(cx), [b]);
        assert_eq!(rooms(cx), [room]);
    }

    // a window where nothing has happened for a while looks for changes 20 times a second instead of 60 and still loads
    // a script changed on disk. anything that redraws it wakes it at once, and playing, drawing or exporting keeps the full pace
    #[gpui::test]
    fn quiet_windows_rest(cx: &mut TestAppContext) {
        let path = fs::canonicalize(crate::tests::scratch("windows-rest")).unwrap().join("a.js");
        fs::write(&path, "text(\"a\").for(9)\n").unwrap();
        let frame = Bounds::new(point(px(0.), px(0.)), size(px(800.), px(500.)));
        cx.update(|cx| raise(cx, Prefs::default(), frame, path.clone(), false)).unwrap();
        let view = cx.update(|cx| cx.windows()[0].downcast::<Origami>().unwrap());
        let pass = |cx: &mut TestAppContext, ms: usize, quiet: bool| -> u8 {
            view.update(cx, |o, _, _| o.desk = Some(Default::default())).unwrap();
            for _ in 0..ms {
                if quiet {
                    view.update(cx, |o, _, _| o.lively = Instant::now() - REST * 2).unwrap();
                }
                cx.executor().advance_clock(Duration::from_millis(1));
                cx.run_until_parked();
            }
            view.update(cx, |o, _, _| o.desk.take().unwrap().ticks).unwrap()
        };
        assert!(pass(cx, 480, false) >= 28);
        let slow = pass(cx, 500, true);
        assert!((9..=11).contains(&slow), "{slow}");
        fs::write(&path, "text(\"b\").for(9)\n").unwrap();
        pass(cx, 50, true);
        assert_eq!(view.update(cx, |o, _, _| o.lines.clone()).unwrap(), ["text(\"b\").for(9)"]);
        pass(cx, 500, true);
        while view.update(cx, |o, _, _| o.waker.is_none()).unwrap() {
            pass(cx, 1, true);
        }
        let woken = view.update(cx, |o, _, cx| {
            o.desk = Some(Default::default());
            cx.notify();
        });
        woken.unwrap();
        cx.run_until_parked();
        assert_eq!(view.update(cx, |o, _, _| o.desk.as_ref().unwrap().ticks).unwrap(), 1);
        assert!(pass(cx, 480, false) >= 28);
        let states: [fn(&mut Origami); 3] = [
            |o| o.player = Some((Instant::now(), 0., None)),
            |o| (o.player, o.busy) = (None, true),
            |o| (o.busy, o.export) = (false, Some(Default::default())),
        ];
        for (i, set) in states.into_iter().enumerate() {
            view.update(cx, |o, _, _| set(o)).unwrap();
            pass(cx, 60, true);
            let ticks = pass(cx, 480, true);
            assert!(ticks >= 28, "{i} {ticks}");
        }
    }

    // quitting with several windows closes the saved ones and asks about each unsaved one, whose text is kept against a crash
    #[gpui::test]
    fn quitting_asks_about_each_unsaved_window(cx: &mut TestAppContext) {
        let dir = fs::canonicalize(crate::tests::scratch("windows-quit")).unwrap();
        let all = [dir.join("a/a.js"), dir.join("b/b.js"), dir.join("c/c.js")];
        for p in &all {
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, "text(\"a\").for(1)\n").unwrap();
            let _ = fs::remove_file(crate::crash::spare(p));
        }
        cx.update(menu::install);
        let frame = Bounds::new(point(px(0.), px(0.)), size(px(800.), px(500.)));
        cx.update(|cx| raise(cx, Prefs::default(), frame, all[0].clone(), false)).unwrap();
        cx.run_until_parked();
        let open = |cx: &mut TestAppContext| -> Vec<WindowHandle<Origami>> {
            cx.update(|cx| cx.windows().into_iter().filter_map(|w| w.downcast::<Origami>()).collect())
        };
        let first = open(cx)[0];
        for p in &all[1..] {
            first.update(cx, |o, window, cx| o.travel(p.clone(), window, cx)).unwrap();
            cx.run_until_parked();
        }
        let tick = |cx: &mut TestAppContext| {
            for _ in 0..5 {
                cx.executor().advance_clock(Duration::from_millis(100));
                cx.run_until_parked();
            }
        };
        tick(cx);
        let wins = open(cx);
        assert_eq!(wins.len(), 3);
        for (w, s) in wins[1..].iter().zip(["b", "c"]) {
            w.update(cx, |o, _, _| (o.lines, o.dirty) = (vec![format!("text(\"{s}\").for(2)")], true))
                .unwrap();
        }
        tick(cx);
        let kept = |p: &PathBuf| fs::read_to_string(crate::crash::spare(p)).ok().map(|t| t.contains(").for(2)"));
        assert_eq!(all.iter().map(kept).collect::<Vec<_>>(), [None, Some(true), Some(true)]);
        cx.dispatch_action(first.into(), menu::Quit);
        cx.run_until_parked();
        cx.simulate_prompt_answer("Cancel");
        cx.simulate_prompt_answer("Discard");
        cx.run_until_parked();
        let left: Vec<_> = open(cx)
            .iter()
            .map(|w| w.update(cx, |o, _, _| (o.script.clone(), o.dirty)).unwrap())
            .collect();
        assert_eq!(left, [(all[1].clone(), true)]);
        assert_eq!(all.iter().map(kept).collect::<Vec<_>>(), [None, Some(true), None]);
    }

    // closing a window while words typed on the picture cannot go back on their line asks first and keeps the window open
    #[gpui::test]
    fn closing_asks_about_typed_words(cx: &mut TestAppContext) {
        let path = fs::canonicalize(crate::tests::scratch("windows-words")).unwrap().join("a.js");
        fs::write(&path, "text(\"a\").for(9)\n").unwrap();
        let frame = Bounds::new(point(px(0.), px(0.)), size(px(800.), px(500.)));
        cx.update(|cx| raise(cx, Prefs::default(), frame, path, false)).unwrap();
        cx.run_until_parked();
        let view = cx.update(|cx| cx.windows()[0].downcast::<Origami>().unwrap());
        view.update(cx, |o, _, _| {
            o.spell(0, (0, 0), "a", false);
            o.words.as_mut().unwrap().now = vec!['b'];
            o.lines[0] = "text(\"a\").for(2)".into();
        })
        .unwrap();
        let mut window = gpui::VisualTestContext::from_window(view.into(), cx);
        assert!(!window.simulate_close());
        assert!(cx.has_pending_prompt());
    }

    // a length still in its box when the window closes is not lost: with nothing unsaved it is written and the window closes, with
    // unsaved typing save saves that first and then writes the length, and when the code does not run the window stays and says
    // why; discard writes neither and cancel keeps the window with the length written
    #[gpui::test]
    fn closing_keeps_a_typed_length(cx: &mut TestAppContext) {
        let src = "stack(\n  color('#111').for(4),\n  text('b').for(1),\n)";
        let both = src.replace("for(4)", "for(2.00)").replace("'b'", "'typed'");
        let typed = ("'b'", "'typed'");
        for (i, (old, new), pick, disk, open) in [
            (0, ("", ""), "", src.replace("for(4)", "for(2.00)"), None),
            (1, typed, "Save", both.clone(), None),
            (2, typed, "Discard", src.into(), None),
            (3, typed, "Cancel", both, Some("")),
            (4, ("for(4)", "for(3)"), "Save", src.replace("for(4)", "for(2.00)"), None),
            (5, ("'b')", "'b'"), "Save", src.replace("'b')", "'b'"), Some("never closed")),
        ] {
            for late in [false, true] {
                let path = fs::canonicalize(crate::tests::scratch(&format!("close-length-{i}-{late}"))).unwrap();
                let path = path.join("edit.js");
                fs::write(&path, src).unwrap();
                let frame = Bounds::new(point(px(0.), px(0.)), size(px(1200.), px(800.)));
                cx.update(|cx| raise(cx, Prefs::default(), frame, path.clone(), false)).unwrap();
                cx.run_until_parked();
                let view = cx.update(|cx| cx.windows()[0].downcast::<Origami>().unwrap());
                let wait = |cx: &mut TestAppContext| {
                    for _ in 0..20 {
                        cx.executor().advance_clock(Duration::from_millis(20));
                        cx.run_until_parked();
                    }
                };
                wait(cx);
                view.update(cx, |o, _, cx| {
                    (o.adjust, o.prefs.panel) = (true, true);
                    o.pick(0);
                    if !old.is_empty() {
                        o.draft(|o| o.lines = src.replacen(old, new, 1).lines().map(String::from).collect());
                    }
                    cx.notify();
                })
                .unwrap();
                wait(cx);
                let mut window = gpui::VisualTestContext::from_window(view.into(), cx);
                let at = window.debug_bounds("adjust-length").unwrap().center();
                window.simulate_click(at, gpui::Modifiers::default());
                window.simulate_keystrokes("2");
                assert_eq!(window.simulate_close(), pick.is_empty(), "{new} {pick}");
                if late {
                    wait(cx);
                }
                if !pick.is_empty() {
                    cx.simulate_prompt_answer(pick);
                }
                wait(cx);
                let left = fs::read_to_string(&path).unwrap();
                assert_eq!(left.trim_end(), disk, "{new} {pick} {late}");
                if pick.is_empty() {
                    cx.update_window(view.into(), |_, window, _| window.remove_window()).unwrap();
                    cx.run_until_parked();
                }
                let note = view.update(cx, |o, window, _| {
                    window.remove_window();
                    o.dirty = false;
                    o.note.clone()
                });
                match open {
                    Some(why) => assert!(note.as_ref().is_ok_and(|n| n.contains(why)), "{new} {pick} {late} {note:?}"),
                    None => assert!(note.is_err(), "{new} {pick} {late} {note:?}"),
                }
                cx.run_until_parked();
            }
        }
    }

    const ROWS: &str = "stack(\n  color('#111').for(4),\n  text('b').for(1),\n)";

    fn wait(cx: &mut TestAppContext) {
        for _ in 0..30 {
            cx.executor().advance_clock(Duration::from_millis(20));
            cx.run_until_parked();
        }
    }

    fn staged(cx: &mut TestAppContext, name: &str, text: &str) -> (gpui::WindowHandle<Origami>, PathBuf) {
        let path = fs::canonicalize(crate::tests::scratch(name)).unwrap().join("edit.js");
        fs::write(&path, ROWS).unwrap();
        let frame = Bounds::new(point(px(0.), px(0.)), size(px(1200.), px(800.)));
        cx.update(|cx| raise(cx, Prefs::default(), frame, path.clone(), false)).unwrap();
        wait(cx);
        let view = cx.update(|cx| cx.windows()[0].downcast::<Origami>().unwrap());
        view.update(cx, |o, _, cx| {
            (o.adjust, o.prefs.panel, o.t) = (true, true, 1.);
            o.pick(0);
            if text != ROWS {
                o.draft(|o| o.lines = text.lines().map(String::from).collect());
            }
            cx.notify();
        })
        .unwrap();
        wait(cx);
        (view, path)
    }

    fn fill(cx: &mut TestAppContext, view: gpui::WindowHandle<Origami>, keys: &str) {
        let mut window = gpui::VisualTestContext::from_window(view.into(), cx);
        let at = window.debug_bounds("adjust-length").unwrap().center();
        window.simulate_click(at, gpui::Modifiers::default());
        window.simulate_keystrokes(keys);
    }

    // cmd+s in the length box saves the script whatever the box holds, also when the clip has unsaved typing or the code does not
    // run, and the length is then written on what was saved
    #[gpui::test]
    fn saving_from_the_length_box_saves(cx: &mut TestAppContext) {
        for (i, (old, new, keys, want)) in [
            ("for(4)", "for(3)", "2", "for(2.00)"),
            ("'b'", "'typed'", "2", "for(2.00)"),
            ("'b'", "'typed'", "4", "for(4)"),
            ("'b'", "'typed'", "0", "for(4)"),
            ("'b')", "'b'", "2", "for(4)"),
        ]
        .into_iter()
        .enumerate()
        {
            let text = ROWS.replacen(old, new, 1);
            let (view, path) = staged(cx, &format!("length-save-{i}"), &text);
            fill(cx, view, &format!("{keys} cmd-s"));
            wait(cx);
            let want = text.replace(if i == 0 { "for(3)" } else { "for(4)" }, want);
            assert_eq!(fs::read_to_string(&path).unwrap().trim_end(), want, "{new} {keys}");
            let (dirty, note) = view
                .update(cx, |o, window, _| {
                    window.remove_window();
                    (o.dirty, o.note.clone())
                })
                .unwrap();
            assert!(!dirty && !note.contains("save the script"), "{new} {keys} {note}");
            cx.run_until_parked();
        }
    }

    fn leaving_after_a_save_drops_nothing(cx: &mut TestAppContext, act: &str) {
        cx.update(menu::install);
        for way in ["close", "quit", "other", "new"] {
            for (old, new) in [("'b'", "'typed'"), ("for(4)", "for(3)"), ("'b')", "'b'")] {
                if act != "length" && new != "'typed'" {
                    continue;
                }
                let text = ROWS.replacen(old, new, 1);
                let (view, path) = staged(cx, &format!("leave-{act}-{way}-{}", new.len()), &text);
                let other = path.with_file_name("other.js");
                fs::write(&other, ROWS.replace("'b'", "'other'")).unwrap();
                if act == "length" {
                    fill(cx, view, "2");
                }
                view.update(cx, |o, window, cx| {
                    match act {
                        "length" => o.enact(),
                        "split" => o.act(crate::later::Act::Split, cx),
                        _ => o.act(crate::later::Act::Trim(false), cx),
                    }
                    o.store();
                    match way {
                        "other" => o.switch(other, window, cx),
                        "new" => {
                            o.create();
                            let b = o.begin.as_mut().unwrap();
                            (b.name, b.dir) = ("fresh".into(), path.parent().unwrap().into());
                            o.found(window, cx);
                        }
                        _ => {}
                    }
                })
                .unwrap();
                match way {
                    "close" => assert!(!gpui::VisualTestContext::from_window(view.into(), cx).simulate_close()),
                    "quit" => cx.update(|cx| cx.dispatch_action(&menu::Quit)),
                    _ => {}
                }
                assert!(!cx.has_pending_prompt(), "{act} {way} {new}");
                wait(cx);
                let left = fs::read_to_string(&path).unwrap();
                let now = view.update(cx, |o, window, _| {
                    window.remove_window();
                    (o.script.clone(), o.note.clone(), o.err.clone())
                });
                if new == "'b'" {
                    assert_eq!(left.trim_end(), text, "{act} {way}");
                    assert!(now.is_ok_and(|n| n.0 == path && !n.2.is_empty()), "{act} {way}");
                } else {
                    let want = if act == "length" { "'#111').for(2.00)" } else { "'#111').for(1" };
                    assert!(
                        left.contains(want) && (new != "'typed'" || left.contains(new)),
                        "{act} {way} {new}: {left}"
                    );
                    match way {
                        "close" | "quit" => assert!(now.is_err(), "{act} {way} {new} {now:?}"),
                        _ => assert!(
                            now.as_ref().is_ok_and(|n| n.0 != path && n.1.is_empty()),
                            "{act} {way} {new} {now:?}"
                        ),
                    }
                }
                cx.run_until_parked();
            }
        }
    }

    // closing, quitting, opening another script or creating a project right after a save first writes the length that still waits,
    // without asking; when the code does not run the window stays and says why
    #[gpui::test]
    fn leaving_writes_a_waiting_length(cx: &mut TestAppContext) {
        leaving_after_a_save_drops_nothing(cx, "length");
    }

    // leaving right after a save first makes the split that still waits
    #[gpui::test]
    fn leaving_makes_a_waiting_split(cx: &mut TestAppContext) {
        leaving_after_a_save_drops_nothing(cx, "split");
    }

    // leaving right after a save first makes the trim that still waits
    #[gpui::test]
    fn leaving_makes_a_waiting_trim(cx: &mut TestAppContext) {
        leaving_after_a_save_drops_nothing(cx, "trim");
    }

    // a length typed right after a split can name a clip the split has changed: save then keeps the split and the typing, and the
    // window stays and says that the length was not written
    #[gpui::test]
    fn closing_tells_of_a_length_lost_to_a_split(cx: &mut TestAppContext) {
        let (view, path) = staged(cx, "length-split", &ROWS.replace("'b'", "'typed'"));
        fill(cx, view, "2");
        view.update(cx, |o, _, cx| o.act(crate::later::Act::Split, cx)).unwrap();
        assert!(!gpui::VisualTestContext::from_window(view.into(), cx).simulate_close());
        cx.simulate_prompt_answer("Save");
        wait(cx);
        let left = fs::read_to_string(&path).unwrap();
        assert!(left.contains("for(3)") && left.contains("'typed'"), "{left}");
        let note = view.update(cx, |o, _, _| o.note.clone()).unwrap();
        assert!(note.contains("changed in the meantime"), "{note}");
        assert!(gpui::VisualTestContext::from_window(view.into(), cx).simulate_close());
    }

    fn discarded_typing_stays_discarded(cx: &mut TestAppContext, act: &str) {
        for late in [false, true] {
            let (view, path) = staged(cx, &format!("spurned-{act}-{late}"), &ROWS.replace("'b'", "'typed'"));
            if act == "length" {
                fill(cx, view, "2");
            }
            view.update(cx, |o, window, cx| {
                o.export = Some(std::sync::Arc::new(std::sync::Mutex::new((String::new(), false))));
                match act {
                    "length" => {
                        o.enact();
                        o.resume(window, cx);
                    }
                    "split" => o.act(crate::later::Act::Split, cx),
                    "trim" => o.act(crate::later::Act::Trim(true), cx),
                    _ => {
                        let c = o.tl.clips[0].clone();
                        let x = |o: &Origami, t: f64| px(o.lead() + (t / o.per_px(window)) as f32);
                        o.grab(&c, x(o, 4.), window);
                        o.vouch(cx);
                        o.drag_to(x(o, 3.), window);
                        o.release();
                    }
                }
                o.leave(window, cx);
            })
            .unwrap();
            if late {
                wait(cx);
            }
            cx.simulate_prompt_answer("Discard");
            wait(cx);
            assert!(cx.has_pending_prompt(), "{act} {late}");
            cx.simulate_prompt_answer("Cancel");
            wait(cx);
            assert_eq!(fs::read_to_string(&path).unwrap(), ROWS, "{act} {late}");
            view.update(cx, |o, window, _| {
                assert!(!o.queued() && o.edging.is_none() && o.drag.is_none(), "{act} {late}");
                o.export = None;
                window.remove_window();
            })
            .unwrap();
            cx.run_until_parked();
        }
    }

    // with nothing unsaved, a window closes at once while files are still being added, also when a length waits for them
    #[gpui::test]
    fn adding_files_does_not_hold_the_window(cx: &mut TestAppContext) {
        let (view, path) = staged(cx, "adding-close", ROWS);
        fill(cx, view, "2");
        view.update(cx, |o, _, _| {
            o.media.adding = true;
            o.falling.push((vec![path.with_file_name("none.mp4")], Default::default()));
        })
        .unwrap();
        assert!(gpui::VisualTestContext::from_window(view.into(), cx).simulate_close());
    }

    // a copy waiting when a window closes does not keep it open, and when a split before it was refused the window stays with that
    // reason and not with what was copied
    #[gpui::test]
    fn a_copy_is_no_refusal(cx: &mut TestAppContext) {
        use crate::later::Act;
        for (own, text) in [(false, ROWS.into()), (true, ROWS.replace("for(4)", "for(3)"))] {
            let (view, path) = staged(cx, &format!("close-copy-{own}"), &text);
            view.update(cx, |o, _, cx| {
                o.act(if own { Act::Split } else { Act::Twin }, cx);
                o.act(Act::Copy(false), cx);
                assert!(o.queued());
            })
            .unwrap();
            assert!(!gpui::VisualTestContext::from_window(view.into(), cx).simulate_close());
            if own {
                cx.simulate_prompt_answer("Save");
            }
            wait(cx);
            let note = view.update(cx, |o, _, _| o.note.clone());
            let left = fs::read_to_string(&path).unwrap();
            match own {
                true => assert!(
                    left.trim_end() == text && note.is_ok_and(|n| n.contains("unsaved changes")),
                    "{left}"
                ),
                false => assert!(left.matches("'#111'").count() == 2 && note.is_err(), "{left} {note:?}"),
            }
        }
    }

    // closing again while the first close still waits does not hide why an edit was refused, and that reason does not hold a later
    // close that waits for something else
    #[gpui::test]
    fn closing_twice_keeps_the_reason(cx: &mut TestAppContext) {
        use crate::later::Act;
        let (view, path) = staged(cx, "close-twice", &ROWS.replace("for(4)", "for(3)"));
        view.update(cx, |o, window, cx| {
            o.act(Act::Split, cx);
            o.store();
            o.leave(window, cx);
            o.leave(window, cx);
        })
        .unwrap();
        wait(cx);
        let note = view.update(cx, |o, _, _| o.note.clone());
        assert!(note.as_ref().is_ok_and(|n| n.contains("unsaved changes")), "{note:?}");
        view.update(cx, |o, window, cx| {
            o.act(Act::Twin, cx);
            o.act(Act::Trim(false), cx);
            assert!(o.queued());
            o.leave(window, cx);
        })
        .unwrap();
        wait(cx);
        assert!(view.update(cx, |_, _, _| ()).is_err());
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("color('#111').for(1),") && text.contains("for(3).at(1)"), "{text}");
    }

    // an edit refused right after the close was pressed keeps the window open with its reason, and no reason is kept once a close
    // has ended, was pressed again at the question, or was cancelled there
    #[gpui::test]
    fn closing_tells_of_an_edit_refused_at_once(cx: &mut TestAppContext) {
        use crate::later::Act;
        let (view, _) = staged(cx, "close-at-once", ROWS);
        view.update(cx, |o, window, cx| {
            o.t = 0.;
            o.later.push(Act::Split);
            o.leave(window, cx);
            o.resume(window, cx);
            assert!(!o.queued() && !o.note.is_empty());
        })
        .unwrap();
        wait(cx);
        let kept = view.update(cx, |o, _, _| (o.note.clone(), o.refused.clone()));
        assert!(kept.as_ref().is_ok_and(|k| k.0.contains("split") && k.1.is_none()), "{kept:?}");
        view.update(cx, |o, window, cx| {
            o.draft(|o| o.lines.push("// more".into()));
            o.later.push(Act::Split);
            o.leave(window, cx);
            o.leave(window, cx);
        })
        .unwrap();
        cx.run_until_parked();
        cx.simulate_prompt_answer("Cancel");
        wait(cx);
        assert!(view.update(cx, |o, _, _| o.refused.is_none() && o.dirty).unwrap());
    }

    // text typed just after a close that waits for a trim is not saved without asking
    #[gpui::test]
    fn typing_after_a_close_is_asked_about(cx: &mut TestAppContext) {
        use crate::later::Act;
        let (view, path) = staged(cx, "close-typed", ROWS);
        view.update(cx, |o, window, cx| {
            o.act(Act::Twin, cx);
            o.act(Act::Trim(false), cx);
            o.leave(window, cx);
            o.draft(|o| o.lines.push("// more".into()));
        })
        .unwrap();
        wait(cx);
        let left = fs::read_to_string(&path).unwrap();
        let dirty = view.update(cx, |o, _, _| o.dirty).unwrap();
        assert!(cx.has_pending_prompt() && dirty && !left.contains("more"), "{left}");
    }

    // typing that was discarded is not saved by a length entered before, when the export question after it is cancelled
    #[gpui::test]
    fn a_length_leaves_discarded_typing(cx: &mut TestAppContext) {
        discarded_typing_stays_discarded(cx, "length");
    }

    // typing that was discarded is not saved by a split pressed before
    #[gpui::test]
    fn a_split_leaves_discarded_typing(cx: &mut TestAppContext) {
        discarded_typing_stays_discarded(cx, "split");
    }

    // typing that was discarded is not saved by a trim pressed before
    #[gpui::test]
    fn a_trim_leaves_discarded_typing(cx: &mut TestAppContext) {
        discarded_typing_stays_discarded(cx, "trim");
    }

    // typing that was discarded is not saved by an edge dragged before, and edges can be dragged again
    #[gpui::test]
    fn an_edge_leaves_discarded_typing(cx: &mut TestAppContext) {
        discarded_typing_stays_discarded(cx, "edge");
    }
}
