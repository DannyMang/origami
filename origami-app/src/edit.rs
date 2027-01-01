use crate::{
    Origami,
    feel::{calm, out},
    later::Act,
    menu::place,
    pen::onset,
    voice::placed,
};
use gpui::{App, Context, Pixels, Point, Window};
use origami_lang::Clip;
use std::{mem, time::Instant};

fn reach(wide: f32, room: f32) -> f32 {
    (wide - room + 40.).max(0.)
}

pub fn links(chain: &str) -> Vec<String> {
    let (mut out, mut depth, mut quote) = (vec![String::new()], 0, None);
    for c in chain.chars() {
        match (quote, c) {
            (Some(q), _) if c == q => quote = None,
            (Some(_), _) => {}
            (_, '"' | '\'' | '`') => quote = Some(c),
            (_, '(' | '[' | '{') => depth += 1,
            (_, ')' | ']' | '}') => depth -= 1,
            (_, '.') if depth == 0 && !out[0].is_empty() => out.push(String::new()),
            _ => {}
        }
        out.last_mut().unwrap().push(c);
    }
    out
}

pub fn pasted(cx: &App) -> String {
    cx.read_from_clipboard().and_then(|i| i.text()).unwrap_or_default()
}

pub fn same<T: PartialEq>(old: &[T], new: &[T]) -> (usize, usize) {
    let head = old.iter().zip(new).take_while(|(a, b)| a == b).count();
    let tail = old[head..]
        .iter()
        .rev()
        .zip(new[head..].iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    (head, tail)
}

#[derive(Default)]
pub struct History(Vec<(usize, usize, Vec<String>)>);

impl History {
    pub fn push(&mut self, lines: Vec<String>) {
        if let Some((head, tail, old)) = self.0.last_mut() {
            (*head, *tail) = same(old, &lines);
            *old = old.drain(*head..old.len() - *tail).collect();
        }
        self.0.push((0, 0, lines));
    }

    pub fn pop(&mut self) -> Option<Vec<String>> {
        let (.., top) = self.0.pop()?;
        if let Some((head, tail, mid)) = self.0.last_mut() {
            *mid = [&top[..*head], mid, &top[top.len() - *tail..]].concat();
            (*head, *tail) = (0, 0);
        }
        Some(top)
    }

    pub fn last(&self) -> Option<&Vec<String>> {
        self.0.last().map(|e| &e.2)
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn clear(&mut self) {
        self.0.clear()
    }
}

impl Origami {
    pub fn glyph(&self) -> f32 {
        self.prefs.font * 0.606
    }

    pub fn gutter(&self) -> f32 {
        12. + if self.prefs.numbers { 5. } else { 1.5 } * self.glyph()
    }

    pub fn inset(&self) -> f32 {
        self.gutter() - self.left
    }

    pub fn sway(&mut self, by: f32) {
        let wide = self.lines.iter().map(|l| l.chars().count()).max().unwrap_or(0) as f32 * self.glyph();
        self.left = (self.left - by).clamp(0., reach(wide, self.side - self.gutter()));
    }

    pub fn row(&self) -> f32 {
        (self.prefs.font * 1.7).round()
    }

    pub fn scale(&mut self, by: f32) {
        self.prefs.font = (self.prefs.font + by).clamp(9., 28.);
        self.prefs.save();
    }

    pub fn text(&self) -> String {
        self.mine().flat_map(|l| [l.as_str(), "\n"]).collect()
    }

    pub fn sure(&self) -> usize {
        match self.dirty && self.lines.len() != self.agreed.len() {
            true => same(&self.agreed, &self.lines).0,
            false => usize::MAX,
        }
    }

    pub fn store(&mut self) {
        let unseen = |text: String| {
            let disk: Vec<&str> = text.lines().collect();
            disk != self.agreed && disk != self.lines
        };
        let late = self.mtime.is_some() && origami_lang::load(&self.script).is_ok_and(unseen);
        self.dirty = self.clash || self.sealed || late;
        if !self.dirty {
            let text = self.text();
            if let Err(e) = origami_lang::save(&self.script, &text) {
                self.dirty = true;
                crate::journal::log(&format!("save failed: {e}"));
                self.note = format!("could not save {}: {e}", place(&self.script).0);
            } else {
                self.agreed.clone_from(&self.lines);
                if self.note.starts_with("could not save") {
                    self.note.clear();
                }
            }
            self.shelve(text);
        }
    }

    pub fn locked(&mut self) -> bool {
        let locked = !self.rifts.is_empty();
        if locked {
            self.note = "the file changed on disk: accept one side of each conflict, above the code".into();
        }
        locked
    }

    pub fn log(&mut self, old: Vec<String>) {
        self.past.push(old);
        self.future.clear();
        self.tracks.fork(self.past.len());
    }

    fn mutate(&mut self, f: impl FnOnce(&mut Self)) -> bool {
        if self.locked() {
            return false;
        }
        if self.slip.is_some() {
            self.drop_drag();
        }
        let old = self.lines.clone();
        self.stale = None;
        f(self);
        let changed = self.lines != old;
        if changed {
            self.log(old);
            self.tracks.own = Some(self.rev);
        }
        changed
    }

    pub fn change(&mut self, f: impl FnOnce(&mut Self)) {
        if self.mutate(f) {
            self.ours = Some(self.ours != Some(false));
            self.store();
        }
    }

    pub fn graft(&mut self, f: impl FnOnce(&mut Self)) -> bool {
        let old = self.lines.clone();
        self.change(|this| {
            f(this);
            if !origami_lang::reads(&this.lines.join("\n")) && origami_lang::reads(&old.join("\n")) {
                this.lines.clone_from(&old);
            }
        });
        let grown = self.lines != old;
        if !grown && self.rifts.is_empty() {
            self.note = "nothing was added: there is no safe place for it in this script, add it in the code".into();
        }
        grown
    }

    pub fn draft(&mut self, f: impl FnOnce(&mut Self)) {
        if self.mutate(f) {
            (self.dirty, self.ours, self.strange) = (true, Some(false), true);
        }
    }

    fn apply(&mut self) {
        self.ours = Some(self.loose.iter().any(|l| l.1 == self.lines));
        self.note.clear();
        self.hem();
        if !self.dirty {
            self.store();
        }
    }

    pub fn hem(&mut self) {
        let fix = |(r, c): (usize, usize)| {
            let r = r.min(self.lines.len().saturating_sub(1));
            (r, c.min(self.lines.get(r).map_or(0, |l| l.chars().count())))
        };
        (self.cursor, self.anchor) = (self.cursor.map(fix), self.anchor.map(fix));
        self.sway(0.);
    }

    pub fn undo(&mut self) {
        if self.queued() || self.stale.is_some() && self.future.last().is_some() && self.waits() {
            return self.park(Act::Undo);
        }
        match self.falling.pop() {
            Some(_) => self.note = "the dropped files were not added".into(),
            None => self.unwind(),
        }
    }

    fn cross(&mut self, back: bool, late: bool, first: bool) {
        match self.stale.filter(|z| self.sel == Some(*z)) {
            Some(_) if back && first => return,
            Some(_) if late => (self.sel, self.unpicked) = (None, true),
            _ => {}
        }
        (self.stale, self.strange) = (None, true);
        (self.tracks.own, self.tracks.back) = (None, Some(self.past.len()));
        let was = if back { self.future.last() } else { self.past.last() };
        let over = |(cut, _): &&([(Vec<String>, Clip); 2], bool)| Some(&cut[back as usize].0) == was && cut[!back as usize].0 == self.lines;
        let ours = |(cut, _): &&([(Vec<String>, Clip); 2], bool)| {
            let was = &cut[(back != late) as usize].1;
            self.opened().is_some_and(|c| self.like(was) == c.z && self.akin(c, was))
        };
        if let Some((cut, freed)) = self.cuts.iter().rev().find(over).filter(ours) {
            self.lent = if *freed { back } else { self.lent };
            self.follow = Some((self.sel, cut[!back as usize].1.clone()));
        }
    }

    pub fn unwind(&mut self) {
        let (late, first) = (self.behind(), self.future.last().is_none());
        if self.rifts.is_empty()
            && let Some(lines) = self.past.pop()
        {
            if self.ours == Some(true) {
                self.owe(self.lines.clone());
            }
            self.future.push(mem::replace(&mut self.lines, lines));
            self.cross(true, late, first);
            self.apply();
        }
    }

    pub fn redo(&mut self) {
        self.later.retain(Act::firm);
        let late = self.behind();
        if self.rifts.is_empty()
            && let Some(lines) = self.future.pop()
        {
            self.past.push(mem::replace(&mut self.lines, lines));
            self.cross(false, late, false);
            self.apply();
        }
    }

    pub fn reveal(&mut self, row: usize) {
        let row = row.min(self.lines.len().saturating_sub(1));
        self.unfold(row);
        let (hidden, mut top) = (self.hidden(), (self.top as usize).min(row));
        while (top..row).filter(|r| !hidden[*r]).count() > self.fit.saturating_sub(1).min(23) {
            top += 1;
        }
        self.top = top as f32;
    }

    pub fn flash(&mut self, row: usize, rows: usize) {
        self.glow = Some((Instant::now(), row, rows));
    }

    pub fn lit(&self) -> Option<(f32, usize, usize)> {
        let (since, row, rows) = self.glow?;
        let secs = since.elapsed().as_secs_f32();
        let left = match calm() {
            true => (secs < 2.) as u8 as f32,
            false => 1. - out(((secs - 1.8) / 0.2).clamp(0., 1.)),
        };
        (left > 0.).then_some((left, row, rows))
    }

    fn added(&mut self, word: &str) -> Option<(usize, usize)> {
        let code = format!("{word}(\"{word}\").at({:.2}).for({})", onset(self.t), self.prefs.text);
        let mut row = 0;
        self.graft(|this| row = placed(&mut this.lines, &code, &["stack(", "cat("]))
            .then(|| (row, self.lines[row].rfind(&code).unwrap_or(0)))
    }

    pub fn caption(&mut self, cx: &mut Context<Self>) {
        if let Some(at) = self.added("caption") {
            self.compose(at, "caption", cx);
            if let Some(w) = &mut self.words {
                w.stays = true;
            }
        }
    }

    pub fn write(&mut self, word: &str) {
        if let Some((row, from)) = self.added(word) {
            let col = self.lines[row][..from].chars().count() + word.len() + 2;
            (self.anchor, self.cursor) = (Some((row, col)), Some((row, col + word.len())));
            self.reveal(row);
            self.flash(row, 1);
        }
    }

    pub fn head(&self) -> f32 {
        76. + if self.finding.is_some() { 30. } else { 0. }
            + if self.clash { 30. } else { 0. }
            + if self.rifts.is_empty() { 0. } else { 30. }
            + self.ledge()
    }

    pub fn line_y(&self, row: usize) -> Option<f32> {
        let (scans, top) = (self.scans(), self.top as usize);
        let shown = row >= top && scans.1.get(row) == Some(&false);
        shown.then(|| self.head() + (top..row).filter(|i| !scans.1[*i]).count() as f32 * self.row())
    }

    pub fn line_at(&self, at: Point<Pixels>) -> Option<usize> {
        let (hidden, n) = (self.hidden(), ((f32::from(at.y) - self.head()) / self.row()).max(0.) as usize);
        (self.top as usize..self.lines.len()).filter(|r| !hidden[*r]).nth(n)
    }

    pub fn spot(&self, at: Point<Pixels>, window: &Window) -> (usize, usize) {
        let x = f32::from(at.x) - f32::from(window.viewport_size().width) + self.side - self.inset();
        let long = |row: usize| self.lines.get(row).map_or(0, |l| l.chars().count());
        let Some(row) = self.line_at(at) else {
            let last = self.lines.len().saturating_sub(1);
            return (last, long(last));
        };
        let len = long(row);
        (row, ((x / self.glyph()).round().max(0.) as usize).min(len))
    }

    pub fn over(&self, at: Point<Pixels>, window: &Window) -> Option<(usize, usize)> {
        let x = f32::from(at.x) - f32::from(window.viewport_size().width) + self.side - self.inset();
        let (hidden, n) = (self.hidden(), (f32::from(at.y) - self.head()) / self.row());
        let mut seen = (self.top as usize..self.lines.len()).filter(|r| !hidden[*r]);
        let (row, col) = (seen.nth(n as usize).filter(|_| n >= 0.)?, (x / self.glyph()).round());
        (0. <= col && col <= self.lines[row].chars().count() as f32).then_some((row, col as usize))
    }

    pub fn place(&mut self, at: Point<Pixels>, window: &Window) {
        self.cursor = Some(self.spot(at, window));
    }

    pub fn creep(&mut self, window: &Window) -> bool {
        if self.picking.is_none() || self.chosen().is_none() {
            return false;
        }
        let (at, size) = (window.mouse_position(), window.viewport_size());
        let (x, y) = (f32::from(at.x) - f32::from(size.width) + self.side, f32::from(at.y));
        let past = |v: f32, low: f32, high: f32| ((v - high).max(0.) - (low - v).max(0.)).clamp(-60., 60.) * 0.35;
        let (across, down) = (
            past(x, self.gutter(), self.side - 24.),
            past(y, self.head(), f32::from(size.height) - 28.),
        );
        let end = self.lines[self.spot(at, window).0].chars().count() as f32 * self.glyph();
        let before = (self.left, self.top);
        if across < 0. || end > self.left + self.side - self.gutter() - 24. {
            self.sway(-across);
        }
        if down != 0. {
            self.roll(-down / self.row());
        }
        let moved = before != (self.left, self.top);
        if moved {
            self.place(at, window);
        }
        moved
    }

    pub fn widen(&mut self, clicks: usize) {
        let Some((r, c)) = self.cursor.filter(|_| clicks > 1) else {
            return;
        };
        let line: Vec<char> = self.lines[r].chars().collect();
        let word = |c: &&char| c.is_alphanumeric() || **c == '_';
        let (a, b) = match clicks {
            2 => (
                c - line[..c].iter().rev().take_while(word).count(),
                c + line[c..].iter().take_while(word).count(),
            ),
            _ => (0, line.len()),
        };
        (self.anchor, self.cursor) = (Some((r, a)), Some((r, b)));
    }

    fn byte(&self, (r, c): (usize, usize)) -> usize {
        self.lines[r].char_indices().nth(c).map_or(self.lines[r].len(), |x| x.0)
    }

    pub fn chosen(&self) -> Option<((usize, usize), (usize, usize))> {
        let last = self.lines.len().checked_sub(1)?;
        let fix = |(r, c): (usize, usize)| (r.min(last), c.min(self.lines[r.min(last)].chars().count()));
        let (a, b) = (fix(self.anchor?), fix(self.cursor?));
        (a != b).then(|| (a.min(b), a.max(b)))
    }

    pub fn picked(&self) -> String {
        let Some((a, b)) = self.chosen() else { return String::new() };
        let all = self.lines[a.0..=b.0].join("\n");
        all[self.byte(a)..all.len() - self.lines[b.0].len() + self.byte(b)].into()
    }

    pub fn cut(&mut self) {
        let Some((a, b)) = self.chosen() else { return };
        let (i, j) = (self.byte(a), self.byte(b));
        let tail = self.lines[b.0][j..].to_string();
        self.lines[a.0].truncate(i);
        self.lines[a.0].push_str(&tail);
        self.lines.drain(a.0 + 1..=b.0);
        (self.cursor, self.anchor) = (Some(a), None);
        self.chase();
    }

    fn chase(&mut self) {
        let Some((_, c)) = self.cursor else { return };
        let x = c as f32 * self.glyph();
        let far = (x - self.side + self.gutter() + 40.).max(0.);
        self.left = match x < self.left && far == 0. {
            true => 0.,
            false => self.left.clamp(far, x),
        };
    }

    pub fn all(&mut self) {
        let last = self.lines.len().saturating_sub(1);
        self.anchor = Some((0, 0));
        self.cursor = Some((last, self.lines.get(last).map_or(0, |l| l.chars().count())));
    }

    pub fn edit(&mut self, k: &str, shift: bool) {
        if self.lines.is_empty() {
            self.lines.push(String::new());
        }
        if matches!(k, "left" | "right" | "up" | "down" | "home" | "end" | "top" | "bottom") {
            self.anchor = self.anchor.or(self.cursor).filter(|_| shift);
        } else if k != "escape" && self.chosen().is_some() {
            self.cut();
            if matches!(k, "backspace" | "delete") {
                return;
            }
        } else {
            self.anchor = None;
        }
        let Some((r, c)) = self.cursor else { return };
        let len = |this: &Self, r: usize| this.lines[r].chars().count();
        let r = r.min(self.lines.len() - 1);
        let c = c.min(len(self, r));
        let i = self.byte((r, c));
        let (r, c) = match k {
            "escape" => return (self.cursor, self.anchor, self.left) = (None, None, 0.),
            "left" => (r, c.saturating_sub(1)),
            "right" => (r, c + 1),
            "up" => (r.saturating_sub(1), c),
            "down" => (r + 1, c),
            "home" => (r, 0),
            "end" => (r, usize::MAX),
            "top" => (0, 0),
            "bottom" => (self.lines.len(), usize::MAX),
            "enter" | "\n" => {
                let mut rest = self.lines[r].split_off(i);
                if k == "enter" && self.lines[r].ends_with('.') && rest.starts_with(char::is_alphabetic) {
                    self.lines[r].pop();
                    rest.insert(0, '.');
                }
                let head = &self.lines[r];
                let tab = self.prefs.tab;
                let deep = head.trim_end().ends_with(['(', '[', '{']) as usize * tab;
                let chain = k == "enter" && rest.starts_with('.') && !head.trim().is_empty();
                let deep = if chain {
                    !head.trim_start().starts_with('.') as usize * tab
                } else {
                    deep
                };
                let pad = (head.len() - head.trim_start().len() + deep) * (k == "enter") as usize;
                let links = if chain { links(&rest) } else { vec![rest] };
                for (n, link) in links.into_iter().enumerate() {
                    self.lines.insert(r + 1 + n, " ".repeat(pad) + &link);
                }
                (r + 1, pad)
            }
            "backspace" if c > 0 => {
                let p = self.lines[r][..i].char_indices().last().map_or(0, |x| x.0);
                self.lines[r].replace_range(p..i, "");
                (r, c - 1)
            }
            "backspace" if r > 0 => {
                let (rest, n) = (self.lines.remove(r), len(self, r - 1));
                self.lines[r - 1].push_str(&rest);
                (r - 1, n)
            }
            k => {
                let tab = " ".repeat(self.prefs.tab);
                let s = match k {
                    "space" => " ",
                    "tab" => &tab,
                    k if k.chars().count() == 1 => k,
                    _ => "",
                };
                self.lines[r].insert_str(i, s);
                (r, c + s.chars().count())
            }
        };
        let r = r.min(self.lines.len() - 1);
        self.cursor = Some((r, c.min(len(self, r))));
        self.reveal(r);
        self.chase();
    }

    pub fn paste(&mut self, cx: &mut Context<Self>) {
        let text = pasted(cx);
        self.draft(|this| {
            for c in text.chars().filter(|c| *c != '\r') {
                this.edit(&c.to_string(), false);
            }
        });
    }

    pub fn delete(&mut self, cx: &mut Context<Self>) {
        if self.cull() {
            return;
        }
        if let Some(gap) = self.gap() {
            return self.close_gap(gap, cx);
        }
        if let Some(all) = self.usages("remove") {
            self.remove(all.into_iter().map(|(c, spot, _)| (c, spot)).collect(), cx);
        }
    }
}

#[cfg(test)]
mod tests {
    // a long run of random edits, undos and redos brings back every earlier version of the script exactly
    #[test]
    fn history_keeps_every_step() {
        let (mut seed, mut lines) = (7u64, vec![String::new(); 3]);
        let mut roll = |n: usize| {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as usize % n.max(1)
        };
        let (mut past, mut future) = (super::History::default(), super::History::default());
        let (mut was, mut ahead): (Vec<Vec<String>>, Vec<Vec<String>>) = (vec![], vec![]);
        for _ in 0..20000 {
            match roll(10) {
                0..2 => {
                    if let Some(old) = past.pop() {
                        assert_eq!(Some(&old), was.pop().as_ref());
                        ahead.push(std::mem::replace(&mut lines, old));
                        future.push(ahead.last().unwrap().clone());
                    }
                }
                2 => {
                    if let Some(new) = future.pop() {
                        assert_eq!(Some(&new), ahead.pop().as_ref());
                        was.push(std::mem::replace(&mut lines, new));
                        past.push(was.last().unwrap().clone());
                    }
                }
                k => {
                    let old = lines.clone();
                    let at = roll(lines.len() + 1);
                    match k {
                        3 => lines.insert(at, format!("{}", roll(3))),
                        4 if at < lines.len() => drop(lines.remove(at)),
                        5 => lines.splice(at.., (0..roll(4)).map(|i| i.to_string())).for_each(drop),
                        6 => lines = lines.iter().rev().cloned().collect(),
                        _ if at < lines.len() => lines[at].push(['a', 'b'][roll(2)]),
                        _ => {}
                    }
                    match roll(5) {
                        0 => assert_eq!(past.pop().as_ref(), was.pop().as_ref()),
                        1 => continue,
                        _ => {}
                    }
                    was.push(old.clone());
                    past.push(old);
                    future.clear();
                    ahead.clear();
                }
            }
            assert_eq!((past.len(), future.len(), past.last()), (was.len(), ahead.len(), was.last()));
        }
        while let Some(old) = past.pop() {
            assert_eq!(Some(old), was.pop());
        }
        while let Some(new) = future.pop() {
            assert_eq!(Some(new), ahead.pop());
        }
    }

    // a chain of effects on one clip is split into its separate steps
    #[test]
    fn links() {
        let got = super::links(".trim(0, 39.673).inputLut(\"a.cube\").exposure(0.3),");
        assert_eq!(got, [".trim(0, 39.673)", ".inputLut(\"a.cube\")", ".exposure(0.3),"]);
    }

    use crate::tests::settle;
    use gpui::{TestAppContext, VisualTestContext};
    use std::{fs, os::unix::fs::PermissionsExt};

    // replacing a media file under the same name reloads the timeline and its thumbnails,
    // and unsaved code on screen stays as it is
    #[gpui::test]
    fn replaced_media_reloads(cx: &mut TestAppContext) {
        let dir = std::env::temp_dir().join("origami-replaced-test");
        fs::create_dir_all(&dir).unwrap();
        let (path, clip) = (dir.join("edit.js"), dir.join("v.mp4"));
        let make = |secs: u32| {
            let src = format!("color=red:s=64x36:r=30:d={secs}");
            crate::tests::film(&clip, &src, &[]);
        };
        make(2);
        fs::write(&path, "stack(video(\"v.mp4\"))\n").unwrap();
        let (view, cx) = crate::tests::shown(cx, false, |app, cx| app.open(path.clone(), cx));
        settle(&view, cx);
        let thumb = format!("{}@0.0", view.update(cx, |o, _| o.tl.clips[0].src.clone()));
        let state = |cx: &mut VisualTestContext| {
            view.update(cx, |o, _| {
                (
                    o.tl.duration,
                    matches!(o.assets.get(&thumb), Some(Some(crate::Asset::Wave(_)))),
                    o.rev,
                    o.clash,
                )
            })
        };
        view.update(cx, |o, _| o.assets.insert(thumb.clone(), Some(crate::Asset::Wave(vec![]))));
        let (_, _, rev, _) = state(cx);
        make(3);
        settle(&view, cx);
        assert_eq!(state(cx), (3., false, rev + 2, false));
        view.update(cx, |o, _| (o.lines, o.dirty) = (vec!["stack(".into()], true));
        make(4);
        settle(&view, cx);
        assert_eq!(state(cx), (3., false, rev + 3, false));
        assert_eq!(view.update(cx, |o, _| o.lines.clone()), ["stack("]);
    }

    // a script that never finishes or has a mistake marks the right line, deleting the script file keeps the code,
    // and saving keeps the file's permissions and never writes through a link
    #[gpui::test]
    fn loads_and_marks(cx: &mut TestAppContext) {
        let dir = std::env::temp_dir().join("origami-loads-test");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("edit.js");
        fs::write(&path, "stack()\n").unwrap();
        let (view, cx) = crate::tests::shown(cx, true, |app, cx| app.open(path.clone(), cx));
        settle(&view, cx);
        fs::write(&path, "while (true) {}").unwrap();
        settle(&view, cx);
        assert!(view.update(cx, |o, _| o.err.starts_with("line 1: a loop ran more than 100 million times")));
        let a = "const a = text(\"a\").for(1)\n";
        for (src, want) in [
            (
                "const b = text(\"b\").for(1)\nstack(a, b,\n  text(\"c\").for(1).opacity(t => NaN))",
                4,
            ),
            ("stack(a,\n  text(\"c\").for(NaN))", 3),
            ("stack(a,\n  text(\"c\", { size: \"big\" }).for(1))", 3),
            ("stack(a,\n  5)", 2),
            ("\n42", 3),
            ("stack(a,\n  text(\"c\".for(1))", 2),
            ("const b = text(\"b).for(1)\nstack(a, b)", 2),
            ("stack(a, color().for(1))", 2),
            ("stack(a,\n  text(\"c\").for(1).scale(t => { throw new Error(\"x\") }))", 3),
            ("stack(a.fade(\"a\"))", 2),
            ("\nstack(a, bb)", 3),
        ] {
            fs::write(&path, format!("{a}{src}")).unwrap();
            settle(&view, cx);
            assert_eq!(view.update(cx, |o, _| (o.bad, o.err.is_empty())), (want, false), "{src}");
        }
        fs::write(&path, "").unwrap();
        settle(&view, cx);
        view.update(cx, |o, _| (o.cursor, o.past) = (Some((0, 0)), Default::default()));
        cx.simulate_keystrokes("t cmd-s");
        settle(&view, cx);
        assert_eq!(fs::read_to_string(&path).unwrap(), "t\n");
        cx.simulate_keystrokes("cmd-z");
        settle(&view, cx);
        assert_eq!(fs::read_to_string(&path).unwrap(), "");
        assert_eq!(view.update(cx, |o, _| (o.lines.len(), o.past.len())), (0, 0));
        cx.simulate_keystrokes("cmd-shift-z");
        settle(&view, cx);
        let one = vec!["t".to_string()];
        fs::remove_file(&path).unwrap();
        settle(&view, cx);
        assert_eq!(
            view.update(cx, |o, _| (o.lines.clone(), o.clash, o.dirty)),
            (one.clone(), true, true)
        );
        view.update_in(cx, |o, window, cx| {
            o.run("e other.js", window, cx);
            assert_eq!(
                (o.script.clone(), o.note.as_str()),
                (path.clone(), "no script named other.js here, nothing opened")
            );
        });
        fs::write(dir.join("keep.js"), "k\n").unwrap();
        std::os::unix::fs::symlink(dir.join("keep.js"), &path).unwrap();
        let store = |cx: &mut VisualTestContext| {
            view.update(cx, |o, _| {
                o.clash = false;
                o.store();
            })
        };
        store(cx);
        fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).unwrap();
        store(cx);
        let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        let kept = (fs::read_to_string(dir.join("keep.js")).unwrap(), fs::read_to_string(&path).unwrap());
        assert_eq!((kept, path.is_symlink(), mode), (("k\n".into(), "t\n".into()), false, 0o640));
    }

    // redo does nothing after another program changed the script, instead of overwriting that change
    #[gpui::test]
    fn redo_keeps_a_change_from_disk(cx: &mut TestAppContext) {
        let path = crate::tests::scratch("redo-disk").join("edit.js");
        fs::write(&path, "text(\"a\").for(1)\n").unwrap();
        let (view, cx) = crate::tests::shown(cx, false, |app, cx| app.open(path.clone(), cx));
        settle(&view, cx);
        view.update(cx, |o, _| o.change(|o| o.lines[0] = "text(\"b\").for(1)".into()));
        settle(&view, cx);
        view.update(cx, |o, _| {
            o.note = "pasted text(\"b\")".into();
            o.undo();
            assert_eq!(o.note, "");
        });
        settle(&view, cx);
        fs::write(&path, "text(\"c\").for(1)\n").unwrap();
        settle(&view, cx);
        view.update(cx, |o, _| o.redo());
        settle(&view, cx);
        assert_eq!(fs::read_to_string(&path).unwrap(), "text(\"c\").for(1)\n");
    }

    // an error of a hundred thousand characters shows only its first thousand
    #[gpui::test]
    fn long_errors_are_cut(cx: &mut TestAppContext) {
        let path = crate::tests::scratch("long-error").join("edit.js");
        fs::write(&path, "throw new Error('x'.repeat(1e5))\n").unwrap();
        let (view, cx) = crate::tests::shown(cx, false, |app, cx| app.open(path.clone(), cx));
        settle(&view, cx);
        assert_eq!(view.update(cx, |o, _| o.err.clone()), format!("line 1: {}", "x".repeat(992)));
    }

    // the text cursor moves to the last line when a reload or undo leaves the code shorter than where it stood
    #[gpui::test]
    fn caret_stays_in_shorter_code(cx: &mut TestAppContext) {
        let path = crate::tests::scratch("caret-short").join("edit.js");
        fs::write(&path, "stack(\n  text(\"a\").for(1),\n  text(\"b\"),\n)\n").unwrap();
        let (view, cx) = crate::tests::shown(cx, false, |app, cx| app.open(path.clone(), cx));
        settle(&view, cx);
        view.update(cx, |o, _| (o.anchor, o.cursor) = (Some((2, 3)), Some((3, 1))));
        fs::write(&path, "text(\"c\")\n").unwrap();
        settle(&view, cx);
        assert_eq!(view.update(cx, |o, _| (o.anchor, o.cursor)), (Some((0, 3)), Some((0, 1))));
        view.update(cx, |o, _| {
            o.change(|o| o.lines.extend(["// d".into(), "// e".into()]));
            (o.anchor, o.cursor) = (Some((1, 4)), Some((2, 4)));
            o.undo();
        });
        assert_eq!(view.update(cx, |o, _| (o.anchor, o.cursor)), (Some((0, 4)), Some((0, 4))));
    }

    // a save into a folder that cannot be written keeps the code on screen as unsaved and says why,
    // and the file is left as it was
    #[gpui::test]
    fn failed_save_keeps_changes(cx: &mut TestAppContext) {
        let dir = std::env::temp_dir().join("origami-unsaved-test");
        let open = |mode| fs::set_permissions(&dir, fs::Permissions::from_mode(mode));
        let _ = open(0o755);
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("edit.js");
        fs::write(&path, "stack()\n").unwrap();
        let (view, cx) = crate::tests::shown(cx, false, |app, cx| app.open(path.clone(), cx));
        settle(&view, cx);
        open(0o555).unwrap();
        view.update(cx, |o, _| o.change(|o| o.lines = vec!["t".into()]));
        let shown = view.update(cx, |o, _| (o.dirty, o.note.clone()));
        assert!(shown.0 && shown.1.starts_with("could not save edit.js: "), "{shown:?}");
        view.update_in(cx, |o, window, cx| {
            o.unsaved("Save them?", window, cx, |o, _, _| o.note = "went on".into())
        });
        cx.simulate_prompt_answer("Save");
        cx.run_until_parked();
        let kept = view.update(cx, |o, _| (o.dirty, o.note.starts_with("could not save")));
        open(0o755).unwrap();
        assert_eq!((kept, fs::read_to_string(&path).unwrap()), ((true, true), "stack()\n".into()));
        view.update(cx, |o, _| o.store());
        assert_eq!(
            (view.update(cx, |o, _| o.dirty), fs::read_to_string(&path).unwrap()),
            (false, "t\n".into())
        );
    }

    // a click in the empty space below the code puts the caret at its end, unfolding it if needed, so the keys typed there go
    // into the code and do not run shortcuts
    #[gpui::test]
    fn clicks_below_the_code_reach_its_end(cx: &mut TestAppContext) {
        let src = "const t = 4\nstack(\n  color('#203040').for(t),\n)";
        let (view, cx) = crate::tests::window(cx, "below-code", src);
        for fold in [false, true] {
            let at = view.update_in(cx, |o, window, cx| {
                window.focus(&o.focus);
                (o.mouse, o.cursor, o.lines) = (true, None, src.lines().map(String::from).collect());
                if fold {
                    o.fold(1, Some(true));
                    assert!(o.hidden()[2]);
                }
                cx.notify();
                let size = window.viewport_size();
                gpui::point(size.width - gpui::px(o.side - 90.), size.height - gpui::px(120.))
            });
            cx.run_until_parked();
            cx.simulate_click(at, gpui::Modifiers::default());
            assert_eq!(view.update(cx, |o, _| (o.cursor, o.chosen())), (Some((3, 1)), None));
            cx.simulate_keystrokes("s f");
            view.update(cx, |o, _| {
                assert_eq!(o.lines[3], ")sf");
                assert!(!o.full && o.lines.len() == 4);
            });
        }
    }

    // shift+click selects from the caret to the click, also below the last line, a second one moves only that end, and
    // backspace then removes just what is selected
    #[gpui::test]
    fn shift_click_extends_the_selection(cx: &mut TestAppContext) {
        let src = "stack(\n  color('#203040').for(4),\n)";
        let (view, cx) = crate::tests::window(cx, "shift-click", src);
        cx.run_until_parked();
        let mut click = |row: f32, col: f32, modifiers: gpui::Modifiers| {
            let at = view.update_in(cx, |o, window, _| {
                window.focus(&o.focus);
                let left = window.viewport_size().width - gpui::px(o.side - o.inset() - col * o.glyph());
                gpui::point(left, gpui::px(o.head() + (row + 0.5) * o.row()))
            });
            cx.simulate_click(at, modifiers);
            view.update(cx, |o, _| o.chosen())
        };
        let (plain, shift) = (gpui::Modifiers::default(), gpui::Modifiers::shift());
        assert_eq!(click(0., 2., shift), None);
        assert_eq!(click(1., 2., plain), None);
        assert_eq!(click(1., 7., shift), Some(((1, 2), (1, 7))));
        assert_eq!(click(0., 5., shift), Some(((0, 5), (1, 2))));
        assert_eq!(click(9., 0., shift), Some(((1, 2), (2, 1))));
        assert_eq!(click(1., 7., shift), Some(((1, 2), (1, 7))));
        cx.simulate_keystrokes("backspace");
        assert_eq!(view.update(cx, |o, _| o.lines[1].clone()), "  ('#203040').for(4),");
    }

    // a click on a clip's line and a search for its name show the first frame of that clip, also when it starts between two
    // frames, not the last frame of the clip before it
    #[gpui::test]
    fn a_code_line_shows_its_own_clip(cx: &mut TestAppContext) {
        let src = "stack(\n  text('a').for(1.009),\n  text('b').at(1.009).for(1),\n)";
        let (view, cx) = crate::tests::window(cx, "line-frame", src);
        cx.run_until_parked();
        let at = view.update_in(cx, |o, window, _| {
            o.mouse = true;
            let left = window.viewport_size().width - gpui::px(o.side - o.inset() - 4. * o.glyph());
            gpui::point(left, gpui::px(o.head() + 2.5 * o.row()))
        });
        cx.simulate_click(at, gpui::Modifiers::default());
        assert_eq!(view.update(cx, |o, _| o.t), 31. / 30.);
        view.update(cx, |o, _| {
            (o.t, o.query) = (0., "b".into());
            o.find(true);
            assert_eq!(o.t, 31. / 30.);
        });
    }

    // a title added to a project that is one sequence goes at the end of the sequence, not over its clips
    #[gpui::test]
    fn titles_join_a_sequence(cx: &mut TestAppContext) {
        let src = "cat(\n  text(\"a\").for(1),\n  text(\"b\").for(1),\n)";
        let (view, cx) = crate::tests::window(cx, "write-cat", src);
        view.update(cx, |o, _| {
            o.write("text");
            let own = o.lines[3].trim_start().to_string();
            assert!(own.starts_with("text(\"text\")") && o.lines.len() == 5, "{:?}", o.lines);
            assert_eq!(o.lines[0], "cat(");
        });
    }

    // Escape scrolls the code back to the start of its lines after a long line was typed and saved, with a conflict open too
    #[gpui::test]
    fn escape_scrolls_the_code_back(cx: &mut TestAppContext) {
        let (view, cx) = crate::tests::window(cx, "escape-left", "color('#203040').for(4)");
        for rifts in [vec![], vec![(0, 1, 0)]] {
            view.update_in(cx, |o, window, _| {
                window.focus(&o.focus);
                (o.lines, o.cursor, o.mouse) = (vec!["// ".into()], Some((0, 3)), true);
                (0..120).for_each(|_| o.edit("x", false));
                assert!(o.left > 0.);
                o.rifts = rifts;
            });
            cx.simulate_keystrokes("escape");
            view.update(cx, |o, _| assert_eq!((o.left, o.cursor), (0., None)));
        }
    }

    // after a long line scrolled the code sideways, writing something else over it, deleting it or undoing it shows the
    // start of the lines again
    #[gpui::test]
    fn code_scrolls_back_when_a_long_line_goes(cx: &mut TestAppContext) {
        let (view, cx) = crate::tests::window(cx, "sideways", "stack(color('#203040').for(4))");
        let long = format!("  video(\"{}\"),", "folder/".repeat(40));
        view.update(cx, |o, _| {
            let write = |o: &mut crate::Origami, text: &str| {
                o.draft(|o| {
                    for c in text.chars().map(String::from) {
                        o.edit(if c == "\n" { "enter" } else { &c }, false);
                    }
                })
            };
            o.all();
            write(o, &format!("stack(\n{long}"));
            assert!(o.left > 0.);
            write(o, "\ntext(\"day one\")");
            assert_eq!(o.left, 0.);
            write(o, &long);
            assert!(o.left > 0.);
            o.all();
            o.draft(|o| o.edit("backspace", false));
            assert_eq!((o.left, o.lines.len()), (0., 1));
            write(o, &long);
            assert!(o.left > 0.);
            (o.past, o.future) = Default::default();
            o.past.push(vec!["stack()".into()]);
            o.undo();
            assert_eq!((o.left, o.lines.len()), (0., 1));
        });
    }
}
