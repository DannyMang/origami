use crate::{complete::DEFS, lint::Issue};

const PLAIN: [&str; 12] = [
    "true",
    "false",
    "null",
    "undefined",
    "typeof",
    "in",
    "of",
    "instanceof",
    "new",
    "this",
    "Infinity",
    "NaN",
];
const KEYS: [&str; 8] = ["if", "for", "while", "switch", "catch", "function", "return", "typeof"];
const MOST: usize = 100;

fn word(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '$'
}

fn bare(lines: &[String]) -> (Vec<char>, Vec<usize>) {
    let (mut out, mut rows, mut quote, mut block) = (vec![], vec![], None, false);
    for line in lines {
        rows.push(out.len());
        let (mut last, mut raw, mut rest, mut slip) = (' ', ' ', false, false);
        for c in line.chars() {
            let was = quote.is_none() && !block && !rest;
            match c {
                _ if rest => {}
                '/' if block && raw == '*' => block = false,
                _ if block => {}
                _ if slip => slip = false,
                '\\' if quote.is_some() => slip = true,
                _ if quote == Some(c) => quote = None,
                _ if quote.is_some() => {}
                '"' | '\'' | '`' => quote = Some(c),
                '/' | '*' if last == '/' => {
                    (rest, block) = (c == '/', c == '*');
                    out.pop();
                    out.push(' ');
                }
                _ => {}
            }
            let code = was && quote.is_none() && !block && !rest;
            out.push(if code { c } else { ' ' });
            (last, raw) = (if code { c } else { ' ' }, if was { ' ' } else { c });
        }
        quote = quote.filter(|&q| q == '`');
        out.push('\n');
    }
    (out, rows)
}

fn words(t: &[char]) -> Vec<(usize, String)> {
    let (mut out, mut i) = (vec![], 0);
    while i < t.len() {
        let n = t[i..].iter().take_while(|&&c| word(c)).count();
        if n > 0 && (i == 0 || t[i - 1] != '.') && !t[i].is_ascii_digit() {
            out.push((i, t[i..i + n].iter().collect()));
        }
        i += n.max(1);
    }
    out
}

fn close(t: &[char], open: usize) -> Option<usize> {
    let mut deep = 0;
    (open..t.len()).find(|&i| {
        deep += match t[i] {
            '(' | '[' | '{' => 1,
            ')' | ']' | '}' => -1,
            _ => 0,
        };
        deep == 0
    })
}

fn touched(t: &[char], at: usize, len: usize) -> bool {
    let after = (at + len..t.len()).find(|&i| !t[i].is_whitespace());
    let (a, b, c) = after.map_or((' ', ' ', ' '), |i| {
        let get = |n: usize| t.get(i + n).copied().unwrap_or(' ');
        (get(0), get(1), get(2))
    });
    let set = match a {
        '=' => b != '=' && b != '>',
        '+' | '-' => b == a || b == '=',
        '*' | '/' | '%' | '&' | '|' | '^' | '?' => b == '=' || b == a && c == '=',
        '.' | '[' => true,
        _ => false,
    };
    set || at > 1 && t[at - 1] == t[at - 2] && "+-".contains(t[at - 1])
}

