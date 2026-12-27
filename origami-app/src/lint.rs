use crate::{
    Origami,
    complete::{DEFS, kind},
    knob::calls,
    view::{BORDER, DIM, ORANGE, PANEL, RED},
    warn::loops,
};
use gpui::{Anchored, Corner, Div, Window, anchored, div, point, prelude::*, px, rgb};
use origami_lang::Kind;
use std::{collections::HashMap, time::Duration};

const MOST: usize = 500;

#[derive(Clone)]
pub struct Issue {
    pub row: usize,
    pub span: (usize, usize),
    pub text: String,
    pub warn: bool,
}

impl Origami {
    fn flags(row: usize, line: &str, total: f64) -> Vec<Issue> {
        let (mut out, mut at) = (vec![], (0, 0));
        let mut cols = |b: usize| {
            at = match b >= at.0 {
                true => (b, at.1 + line[at.0..b].chars().count()),
                false => (b, at.1 - line[b..at.0].chars().count()),
            };
            at.1
        };
        let mut flag = |a: usize, b: usize, text: String| {
            if out.len() < MOST {
                let span = (cols(a), cols(b));
                out.push(Issue {
                    row,
                    span,
                    text,
                    warn: false,
                })
            }
        };
        for (call, name, end, found) in calls(line) {
            for k in found.iter().filter(|k| k.label != "#") {
                let what = if k.label.parse::<usize>().is_ok() { &call } else { &k.label };
                match k.hi <= k.lo {
                    true if k.value < 0. && call != "shift" => flag(k.span.0, k.span.1, format!("{call} cannot be negative")),
                    false if k.value < k.lo - 1e-9 || k.value > k.hi + 1e-9 => {
                        flag(k.span.0, k.span.1, format!("{what} takes {} to {}", k.lo, k.hi))
                    }
                    _ => {}
                }
            }
            match (call.as_str(), &found[..]) {
                ("trim", [a, b]) if b.value <= a.value => flag(name, end + 1, "trim start must be before its end".into()),
                ("trim", [.., b]) if total > 0. && b.value > total + 0.05 => {
                    flag(b.span.0, b.span.1, format!("the file is only {total:.2} s long"))
                }
                ("trim", [a, ..]) if total > 0. && a.value > total => {
                    flag(a.span.0, a.span.1, format!("the file is only {total:.2} s long"))
                }
                _ => {}
            }
        }
        out
    }

