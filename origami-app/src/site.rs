use crate::{Origami, clip::set, keys::secs};
use origami_lang::Clip;

fn turn(op: &str, old: &str, new: &str) -> String {
    let (was, by) = (old.trim(), new.parse::<f64>().unwrap_or(0.));
    let plain = was.chars().all(|c| c.is_alphanumeric() || "_$.".contains(c));
    match secs(was.trim_matches(['"', '\''])).or(Some(0.).filter(|_| was.is_empty())) {
        _ if op != "shift" => new.into(),
        Some(t) => Some(format!("{:.4}", t + by)).filter(|s| s.parse() != Ok(0.)).unwrap_or_default(),
        None if plain => format!("{was} {} {:.4}", if by < 0. { '-' } else { '+' }, by.abs()),
        None => format!("({was}) {} {:.4}", if by < 0. { '-' } else { '+' }, by.abs()),
    }
}

impl Origami {
    pub fn retime(&mut self, c: &Clip, verb: &str, edits: &[(&str, String)]) {
        let Some((c, ..)) = self.used(c.clone(), verb).filter(|_| !edits.is_empty()) else {
            return;
        };
        for (op, new) in edits {
            set(&mut self.lines, c.line, op, |old| turn(op, old, new));
        }
    }
}
