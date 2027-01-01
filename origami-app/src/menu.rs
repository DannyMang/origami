use crate::{
    Origami, agent,
    feel::heed,
    journal,
    later::Act,
    mouse,
    prefs::{COMMANDS, Prefs},
    pulse,
    release::{Update, VERSION, back, latest},
    view::{BG, DOCS, FONT, TEXT},
    windows::{PACE, front, label, lift},
};
use gpui::{
    Action, App, Bounds, ClipboardItem, Context, Div, ElementInputHandler, KeyBinding, KeyDownEvent, Keystroke, Menu, MenuItem,
    MouseDownEvent, OsAction, PathPromptOptions, Pixels, PromptButton, PromptLevel, SharedString, Window, actions, canvas, div, prelude::*,
    px, rgb, size,
};
use std::{
    env,
    ffi::OsStr,
    fs,
    path::{Path, PathBuf},
    sync::Mutex,
};

actions!(
    origami,
    [
        About,
        Updates,
        Settings,
        Hide,
        HideOthers,
        Quit,
        New,
        Open,
        Import,
        Ripple,
        Export,
        History,
        Close,
        Minimize,
        Zoom,
        FullScreen,
        Panel,
        Docs,
        WhatsNew,
        Share,
        Connect,
        Report,
        Reveal,
        ImportNotes,
        Split
    ]
);

#[derive(Clone, PartialEq, Action)]
#[action(namespace = origami, no_json)]
pub struct Chord(pub &'static str);

#[derive(Clone, PartialEq, Action)]
#[action(namespace = origami, no_json)]
pub struct Reopen(pub PathBuf);

const CHORDS: [&str; 15] = [
    "cmd-s",
    "cmd-z",
    "shift-cmd-z",
    "cmd-x",
    "cmd-c",
    "cmd-v",
    "cmd-d",
    "cmd-t",
    "cmd-a",
    "cmd-f",
    "cmd-=",
    "cmd--",
    "cmd-0",
    "alt-cmd-[",
    "alt-cmd-]",
];

pub const STARTER: &str = "stack(\n)\n";

pub static ARRIVED: Mutex<Option<PathBuf>> = Mutex::new(None);

pub fn readable(path: &Path, window: &mut Window, cx: &mut App) -> Option<PathBuf> {
    let read = fs::canonicalize(path)
        .ok()
        .filter(|p| p.extension().is_some_and(|e| e == "js"))
        .ok_or("it is missing or not a .js script".to_string())
        .and_then(|p| origami_lang::load(&p).map(|_| p).map_err(|e| e.to_string()));
    let why = match read {
        Ok(path) => return Some(path),
        Err(why) => why,
    };
    let detail = format!("{} was not opened: {why}.", place(path).0);
    let ok = [PromptButton::ok("OK")];
    drop(window.prompt(PromptLevel::Warning, "Origami opens .js scripts", Some(&detail), &ok, cx));
    None
}

pub fn local(url: &str) -> Option<PathBuf> {
    let mut bytes = url.strip_prefix("file://")?.bytes();
    let hex = |b: Option<u8>| (b? as char).to_digit(16);
    let mut out = vec![];
    while let Some(b) = bytes.next() {
        out.push(match b {
            b'%' => (hex(bytes.next())? * 16 + hex(bytes.next())?) as u8,
            b => b,
        });
    }
    String::from_utf8(out).ok().map(PathBuf::from)
}

pub fn place(p: &Path) -> (String, String) {
    let name = |s: Option<&OsStr>| s.unwrap_or_default().to_string_lossy().to_string();
    (name(p.file_name()), name(p.parent().and_then(Path::file_name)))
}

pub fn menus(recent: &[PathBuf]) -> Vec<Menu> {
    let menu = |name: &'static str, items| Menu { name: name.into(), items };
    let key = |name: &'static str, keys| MenuItem::action(name, Chord(keys));
    let os = |name: &'static str, keys, kind| MenuItem::os_action(name, Chord(keys), kind);
    let opened = recent.iter().filter(|p| p.exists()).map(|p| {
        let (name, dir) = label(p);
        MenuItem::action(format!("{name} \u{2014} {dir}"), Reopen(p.clone()))
    });
    let share = pulse::shared().map(|on| {
        let name = if on {
            "\u{2713} Share Usage and Crash Reports"
        } else {
            "Share Usage and Crash Reports"
        };
        MenuItem::action(name, Share)
    });
    let rest = [
        MenuItem::separator(),
        MenuItem::action("Hide Origami", Hide),
        MenuItem::action("Hide Others", HideOthers),
        MenuItem::separator(),
        MenuItem::action("Quit Origami", Quit),
    ];
    vec![
        menu(
            "Origami",
            [
                MenuItem::action("About Origami", About),
                MenuItem::action("Check for Updates\u{2026}", Updates),
                MenuItem::action("Settings\u{2026}", Settings),
            ]
            .into_iter()
            .chain(share)
            .chain(rest)
            .collect(),
        ),
        menu(
            "File",
            vec![
                MenuItem::action("New", New),
                MenuItem::action("Open\u{2026}", Open),
                MenuItem::submenu(menu("Open Recent", opened.collect())),
                MenuItem::separator(),
                key("Save", "cmd-s"),
                MenuItem::action("History\u{2026}", History),
                MenuItem::action("Import\u{2026}", Import),
                MenuItem::action("Export\u{2026}", Export),
                MenuItem::action("Import Notes\u{2026}", ImportNotes),
                MenuItem::separator(),
                MenuItem::action("Close Window", Close),
            ],
        ),
        menu(
            "Edit",
            vec![
                os("Undo", "cmd-z", OsAction::Undo),
                os("Redo", "shift-cmd-z", OsAction::Redo),
                MenuItem::separator(),
                os("Cut", "cmd-x", OsAction::Cut),
                os("Copy", "cmd-c", OsAction::Copy),
                os("Paste", "cmd-v", OsAction::Paste),
                key("Duplicate", "cmd-d"),
                key("Dissolve into Next", "cmd-t"),
                MenuItem::action("Split at Playhead", Split),
                MenuItem::action("Delete and Close Gap", Ripple),
                os("Select All", "cmd-a", OsAction::SelectAll),
                MenuItem::separator(),
                key("Find", "cmd-f"),
            ],
        ),
        menu(
            "View",
            vec![
                MenuItem::action("Full-screen Preview", FullScreen),
                MenuItem::action("Show or Hide Code Panel", Panel),
                MenuItem::separator(),
                key("Bigger Text", "cmd-="),
                key("Smaller Text", "cmd--"),
                key("Actual Size", "cmd-0"),
                MenuItem::separator(),
                key("Fold", "alt-cmd-["),
                key("Unfold", "alt-cmd-]"),
            ],
        ),
        menu(
            "Window",
            vec![MenuItem::action("Minimize", Minimize), MenuItem::action("Zoom", Zoom)],
        ),
        menu(
            "Help",
            vec![
                MenuItem::action("Origami Docs", Docs),
                MenuItem::action("What's New", WhatsNew),
                MenuItem::separator(),
                MenuItem::action("Copy Agent Setup Command", Connect),
                MenuItem::separator(),
                MenuItem::action("Report a Bug\u{2026}", Report),
                MenuItem::action("Show Crash Log", Reveal),
            ],
        ),
    ]
}

pub fn bind(cx: &mut App, prefs: &Prefs) {
    let key = |id: &str| Some(prefs.key(id).to_string()).filter(|k| k.split_whitespace().all(|k| Keystroke::parse(k).is_ok()));
    let chord = |k: &'static str| match COMMANDS.iter().find(|c| c.3 == k) {
        Some(c) => key(c.0),
        None => Some(k.to_string()),
    };
    cx.clear_key_bindings();
    cx.bind_keys([
        KeyBinding::new("cmd-h", Hide, None),
        KeyBinding::new("alt-cmd-h", HideOthers, None),
        KeyBinding::new("cmd-q", Quit, None),
        KeyBinding::new("cmd-w", Close, None),
        KeyBinding::new("cmd-m", Minimize, None),
    ]);
    cx.bind_keys(key("new").map(|k| KeyBinding::new(&k, New, None)));
    cx.bind_keys(key("open").map(|k| KeyBinding::new(&k, Open, None)));
    cx.bind_keys(key("import").map(|k| KeyBinding::new(&k, Import, None)));
    cx.bind_keys(key("export").map(|k| KeyBinding::new(&k, Export, None)));
    cx.bind_keys(key("history").map(|k| KeyBinding::new(&k, History, None)));
    cx.bind_keys(key("settings").map(|k| KeyBinding::new(&k, Settings, None)));
    cx.bind_keys(key("full").map(|k| KeyBinding::new(&k, FullScreen, Some("menu"))));
    cx.bind_keys(key("ripple").map(|k| KeyBinding::new(&k, Ripple, Some("menu"))));
    cx.bind_keys(CHORDS.iter().filter_map(|&k| Some(KeyBinding::new(&chord(k)?, Chord(k), None))));
}

