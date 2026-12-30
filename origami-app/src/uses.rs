use crate::{
    motion::{Call, trail},
    tune::shut,
};
use std::{collections::HashMap, rc::Rc};

#[derive(Clone)]
pub struct Step {
    pub calls: Vec<Call>,
    pub own: bool,
}

pub type Traced = (String, HashMap<usize, Rc<Vec<Vec<Step>>>>);

fn tail(code: &str) -> &str {
    let word = |c: char| c.is_ascii_alphanumeric() || "_$".contains(c);
    &code[code.trim_end_matches(word).len()..]
}

fn opener(code: &str, at: usize) -> Option<usize> {
    let mut depth = 0;
    code.as_bytes()[..at].iter().rposition(|c| {
        depth += match c {
            b')' | b']' | b'}' => 1,
            b'(' | b'[' | b'{' => -1,
            _ => 0,
        };
        depth < 0
    })
}

fn member(code: &str) -> bool {
    code.ends_with('.') && !code.ends_with("...")
}

pub fn paths(code: &str, maker: usize) -> Option<Vec<Vec<Step>>> {
    let (calls, mut out) = (trail(code, maker)?, vec![]);
    climb(code, (maker, end(&calls)), vec![Step { calls, own: true }], false, &mut out)?;
    out.sort_by_cached_key(|p| p.iter().rev().map(|s| s.calls[0].0).collect::<Vec<_>>());
    Some(out)
}

pub fn end(calls: &[Call]) -> usize {
    calls[calls.len() - 1].2 + 1
}

fn climb(code: &str, (from, to): (usize, usize), mut path: Vec<Step>, list: bool, out: &mut Vec<Vec<Step>>) -> Option<()> {
    if path.len() > 32 || out.len() > 256 {
        return None;
    }
    let head = code[..from].trim_end();
    let head = head.strip_suffix("...").map_or(head, str::trim_end);
    let next = code[to..].trim_start().chars().next();
    let Some(open) = opener(code, from) else {
        if next.is_some_and(|c| "?|&.[:+=".contains(c)) {
            return None;
        }
        return settle(code, head, path, list, out);
    };
    if !head.ends_with(['(', '[', ',']) || !next.is_some_and(|c| ",)]".contains(c)) {
        return None;
    }
    let name = tail(&code[..open]);
    let start = open - name.len();
    match (&code[open..=open], name, member(&code[..start])) {
        ("(", "cat" | "stack", false) => {
            let calls = trail(code, start)?;
            let span = (start, end(&calls));
            path.push(Step { calls, own: false });
            climb(code, span, path, false, out)
        }
        ("[", "", _) if !code[..open].trim_end().ends_with([')', ']']) => climb(code, (open, shut(code, open)? + 1), path, true, out),
        ("(", "matte", true) => Some(out.push(path)),
        ("(", "parent" | "follow", true) => Some(()),
        _ => None,
    }
}

fn settle(code: &str, head: &str, path: Vec<Step>, list: bool, out: &mut Vec<Vec<Step>>) -> Option<()> {
    let maker = head.strip_suffix("=>").map(|h| {
        let h = h.trim_end();
        let cut = if h.ends_with(')') {
            opener(code, h.len() - 1)
        } else {
            Some(h.len() - tail(h).len())
        };
        cut.map_or("", |i| h[..i].trim_end())
    });
    let Some(lead) = maker.unwrap_or(head).strip_suffix('=') else {
        let free = maker.is_none() && !head.ends_with(['?', ':', '&', '|', '+', '-', '*', '/', '<', '>', '!', '%', '^', '~']);
        return free.then(|| out.push(path));
    };
    let lead = lead.trim_end();
    let name = tail(lead);
    let made = lead.len() - name.len();
    if name.is_empty() || !["const", "let", "var", ","].iter().any(|k| code[..made].trim_end().ends_with(k)) {
        return None;
    }
    for (i, _) in code.match_indices(name) {
        let whole =
            tail(&code[..i]).is_empty() && !code[i + name.len()..].starts_with(|c: char| c.is_ascii_alphanumeric() || "_$".contains(c));
        if i == made || !whole || member(&code[..i]) {
            continue;
        }
        let calls = trail(code, i)?;
        let to = end(&calls);
        if code[to..].trim_start().starts_with('.') {
            continue;
        }
        let called = calls[0].2 > calls[0].1;
        if called != maker.is_some() || list && calls.len() > 1 {
            return None;
        }
        let (mut path, own) = (path.clone(), !list && path.iter().all(|s| s.own));
        path.push(Step { calls, own });
        climb(code, (i, to), path, list, out)?;
    }
    Some(())
}