pub fn loops(lines: &[String]) -> Vec<Issue> {
    let ((t, rows), mut out) = (bare(lines), vec![]);
    let names = words(&t);
    let within = |a: usize, b: usize| &names[names.partition_point(|n| n.0 < a)..names.partition_point(|n| n.0 < b)];
    let next = |i: usize| (i..t.len()).find(|&i| !t[i].is_whitespace());
    let called = |n: &(usize, String)| next(n.0 + n.1.chars().count()).is_some_and(|i| t[i] == '(');
    let flag = |a: usize, b: usize, text: String| {
        let row = rows.partition_point(|&r| r <= a) - 1;
        let end = rows.get(row + 1).map_or(t.len(), |r| r - 1);
        Issue {
            row,
            span: (a - rows[row], b.min(end) - rows[row]),
            text,
            warn: true,
        }
    };
    for (n, (at, name)) in names.iter().enumerate() {
        if out.len() == MOST {
            break;
        }
        let end = at + name.chars().count();
        if name == "function" {
            let Some(own) = names.get(n + 1).filter(|own| next(end) == Some(own.0)) else {
                continue;
            };
            let args = next(own.0 + own.1.chars().count()).filter(|&i| t[i] == '(');
            let body = args.and_then(|i| close(&t, i)).and_then(|i| next(i + 1)).filter(|&i| t[i] == '{');
            let Some((from, to)) = body.and_then(|i| Some((i, close(&t, i)?))) else {
                continue;
            };
            let inside = within(from, to);
            let forks = inside.iter().any(|w| KEYS[..6].contains(&w.1.as_str()) || w.1 == "try")
                || t[from..to]
                    .windows(2)
                    .any(|w| matches!(w, ['?', _] | ['&', '&'] | ['|', '|'] | ['=', '>']));
            if let Some(call) = inside.iter().find(|w| w.1 == own.1 && called(w)).filter(|_| !forks) {
                let text = format!("{} calls itself every time it runs, so it never ends", own.1);
                out.push(flag(call.0, call.0 + own.1.chars().count(), text));
            }
            continue;
        }
        if name != "while" && name != "for" {
            continue;
        }
        let Some((open, shut)) = next(end).filter(|&i| t[i] == '(').and_then(|i| Some((i, close(&t, i)?))) else {
            continue;
        };
        let cuts: Vec<usize> = (open + 1..shut).filter(|&i| t[i] == ';').collect();
        let (test, step) = match (name.as_str(), &cuts[..]) {
            ("while", _) => ((open + 1, shut), (shut, shut)),
            (_, &[a, b]) => ((a + 1, b), (b + 1, shut)),
            _ => continue,
        };
        let Some(first) = next(shut + 1) else {
            continue;
        };
        let after = t[..*at].iter().rev().find(|c| !c.is_whitespace());
        if name == "while" && t[first] != '{' && after == Some(&'}') {
            continue;
        }
        let line = || (first..t.len()).find(|&i| t[i] == ';' || t[i] == '\n').unwrap_or(t.len());
        let Some(last) = (if t[first] == '{' { close(&t, first) } else { Some(line()) }) else {
            continue;
        };
        let inside = within(first, last);
        if inside.iter().any(|w| ["break", "return", "throw"].contains(&w.1.as_str())) {
            continue;
        }
        let asked: String = t[test.0..test.1].iter().filter(|c| !c.is_whitespace()).collect();
        if ["", "true", "1"].contains(&asked.as_str()) {
            out.push(flag(*at, shut + 1, "this loop never ends: nothing inside it breaks out".into()));
            continue;
        }
        let mut vars: Vec<&str> = vec![];
        for w in within(test.0, test.1).iter().map(|w| w.1.as_str()) {
            if !PLAIN.contains(&w) && !vars.contains(&w) {
                vars.push(w);
            }
        }
        let own = |w: &(usize, String)| !KEYS.contains(&w.1.as_str()) && !DEFS.iter().any(|d| d.name == w.1 && !d.method);
        let spread = (first..last).any(|i| "]}".contains(t[i]) && next(i + 1).is_some_and(|j| t[j] == '=' && !"=>".contains(t[j + 1])));
        if vars.is_empty() || asked.contains('(') || spread || inside.iter().any(|w| called(w) && own(w)) {
            continue;
        }
        let moved = |w: &(usize, String)| vars.contains(&w.1.as_str()) && touched(&t, w.0, w.1.chars().count());
        if ![test, step, (first, last)].iter().any(|&(a, b)| within(a, b).iter().any(moved)) {
            let text = format!("this loop never ends: nothing inside it changes {}", vars.join(" or "));
            out.push(flag(*at, shut + 1, text));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(src: &str) -> Vec<(usize, (usize, usize), String)> {
        let lines: Vec<String> = src.lines().map(String::from).collect();
        loops(&lines).into_iter().map(|i| (i.row, i.span, i.text)).collect()
    }

    // a loop with no way out, a loop whose condition nothing changes, and a function that always calls itself
    // are each marked on their own line with the reason
    #[test]
    fn loops_that_cannot_end_are_marked() {
        let out = "this loop never ends: nothing inside it breaks out";
        let same = |v: &str| format!("this loop never ends: nothing inside it changes {v}");
        for (src, want) in [
            ("let i = 0\nwhile (true) { i++ }", vec![(1, (0, 12), out.to_string())]),
            ("for (;;) {\n  text('a')\n}", vec![(0, (0, 8), out.into())]),
            ("  while (1) i++", vec![(0, (2, 11), out.into())]),
            ("let i = 0\nwhile (i < 10) {\n  text('a')\n}", vec![(1, (0, 14), same("i"))]),
            ("for (let i = 0; i < n; ) { j++ }", vec![(0, (0, 24), same("i or n"))]),
            (
                "while (i < 3) {}\nwhile (true) {}",
                vec![(0, (0, 13), same("i")), (1, (0, 12), out.into())],
            ),
            (
                "function grow(n) {\n  return grow(n + 1)\n}",
                vec![(1, (9, 13), "grow calls itself every time it runs, so it never ends".into())],
            ),
        ] {
            assert_eq!(found(src), want, "{src}");
        }
    }

    // loops that can end are left alone: ones that break out, change what they test, test a call, call one of the
    // script's own functions, or are only mentioned in quoted text or a comment
    #[test]
    fn loops_that_can_end_are_not_marked() {
        for src in [
            "while (true) { if (i++ > 3) break }",
            "const f = () => { for (;;) { return 1 } }",
            "while (i < 10) { i++ }",
            "while (i < 10) i += 2",
            "while (i < 10) { i = i * 2 }",
            "while (--i) {}",
            "for (let i = 0; i < 10; i++) {}",
            "for (let i = 10; i--; ) {}",
            "for (const c of clips) {}",
            "while (list.length) { list.pop() }",
            "while (!state.done) { state.step() }",
            "while (next()) {}",
            "while (!done) { check() }",
            "while (a < b) { [a, b] = [b, a + 1] }",
            "do { i++ } while (i < 10)",
            "do {\n  i++\n}\nwhile (i < 10)",
            "// while (true) {}",
            "/* for (;;) {}\n while (true) {} */",
            "text('while (true) {}')",
            "text(\"it's\"); while (i < 2) { i++ } // don't",
            "text('a').for(3)",
            "while (true) {",
            "function fact(n) { return n > 1 ? n * fact(n - 1) : 1 }",
            "function walk(n) {\n  if (n) walk(n - 1)\n}",
            "function tick() { later(() => tick()) }",
            "function a() { b() }",
        ] {
            assert_eq!(found(src), vec![], "{src}");
        }
    }
}
