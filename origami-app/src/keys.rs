use crate::{Mode, Origami, edit::pasted, input::text, later::Act, mouse::Grab};
use gpui::{ClipboardItem, Context, KeyDownEvent, Keystroke, ScrollStrategy, Window};
use origami_engine::{Opts, SILENT, shell, silent};
use origami_lang::{Clip, Kind};
use std::{
    env, fs, mem,
    process::Command,
    time::{Duration, Instant},
};

pub fn stamp(t: f64) -> String {
    let c = (t * 100.).round() as u64;
    format!("{}:{:02}.{:02}", c / 6000, c / 100 % 60, c % 100)
}

pub fn named(key: &Keystroke) -> String {
    match key.key.as_str() {
        k @ ("enter" | "escape" | "backspace" | "delete" | "space" | "tab") => k.to_string(),
        k => key.key_char.clone().unwrap_or(k.to_string()),
    }
}

pub fn pressed(key: &Keystroke) -> String {
    match named(key) {
        k if key.modifiers.shift && ["backspace", "delete"].contains(&k.as_str()) => "shift-backspace".into(),
        k => k,
    }
}

pub fn type_into(text: &mut String, k: &str) {
    match k {
        "backspace" => drop(text.pop()),
        "space" => text.push(' '),
        k if k.chars().count() == 1 => text.push_str(k),
        _ => {}
    }
}

pub fn secs(s: &str) -> Option<f64> {
    s.split(':').try_fold(0., |a, x| x.parse::<f64>().ok().map(|x| a * 60. + x))
}

impl Origami {
    pub fn code(&self, c: &Clip, a: f64, b: f64) -> String {
        let (a, b) = (a.clamp(c.start, c.end), b.clamp(c.start, c.end));
        if !matches!(c.kind, Kind::Video | Kind::Sound) {
            return format!("{}.for({})", c.label, ((b - a) * 100.).round() / 100.);
        }
        let src = |t: f64| stamp(c.src_in + if c.reverse { c.end - t } else { t - c.start } * c.speed);
        let (a, b) = if c.reverse { (b, a) } else { (a, b) };
        format!("{}.trim(\"{}\", \"{}\")", c.label, src(a), src(b))
    }

    fn sifted(&mut self, key: &Keystroke, cx: &Context<Self>) -> bool {
        if !self.sifting() || !key.modifiers.platform {
            return false;
        }
        match key.key.as_str() {
            "a" => self.sift.2 = !self.sift.0.is_empty(),
            "v" => {
                let text = pasted(cx);
                text.chars().filter(|c| !c.is_control()).for_each(|c| self.sieve(&c.to_string()));
            }
            "z" if self.menu == "font" => {
                self.menu = "";
                return false;
            }
            "c" | "x" | "z" | "d" | "t" | "k" | "b" => {}
            _ => {
                self.menu = "";
                return false;
            }
        }
        true
    }

    pub fn sieve(&mut self, k: &str) {
        if mem::take(&mut self.sift.2) && (["backspace", "space"].contains(&k) || k.chars().count() == 1) {
            self.sift.0.clear();
        }
        type_into(&mut self.sift.0, k);
        self.sift.1 = 0.;
        self.reel.scroll_to_item(0);
        self.rack.scroll_to_item(0, ScrollStrategy::Top);
    }

    pub fn modal(&self) -> bool {
        !["", "comments"].contains(&self.menu) && !self.sifting() && self.take.is_none()
    }

    pub fn typed(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let held = e.keystroke.modifiers;
        let chord = held.platform || held.control || e.keystroke.key == "escape";
        if self.desk.is_none() && self.prefs.orphan(&e.keystroke) || self.modal() && !chord {
            cx.stop_propagation();
        } else if e.is_held && self.poised() && text(&e.keystroke) {
            cx.stop_propagation();
        } else if self.heard && self.hears() && text(&e.keystroke) {
            self.struck = Some(e.keystroke.clone());
        } else {
            self.key(e, window, cx);
        }
    }