pub fn install(cx: &mut App) {
    bind(cx, &Prefs::default());
    cx.intercept_keystrokes(|_, window, cx| {
        if let Some(Some(view)) = window.root::<Origami>() {
            view.update(cx, |this, _| this.keyed = true);
        }
    })
    .detach();
    cx.on_action(|_: &Hide, cx| cx.hide());
    cx.on_action(|_: &HideOthers, cx| cx.hide_other_apps());
    cx.on_action(|_: &Docs, cx| cx.open_url(DOCS));
    cx.on_action(|_: &WhatsNew, cx| cx.open_url(&format!("{DOCS}/changelog.html")));
    cx.on_action(|_: &Report, cx| cx.open_url(&journal::mail()));
    cx.on_action(|_: &Reveal, cx| cx.reveal_path(&journal::shown()));
    route(cx, |_, _: &About, window, cx| {
        let about = format!("Version {VERSION}\n\u{a9} 2026 Daniel Ung \u{b7} GPL-3.0-only");
        let picks = [PromptButton::ok("OK"), PromptButton::new("Third-Party Notices")];
        let answer = window.prompt(PromptLevel::Info, "Origami", Some(&about), &picks, cx);
        cx.spawn(async move |_, cx| {
            if answer.await == Ok(1) {
                cx.update(|cx| cx.open_url(&notices(env::current_exe().ok().as_deref())))?;
            }
            anyhow::Ok(())
        })
        .detach();
    });
    route(cx, |this, _: &Connect, _, cx| {
        this.note = match agent::port() {
            Some(_) => {
                cx.write_to_clipboard(ClipboardItem::new_string(agent::link()));
                "copied: paste it in a terminal to connect Claude Code".into()
            }
            None => "no agent can connect: the port is in use, pick another in Settings, under Agent".into(),
        };
        cx.notify();
    });
    route(cx, |this, _: &Updates, window, cx| this.check(window, cx));
    route(cx, |this, _: &Settings, _, cx| this.tuning(cx));
    route(cx, |this, _: &Share, _, cx| this.share(pulse::shared() != Some(true), cx));
    cx.on_action(|_: &Quit, cx| {
        cx.defer(|cx| {
            for handle in cx.windows().into_iter().filter_map(|w| w.downcast::<Origami>()) {
                let _ = handle.update(cx, |this, window, cx| this.leave(window, cx));
            }
        })
    });
    route(cx, |this, _: &New, _, cx| {
        this.create();
        cx.notify();
    });
    route(cx, |this, _: &Open, window, cx| {
        this.browse(false, None, window, cx, Origami::switch)
    });
    route(cx, |this, Reopen(path): &Reopen, window, cx| this.switch(path.clone(), window, cx));
}

fn notices(app: Option<&Path>) -> String {
    let held = app.and_then(|a| Some(a.parent()?.parent()?.join("Resources/THIRD-PARTY.md")));
    match held.filter(|f| f.is_file()).as_deref().and_then(Path::to_str) {
        Some(file) => format!("file://{}", file.split('/').map(journal::quote).collect::<Vec<_>>().join("/")),
        None => "https://github.com/DannyMang/origami/blob/main/THIRD-PARTY.md".into(),
    }
}

fn route<A: Action + Clone>(cx: &mut App, f: fn(&mut Origami, &A, &mut Window, &mut Context<Origami>)) {
    cx.on_action(move |a: &A, cx| {
        let a = a.clone();
        cx.defer(move |cx| {
            if let Some(handle) = front(cx).and_then(|w| w.downcast::<Origami>()) {
                let _ = handle.update(cx, |this, window, cx| {
                    window.activate_window();
                    f(this, &a, window, cx);
                });
            }
        });
    });
}