    pub fn issues(&self) -> Vec<Issue> {
        let (mut out, mut totals) = (vec![], HashMap::new());
        for c in self.tl.clips.iter().filter(|c| matches!(c.kind, Kind::Video | Kind::Sound)) {
            totals.entry(c.line as usize).or_insert(c.total);
        }
        let mut kept = self.linted.borrow_mut();
        kept.resize_with(self.lines.len(), Default::default);
        for ((row, line), (seen, at, found)) in self.lines.iter().enumerate().zip(kept.iter_mut()) {
            let total = totals.get(&(row + 1)).copied().unwrap_or(0.);
            if seen != line || *at != total {
                (*seen, *at, *found) = (line.clone(), total, Self::flags(row, line, total));
            }
            out.extend(found.iter().take(MOST - out.len()).cloned());
        }
        let (mut open, mut seat): (Vec<char>, Vec<(usize, usize, usize)>) = (vec![], vec![]);
        let loose = if self.bad == 0 || self.dirty { &self.lines[..] } else { &[] };
        for (row, line) in loose.iter().enumerate() {
            let (mut quote, mut last, mut name) = (None, ' ', 0);
            for (col, c) in line.chars().enumerate() {
                match (quote, c) {
                    (Some(q), _) if c == q && last != '\\' => quote = None,
                    (Some(_), _) => {}
                    (_, '"' | '\'' | '`') => quote = Some(c),
                    (_, '/') if last == '/' => break,
                    (_, '(' | '[' | '{') => {
                        if open.len() < MOST {
                            seat.push((row, col - name, col));
                        }
                        open.push(c);
                    }
                    (_, ')' | ']' | '}') => match open.last() {
                        Some(o) if "([{".find(*o) == ")]}".find(c) => {
                            open.pop();
                            seat.truncate(open.len());
                        }
                        _ if out.len() < MOST => out.push(Issue {
                            row,
                            span: (col, col + 1),
                            text: format!("nothing opens this {c}"),
                            warn: false,
                        }),
                        _ => {}
                    },
                    _ => {}
                }
                (last, name) = (c, if c.is_alphanumeric() || c == '_' { name + 1 } else { 0 });
            }
        }
        for (&(row, from, col), c) in seat.iter().zip(&open).take(MOST - out.len()) {
            out.push(Issue {
                row,
                span: (from, col + 1),
                text: format!("this {c} is never closed"),
                warn: false,
            });
        }
        if let Some(line) = (self.bad as usize).checked_sub(1).and_then(|r| self.lines.get(r)) {
            let from = line.chars().take_while(|c| c.is_whitespace()).count();
            out.push(Issue {
                row: self.bad as usize - 1,
                span: (from, line.chars().count()),
                text: self.err.clone(),
                warn: false,
            });
        }
        let noted = self
            .tl
            .note
            .strip_prefix("line ")
            .and_then(|n| n.split_once(": "))
            .filter(|_| !self.dirty);
        let noted = noted.and_then(|(n, text)| {
            let row = n.parse::<usize>().ok()?.checked_sub(1)?;
            let line = self.lines.get(row)?;
            let from = line.chars().take_while(|c| c.is_whitespace()).count();
            Some(Issue {
                row,
                span: (from, line.chars().count()),
                text: text.into(),
                warn: true,
            })
        });
        let calm = |w: &Issue| self.bad as usize != w.row + 1;
        out.extend(
            loops(&self.lines)
                .into_iter()
                .chain(noted)
                .filter(calm)
                .take(MOST.saturating_sub(out.len())),
        );
        out
    }

    fn about(&self, row: usize, col: usize) -> Option<(usize, String)> {
        let line: Vec<char> = self.lines.get(row)?.chars().collect();
        let word = |c: &char| c.is_alphanumeric() || *c == '_';
        let from = col.min(line.len()) - line[..col.min(line.len())].iter().rev().take_while(|c| word(c)).count();
        let name: String = line[from..].iter().take_while(|c| word(c)).collect();
        let (dot, call) = (
            from > 0 && line[from - 1] == '.',
            line.get(from + name.chars().count()) == Some(&'('),
        );
        if let Some(d) = DEFS.iter().find(|d| d.name == name && call && d.method == dot) {
            return Some((from, format!("{}({})  {}", d.name, d.args, d.about)));
        }
        if dot && !call && ["pos", "scale", "rotate", "opacity", "depth", "rotateX", "rotateY"].contains(&name.as_str()) {
            let tip = format!(
                "{name} read as an argument: the property it is given to follows this clip's {name} at the same moment on the timeline"
            );
            return Some((from, tip));
        }
        let made = kind(&self.lines, &name).filter(|_| !name.is_empty() && !dot && !call)?;
        let clip = self.tl.clips.iter().find(|c| c.label == name);
        let more = match (made, clip) {
            ("Video", Some(c)) => format!(
                "  {:.2} s, {}x{}{}",
                c.total,
                c.w,
                c.h,
                if c.audio { ", has sound" } else { ", silent" }
            ),
            ("Audio", Some(c)) => format!("  {:.2} s", c.total),
            _ => String::new(),
        };
        let can = match made {
            "Audio" => "timing and sound methods; no picture, so no colour",
            "Shape" => "timing, placement and colour methods; no source to trim",
            "Text" => "timing, placement, colour and per-letter methods; no source to trim",
            "Group" => "methods apply to every clip inside",
            _ => "timing, sound, placement and colour methods",
        };
        Some((from, format!("{name}: {made}{more}  ({can})")))
    }

    pub fn dwell(&mut self) -> bool {
        let due = self.hover.is_some() && !self.tipped && self.since.elapsed() > Duration::from_millis(450);
        self.tipped |= due;
        due
    }

