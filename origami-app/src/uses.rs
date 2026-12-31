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

const MOST: usize = 256;
const DEEP: usize = 32;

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
    let (calls, mut out, mut left) = (trail(code, maker)?, vec![], MOST * DEEP);
    climb(
        code,
        (maker, end(&calls)),
        vec![Step { calls, own: true }],
        false,
        (&mut out, &mut left),
    )?;
    out.sort_by_cached_key(|p| p.iter().rev().map(|s| s.calls[0].0).collect::<Vec<_>>());
    Some(out)
}

pub fn end(calls: &[Call]) -> usize {
    calls[calls.len() - 1].2 + 1
}

fn climb(
    code: &str,
    (from, to): (usize, usize),
    mut path: Vec<Step>,
    list: bool,
    (out, left): (&mut Vec<Vec<Step>>, &mut usize),
) -> Option<()> {
    *left = left.checked_sub(1)?;
    if path.len() > DEEP || out.len() > MOST {
        return None;
    }
    let head = code[..from].trim_end();
    let head = head.strip_suffix("...").map_or(head, str::trim_end);
    let next = code[to..].trim_start().chars().next();
    let Some(open) = opener(code, from) else {
        if next.is_some_and(|c| "?|&.[:+=".contains(c)) {
            return None;
        }
        return settle(code, head, path, list, (out, left));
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
            climb(code, span, path, false, (out, left))
        }
        ("[", "", _) if !code[..open].trim_end().ends_with([')', ']']) => {
            climb(code, (open, shut(code, open)? + 1), path, true, (out, left))
        }
        ("(", "matte", true) => Some(out.push(path)),
        ("(", "parent" | "follow", true) => Some(()),
        _ => None,
    }
}

fn settle(code: &str, head: &str, path: Vec<Step>, list: bool, (out, left): (&mut Vec<Vec<Step>>, &mut usize)) -> Option<()> {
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
        climb(code, (i, to), path, list, (out, left))?;
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::{MOST, paths};
    use crate::tests::spent;
    use std::fmt::Write;

    // functions that use each other many times over and end nowhere are given up on, and the most uses a clip may have,
    // each through its own consts and groups, are all found
    #[test]
    fn tangled_uses_are_given_up_on() {
        let mut nest = String::from("const a0 = () => video('v.mp4')\n");
        (1..13).for_each(|i| writeln!(nest, "const a{i} = () => cat(a{0}(), a{0}(), a{0}())", i - 1).unwrap());
        nest += "text('x').follow(a12())";
        let at = spent();
        assert!(paths(&nest, nest.find("video").unwrap()).is_none());
        assert!(spent() - at < 0.5);
        let mut wide = String::from("const v = video('v.mp4')\n");
        (0..MOST).for_each(|i| {
            writeln!(
                wide,
                "const a{i} = v.trim(0, 1)\nconst b{i} = cat([a{i}])\nconst c{i} = stack(b{i})"
            )
            .unwrap()
        });
        write!(wide, "stack({})", (0..MOST).map(|i| format!("c{i}")).collect::<Vec<_>>().join(", ")).unwrap();
        assert_eq!(paths(&wide, wide.find("video").unwrap()).map(|p| p.len()), Some(MOST));
    }
}