    pub fn key(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        (self.keyed, self.hover) = (true, None);
        let key = &e.keystroke;
        if key.key == "escape" || self.cursor.is_some() {
            self.later.retain(Act::firm);
        }
        if key.key == "escape" {
            self.tracks.aim(None);
            if self.drag.is_none() && self.slip.is_none() {
                self.unrise();
            }
        }
        if self.doubt.is_some() {
            return self.waver(key, cx);
        }
        if self.desk.is_some() {
            return self.steer(key, cx);
        }
        if self.begin.is_some() {
            return self.name(key, window, cx);
        }
        let steps = self.past.len();
        if key.key == "escape" && self.drag.take_if(|d| matches!(d.0, Grab::Volume(..))).is_some() {
            return cx.notify();
        }
        if self.slip.is_some_and(|s| s.still) {
            (self.slip, self.hand) = (None, None);
        }
        if key.key == "escape" && self.turning.take().is_some() {
            let began = self.hand.take().is_none_or(|h| h.began());
            if let Some(p) = &mut self.paint {
                p.wet = None;
            }
            match self.past.last() == Some(&self.lines) {
                true => drop(self.past.pop()),
                false if began => self.unwind(),
                false => {}
            }
            return cx.notify();
        }
        if self.spanning() {
            if key.key == "escape" || !key.modifiers.platform && self.prefs.plain(&named(key)) == "r" {
                self.oblong = None;
                return cx.notify();
            }
            self.release();
        }
        if self.drag.is_some() || self.slip.is_some() {
            let held = (self.sel, self.lent, self.many.clone());
            self.release();
            if key.key == "escape" {
                (self.sel, self.lent, self.many) = held;
                self.edging = None;
            }
            if key.key == "escape" && self.past.len() > steps {
                self.unwind();
                return cx.notify();
            }
        }
        let save = key.modifiers.control && matches!(key.key.as_str(), "s" | "0" | "f");
        if key.modifiers.control && !save || self.script.as_os_str().is_empty() {
            return cx.propagate();
        }
        if self.ship.is_some() {
            match key.key.as_str() {
                "escape" => self.ship = None,
                "enter" => self.go(window, cx),
                _ => {}
            }
            return cx.notify();
        }
        if self.words.is_some() {
            self.strike(key, cx);
            return cx.notify();
        }
        if self.entry.is_some() {
            self.punch(key, cx);
            return cx.notify();
        }
        if self.spent {
            let typed = |k: &str| matches!(k, "backspace" | "delete" | "tab" | "-" | "." | ",") || k.chars().all(|c| c.is_ascii_digit());
            let more = !key.modifiers.platform && typed(&key.key);
            self.spent = more;
            if more || matches!(key.key.as_str(), "enter" | "escape") {
                self.note = if more {
                    "click a value to type a number in it".into()
                } else {
                    String::new()
                };
                return cx.notify();
            }
        }
        if self.writing.is_some() {
            self.jot(key, cx);
            return cx.notify();
        }
        if self.poised() && text(key) {
            self.letter(key, cx);
            return cx.notify();
        }
        if key.key != "escape" && self.cursor.is_none() && !self.field() {
            if e.is_held && self.waits() {
                return;
            }
            if self.queued() {
                return self.park(Act::Key(e.clone()));
            }
        }
        let k = named(key);
        let plain = !(key.modifiers.platform || key.modifiers.shift || key.modifiers.alt || save);
        let shown = match self.prefs.plain(&k) {
            "escape" | "f" | "space" | "left" | "right" => true,
            "home" | "end" | "up" | "down" | "j" | "k" | "l" => self.mouse,
            _ => false,
        };
        if self.full && !(shown || key.modifiers.platform && key.key == "s") {
            return;
        }
        if k == "escape" && !self.menu.is_empty() && !self.sifting() {
            self.menu = "";
            return cx.notify();
        }
        if k == "escape" && self.peek.is_some() {
            self.blink(cx);
            return cx.notify();
        }
        if self.cursor.is_some() {
            self.unpin(cx);
        }
        let typing = self.sifting() || matches!(self.mode, Mode::Command(_) | Mode::Search(_));
        if self.sifted(key, cx) || self.narrow(&k, window) || self.sought(&k) {
            return cx.notify();
        }
        if self.paint.take().is_some() && k == "escape" {
            return cx.notify();
        }
        if k == "escape"
            && (mem::take(&mut self.pen)
                | mem::take(&mut self.commenting)
                | self.trace.take().is_some()
                | self.oblong.take().is_some()
                | self.ghost.take().is_some())
        {
            return cx.notify();
        }
        if k == "enter" && self.trace.as_ref().is_some_and(|p| p.len() > 1) {
            self.ink(true);
            return cx.notify();
        }
        if self.take.is_some() && matches!(k.as_str(), "escape" | "space") {
            self.finish(k == "space", false);
            return cx.notify();
        }
        let bare = !(key.modifiers.platform || key.modifiers.alt || save);
        if bare && !self.full && !self.field() && (self.drive(&k, e.is_held, cx) || self.riffle(&k, e.is_held, cx)) {
            return cx.notify();
        }
        if k == "escape" && (self.media.open || self.adjust) && self.prefs.panel {
            (self.media.open, self.adjust) = (false, false);
            return cx.notify();
        }
        let again = key.modifiers.platform && key.key == "g";
        if self.finding.is_some() && (again || !(self.away || key.modifiers.platform || save)) {
            self.search(if again { "enter" } else { &k }, key.modifiers.shift);
            return cx.notify();
        }
        if self.choose(&k, plain) || self.cursor.is_none() && self.leaf(&k, plain, cx) {
            return cx.notify();
        }
        if self.knobbed.take().is_some() && k == "escape" {
            return cx.notify();
        }
        if k == "escape" && self.key.take().is_some() {
            return cx.notify();
        }
        if k == "escape" && self.gap().is_some() {
            self.gap = None;
            return cx.notify();
        }
        if k == "escape" && !mem::take(&mut self.failed).is_empty() {
            return cx.notify();
        }
        let free = self.cursor.is_none() && self.finding.is_none();
        match (key.modifiers.platform || save, key.key.as_str()) {
            (true, "s") => {
                self.store();
                if self.clash {
                    self.note = "the file changed on disk: choose what to keep, above the code".into();
                }
            }
            (true, "f") => {
                if !mem::take(&mut self.away) || self.finding.is_none() {
                    self.finding = self.finding.take().xor(Some(String::new()));
                }
                self.menu = "";
                self.aim();
            }
            (true, "0") => self.reset(),
            (true, "[" | "]") if key.modifiers.alt => {
                let row = self
                    .cursor
                    .map(|c| c.0)
                    .or(self.focused().map(|c| (c.line as usize).saturating_sub(1)));
                self.fold(row.unwrap_or(0), Some(key.key == "["));
            }
            (true, "z") if key.modifiers.shift => self.redo(),
            (true, "z") => self.undo(),
            (true, "=" | "+") => self.scale(1.),
            (true, "-") => self.scale(-1.),
            (true, "v") if key.modifiers.alt => {
                if free && self.mouse {
                    self.act(Act::Dress, cx);
                }
            }
            (true, "v") if self.cursor.is_some() => self.paste(cx),
            (true, "a") if self.cursor.is_some() => self.all(),
            (true, "c" | "x") if self.cursor.is_some() => {
                cx.write_to_clipboard(ClipboardItem::new_string(self.picked()));
                if key.key == "x" {
                    self.draft(Self::cut);
                }
            }
            (true, "c" | "x") if free => self.act(Act::Copy(key.key == "x"), cx),
            (true, "v") if free => self.act(Act::Lay, cx),
            (true, "d") if free && self.mouse => self.act(Act::Twin, cx),
            (true, "a") if self.mouse && !self.field() => self.act(Act::Every, cx),
            (true, "t") if free && self.mouse && !self.pen => self.act(Act::Mix, cx),
            (true, arrow @ ("left" | "right" | "up" | "down")) if self.cursor.is_some() => {
                let to = ["home", "end", "top", "bottom"][["left", "right", "up", "down"].iter().position(|a| *a == arrow).unwrap_or(0)];
                self.edit(to, key.modifiers.shift);
            }
            (true, "k" | "b")
                if free && self.mouse && !(key.modifiers.shift || key.modifiers.alt || self.field() || self.tl.clips.is_empty()) =>
            {
                self.note = match self.prefs.said("split") {
                    key if key.is_empty() => "split has no key: pick a single key in Settings, Keyboard".into(),
                    key => format!("split is {key}: Settings, Keyboard can make it another single key, without \u{2318}"),
                };
            }
            (true, _) => return cx.propagate(),
            (_, "escape") if self.cursor.is_some() && !self.rifts.is_empty() => self.edit("escape", false),
            (_, "up" | "down") if self.cursor.is_none() && key.modifiers.alt => {}
            _ if self.cursor.is_some() => {
                let (at, steps, gap) = (self.cursor, self.past.len(), k == "space" || k == " ");
                let fast = |since: Instant| since.elapsed() < Duration::from_secs(1);
                let joins = self.anchor.is_none() && self.run.is_some_and(|r| (Some(r.0), r.1) == (at, steps) && fast(r.2));
                self.draft(|this| this.edit(&k, key.modifiers.shift));
                let (letter, wrote) = (k.chars().count() == 1 && !k.contains(char::is_whitespace), self.past.len() > steps);
                if wrote && letter && joins {
                    self.past.pop();
                }
                let runs = wrote && (letter || gap);
                self.run = self.cursor.filter(|_| runs).map(|c| (c, self.past.len(), Instant::now()));
                self.suggest(&k);
            }
            (_, "escape") if self.full => self.fullscreen(),
            _ if e.is_held && self.mouse && !typing && self.prefs.plain(&k) == "l" => {}
            _ if typing => return self.press(&k, window, cx),
            _ => return self.press(&pressed(key), window, cx),
        }
        cx.notify();
    }

    pub fn press(&mut self, k: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.note.clear();
        match mem::replace(&mut self.mode, Mode::Normal) {
            mode @ (Mode::Command(_) | Mode::Search(_)) => {
                let cmd = matches!(mode, Mode::Command(_));
                let (Mode::Command(mut s) | Mode::Search(mut s)) = mode else {
                    return;
                };
                match k {
                    "enter" if cmd => {
                        self.last = s.clone();
                        self.run(&s, window, cx);
                    }
                    "enter" => {
                        self.query = s;
                        self.find(true);
                    }
                    "escape" => {}
                    "backspace" if s.is_empty() => {}
                    k => {
                        type_into(&mut s, k);
                        self.mode = if cmd { Mode::Command(s) } else { Mode::Search(s) };
                    }
                }
            }
            mode => {
                self.mode = mode;
                let f = self.fps();
                match self.prefs.plain(k) {
                    _ if !self.mouse => self.normal(k, window, cx),
                    "backspace" | "delete" => self.act(Act::Delete, cx),
                    "shift-backspace" => self.act(Act::Excise, cx),
                    "s" | "S" => self.act(Act::Split, cx),
                    "head" => self.act(Act::Trim(true), cx),
                    "tail" => self.act(Act::Trim(false), cx),
                    "home" | "end" | "up" | "down" | "j" | "k" | "l" if self.take.is_some() || self.comparing() => {}
                    "home" => self.seek(0.),
                    "end" => self.jump(self.tl.duration),
                    "j" => self.seek(self.t - 1.),
                    "k" if self.player.is_some() => (self.player, self.rate) = (None, self.rate.min(1.)),
                    "l" if self.player.is_none() => self.play(),
                    "l" if self.rate < 2. => self.pace(),
                    "up" => self.leap(false, 1),
                    "down" => self.leap(true, 1),
                    "f" => self.fullscreen(),
                    "space" => self.toggle(),
                    "t" => self.pen(),
                    "r" => self.oblong(),
                    "c" => self.comment(),
                    "left" => self.seek(self.t - 1. / f),
                    "right" => self.seek(self.t + 1. / f),
                    ":" => self.mode = Mode::Command(String::new()),
                    "escape" if self.help || self.prefs.vim => (self.mouse, self.help) = (!self.prefs.vim, false),
                    "escape" => self.unpick(),
                    _ => {}
                }
            }
        }
        cx.notify();
    }