    pub fn tip(&self, window: &Window) -> Option<(Anchored, Div, String)> {
        let (row, col) = self.hover.filter(|_| {
            self.tipped
                && self.menu.is_empty()
                && self.picking.is_none()
                && self.knobbed.is_none()
                && self.offers.1.is_empty()
                && self.turning.is_none()
        })?;
        let scans = self.scans();
        let issue = scans.2.iter().find(|i| i.row == row && i.span.0 <= col && col <= i.span.1);
        let (from, text, tone) = match issue {
            Some(i) => (i.span.0, i.text.clone(), Some(if i.warn { ORANGE } else { RED })),
            None => self.about(row, col).map(|a| (a.0, a.1, None))?,
        };
        let (y, far) = (self.line_y(row)?, window.viewport_size());
        let (w, h) = (f32::from(far.width), f32::from(far.height));
        let tall = (text.chars().count() as f32 / 45.).ceil() * 20. + 20.;
        let (corner, top) = match y + self.row() + tall > h && y > h / 2. {
            true => (Corner::BottomLeft, y),
            false => (Corner::TopLeft, y + self.row()),
        };
        let left = (w - self.side + self.inset() + from as f32 * self.glyph()).min(w - 420.);
        Some((
            anchored()
                .anchor(corner)
                .position(point(px(left), px(top)))
                .snap_to_window_with_margin(px(8.)),
            div()
                .debug_selector(|| "tip".into())
                .max_w(px(410.))
                .px_3()
                .py_1()
                .bg(rgb(PANEL))
                .border_1()
                .border_color(rgb(tone.unwrap_or(BORDER)))
                .rounded(px(6.))
                .text_size(px(12.))
                .text_color(rgb(tone.unwrap_or(DIM)))
                .child(text.clone()),
            text,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::MOST;
    use gpui::px;

    // a trim written with sums and divisions that stays inside the file gets no warning that the file is too short
    #[gpui::test]
    fn sums_are_not_flagged(cx: &mut gpui::TestAppContext) {
        let clip = crate::tests::scratch("lint-sums").join("v.mp4");
        crate::tests::film(&clip, "testsrc=s=64x36:r=30:d=1", &["-pix_fmt", "yuv420p"]);
        let src = format!("video(\"{}\").trim(2/10, 2/10 + 0.1)", clip.display());
        let (view, cx) = crate::tests::window(cx, "lint-sums", &src);
        assert_eq!(view.update(cx, |o, _| o.issues().len()), 0);
    }

    // the tip of a line at the bottom of the window opens above the line, and no tip crosses an edge of the window
    #[gpui::test]
    fn tips_stay_in_the_window(cx: &mut gpui::TestAppContext) {
        let (view, cx) = cx.add_window_view(|_, cx| {
            let mut app = crate::fresh(cx.focus_handle(), vec![]);
            app.script = "tips.js".into();
            app.lines = vec!["let i = 0".to_string()];
            app.lines.extend((0..200).map(|_| "while (i < 3) {}".to_string()));
            app
        });
        cx.run_until_parked();
        let far = cx.update(|window, _| window.viewport_size());
        let all = view.update(cx, |o, _| (1..200).filter_map(|r| Some((r, o.line_y(r)?))).collect::<Vec<_>>());
        let last = *all.iter().rfind(|a| a.1 + 24. < f32::from(far.height)).unwrap();
        for (row, y) in [all[0], last] {
            view.update(cx, |o, cx| {
                (o.hover, o.tipped) = (Some((row, 1)), true);
                cx.notify();
            });
            cx.run_until_parked();
            let tip = cx.debug_bounds("tip").unwrap();
            assert!(tip.top() >= px(8.) && tip.left() >= px(8.), "{tip:?}");
            assert!(tip.bottom() <= far.height - px(8.) && tip.right() <= far.width - px(8.), "{tip:?}");
            assert!(tip.bottom() <= px(y + 1.) || tip.top() >= px(y + 10.), "{tip:?} covers {y}");
        }
        assert!(cx.debug_bounds("tip").unwrap().bottom() <= px(last.1 + 1.));
    }

    // a loop that cannot end and a line the script had to adjust are underlined as warnings with their reason; an
    // unsaved edit hides the adjusted line's warning, and a line with an error shows only the error
    #[gpui::test]
    fn warnings_sit_on_their_lines(cx: &mut gpui::TestAppContext) {
        let src = "let i = 0\nwhile (i < 3) {}\ntext('a').for(1).trim(0, 2).for(4)";
        let (view, cx) = crate::tests::shown(cx, false, |app, _| {
            app.lines = src.lines().map(String::from).collect();
            let mut tl = (*app.tl).clone();
            tl.note = "line 3: for(4) is longer than the trim, which lasts 2 seconds".into();
            app.tl = std::sync::Arc::new(tl);
        });
        let seen = |o: &crate::Origami| o.issues().into_iter().map(|i| (i.row, i.warn, i.text)).collect::<Vec<_>>();
        let (spin, long) = (
            (1, true, "this loop never ends: nothing inside it changes i".to_string()),
            (2, true, "for(4) is longer than the trim, which lasts 2 seconds".to_string()),
        );
        view.update(cx, |o, _| {
            assert_eq!(seen(o), [spin.clone(), long.clone()]);
            o.dirty = true;
            assert_eq!(seen(o), [spin]);
            (o.dirty, o.bad, o.err) = (false, 2, "line 2: stopped".into());
            assert_eq!(seen(o), [(1, false, "line 2: stopped".to_string()), long]);
        });
    }

    // when a saved script has a mistake, the line the message names is the only one underlined, whether
    // a bracket was left open or there is one too many
    #[gpui::test]
    fn the_named_line_is_the_one_underlined(cx: &mut gpui::TestAppContext) {
        let dir = crate::tests::scratch("lint-named");
        let rows = [
            "stack(",
            "  color(\"#203040\").for(2),",
            "  text(\"a\").for(1),",
            "  text(\"b\").for(1),",
            ")",
        ];
        let marked = |cx: &mut gpui::TestAppContext, name: &str, src: String| {
            let path = dir.join(name);
            std::fs::write(&path, &src).unwrap();
            let (view, cx) = crate::tests::shown(cx, false, |app, cx| {
                (app.script, app.lines) = (path.clone(), src.lines().map(String::from).collect());
                app.took(origami_lang::eval(&path, false, origami_engine::footprint), cx);
            });
            view.update(cx, |o, _| (o.err.clone(), o.issues().iter().map(|i| i.row + 1).collect::<Vec<_>>()))
        };
        let open = marked(cx, "open.js", rows[..4].join("\n"));
        assert_eq!(open, ("line 4: SyntaxError: abrupt end".into(), vec![4]));
        let shut = marked(cx, "shut.js", rows.join("\n").replace("for(1),", "for(1)),"));
        assert_eq!(shut.0, "line 4: SyntaxError: expected token ';', got ')' in expression statement");
        assert_eq!(shut.1, [4]);
    }

    // warnings on enormous lines of brackets stay fast and stop after the first few hundred
    #[gpui::test]
    fn huge_lines_lint_quickly(cx: &mut gpui::TestAppContext) {
        let (view, cx) = crate::tests::shown(cx, false, |app, _| {
            let lines = [
                format!("  ab({}", "a(".repeat(50_000)),
                "(\\\"".repeat(50_000),
                "(/*".repeat(50_000),
            ];
            (app.lines, app.bad, app.err, app.dirty) = (lines.into(), 1, "wrong".into(), true);
        });
        view.update(cx, |o, _| {
            let start = std::time::Instant::now();
            let found = o.issues();
            let spans: Vec<_> = found[..2].iter().map(|i| (i.row, i.span, i.text.as_str())).collect();
            assert_eq!(
                spans,
                [(0, (2, 5), "this ( is never closed"), (0, (5, 7), "this ( is never closed")]
            );
            assert_eq!((found.len(), found[MOST].text.as_str()), (MOST + 1, "wrong"));
            o.lines = vec!["\u{e9}.opacity(3)".repeat(20_000)];
            let found = o.issues();
            assert_eq!(
                (found.len(), found[1].span, found[1].text.as_str()),
                (MOST + 1, (22, 23), "opacity takes 0 to 1")
            );
            assert!(start.elapsed().as_secs() < 2);
        });
    }
}
