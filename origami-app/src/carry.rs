use crate::{clip::whole, complete::DEFS, voice::bare};
use origami_lang::find;
use std::{collections::HashSet, ops::Range, path::Path};

const LOADS: [&str; 9] = [
    "video(",
    "sound(",
    "image(",
    "model(",
    "captions(",
    ".look(",
    ".inputLut(",
    "font:",
    "light:",
];
const KNOWN: [&str; 10] = [
    "true",
    "false",
    "null",
    "undefined",
    "NaN",
    "Infinity",
    "Math",
    "Number",
    "String",
    "Array",
];

fn split(src: &str) -> (Vec<Range<usize>>, Vec<Range<usize>>) {
    let (mut words, mut quotes, mut quote, mut from, mut skip) = (vec![], vec![], None, None, false);
    for (i, c) in src.char_indices().chain([(src.len(), ' ')]) {
        match (quote, c) {
            _ if std::mem::take(&mut skip) => {}
            (Some(_), '\\') => skip = true,
            (Some((q, at)), _) if c == q => {
                quotes.push(at + 1..i);
                quote = None;
            }
            (Some(_), _) => {}
            (_, c) if c.is_alphanumeric() || "_$".contains(c) => _ = from.get_or_insert(i),
            _ => {
                words.extend(
                    from.take()
                        .map(|at| at..i)
                        .filter(|w| !src[w.clone()].starts_with(|c: char| c.is_ascii_digit())),
                );
                quote = Some((c, i)).filter(|_| "\"'`".contains(c));
            }
        }
    }
    (words, quotes)
}

fn taken(src: &str) -> HashSet<&str> {
    let params = src.match_indices("=>").map(|m| {
        let head = src[..m.0].trim_end();
        match head.strip_suffix(')') {
            Some(h) => &h[h.rfind('(').map_or(0, |i| i + 1)..],
            None => &head[head.rfind(|c: char| !c.is_alphanumeric() && !"_$".contains(c)).map_or(0, |i| i + 1)..],
        }
    });
    params.flat_map(|p| p.split(',')).map(str::trim).collect()
}

fn inside(src: &str) -> Option<char> {
    let (_, quotes) = split(src);
    let mut depth = 0;
    let mut back = src
        .char_indices()
        .rev()
        .filter(|(i, _)| !quotes.iter().any(|q| q.contains(i)))
        .map(|c| c.1);
    back.find(|c| {
        depth += match c {
            ')' | ']' | '}' => 1,
            '(' | '[' | '{' => -1,
            _ => 0,
        };
        depth < 0
    })
}

fn level(src: &str) -> Option<bool> {
    let (_, quotes) = split(src);
    let (mut depth, mut lone) = (0i32, true);
    for (_, c) in src.char_indices().filter(|(i, _)| !quotes.iter().any(|q| q.contains(i))) {
        depth += match c {
            '(' | '[' | '{' => 1,
            ')' | ']' | '}' => -1,
            _ => 0,
        };
        lone &= depth > 0 || c != ',';
    }
    (depth == 0).then_some(lone)
}

fn starts(l: &str, name: &str) -> bool {
    let rest = ["const ", "let ", "var "].iter().find_map(|k| l.strip_prefix(k));
    rest.and_then(|l| l.split_once('=')).is_some_and(|p| p.0.trim() == name)
}

fn meaning(lines: &[String], name: &str) -> Option<String> {
    let set = |l: &String| {
        l.trim_start()
            .strip_prefix(name)
            .is_some_and(|l| l.trim_start().starts_with(['=', '+', '-', '*', '/']))
    };
    let at = lines.iter().position(|l| starts(l, name)).filter(|_| !lines.iter().any(set))?;
    let mut all = String::new();
    for (i, line) in lines.iter().enumerate().skip(at) {
        all += line[..bare(line)].trim();
        let mut rest = lines[i + 1..].iter().map(|l| l[..bare(l)].trim());
        let next = rest.find(|l| !l.is_empty()).unwrap_or_default();
        let more = next.starts_with(['.', '?', ':', '+', '-', '*', '&', '|']);
        if !more && !all.ends_with(['=', '?', ':', '+', '-', '*', '/', '&', '|']) && level(&all).is_some() {
            break;
        }
    }
    let value = all.split_once('=')?.1.trim().trim_end_matches(';').to_string();
    level(&value).filter(|lone| *lone && !value.is_empty())?;
    let simple = value.chars().all(|c| c.is_alphanumeric() || "_$.".contains(c))
        || whole(&value)
        || matches!(&split(&value).1[..], [q] if *q == (1..value.len() - 1));
    Some(if simple { value } else { format!("({value})") })
}

pub fn packed(lines: &[String], item: &str, dir: &Path) -> Result<String, String> {
    let mut item = match item.split_once('=') {
        Some((head, rest)) if ["const ", "let ", "var "].iter().any(|k| head.starts_with(k)) => rest.trim().to_string(),
        _ => item.to_string(),
    };
    for round in 0.. {
        let ((words, quotes), own) = (split(&item), taken(&item));
        let odd = words.into_iter().find(|w| {
            let (head, name, tail) = (item[..w.start].trim_end(), &item[w.clone()], item[w.end..].trim_start());
            let part = head.ends_with('.') && !head.ends_with("..") || tail.starts_with(':') && head.ends_with(['{', ',']);
            let known = KNOWN.contains(&name) || DEFS.iter().any(|d| !d.method && d.name == name);
            !part && !own.contains(name) && (!known || meaning(lines, name).is_some())
        });
        if quotes.iter().any(|q| item[q.clone()].contains("${")) {
            return Err("this clip's text is put together from other values in its script, nothing pasted".into());
        }
        if let Some(name) = own.iter().find(|name| lines.iter().any(|l| starts(l, name))) {
            return Err(format!(
                "{name} is a value in that script and also a name inside this clip, nothing pasted"
            ));
        }
        let Some(odd) = odd else { break };
        let name = item[odd.clone()].to_string();
        let value = meaning(lines, &name).filter(|_| round < 64);
        let value = value.ok_or(format!(
            "{name} is only in the script you copied from, nothing pasted: copy its code over first"
        ))?;
        let (head, tail) = (item[..odd.start].trim_end(), item[odd.end..].trim_start());
        let short = head.ends_with(['{', ',']) && tail.starts_with([',', '}']) && inside(head) == Some('{');
        item.replace_range(odd, &if short { format!("{name}: {value}") } else { value });
    }
    let quotes = split(&item).1;
    let made = LOADS.iter().flat_map(|k| item.match_indices(k)).any(|(i, k)| {
        let arg = item[i + k.len()..].trim_start();
        let at = item.len() - arg.len();
        let ends = |q: &Range<usize>| item[q.end + 1..].trim_start().starts_with([',', ')', '}']);
        !quotes.iter().any(|q| q.contains(&i)) && (arg.starts_with('(') || quotes.iter().any(|q| q.start == at + 1 && !ends(q)))
    });
    if made {
        return Err("this clip's file or font name is put together from other values in its script, nothing pasted".into());
    }
    for q in quotes.into_iter().rev() {
        let said = item[..q.start - 1].trim_end();
        if let Some(path) = find(dir, &item[q.clone()]).filter(|_| LOADS.iter().any(|k| said.ends_with(k))) {
            let whole = serde_json::to_string(&path.to_string_lossy()).unwrap_or_default();
            item.replace_range(q.start - 1..q.end + 1, &whole);
        }
    }
    Ok(item)
}