    fn normal(&mut self, k: &str, window: &mut Window, cx: &mut Context<Self>) {
        let (f, t) = (self.fps(), self.t);
        if let Some(p) = self.pending.take() {
            let c = k.chars().next().unwrap_or(' ');
            match (p, k) {
                ('g', "g") => self.seek(0.),
                ('g', "d") => self.editor(),
                ('z', "a") => self.fold(self.focused().map_or(0, |c| (c.line as usize).saturating_sub(1)), None),
                ('z', "M") => self.fold_all(false),
                ('z', "R") => self.folded.clear(),
                ('m', _) => drop(self.marks.insert(c, t)),
                ('\'', _) => self.seek(self.marks.get(&c).copied().unwrap_or(t)),
                _ => {}
            }
            return;
        }
        if k.len() == 1 && k.as_bytes()[0].is_ascii_digit() && (k != "0" || !self.count.is_empty()) {
            return self.count.push_str(k);
        }
        let n = mem::take(&mut self.count).parse::<f64>().unwrap_or(1.);
        match k {
            "h" => self.seek(t - n / f),
            "l" => self.seek(t + n / f),
            "H" => self.seek(t - n),
            "L" => self.seek(t + n),
            "w" | "b" => self.leap(k == "w", n as usize),
            "0" => self.seek(0.),
            "$" | "G" => self.jump(self.tl.duration),
            "g" | "m" | "'" | "z" => self.pending = k.chars().next(),
            "j" | "k" => {
                let top = self.under().len().saturating_sub(1);
                self.layer = if k == "k" { self.layer + 1 } else { self.layer.saturating_sub(1) }.min(top);
                (self.sel, self.unpicked) = (self.sel.filter(|_| self.motion || self.web), false);
                self.whole = false;
            }
            "<" | ">" => self.act(Act::Shift(if k == "<" { -n / f } else { n / f }), cx),
            "space" => self.toggle(),
            "x" => self.act(Act::Delete, cx),
            "t" => self.pen(),
            "r" => self.oblong(),
            "c" => self.comment(),
            "i" => (self.mouse, self.mode) = (true, Mode::Normal),
            "v" => self.mode = if self.mode == Mode::Normal { Mode::Visual(t) } else { Mode::Normal },
            "y" => {
                let Some(c) = self.focused() else { return };
                let (a, b) = if let Mode::Visual(a) = self.mode {
                    (a.min(t), a.max(t))
                } else {
                    (c.start, c.end)
                };
                let code = self.code(c, a, b);
                cx.write_to_clipboard(ClipboardItem::new_string(code.clone()));
                (self.note, self.mode) = (format!("yanked {code}"), Mode::Normal);
            }
            ":" => self.mode = Mode::Command(String::new()),
            "/" => self.mode = Mode::Search(String::new()),
            "n" => self.find(true),
            "N" => self.find(false),
            "." => self.run(&self.last.clone(), window, cx),
            "escape" if self.help || self.mode != Mode::Normal => (self.mode, self.help) = (Mode::Normal, false),
            "escape" => self.unpick(),
            _ => {}
        }
    }

    fn leap(&mut self, forward: bool, n: usize) {
        let (t, f) = (self.t, self.fps());
        let half = 0.5 / f;
        let mut edges: Vec<f64> = self.tl.clips.iter().flat_map(|c| [c.start, c.end].map(|x| self.first(x))).collect();
        edges.sort_by(f64::total_cmp);
        let hit = match forward {
            true => edges.iter().filter(|&&x| x > t + half).nth(n - 1),
            false => edges.iter().rev().filter(|&&x| x < t - half).nth(n - 1),
        };
        self.jump(hit.copied().unwrap_or(t));
    }

    fn jump(&mut self, t: f64) {
        self.player = self.player.take().filter(|_| self.snapped(t) < self.end());
        self.seek(t);
    }

    pub fn find(&mut self, forward: bool) {
        let q = &self.query;
        let mut hits: Vec<f64> = self
            .tl
            .clips
            .iter()
            .filter(|c| !q.is_empty() && c.label.contains(q))
            .map(|c| self.first(c.start))
            .collect();
        hits.sort_by(f64::total_cmp);
        let hit = match forward {
            true => hits.iter().find(|&&s| s > self.t + 1e-6).or(hits.first()),
            false => hits.iter().rev().find(|&&s| s < self.t - 1e-6).or(hits.last()),
        };
        self.seek(hit.copied().unwrap_or(self.t));
    }

    pub fn shift(&mut self, dt: f64) {
        self.note.clear();
        if self.behind() {
            return self.note = self.unread("move");
        }
        let Some(c) = self.focused().cloned() else { return };
        let all = self.party(&c);
        let dt = all.iter().fold(dt, |dt, c| self.halt(&Grab::Move, c, dt));
        self.change(|this| this.tow(&Grab::Move, &all, dt));
    }

    fn editor(&self) {
        let Some(c) = self.focused() else { return };
        let editor = env::var("EDITOR").unwrap_or("zed".into());
        let _ = origami_lang::start(Command::new(editor).arg(format!("{}:{}", self.script.display(), c.line)));
    }