impl Origami {
    pub fn hoist(&self, cx: &mut Context<Self>) {
        let recent = self.recent.clone();
        cx.spawn(async move |_, cx| {
            cx.background_executor().spawn(async {}).await;
            cx.update(|cx| cx.set_menus(menus(&recent)))
        })
        .detach();
    }

    pub fn listen(&self, cx: &mut Context<Self>) -> Div {
        let chord = |this: &mut Self, Chord(keys): &Chord, window: &mut Window, cx: &mut Context<Self>| {
            let keystroke = Keystroke::parse(keys).unwrap();
            this.key(&KeyDownEvent { keystroke, is_held: false }, window, cx);
            cx.stop_propagation();
        };
        let (focus, me) = (self.focus.clone(), cx.entity());
        let hear = move |_: Bounds<Pixels>, _: (), window: &mut Window, cx: &mut App| {
            let near = Bounds::new(window.mouse_position(), size(px(0.), px(20.)));
            window.handle_input(&focus, ElementInputHandler::new(near, me), cx);
        };
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(BG))
            .text_color(rgb(TEXT))
            .text_size(px(13.))
            .font_family(FONT)
            .on_key_down(cx.listener(|this, e: &KeyDownEvent, window, cx| this.typed(e, window, cx)))
            .track_focus(&self.focus)
            .children(self.heard.then(|| canvas(|_, _, _| (), hear).absolute()))
            .capture_any_mouse_down(cx.listener(|this, e: &MouseDownEvent, window, _| {
                this.keyed = false;
                let up = f32::from(window.viewport_size().height - e.position.y) - 28. - this.dock;
                this.gap = this.gap.filter(|_| (0. ..34.).contains(&up));
            }))
            .on_action(cx.listener(|this, _: &Close, window, cx| this.leave(window, cx)))
            .on_action(|_: &Minimize, window, _| window.minimize_window())
            .on_action(|_: &Zoom, window, _| window.zoom_window())
            .when(!self.script.as_os_str().is_empty() && self.desk.is_none(), |root| {
                root.on_action(cx.listener(chord))
                    .on_action(cx.listener(|this, _: &FullScreen, _, cx| {
                        this.fullscreen();
                        cx.notify();
                    }))
                    .on_action(cx.listener(|this, _: &Panel, _, cx| {
                        this.tuck(cx);
                        cx.notify();
                    }))
                    .on_action(cx.listener(|this, _: &Import, _, cx| {
                        if this.usher() {
                            this.forage(cx);
                        }
                    }))
                    .on_action(cx.listener(|this, _: &Ripple, _, cx| {
                        if !this.field() && !this.full && this.usher() {
                            this.act(Act::Excise, cx);
                            cx.notify();
                        }
                    }))
                    .on_action(cx.listener(|this, _: &Export, _, cx| {
                        this.ask();
                        cx.notify();
                    }))
                    .on_action(cx.listener(|this, _: &ImportNotes, window, cx| {
                        this.browse(false, Some("Import".into()), window, cx, |this, file, _, cx| this.take(file, cx))
                    }))
                    .on_action(cx.listener(|this, _: &Split, _, cx| {
                        if !this.full && this.usher() {
                            this.lull();
                            this.act(Act::Split, cx);
                            cx.notify();
                        }
                    }))
                    .on_action(cx.listener(|this, _: &History, _, cx| {
                        this.menu = "";
                        this.history(Some(0));
                        cx.notify();
                    }))
            })
    }

    fn check(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let found = cx.background_executor().spawn(async { latest(true) });
        cx.spawn_in(window, async move |this, cx| {
            let found = found.await;
            this.update_in(cx, |this, window, cx| this.offer(found, true, window, cx))
        })
        .detach();
    }

    pub fn offer(&mut self, found: Option<Option<Update>>, asked: bool, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(found) = &found {
            self.latest = found.clone();
            cx.notify();
        }
        let (said, detail) = match &found {
            Some(Some((tag, _, true))) if back(tag) => (
                format!("Origami v{VERSION} was withdrawn"),
                Some(format!(
                    "It has a problem that is being fixed. Download v{tag} to go back to the last good version; your scripts stay as they are."
                )),
            ),
            Some(Some((tag, _, true))) => (
                format!("Origami v{tag} is available"),
                Some(format!(
                    "v{VERSION} is no longer supported. Download the new version to keep getting fixes; your scripts stay as they are."
                )),
            ),
            _ if !asked => return,
            Some(Some((tag, ..))) => (format!("Origami v{tag} is available"), None),
            Some(None) => (format!("Origami v{VERSION} is the newest version"), None),
            None => ("Could not check for updates".into(), None),
        };
        let picks = match found {
            Some(Some(_)) => [PromptButton::new("Download"), PromptButton::cancel("Later")].to_vec(),
            _ => [PromptButton::ok("OK")].to_vec(),
        };
        let answer = window.prompt(PromptLevel::Info, &said, detail.as_deref(), &picks, cx);
        cx.spawn(async move |_, cx| {
            if let (Ok(0), Some(Some((_, url, _)))) = (answer.await, found) {
                cx.update(|cx| cx.open_url(&url))?;
            }
            anyhow::Ok(())
        })
        .detach();
    }

    pub fn browse(
        &mut self,
        dirs: bool,
        prompt: Option<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, PathBuf, &mut Window, &mut Context<Self>) + 'static,
    ) {
        let options = PathPromptOptions {
            files: !dirs,
            directories: dirs,
            multiple: false,
            prompt,
        };
        let picked = cx.prompt_for_paths(options);
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(mut paths))) = picked.await
                && let Some(path) = paths.pop()
            {
                let _ = this.update_in(cx, |this, window, cx| then(this, path, window, cx));
            }
        })
        .detach();
    }

    pub fn switch(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = readable(&path, window, cx) else { return };
        if lift(&path, window, cx) {
            return;
        }
        let name = place(&path).0;
        if self.take.is_some() {
            return self.note = "finish the voiceover before opening another script".into();
        }
        if path != self.script {
            self.unsaved(&format!("Save them before opening {name}?"), window, cx, move |this, _, cx| {
                this.open(path, cx);
                cx.notify();
            });
        }
    }

    pub fn unsaved(
        &mut self,
        detail: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, &mut Window, &mut Context<Self>) + 'static,
    ) {
        self.seal(false);
        if !self.dirty && !self.pending() {
            return then(self, window, cx);
        }
        if self.parting {
            return;
        }
        self.parting = self.dirty;
        if !self.dirty {
            self.refused.get_or_insert_default();
        }
        let answer = self.dirty.then(|| {
            window.prompt(
                PromptLevel::Warning,
                "You have unsaved changes",
                Some(detail),
                &["Save", "Discard", "Cancel"],
                cx,
            )
        });
        let (asked, detail, script) = (self.dirty, detail.to_string(), self.script.clone());
        cx.spawn_in(window, async move |this, cx| {
            let pick = match answer {
                Some(answer) => answer.await.unwrap_or(2),
                None => 0,
            };
            let waited = this.update(cx, |this, cx| {
                let waited = pick == 0 && (!asked || this.queued());
                if waited {
                    this.note.clear();
                }
                if waited && asked {
                    this.refused.get_or_insert_default();
                    if this.dirty {
                        this.store();
                    }
                }
                this.answered(pick != 1, cx);
                waited
            })?;
            let busy = |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
                this.resume(window, cx);
                this.pending() && !this.parting
            };
            while waited && this.update_in(cx, busy)? {
                cx.background_executor().timer(PACE).await;
            }
            this.update_in(cx, |this, window, cx| {
                if waited {
                    let why = this.refused.take().filter(|_| !this.parting && this.script == script);
                    let Some(why) = why else { return cx.notify() };
                    if !why.is_empty() {
                        this.note = why;
                        return cx.notify();
                    }
                }
                if !asked && this.dirty {
                    return this.unsaved(&detail, window, cx, then);
                }
                if pick == 0 && this.dirty {
                    this.stay();
                    this.store();
                }
                match pick {
                    0 if this.dirty => cx.notify(),
                    0 | 1 => then(this, window, cx),
                    _ => {}
                }
            })
        })
        .detach();
    }

    pub fn leave(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.unsaved("Save them before closing?", window, cx, Self::quit);
    }

    pub fn quit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.export.is_none() {
            return self.depart(window, cx);
        }
        if self.parting {
            return;
        }
        self.parting = true;
        let answer = window.prompt(
            PromptLevel::Warning,
            "An export is running. Quit and stop it?",
            None,
            &["Quit", "Cancel"],
            cx,
        );
        cx.spawn_in(window, async move |this, cx| {
            let pick = answer.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.answered(pick != Ok(0), cx);
                if pick == Ok(0) {
                    this.depart(window, cx);
                }
            });
        })
        .detach();
    }

    fn depart(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        (self.dirty, self.export) = (false, None);
        drop(self.keep(cx));
        window.remove_window();
    }

    pub fn woke(&mut self, cx: &mut Context<Self>) {
        heed();
        let mut disk = Prefs::load();
        (disk.window, disk.spot) = (self.prefs.window, self.prefs.spot);
        (disk.side, disk.dock, disk.panel) = (self.prefs.side, self.prefs.dock, self.prefs.panel);
        if disk != self.prefs {
            self.prefs = disk;
            self.tuned(cx);
        }
        self.recent = mouse::opened();
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use gpui::{ClipboardItem, Entity, TestAppContext, VisualTestContext};
    use std::sync::Arc;

    fn items(menu: &Menu) -> Vec<(String, Box<dyn Action>)> {
        let item = |i: &MenuItem| match i {
            MenuItem::Action { name, action, .. } => vec![(name.to_string(), action.boxed_clone())],
            MenuItem::Submenu(m) => items(m),
            _ => vec![],
        };
        menu.items.iter().flat_map(item).collect()
    }

    fn press(cx: &mut VisualTestContext, keys: &str) -> bool {
        let typed = Keystroke::parse(keys).unwrap();
        let used = cx.update(|window, cx| window.dispatch_keystroke(typed.clone(), cx));
        let app = &mut cx.cx;
        let item = menus(&[]).iter().flat_map(items).map(|i| i.1).find(|a| {
            let keymap = app.update(|cx| cx.key_bindings());
            let first = keymap
                .borrow()
                .bindings_for_action(a.as_ref())
                .next()
                .map(|b| b.keystrokes()[0].inner().clone());
            first == Some(typed.clone())
        });
        if let Some(action) = item.filter(|a| !used && app.update(|cx| cx.is_action_available(a.as_ref()))) {
            app.update(|cx| cx.dispatch_action(action.as_ref()));
        }
        cx.run_until_parked();
        used
    }

    const PAIR: &str = "stack(\n  color(\"#203040\").for(4),\n  text(\"a\").for(4),\n)";

    pub(crate) fn project<'a>(cx: &'a mut TestAppContext, name: &str, src: &str) -> (Entity<Origami>, &'a mut VisualTestContext, PathBuf) {
        let dir = crate::tests::scratch(name);
        let path = fs::canonicalize(&dir).unwrap().join("edit.js");
        fs::write(&path, src).unwrap();
        let tl = origami_lang::eval(&path, false, origami_engine::footprint).unwrap();
        cx.update(install);
        let (view, cx) = cx.add_window_view(|window, cx| {
            let mut app = crate::fresh(cx.focus_handle(), vec![]);
            (app.script, app.lines, app.tl) = (path.clone(), src.lines().map(String::from).collect(), Arc::new(tl));
            window.focus(&app.focus);
            window.activate_window();
            app
        });
        (view, cx, path)
    }

    // a file opened from finder with spaces or accents in its name resolves to the right path,
    // and open recent lists only projects that still exist; every key the menus pass on has an item
    #[test]
    fn urls_and_menus() {
        let film = local("file:///Users/me/My%20Films/caf%C3%A9.js");
        assert_eq!(film, Some(PathBuf::from("/Users/me/My Films/café.js")));
        assert_eq!((local("https://example.com/a.js"), local("file:///a%2")), (None, None));
        let dir = env::temp_dir().join("origami-menus-test/trip");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("edit.js"), "").unwrap();
        let all: Vec<_> = menus(&[dir.join("edit.js"), dir.join("gone.js")]).iter().flat_map(items).collect();
        let reopen = |(name, a): &(String, Box<dyn Action>)| a.as_any().downcast_ref::<Reopen>().map(|r| (name.clone(), r.0.clone()));
        let recent: Vec<_> = all.iter().filter_map(reopen).collect();
        assert_eq!(recent, [("trip \u{2014} origami-menus-test".to_string(), dir.join("edit.js"))]);
        let mut chords: Vec<_> = all
            .iter()
            .filter_map(|i| i.1.as_any().downcast_ref::<Chord>().map(|c| c.0))
            .collect();
        let mut keys = CHORDS.to_vec();
        chords.sort();
        keys.sort();
        assert_eq!(chords, keys);
    }

    // a shortcut that also has a menu item acts once, not twice: cmd+z undoes one step and cmd+v pastes once
    #[gpui::test]
    fn menu_keys_fire_once(cx: &mut TestAppContext) {
        let (view, cx, _) = project(cx, "keys-once", PAIR);
        for keys in CHORDS.iter().chain(&["f"]) {
            assert!(press(cx, keys), "{keys}");
        }
        let state = |cx: &mut VisualTestContext| view.update(cx, |o, _| (o.lines.join("\n"), o.past.len()));
        view.update(cx, |o, _| {
            (o.full, o.finding, o.cursor) = (false, None, None);
            (o.lines, o.past) = (vec!["c".into()], Default::default());
            o.past.push(vec!["a".into()]);
            o.past.push(vec!["b".into()]);
        });
        assert!(press(cx, "cmd-z"));
        assert_eq!(state(cx), ("b".into(), 1));
        cx.dispatch_action(Chord("cmd-z"));
        assert_eq!(state(cx), ("a".into(), 0));
        view.update(cx, |o, _| (o.lines, o.cursor) = (vec![String::new()], Some((0, 0))));
        cx.write_to_clipboard(ClipboardItem::new_string("xy".into()));
        assert!(press(cx, "cmd-v"));
        assert_eq!(state(cx).0, "xy");
        cx.dispatch_action(Chord("cmd-v"));
        assert_eq!(state(cx).0, "xyxy");
    }

    // s is the only key that splits; the Edit menu's item splits too, also with the caret in the code or in vim mode, shows no
    // key, so s still types in the code, and waits while a dialog is open or the picture fills the screen
    #[gpui::test]
    fn split_has_one_key(cx: &mut TestAppContext) {
        let (view, cx, _) = project(cx, "split-key", PAIR);
        let splits = |cx: &mut VisualTestContext, act: &dyn Fn(&mut VisualTestContext)| {
            view.update(cx, |o, _| {
                (o.t, o.sel, o.lines) = (2., Some(0), PAIR.lines().map(String::from).collect())
            });
            act(cx);
            view.update(cx, |o, _| o.lines.len() - PAIR.lines().count())
        };
        let pressed = |cx: &mut VisualTestContext, keys: &str| splits(cx, &|cx| cx.simulate_keystrokes(keys));
        assert_eq!(["s", "cmd-k", "cmd-b"].map(|k| pressed(cx, k)), [1, 0, 0]);
        let edit = &menus(&[])[2];
        assert!(items(edit).iter().any(|i| i.0 == "Split at Playhead" && i.1.partial_eq(&Split)));
        assert!(cx.update(|_, cx| cx.key_bindings().borrow().bindings_for_action(&Split).next().is_none()));
        let picked = |cx: &mut VisualTestContext| splits(cx, &|cx| cx.dispatch_action(Split));
        assert_eq!(picked(cx), 1);
        view.update(cx, |o, _| o.cursor = Some((0, 0)));
        assert_eq!(
            (pressed(cx, "s"), view.update(cx, |o, _| o.lines[0].clone())),
            (0, "sstack(".into())
        );
        view.update(cx, |o, _| (o.dirty, o.cursor) = (false, Some((0, 0))));
        assert_eq!(picked(cx), 1);
        view.update(cx, |o, _| o.mouse = false);
        assert_eq!(picked(cx), 1);
        view.update(cx, |o, _| o.create());
        assert_eq!(picked(cx), 0);
        view.update(cx, |o, _| (o.begin, o.full) = (None, true));
        assert_eq!(picked(cx), 0);
    }

    // shift+delete, the edit menu and a key chosen in settings delete a clip and close its gap; while the caret is in the
    // code shift+delete removes a letter and the menu item does nothing
    #[gpui::test]
    fn ripple_has_a_key_and_an_item(cx: &mut TestAppContext) {
        let src = "stack(\n  color(\"#111\").for(2),\n  color(\"#222\").for(2).at(3),\n)";
        let (view, cx, _) = project(cx, "ripple-keys", src);
        let after = |cx: &mut VisualTestContext, act: &dyn Fn(&mut VisualTestContext)| {
            view.update(cx, |o, _| (o.sel, o.lines) = (Some(0), src.lines().map(String::from).collect()));
            act(cx);
            cx.run_until_parked();
            view.update(cx, |o, _| o.lines.join("\n"))
        };
        let closed = "stack(\n  color(\"#222\").for(2).at(1),\n)";
        for keys in ["shift-backspace", "shift-delete"] {
            assert_eq!(after(cx, &|cx| cx.simulate_keystrokes(keys)), closed);
        }
        assert_eq!(after(cx, &|cx| cx.dispatch_action(Ripple)), closed);
        assert_eq!(
            after(cx, &|cx| cx.simulate_keystrokes("backspace")),
            src.replace("  color(\"#111\").for(2),\n", "")
        );
        view.update(cx, |o, _| o.cursor = Some((0, 6)));
        assert_eq!(after(cx, &|cx| cx.dispatch_action(Ripple)), src);
        assert_eq!(
            after(cx, &|cx| cx.simulate_keystrokes("shift-backspace")),
            src.replacen("stack(", "stack", 1)
        );
        view.update(cx, |o, cx| {
            (o.cursor, o.dirty) = (None, false);
            o.prefs.assign("ripple", "r");
            bind(cx, &o.prefs);
        });
        assert_eq!(after(cx, &|cx| cx.simulate_keystrokes("shift-backspace")), src);
        assert_eq!(after(cx, &|cx| cx.simulate_keystrokes("r")), closed);
        assert_eq!(crate::prefs::caps("shift-backspace"), ["\u{21e7}", "\u{232b}"]);
    }

    // import is in the File menu under cmd+i once a project is open, and waits while a dialog is open
    #[gpui::test]
    fn import_has_a_key(cx: &mut TestAppContext) {
        let (view, cx, _) = project(cx, "import-key", PAIR);
        assert!(cx.cx.update(|cx| cx.is_action_available(&Import)));
        let file = &menus(&[])[1];
        assert!(items(file).iter().any(|i| i.0 == "Import\u{2026}" && i.1.partial_eq(&Import)));
        let bound = cx.update(|_, cx| cx.key_bindings().borrow().bindings_for_action(&Import).next().cloned());
        assert_eq!(bound.unwrap().keystrokes()[0].inner(), &Keystroke::parse("cmd-i").unwrap());
        view.update(cx, |o, _| o.ask());
        assert!(press(cx, "cmd-i"));
        assert!(view.update(cx, |o, _| o.ship.is_some()));
    }

    // a broken shortcut in the settings file is ignored instead of stopping the app from opening
    #[gpui::test]
    fn odd_saved_keys_are_skipped(cx: &mut TestAppContext) {
        let mut prefs = Prefs::default();
        prefs.keys.insert("new".into(), "x->y z-w".into());
        cx.update(|cx| bind(cx, &prefs));
        let bound = cx.update(|cx| cx.key_bindings().borrow().bindings_for_action(&New).count());
        assert_eq!(bound, 0);
    }

    // on the launch screen the editing, save and export menu items are off, cmd+n still starts a new project,
    // and report a bug opens a message to support
    #[gpui::test]
    fn launch_menus(cx: &mut TestAppContext) {
        let (view, cx) = crate::basics::launch(cx);
        let on = |a: &dyn Action| cx.cx.update(|cx| cx.is_action_available(a));
        assert_eq!([on(&Chord("cmd-z")), on(&FullScreen), on(&Export), on(&Import)], [false; 4]);
        assert_eq!([on(&New), on(&Open), on(&Quit), on(&Updates)], [true; 4]);
        assert!(!press(cx, "cmd-z") && press(cx, "cmd-n"));
        assert!(view.update(cx, |o, _| o.begin.is_some()));
        cx.dispatch_action(Report);
        let mail = cx.cx.opened_url().unwrap_or_default();
        assert!(mail.starts_with("mailto:support@origami.video?subject=Origami%20"), "{mail}");
    }

    // the code panel hides from its button and the View menu, the preview and timeline take its space, and closing the
    // window remembers it with its width. find, history, assets, a conflict, a click to a line and cmd+0 bring it back
    #[gpui::test]
    fn the_code_panel_hides(cx: &mut TestAppContext) {
        let (view, cx, path) = project(cx, "hide-panel", PAIR);
        view.update(cx, |o, cx| {
            (o.side, o.shelf) = (400., Some(Arc::new(crate::shelf::Shelf::new(&path))));
            cx.notify();
        });
        let wide = |cx: &mut VisualTestContext| {
            cx.run_until_parked();
            let bar = cx.debug_bounds("tools").unwrap();
            let all = cx.update(|window, _| window.viewport_size().width);
            view.update(cx, |o, _| (o.prefs.panel, f32::from(all - bar.right())))
        };
        assert_eq!(wide(cx), (true, 400.));
        let at = cx.debug_bounds("panel").unwrap().center();
        cx.simulate_click(at, Default::default());
        assert_eq!(wide(cx), (false, 0.));
        cx.simulate_click(at, Default::default());
        assert_eq!(wide(cx), (true, 400.));
        let hide = |cx: &mut VisualTestContext| {
            cx.dispatch_action(Panel);
            assert_eq!(wide(cx), (false, 0.));
        };
        for keys in ["cmd-f", "cmd-y"] {
            hide(cx);
            cx.simulate_keystrokes(keys);
            assert_eq!(wide(cx), (true, 400.), "{keys}");
        }
        hide(cx);
        view.update(cx, |o, cx| o.pile(cx));
        assert_eq!(wide(cx), (true, 400.));
        hide(cx);
        cx.dispatch_action(Panel);
        assert!(wide(cx).0 && view.update(cx, |o, _| o.media.open));
        hide(cx);
        view.update(cx, |o, cx| {
            o.visit(1);
            cx.notify();
        });
        assert!(wide(cx).0 && view.update(cx, |o, _| o.cursor.is_some()));
        hide(cx);
        cx.simulate_keystrokes("cmd-0");
        assert_eq!(wide(cx), (true, 520.));
        view.update(cx, |o, cx| {
            o.clash = true;
            o.tuck(cx);
            assert!(o.prefs.panel && o.note.contains("choose what to keep"));
            o.clash = false;
        });
        hide(cx);
        view.update(cx, |o, cx| {
            o.clash = true;
            cx.notify();
        });
        assert!(wide(cx).0);
        view.update(cx, |o, _| o.clash = false);
        hide(cx);
        fs::write(&path, "stack(\n  color(\"#203040\").for(4),\n  nope(\"a\"),\n)").unwrap();
        crate::tests::settle(&view, cx);
        assert_eq!(view.update(cx, |o, _| (o.bad, o.err.is_empty())), (3, false));
        assert!(!wide(cx).0);
        let at = cx.debug_bounds("show-error").unwrap().center();
        cx.simulate_click(at, Default::default());
        assert_eq!(wide(cx), (true, 520.));
        hide(cx);
        view.update(cx, |o, cx| drop(o.keep(cx)));
        let kept = Prefs::load();
        assert_eq!((kept.panel, kept.side), (false, 520.));
        Prefs::default().save();
    }

    // after a crash the launch screen says so, and clicking the line starts a bug report
    #[gpui::test]
    fn launch_tells_of_a_crash(cx: &mut TestAppContext) {
        let (view, cx) = crate::tests::shown(cx, false, |_, _| {});
        cx.run_until_parked();
        assert!(cx.debug_bounds("crashed").is_none());
        view.update(cx, |o, cx| {
            o.crashed = true;
            cx.notify();
        });
        cx.run_until_parked();
        let at = cx.debug_bounds("crashed").unwrap().center();
        cx.simulate_mouse_down(at, gpui::MouseButton::Left, gpui::Modifiers::default());
        let mail = cx.cx.opened_url().unwrap_or_default();
        assert!(mail.starts_with("mailto:support@origami.video?subject=Origami%20"), "{mail}");
    }

    // the about box names the version, the copyright and the licence, and its second button opens the notices
    // for the open-source parts: the copy inside the app when there is one, the one on GitHub otherwise
    #[gpui::test]
    fn about_shows_the_licence(cx: &mut TestAppContext) {
        let (_, cx, path) = project(cx, "about", PAIR);
        cx.dispatch_action(About);
        cx.run_until_parked();
        let about = format!("Version {VERSION}\n\u{a9} 2026 Daniel Ung \u{b7} GPL-3.0-only");
        assert_eq!(cx.pending_prompt(), Some(("Origami".into(), about)));
        cx.simulate_prompt_answer("Third-Party Notices");
        cx.run_until_parked();
        let online = "https://github.com/DannyMang/origami/blob/main/THIRD-PARTY.md";
        assert_eq!(cx.cx.opened_url().as_deref(), Some(online));
        let app = path.with_file_name("Origami 2.app/Contents");
        fs::create_dir_all(app.join("Resources")).unwrap();
        assert_eq!(notices(Some(&app.join("MacOS/origami-app"))), online);
        fs::write(app.join("Resources/THIRD-PARTY.md"), "").unwrap();
        let held = notices(Some(&app.join("MacOS/origami-app")));
        assert!(
            held.starts_with("file:///") && held.ends_with("/Origami%202.app/Contents/Resources/THIRD-PARTY.md"),
            "{held}"
        );
        assert_eq!(notices(None), online);
    }

    // closing the window of a running export stops the export, and the older file is left as it was
    #[gpui::test]
    fn closing_stops_the_export(cx: &mut TestAppContext) {
        let _one = crate::ship::tests::ONE.lock();
        let (view, cx, path) = project(cx, "close-export", PAIR);
        let out = path.with_file_name("older.mp4");
        fs::write(&out, "older").unwrap();
        fs::write(&path, "settings({ size: [64, 36] })\ncolor(\"#fff\").for(3000)").unwrap();
        let tl = Arc::new(origami_lang::eval(&path, false, origami_engine::footprint).unwrap());
        view.update_in(cx, |o, window, cx| {
            o.tl = tl;
            o.send(out.to_string_lossy().into(), Default::default(), cx);
            o.depart(window, cx);
        });
        cx.run_until_parked();
        let left = fs::read_dir(path.parent().unwrap()).unwrap().flatten().map(|f| f.file_name());
        assert!(!left.into_iter().any(|f| f.to_string_lossy().ends_with(".older.mp4")));
        assert_eq!(fs::read(&out).unwrap(), b"older");
    }

    // quitting while an export runs asks first, and cancel keeps both the app and the export going;
    // unsaved changes are asked about before that
    #[gpui::test]
    fn quit_asks_while_exporting(cx: &mut TestAppContext) {
        let (view, cx, path) = project(cx, "quit-export", PAIR);
        let job = Arc::new(std::sync::Mutex::new(("exporting 10%".to_string(), false)));
        view.update(cx, |o, _| o.export = Some(job));
        let asked = |cx: &mut VisualTestContext| cx.pending_prompt().map(|p| p.0);
        let running = Some("An export is running. Quit and stop it?".to_string());
        cx.simulate_keystrokes("cmd-q");
        assert_eq!(asked(cx), running);
        cx.simulate_prompt_answer("Cancel");
        cx.run_until_parked();
        view.update_in(cx, |o, window, cx| o.run("q", window, cx));
        assert_eq!(asked(cx), running);
        cx.simulate_prompt_answer("Cancel");
        cx.run_until_parked();
        view.update(cx, |o, _| {
            o.lines.push("// mine".into());
            o.dirty = true;
        });
        cx.simulate_keystrokes("cmd-w");
        assert_eq!(asked(cx), Some("You have unsaved changes".into()));
        cx.simulate_prompt_answer("Save");
        cx.run_until_parked();
        assert_eq!(asked(cx), running);
        cx.simulate_prompt_answer("Cancel");
        cx.run_until_parked();
        assert!(fs::read_to_string(&path).unwrap().ends_with("// mine\n"));
        assert!(view.update(cx, |o, _| o.export.is_some() && !o.dirty));
    }

    // pressing cmd+q again while the quit question or the question about unsaved changes is open does not ask twice
    #[gpui::test]
    fn quit_asks_once(cx: &mut TestAppContext) {
        let (view, cx, _) = project(cx, "quit-once", PAIR);
        let job = Arc::new(std::sync::Mutex::new(("exporting 10%".to_string(), false)));
        view.update(cx, |o, _| o.export = Some(job));
        cx.simulate_keystrokes("cmd-q cmd-q");
        view.update_in(cx, |o, window, cx| o.run("q", window, cx));
        assert!(cx.has_pending_prompt());
        cx.simulate_prompt_answer("Cancel");
        cx.run_until_parked();
        assert!(!cx.has_pending_prompt());
        cx.simulate_keystrokes("cmd-q");
        assert!(cx.has_pending_prompt());
        cx.simulate_prompt_answer("Cancel");
        cx.run_until_parked();
        view.update(cx, |o, _| (o.export, o.dirty) = (None, true));
        for _ in 0..2 {
            cx.simulate_keystrokes("cmd-q cmd-w");
            assert_eq!(cx.pending_prompt().map(|p| p.0), Some("You have unsaved changes".into()));
            cx.simulate_prompt_answer("Cancel");
            cx.run_until_parked();
            assert!(!cx.has_pending_prompt());
        }
        assert!(view.update(cx, |o, _| o.dirty));
    }

    // a forced quit keeps unsaved code for the next launch,
    // while choosing to discard changes on quit keeps nothing
    #[gpui::test]
    fn forced_quit_keeps_unsaved(cx: &mut TestAppContext) {
        let (view, cx, path) = project(cx, "forced-quit", PAIR);
        let spare = crate::crash::spare(&path);
        fs::create_dir_all(spare.parent().unwrap()).unwrap();
        fs::write(&spare, format!("{}\0// mine\n", path.display())).unwrap();
        let edit = |o: &mut Origami, _: &mut Context<Origami>| {
            o.lines.push("// mine".into());
            o.dirty = true;
        };
        view.update(cx, |_, cx| cx.on_app_quit(Origami::keep).detach());
        view.update(cx, edit);
        view.update_in(cx, |o, window, cx| o.run("q!", window, cx));
        drop(view.update(cx, |o, cx| o.keep(cx)));
        assert!(!spare.exists());
        view.update(cx, edit);
        cx.cx.update(|cx| cx.shutdown());
        assert!(fs::read_to_string(spare).unwrap().ends_with("// mine\n"));
        assert!(!fs::read_to_string(path).unwrap().contains("// mine"));
    }

    // opening another project with unsaved changes asks first: cancel keeps the edits, discard opens the other one,
    // and a file that is not a readable script is refused
    #[gpui::test]
    fn opening_keeps_unsaved(cx: &mut TestAppContext) {
        let (view, cx, path) = project(cx, "open-unsaved", PAIR);
        let other = path.with_file_name("other.js");
        fs::write(&other, "stack(text(\"b\").for(1))\n").unwrap();
        view.update(cx, |o, _| {
            o.lines.push("// mine".into());
            o.dirty = true;
        });
        let shown = |cx: &mut VisualTestContext| view.update(cx, |o, _| (o.script.clone(), o.dirty, o.lines.last().cloned()));
        cx.dispatch_action(Reopen(other.clone()));
        let ask = (
            "You have unsaved changes".to_string(),
            "Save them before opening other.js?".to_string(),
        );
        assert_eq!(cx.pending_prompt(), Some(ask));
        cx.simulate_prompt_answer("Cancel");
        cx.run_until_parked();
        assert_eq!(shown(cx), (path.clone(), true, Some("// mine".into())));
        let arrived = local(&format!("file://{}", other.display())).unwrap();
        view.update_in(cx, |o, window, cx| o.switch(arrived, window, cx));
        cx.simulate_prompt_answer("Discard");
        cx.run_until_parked();
        assert_eq!(view.update(cx, |o, _| (o.script.clone(), o.dirty)), (other.clone(), false));
        assert!(!fs::read_to_string(&path).unwrap().contains("// mine"));
        view.update_in(cx, |o, window, cx| o.switch(path.with_file_name("clip.mp4"), window, cx));
        assert_eq!(cx.pending_prompt().map(|p| p.0), Some("Origami opens .js scripts".into()));
        cx.simulate_prompt_answer("OK");
        let (latin, bytes) = (path.with_file_name("latin.js"), b"// caf\xe9\nstack(text(\"a\").for(1))\n");
        fs::write(&latin, bytes).unwrap();
        cx.dispatch_action(Reopen(latin.clone()));
        let why = "latin.js was not opened: stream did not contain valid UTF-8.";
        assert_eq!(cx.pending_prompt().map(|p| p.1), Some(why.into()));
        cx.simulate_prompt_answer("OK");
        cx.run_until_parked();
        assert_eq!(view.update(cx, |o, _| o.script.clone()), other);
        assert_eq!(fs::read(&latin).unwrap(), bytes);
    }

    // a save that fails keeps the code on screen as unsaved and says why,
    // and cmd+s works again once the file can be written
    #[gpui::test]
    fn failed_save_stays_unsaved(cx: &mut TestAppContext) {
        use std::os::unix::fs::PermissionsExt;
        let (view, cx, path) = project(cx, "failed-save", PAIR);
        let (disk, other) = (fs::read_to_string(&path).unwrap(), path.with_file_name("other.js"));
        fs::write(&other, "stack(text(\"b\").for(1))\n").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o444)).unwrap();
        view.update(cx, |o, _| {
            o.lines.push("// mine".into());
            o.store();
        });
        let shown = |cx: &mut VisualTestContext| view.update(cx, |o, _| (o.script.clone(), o.dirty, o.note.clone()));
        let failed = (
            path.clone(),
            true,
            "could not save edit.js: Permission denied (os error 13)".to_string(),
        );
        assert_eq!(shown(cx), failed);
        cx.dispatch_action(Reopen(other));
        cx.simulate_prompt_answer("Save");
        cx.run_until_parked();
        assert_eq!((shown(cx), fs::read_to_string(&path).unwrap()), (failed, disk));
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
        cx.simulate_keystrokes("cmd-s");
        assert!(fs::read_to_string(&path).unwrap().ends_with("// mine\n"));
        assert_eq!(shown(cx), (path, false, String::new()));
    }

    // check for updates says when it could not check instead of claiming you are up to date,
    // a version that is no longer supported is told to download the new one,
    // and a withdrawn version is told to go back to the one the feed names
    #[gpui::test]
    fn offers_updates(cx: &mut TestAppContext) {
        let (view, cx, _) = project(cx, "offer", PAIR);
        let get = "https://origami.video/Origami.dmg".to_string();
        let up: Update = ("99.0.0".into(), get.clone(), false);
        let offer = |cx: &mut VisualTestContext, found: Option<Option<Update>>, asked: bool| {
            view.update_in(cx, |o, window, cx| o.offer(found, asked, window, cx))
        };
        offer(cx, None, true);
        assert_eq!(cx.pending_prompt().map(|p| p.0), Some("Could not check for updates".into()));
        cx.simulate_prompt_answer("OK");
        offer(cx, Some(None), true);
        assert_eq!(
            cx.pending_prompt().map(|p| p.0),
            Some(format!("Origami v{VERSION} is the newest version"))
        );
        cx.simulate_prompt_answer("OK");
        for found in [Some(Some(up.clone())), None] {
            offer(cx, found, false);
            assert!(!cx.has_pending_prompt());
        }
        assert_eq!(view.update(cx, |o, _| o.latest.clone()), Some(up));
        offer(cx, Some(Some(("99.0.0".into(), get.clone(), true))), false);
        let (said, detail) = cx.pending_prompt().unwrap();
        assert!(said == "Origami v99.0.0 is available" && detail.starts_with(&format!("v{VERSION} is no longer supported")));
        cx.simulate_prompt_answer("Download");
        cx.run_until_parked();
        assert_eq!(cx.opened_url(), Some(get.clone()));
        offer(cx, Some(Some(("0.0.1".into(), get, true))), false);
        let (said, detail) = cx.pending_prompt().unwrap();
        assert!(said == format!("Origami v{VERSION} was withdrawn") && detail.starts_with("It has a problem"));
        assert!(detail.contains("Download v0.0.1 to go back"));
        cx.simulate_prompt_answer("Later");
    }
}