    pub fn run(&mut self, cmd: &str, window: &mut Window, cx: &mut Context<Self>) {
        let (head, arg) = cmd.trim().split_once(' ').unwrap_or((cmd.trim(), ""));
        let dir = self.script.parent().unwrap().to_path_buf();
        match head {
            "q" if self.dirty => self.note = "unsaved changes: cmd+s saves, :q! discards".into(),
            "q" | "q!" => self.quit(window, cx),
            "goto" => self.seek(secs(arg).unwrap_or(self.t)),
            "f" => self.seek(arg.parse::<f64>().map_or(self.t, |n| n / self.fps())),
            "e" if !dir.join(arg).is_file() => self.note = format!("no script named {arg} here, nothing opened"),
            "e" => self.switch(dir.join(arg), window, cx),
            "set" => {
                self.prefs.looping = arg == "loop";
                self.prefs.save();
            }
            "help" => self.help = !self.help,
            "history" if arg == "clear" => self.purge(cx),
            "history" => self.saves = self.versions(Some(0)),
            "ir" => {
                let room = dir.join(".origami");
                let _ = fs::create_dir_all(&room);
                let ir = serde_json::to_string_pretty(&*self.tl).unwrap_or_default();
                let wrote = fs::symlink_metadata(&room).is_ok_and(|m| m.is_dir()) && origami_lang::save(&room.join("ir.json"), ir).is_ok();
                self.note = format!("{} .origami/ir.json", if wrote { "wrote" } else { "could not write" });
            }
            "export" => {
                let name = arg.split(' ').find(|a| !a.is_empty() && !a.starts_with("--")).unwrap_or("out.mp4");
                let out = dir.join(name).to_string_lossy().to_string();
                let opts = Opts::named(&out);
                let dry = arg.contains("--dry-run");
                if opts.codec.sound() && silent(&self.tl) && (dry || !self.tl.clips.is_empty()) {
                    return self.note = SILENT.into();
                }
                if dry {
                    let line = shell(&self.tl, &out, &opts);
                    let sh = dir.join("export.sh");
                    return self.vet(sh.clone(), window, cx, move |this, both, _| {
                        let sh = both.unwrap_or(sh);
                        let wrote = origami_lang::save(&sh, format!("{line}\n")).is_ok();
                        let name = sh.file_name().unwrap_or_default().to_string_lossy();
                        this.note = format!("{} {name}", if wrote { "wrote" } else { "could not write" });
                    });
                }
                self.vet(dir.join(name), window, cx, move |this, both, cx| {
                    this.send(both.map_or(out, |b| b.to_string_lossy().to_string()), opts, cx)
                });
            }
            t => match secs(t) {
                Some(t) => self.seek(t),
                None => self.note = format!("unknown command: {cmd}"),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{Modifiers, MouseButton, point, px};
    use std::{
        sync::{Arc, Mutex},
        thread,
        time::{Duration, Instant},
    };

    // time labels roll over into minutes instead of showing 60 seconds
    #[test]
    fn stamps_carry() {
        assert_eq!(
            [stamp(59.996), stamp(0.), stamp(61.5), stamp(3599.999)],
            ["1:00.00", "0:00.00", "1:01.50", "60:00.00"]
        );
    }

    // cmd+k and cmd+b, which split a clip in other editors, say which key does it here and change nothing; the note follows the
    // key set in Settings, and there is none while typing or with an empty timeline
    #[gpui::test]
    fn old_split_keys_name_the_new_one(cx: &mut gpui::TestAppContext) {
        let src = "stack(color('#203040').for(4))";
        let (view, cx) = crate::tests::window(cx, "split-hint", src);
        view.update_in(cx, |o, window, _| window.focus(&o.focus));
        let mut said = |set: &dyn Fn(&mut Origami)| {
            view.update(cx, |o, _| {
                (o.t, o.mouse, o.cursor) = (2., true, None);
                o.note.clear();
                set(o);
            });
            ["cmd-k", "cmd-b"].map(|k| {
                cx.simulate_keystrokes(k);
                view.update(cx, |o, _| {
                    assert!(o.lines == [src] && o.past.len() == 0);
                    mem::take(&mut o.note)
                })
            })
        };
        assert_eq!(
            said(&|_| ()),
            ["split is S: Settings, Keyboard can make it another single key, without \u{2318}"; 2]
        );
        assert_eq!(said(&|o| o.cursor = Some((0, 3))), [""; 2]);
        assert_eq!(said(&|o| o.finding = Some(String::new())), [""; 2]);
        assert_eq!(
            said(&|o| {
                o.finding = None;
                o.prefs.assign("split", "x");
            }),
            ["split is X: Settings, Keyboard can make it another single key, without \u{2318}"; 2]
        );
        let unset = said(&|o| drop(o.prefs.keys.insert("split".into(), String::new())));
        assert_eq!(unset, ["split has no key: pick a single key in Settings, Keyboard"; 2]);
        assert_eq!(said(&|o| o.tl = Default::default()), [""; 2]);
    }

    // cmd+d duplicates as before and then names the key that dissolves, the one set in Settings; with several clips it follows
    // the count, without a key for it nothing is added, and a refusal stays as it was
    #[gpui::test]
    fn duplicates_name_the_dissolve_key(cx: &mut gpui::TestAppContext) {
        let src = "stack(\n  text('a').for(1),\n  text('b').for(1).at(2),\n)";
        let path = crate::tests::scratch("twin-hint").join("edit.js");
        fs::write(&path, src).unwrap();
        let (view, cx) = crate::tests::shown(cx, true, |o, cx| o.open(path, cx));
        let mut said = |many: Vec<u32>, src: &str, keys: &[(&str, &str)], press: &str| {
            crate::tests::settle(&view, cx);
            view.update(cx, |o, _| {
                (o.lines, o.t) = (src.lines().map(String::from).collect(), 0.5);
                o.store();
            });
            crate::tests::settle(&view, cx);
            view.update(cx, |o, _| {
                (o.sel, o.many, o.unpicked) = (many.last().copied(), many, false);
                o.prefs.keys = keys.iter().map(|(id, key)| (id.to_string(), key.to_string())).collect();
            });
            cx.simulate_keystrokes(press);
            view.update(cx, |o, _| (o.lines.len(), o.note.clone()))
        };
        let one = |note: &str| (5, note.to_string());
        assert_eq!(said(vec![0], src, &[], "cmd-d"), one("duplicated \u{b7} dissolve is \u{2318}T"));
        assert_eq!(
            said(vec![0], src, &[("dissolve", "shift-cmd-x")], "cmd-d"),
            one("duplicated \u{b7} dissolve is \u{21e7}\u{2318}X")
        );
        assert_eq!(said(vec![0], src, &[("dissolve", "")], "cmd-d"), one("duplicated"));
        assert_eq!(
            said(vec![0, 1], src, &[], "cmd-d"),
            (6, "duplicated 2 clips \u{b7} dissolve is \u{2318}T".into())
        );
        let loops = "stack(...[0, 1].map((i) => text('a').for(1).at(i)))";
        let (rows, note) = said(vec![0], loops, &[], "cmd-d");
        assert!(rows == 1 && note.contains("holds more than"), "{note}");
    }

    // escape closes whichever popup menu is open
    #[gpui::test]
    fn escape_closes_any_menu(cx: &mut gpui::TestAppContext) {
        let (view, cx) = crate::tests::window(cx, "menus", "stack(color('#203040').for(1))");
        for menu in ["clip", "mic", "+", "\u{22ef}", "follow", "chip"] {
            view.update_in(cx, |o, window, cx| {
                o.menu = menu;
                let keystroke = Keystroke::parse("escape").unwrap();
                o.key(&KeyDownEvent { keystroke, is_held: false }, window, cx);
                assert_eq!(o.menu, "", "{menu}");
            });
        }
    }

    fn popup<'a>(cx: &'a mut gpui::TestAppContext, name: &str) -> (gpui::Entity<Origami>, &'a mut gpui::VisualTestContext) {
        let path = crate::tests::scratch(name).join("edit.js");
        std::fs::write(&path, LINKED).unwrap();
        let (view, cx) = crate::tests::shown(cx, true, |o, cx| o.open(path, cx));
        cx.simulate_resize(gpui::size(gpui::px(1512.), gpui::px(900.)));
        crate::tests::settle(&view, cx);
        (view, cx)
    }

    fn unfold(view: &gpui::Entity<Origami>, cx: &mut gpui::VisualTestContext, menu: &'static str) -> &'static str {
        view.update(cx, |o, cx| {
            (o.sel, o.unpicked, o.t, o.menu, o.cursor) = (Some(0), false, 1.5, menu, None);
            (o.media.open, o.prefs.panel) = (menu == "views", true);
            (o.motion, o.tie) = (["follow", "chip"].contains(&menu), Some((1, "opacity")));
            cx.notify();
        });
        cx.run_until_parked();
        view.update(cx, |o, _| o.menu)
    }

    const LINKED: &str = "const a = text('a').for(2)\nconst b = text('b').for(2).at(3).opacity(a.opacity)\nstack(\n  a,\n  b,\n)";

    // while a menu is open the letters and other plain keys do nothing, wherever the caret is, and act again once it is closed;
    // a menu with a search field takes them itself, and the list of comments leaves them to the timeline
    #[gpui::test]
    fn open_menus_hold_the_keys(cx: &mut gpui::TestAppContext) {
        let (view, cx) = popup(cx, "menu-keys");
        let state = |cx: &mut gpui::VisualTestContext| {
            crate::tests::settle(&view, cx);
            view.update(cx, |o, _| (o.lines.join("\n"), o.t, o.pen, o.menu, o.player.is_some()))
        };
        for menu in [
            "clip",
            "+",
            "\u{22ef}",
            "mic",
            "projects",
            "views",
            "follow",
            "chip",
            "control-menu",
        ] {
            for caret in [None, Some((1, 2))] {
                assert_eq!(unfold(&view, cx, menu), menu);
                view.update(cx, |o, _| o.cursor = caret);
                cx.simulate_keystrokes("a d j u s t r c space delete shift-backspace left enter");
                assert_eq!(state(cx), (LINKED.into(), 1.5, false, menu, false), "{menu}");
                cx.simulate_keystrokes("escape");
                assert_eq!(state(cx), (LINKED.into(), 1.5, false, "", false), "{menu}");
            }
        }
        for (menu, t) in [("comments", 0.5), ("", 0.5)] {
            assert_eq!(unfold(&view, cx, menu), menu);
            cx.simulate_keystrokes("j");
            assert_eq!(state(cx).1, t);
        }
        view.update(cx, |o, _| (o.sel, o.t) = (Some(0), 1.));
        cx.simulate_keystrokes("s");
        assert_ne!(state(cx).0, LINKED);
    }

    // a menu that is no longer on screen, because its clip or link is gone or the window is too narrow for it, holds no keys
    #[gpui::test]
    fn hidden_menus_hold_no_keys(cx: &mut gpui::TestAppContext) {
        let (view, cx) = popup(cx, "menu-gone");
        let unlinked = LINKED.replace(".opacity(a.opacity)", "");
        let alone = LINKED.replace("  b,\n", "");
        for (menu, left) in [("follow", Some(&alone)), ("chip", Some(&unlinked)), ("+", None)] {
            for undone in [true, false] {
                let write = |o: &mut Origami, src: &str| o.change(|o| o.lines = src.lines().map(String::from).collect());
                view.update(cx, |o, _| {
                    write(o, left.map_or(LINKED, |l| l));
                    write(o, LINKED);
                });
                crate::tests::settle(&view, cx);
                assert_eq!(unfold(&view, cx, menu), menu);
                match left {
                    None => cx.simulate_resize(gpui::size(gpui::px(700.), gpui::px(900.))),
                    Some(_) if undone => cx.simulate_keystrokes("cmd-z"),
                    Some(src) => view.update(cx, |o, _| std::fs::write(&o.script, src).unwrap()),
                }
                (0..3).for_each(|_| crate::tests::settle(&view, cx));
                cx.simulate_keystrokes("left");
                let seen = view.update(cx, |o, _| (o.menu, (o.t * 30.).round()));
                assert_eq!(seen, ("", 44.), "{menu} {undone}");
                cx.simulate_resize(gpui::size(gpui::px(1512.), gpui::px(900.)));
            }
        }
    }

    // cmd+f over an open menu closes it and the letters after it go to the search
    #[gpui::test]
    fn find_opens_over_a_menu(cx: &mut gpui::TestAppContext) {
        let (view, cx) = popup(cx, "menu-find");
        for (menu, chord) in [("+", "cmd-f"), ("clip", "ctrl-f"), ("projects", "cmd-f")] {
            view.update(cx, |o, _| o.finding = None);
            assert_eq!(unfold(&view, cx, menu), menu);
            cx.simulate_keystrokes(&format!("{chord} a s"));
            let seen = view.update(cx, |o, _| (o.menu, o.finding.clone(), o.lines.join("\n")));
            assert_eq!(seen, ("", Some("as".into()), LINKED.into()), "{menu}");
        }
    }

    // one dialog opens at a time, over closed menus, and never out of sight behind full screen
    #[gpui::test]
    fn dialogs_open_one_at_a_time(cx: &mut gpui::TestAppContext) {
        let (view, cx) = crate::tests::window(cx, "stacked", "stack(color('#203040').for(1))");
        view.update_in(cx, |o, window, cx| {
            (o.menu, o.full) = ("clip", true);
            o.ask();
            o.create();
            assert!(o.ship.is_some() && o.begin.is_none() && o.menu.is_empty());
            o.tick(window, cx);
            assert!(!o.full);
            o.tuning(cx);
            assert!(o.desk.is_none());
        });
    }

    // a suggestion can be picked with the mouse
    #[gpui::test]
    fn suggestions_take_a_click(cx: &mut gpui::TestAppContext) {
        let (view, cx) = crate::tests::window(cx, "offered", "color('#203040').for(1)");
        view.update(cx, |o, cx| {
            o.lines.push("clip.te".into());
            (o.mouse, o.cursor) = (true, Some((1, 7)));
            o.suggest("e");
            cx.notify();
        });
        cx.run_until_parked();
        let at = cx.debug_bounds("offer-0").unwrap().center();
        cx.simulate_click(at, gpui::Modifiers::default());
        let (line, open) = view.update(cx, |o, _| (o.lines[1].clone(), !o.offers.1.is_empty()));
        assert!(line.starts_with("clip.temperature") && !open, "{line}");
    }

    // the sliders on a keyframe's card follow the pointer while it is still over the card
    #[gpui::test]
    fn key_sliders_follow_over_the_card(cx: &mut gpui::TestAppContext) {
        let src = "color('#203040').for(4)\n  .opacity(keys([0, 2], [0.2, 0.8]))";
        let (view, cx) = crate::tests::window(cx, "key-card", src);
        view.update(cx, |o, cx| {
            let z = o.tl.clips[0].z;
            (o.motion, o.sel, o.key) = (true, Some(z), Some((z, "opacity", 1)));
            cx.notify();
        });
        cx.run_until_parked();
        let card = cx.debug_bounds("key-card").unwrap().origin;
        let on = |x: f32| card + gpui::point(gpui::px(x), gpui::px(40.));
        cx.simulate_mouse_down(on(180.), gpui::MouseButton::Left, gpui::Modifiers::default());
        let was = view.update(cx, |o, _| o.lines.clone());
        cx.simulate_mouse_move(on(210.), gpui::MouseButton::Left, gpui::Modifiers::default());
        assert_ne!(view.update(cx, |o, _| o.lines.clone()), was);
        cx.simulate_mouse_up(on(210.), gpui::MouseButton::Left, gpui::Modifiers::default());
        assert!(view.update(cx, |o, _| o.slip.is_none()));
    }

    // the card offers an ease on every key but the first, which has no move leading to it
    #[gpui::test]
    fn first_keys_offer_no_ease(cx: &mut gpui::TestAppContext) {
        let src = "color('#203040').for(4)\n  .opacity(keys([0, 0], [2, 0.8]))";
        let (view, cx) = crate::tests::window(cx, "first-key", src);
        for (i, offered) in [(1, true), (0, false)] {
            view.update(cx, |o, cx| {
                let z = o.tl.clips[0].z;
                (o.motion, o.sel, o.key) = (true, Some(z), Some((z, "opacity", i)));
                cx.notify();
            });
            cx.run_until_parked();
            assert!(cx.debug_bounds("key-card").is_some());
            assert_eq!(cx.debug_bounds("ease-springOut").is_some(), offered, "{i}");
        }
    }

    // escape takes the text cursor out of the code while a change from disk still waits for an answer
    #[gpui::test]
    fn escape_leaves_the_code_during_a_conflict(cx: &mut gpui::TestAppContext) {
        let (view, cx) = crate::tests::window(cx, "rift-escape", "stack(color('#203040').for(1))");
        view.update_in(cx, |o, window, cx| {
            let line = |s: &str| vec![s.to_string()];
            (o.rifts, o.cursor) = (crate::merge::merge(&line("a"), &line("b"), &line("c")).1, Some((0, 0)));
            assert!(!o.rifts.is_empty());
            let keystroke = Keystroke::parse("escape").unwrap();
            o.key(&KeyDownEvent { keystroke, is_held: false }, window, cx);
            assert_eq!(o.cursor, None);
        });
    }

    // the status line describes a clip the way the script writes it: a title by how long it lasts,
    // a video by the part of its file that plays
    #[gpui::test]
    fn clips_are_described_as_written(cx: &mut gpui::TestAppContext) {
        crate::tests::film(
            &env::temp_dir().join("origami-described-test.mp4"),
            "color=red:s=64x36:r=30:d=4",
            &[],
        );
        let src = "const v = video(\"origami-described-test.mp4\")\nconst title = text(\"hi\").for(2.5)\ncat(v.trim(1, 3), title)";
        let (view, _) = crate::tests::window(cx, "described", src);
        let said = view.update(cx, |o, _| o.tl.clips.iter().map(|c| o.code(c, c.start, c.end)).collect::<Vec<_>>());
        assert_eq!(said, ["v.trim(\"0:01.00\", \"0:03.00\")", "title.for(2.5)"]);
    }

    // starting an export while one is running says so instead of starting a second,
    // and a running export stops promptly when the app quits
    #[gpui::test]
    fn one_export_at_a_time(cx: &mut gpui::TestAppContext) {
        let _one = crate::ship::tests::ONE.lock();
        let dir = crate::tests::scratch("twice");
        fs::write(dir.join("edit.js"), "color('#203040').for(1)").unwrap();
        let tl = origami_lang::eval(&dir.join("edit.js"), false, origami_engine::footprint).unwrap();
        let (view, cx) = crate::tests::shown(cx, false, |app, _| (app.script, app.tl) = (dir.join("edit.js"), Arc::new(tl)));
        let job = Arc::new(Mutex::new(("exporting 40%".to_string(), false)));
        view.update_in(cx, |o, window, cx| {
            o.export = Some(job.clone());
            o.run("export out.mp4", window, cx);
            assert_eq!(o.note, "an export is already running: wait for it to finish");
            assert!(Arc::ptr_eq(o.export.as_ref().unwrap(), &job));
        });
        fs::write(dir.join("v.js"), "video('a.mp4').trim(0, 1)").unwrap();
        crate::tests::film(&dir.join("a.mp4"), "color=white:s=64x36:r=30:d=1", &[]);
        let mut tl = origami_lang::eval(&dir.join("v.js"), false, origami_engine::footprint).unwrap();
        assert!(
            origami_lang::status(Command::new("mkfifo").arg(dir.join("never.mp4")))
                .unwrap()
                .success()
        );
        tl.clips[0].src = dir.join("never.mp4").to_string_lossy().to_string();
        let from = Instant::now();
        let stuck = thread::spawn(move || origami_engine::render(&tl, &dir.join("out.mp4").to_string_lossy(), &Opts::default(), |_| {}));
        thread::sleep(Duration::from_millis(500));
        origami_engine::halt();
        assert!(stuck.join().unwrap().is_err() && from.elapsed() < Duration::from_secs(10));
    }

    // the export command asks before replacing an existing file, offering cancel, keep both or replace,
    // and warns first when the script has an error
    #[gpui::test]
    fn export_command_asks_before_replacing(cx: &mut gpui::TestAppContext) {
        let _one = crate::ship::tests::ONE.lock();
        let dir = crate::tests::scratch("replace");
        fs::write(dir.join("edit.js"), "settings({ size: [64, 36] })\ncolor('#203040').for(1)").unwrap();
        fs::write(dir.join("take.mp4"), "footage").unwrap();
        fs::write(dir.join("export.sh"), "mine").unwrap();
        let tl = origami_lang::eval(&dir.join("edit.js"), false, origami_engine::footprint).unwrap();
        let (view, cx) = crate::tests::shown(cx, false, |app, _| (app.script, app.tl) = (dir.join("edit.js"), Arc::new(tl)));
        let run = |cx: &mut gpui::VisualTestContext, cmd: &str, answer: &'static str| {
            view.update_in(cx, |o, window, cx| {
                o.export = None;
                o.run(cmd, window, cx)
            });
            let said = crate::doubt::tests::asked(&view, cx).map(|p| p.0);
            if said.is_some() {
                crate::doubt::tests::answer(&view, cx, answer);
            }
            let warned = cx.pending_prompt().map(|p| p.0);
            if warned.is_some() {
                cx.simulate_prompt_answer(answer);
            }
            cx.run_until_parked();
            let job = view.update(cx, |o, _| o.export.as_ref().map(|j| j.lock().unwrap().0.clone()));
            (said.or(warned), job)
        };
        let exists = |name: &str| Some(format!("\u{201c}{name}\u{201d} already exists"));
        assert_eq!(run(cx, "export take.mp4", "doubt-Cancel"), (exists("take.mp4"), None));
        let both = format!("exported {}", dir.join("take 2.mp4").display());
        assert_eq!(run(cx, "export take.mp4", "doubt-Keep Both"), (exists("take.mp4"), Some(both)));
        assert_eq!(run(cx, "export --dry-run", "doubt-Cancel"), (exists("export.sh"), None));
        assert_eq!(fs::read_to_string(dir.join("export.sh")).unwrap(), "mine");
        run(cx, "export --dry-run", "doubt-Replace");
        assert!(fs::read_to_string(dir.join("export.sh")).unwrap().starts_with("ffmpeg "));
        assert_eq!(run(cx, "export new.mp4", "Cancel").0, None);
        assert!(dir.join("new.mp4").exists() && fs::read(dir.join("take.mp4")).unwrap() == b"footage");
        view.update(cx, |o, _| o.err = "line 2: boom".into());
        let broken = Some("The script has an error".to_string());
        assert_eq!(run(cx, "export late.mp4", "Cancel"), (broken.clone(), None));
        let late = format!("exported {}", dir.join("late.mp4").display());
        assert_eq!(run(cx, "export late.mp4", "Export"), (broken, Some(late)));
    }

    // a dry-run export into a folder that cannot be written says it failed instead of claiming success
    #[gpui::test]
    fn dry_run_says_when_it_fails(cx: &mut gpui::TestAppContext) {
        use std::os::unix::fs::PermissionsExt;
        let dir = env::temp_dir().join("origami-dry-test");
        let lock = |mode| fs::set_permissions(&dir, fs::Permissions::from_mode(mode));
        let _ = lock(0o755);
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("edit.js"), "settings({ size: [64, 36] })\ncolor('#203040').for(1)").unwrap();
        let tl = origami_lang::eval(&dir.join("edit.js"), false, origami_engine::footprint).unwrap();
        let (view, cx) = crate::tests::shown(cx, false, |app, _| (app.script, app.tl) = (dir.join("edit.js"), Arc::new(tl)));
        lock(0o555).unwrap();
        view.update_in(cx, |o, window, cx| o.run("export --dry-run", window, cx));
        cx.run_until_parked();
        lock(0o755).unwrap();
        assert_eq!(
            view.update(cx, |o, _| (o.note.clone(), dir.join("export.sh").exists())),
            ("could not write export.sh".into(), false)
        );
    }

    // the export command makes only the sound for a name that ends like a sound file, in the dry run too, and says so when there
    // is none
    #[gpui::test]
    fn export_by_a_sound_name(cx: &mut gpui::TestAppContext) {
        let dir = crate::tests::scratch("keys-sound");
        crate::tests::film(&dir.join("s.wav"), "sine=d=1", &[]);
        let write = |sound: &str| {
            let src = format!("settings({{ size: [64, 36] }})\nstack(color('#203040').for(1){sound})");
            fs::write(dir.join("edit.js"), src).unwrap();
        };
        write(", sound('s.wav')");
        let (view, cx) = crate::tests::shown(cx, true, |app, cx| app.open(dir.join("edit.js"), cx));
        crate::tests::settle(&view, cx);
        for (name, kinds) in [("song.wav", "pcm_s16le"), ("song.M4A", "aac"), ("film.mov", "h264 aac")] {
            view.update_in(cx, |o, window, cx| o.run(&format!("export {name}"), window, cx));
            cx.run_until_parked();
            let (note, done) = view.update(cx, |o, _| o.export.take().unwrap().lock().unwrap().clone());
            assert!(done && note.ends_with(name), "{note}");
            let args = ["-v", "error", "-show_entries", "stream=codec_name", "-of", "csv=p=0"];
            let told = origami_lang::output(origami_lang::ffprobe().args(args).arg(dir.join(name))).unwrap();
            let told = String::from_utf8_lossy(&told.stdout)
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ");
            assert_eq!(told, kinds, "{name}");
        }
        view.update_in(cx, |o, window, cx| o.run("export dry.wav --dry-run", window, cx));
        cx.run_until_parked();
        assert!(fs::read_to_string(dir.join("export.sh")).unwrap().contains("pcm_s16le"));
        write("");
        view.update(cx, |o, cx| o.open(dir.join("edit.js"), cx));
        crate::tests::settle(&view, cx);
        for cmd in ["export new.wav", "export new.wav --dry-run"] {
            view.update_in(cx, |o, window, cx| o.run(cmd, window, cx));
            assert!(view.update(cx, |o, _| o.note == SILENT && o.export.is_none()), "{cmd}");
        }
        view.update_in(cx, |o, window, cx| {
            Arc::make_mut(&mut o.tl).clips.clear();
            o.run("export new.wav", window, cx);
            assert_eq!(o.note, "nothing to export yet: add a clip first");
        });
    }

    // after single-key shortcuts are moved in settings, their old keys still type letters into the code
    #[gpui::test]
    fn moved_keys_still_type(cx: &mut gpui::TestAppContext) {
        let (view, cx) = crate::tests::window(cx, "moved", "stack()");
        view.update_in(cx, |o, window, _| {
            for (id, key) in [
                ("play", "p"),
                ("split", "q"),
                ("type", "y"),
                ("full", "g"),
                ("delete", "z"),
                ("back", "["),
            ] {
                o.prefs.assign(id, key);
            }
            o.cursor = Some((0, 6));
            window.focus(&o.focus);
        });
        cx.simulate_keystrokes("s space t f backspace left x");
        assert_eq!(view.update(cx, |o, _| o.lines.clone()), ["stack(s xt)"]);
    }

    // arrow, tab and delete keys pressed while typing a command do not add their names to it
    #[gpui::test]
    fn command_line_ignores_named_keys(cx: &mut gpui::TestAppContext) {
        let (view, cx) = crate::tests::window(cx, "named", "stack(color(\"#203040\").for(4))");
        view.update_in(cx, |o, window, _| window.focus(&o.focus));
        cx.simulate_keystrokes(": 2 left right up down tab delete");
        assert!(view.update(cx, |o, _| o.mode == Mode::Command("2".into())));
        cx.simulate_keystrokes("enter");
        assert_eq!(view.update(cx, |o, _| (o.t, o.note.clone())), (2., String::new()));
    }

    // home and end go to the first and last frame, also in full screen; while the caret is in the code they move the
    // caret instead, and in vim mode they do nothing
    #[gpui::test]
    fn home_and_end_go_to_the_ends(cx: &mut gpui::TestAppContext) {
        let (view, cx) = crate::tests::window(cx, "ends", "stack(color(\"#203040\").for(4))");
        view.update_in(cx, |o, window, _| {
            window.focus(&o.focus);
            o.t = 1.;
        });
        let after = |cx: &mut gpui::VisualTestContext, keys: &str| {
            cx.simulate_keystrokes(keys);
            view.update(cx, |o, _| (o.t * 30.).round())
        };
        assert_eq!((after(cx, "end"), after(cx, "home")), (119., 0.));
        assert_eq!((after(cx, "f end"), after(cx, "home escape")), (119., 0.));
        view.update(cx, |o, _| (o.t, o.cursor) = (1., Some((0, 6))));
        assert_eq!(after(cx, "end"), 30.);
        assert_eq!(view.update(cx, |o, _| o.cursor.unwrap().1), 30);
        assert_eq!(after(cx, "home"), 30.);
        assert_eq!(view.update(cx, |o, _| o.cursor.take().unwrap().1), 0);
        view.update(cx, |o, _| o.mouse = false);
        assert_eq!(after(cx, "end"), 30.);
    }

    // up and down go to the previous and next place where a clip starts or ends, and stay put past the first and the
    // last; with option held and in vim mode they do nothing, and in the code they move the caret
    #[gpui::test]
    fn up_and_down_go_from_cut_to_cut(cx: &mut gpui::TestAppContext) {
        let src = "stack(\n  cat(color(\"#203040\").for(1), color(\"#fff\").for(2)),\n  text(\"a\").at(0.5).for(1),\n)";
        let (view, cx) = crate::tests::window(cx, "cuts", src);
        view.update_in(cx, |o, window, _| window.focus(&o.focus));
        let after = |cx: &mut gpui::VisualTestContext, keys: &str| {
            cx.simulate_keystrokes(keys);
            view.update(cx, |o, _| (o.t * 30.).round())
        };
        assert_eq!(
            ["down", "down", "down", "down", "down"].map(|k| after(cx, k)),
            [15., 30., 45., 89., 89.]
        );
        assert_eq!(
            ["up", "alt-up", "alt-down", "up", "up"].map(|k| after(cx, k)),
            [45., 45., 45., 30., 15.]
        );
        assert_eq!(["up", "up"].map(|k| after(cx, k)), [0., 0.]);
        view.update(cx, |o, _| o.cursor = Some((0, 0)));
        assert_eq!((after(cx, "down"), view.update(cx, |o, _| o.cursor.take())), (0., Some((1, 0))));
        view.update(cx, |o, _| o.mouse = false);
        assert_eq!(after(cx, "down"), 0.);
    }

    // up and down reach every cut also when one falls halfway between two frames
    #[gpui::test]
    fn cuts_between_frames_are_passed(cx: &mut gpui::TestAppContext) {
        let src = "cat(color(\"#203040\").for(0.7), color(\"#fff\").for(0.45), color(\"#000\").for(4))";
        let (view, cx) = crate::tests::window(cx, "half-cuts", src);
        view.update_in(cx, |o, window, _| {
            window.focus(&o.focus);
            o.seek(3.5);
        });
        let frames = ["up", "up", "up", "down", "down", "down"].map(|k| {
            cx.simulate_keystrokes(k);
            view.update(cx, |o, _| (o.t * 30.).round())
        });
        assert_eq!(frames, [35., 21., 0., 21., 35., 154.]);
    }

    // going to a cut that falls between two frames lands on the first frame that shows the clip after it
    #[gpui::test]
    fn cuts_land_on_the_clip_they_start(cx: &mut gpui::TestAppContext) {
        let src = "stack(color(\"#203040\").for(1), color(\"#fff\").at(2.012).for(2))";
        let (view, cx) = crate::tests::window(cx, "cut-lands", src);
        view.update_in(cx, |o, window, _| window.focus(&o.focus));
        for (key, frame) in [("end", 119.), ("up", 61.), ("home", 0.), ("down", 30.), ("down", 61.)] {
            cx.simulate_keystrokes(key);
            let (at, shown) = view.update(cx, |o, _| ((o.t * 30.).round(), o.under().len()));
            assert_eq!((at, shown), (frame, usize::from(frame != 30.)), "{key}");
        }
    }

    // going to the end while playing stops there instead of starting over
    #[gpui::test]
    fn the_end_stops_playback(cx: &mut gpui::TestAppContext) {
        let (view, cx) = crate::tests::window(cx, "end-stops", "stack(color(\"#203040\").for(4))");
        view.update_in(cx, |o, window, _| window.focus(&o.focus));
        for key in ["end", "down"] {
            view.update(cx, |o, _| {
                o.t = 1.;
                o.play();
            });
            cx.simulate_keystrokes(key);
            assert_eq!(
                view.update(cx, |o, _| ((o.t * 30.).round(), o.player.is_some())),
                (119., false),
                "{key}"
            );
        }
    }

    // holding l down plays at normal speed: only a new press makes it faster
    #[gpui::test]
    fn holding_l_keeps_the_speed(cx: &mut gpui::TestAppContext) {
        let (view, cx) = crate::tests::window(cx, "held-l", "stack(color(\"#203040\").for(4))");
        for (is_held, rate) in [(false, 1.), (true, 1.), (false, 2.)] {
            view.update_in(cx, |o, window, cx| {
                let keystroke = Keystroke::parse("l").unwrap();
                o.key(&KeyDownEvent { keystroke, is_held }, window, cx);
                assert_eq!((o.player.is_some(), o.rate), (true, rate));
            });
        }
    }

    // l plays and, pressed again, goes up to double speed and no further; k stops and puts double speed back to normal;
    // j jumps back a second and keeps playing if it was. typed into the code, a command or the search they are letters,
    // and in vim mode they keep their vim meaning
    #[gpui::test]
    fn j_k_l_drive_playback(cx: &mut gpui::TestAppContext) {
        let (view, cx) = crate::tests::window(cx, "shuttle", "stack(color(\"#203040\").for(4))");
        view.update_in(cx, |o, window, _| {
            window.focus(&o.focus);
            o.t = 3.;
        });
        let after = |cx: &mut gpui::VisualTestContext, keys: &str| {
            cx.simulate_keystrokes(keys);
            view.update(cx, |o, _| (o.player.is_some(), o.rate, o.t))
        };
        assert_eq!(after(cx, "k"), (false, 1., 3.));
        assert_eq!(
            ["l", "l", "l"].map(|k| after(cx, k)),
            [(true, 1., 3.), (true, 2., 3.), (true, 2., 3.)]
        );
        assert_eq!(
            ["j", "k", "k", "j"].map(|k| after(cx, k)),
            [(true, 2., 2.), (false, 1., 2.), (false, 1., 2.), (false, 1., 1.)]
        );
        view.update(cx, |o, _| o.rate = 0.5);
        assert_eq!(["l", "k", "l", "l"].map(|k| after(cx, k).1), [0.5, 0.5, 0.5, 1.]);
        assert_eq!(after(cx, "k"), (false, 1., 1.));
        view.update(cx, |o, _| o.mouse = false);
        assert_eq!(after(cx, "j k l"), (false, 1., 31. / 30.));
        view.update(cx, |o, _| (o.mouse, o.t) = (true, 1.));
        view.update(cx, |o, _| o.cursor = Some((0, 0)));
        assert_eq!(after(cx, "j k l"), (false, 1., 1.));
        assert!(view.update(cx, |o, _| o.cursor.take().is_some() && o.lines[0].starts_with("jklstack")));
        assert_eq!(after(cx, ": j k l"), (false, 1., 1.));
        assert!(view.update(cx, |o, _| o.mode == Mode::Command("jkl".into())));
        cx.simulate_keystrokes("escape cmd-f");
        assert_eq!(after(cx, "j k l"), (false, 1., 1.));
        assert_eq!(view.update(cx, |o, _| o.finding.take()), Some("jkl".into()));
    }

    // backspace takes letters off a typed command and, once none are left, leaves the command line; in the settings
    // search it works the same, and letters pressed with cmd held stay out of it
    #[gpui::test]
    fn typing_goes_in_and_comes_out(cx: &mut gpui::TestAppContext) {
        let (view, cx) = crate::tests::window(cx, "typing", "stack(color(\"#203040\").for(4))");
        view.update_in(cx, |o, window, _| window.focus(&o.focus));
        let typed = |cx: &mut gpui::VisualTestContext, keys: &str| {
            cx.simulate_keystrokes(keys);
            view.update(cx, |o, _| o.mode.clone())
        };
        assert!(typed(cx, ": a space b backspace") == Mode::Command("a ".into()));
        assert!(typed(cx, "backspace backspace") == Mode::Command(String::new()));
        assert!(typed(cx, "backspace") == Mode::Normal);
        view.update(cx, |o, cx| o.tuning(cx));
        cx.simulate_keystrokes("t a b space w x backspace cmd-j");
        assert_eq!(view.update(cx, |o, _| o.desk.as_ref().unwrap().query.clone()), "tab w");
    }

    // the clock at the end of a video that is not a whole number of frames long shows the last frame, one after the frame before
    #[gpui::test]
    fn the_clock_reaches_the_end(cx: &mut gpui::TestAppContext) {
        let (view, cx) = crate::tests::window(cx, "clock-end", "stack(color(\"#203040\").for(9.025))");
        cx.run_until_parked();
        view.update(cx, |o, _| {
            o.t = o.end();
            let end = o.timecode();
            o.step(-1.);
            assert_eq!([end, o.timecode()], ["00:00:09:00", "00:00:08:29"]);
        });
    }

    // clicking the timecode copies a time that lands on the frame shown, even at high frame rates
    #[gpui::test]
    fn copies_the_frame_shown(cx: &mut gpui::TestAppContext) {
        let src = "settings({ fps: 120 })\nstack(color(\"#203040\").for(4))";
        let (view, cx) = crate::tests::window(cx, "timecode", src);
        cx.run_until_parked();
        for (frame, want) in [(1., "0.008"), (2., "0.016"), (121., "1.008")] {
            let at = view.update_in(cx, |o, window, cx| {
                o.t = frame / 120.;
                cx.notify();
                let (w, h) = (f32::from(window.viewport_size().width), f32::from(window.viewport_size().height));
                point(px(w - o.side - 12. - 16. - 21. * 7.8 + 60.), px(h - 28. - o.dock - 17.))
            });
            cx.run_until_parked();
            cx.simulate_mouse_move(at, None, Modifiers::default());
            cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
            cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
            let copied = cx.read_from_clipboard().and_then(|i| i.text()).unwrap();
            assert_eq!(copied, want);
            assert_eq!((copied.parse::<f64>().unwrap() * 120.).ceil(), frame);
        }
    }
}
