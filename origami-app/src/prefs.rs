use crate::{crash, shelf};
use gpui::Keystroke;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, from_value, to_value};
use std::{collections::BTreeMap, fs, path::PathBuf, sync::atomic::Ordering::Relaxed};

pub const COMMANDS: [(&str, &str, &str, &str); 34] = [
    ("play", "Playback", "Play or pause", "space"),
    ("rewind", "Playback", "Jump back one second", "j"),
    ("stop", "Playback", "Stop", "k"),
    ("faster", "Playback", "Play, then faster", "l"),
    ("back", "Playback", "Step one frame back", "left"),
    ("forward", "Playback", "Step one frame forward", "right"),
    ("start", "Playback", "Go to the start", "home"),
    ("finish", "Playback", "Go to the end", "end"),
    ("previous", "Playback", "Go to the previous cut", "up"),
    ("next", "Playback", "Go to the next cut", "down"),
    ("full", "Playback", "Full-screen preview", "f"),
    ("split", "Timeline", "Split at playhead", "s"),
    ("head", "Timeline", "Trim start to playhead", ""),
    ("tail", "Timeline", "Trim end to playhead", ""),
    ("delete", "Timeline", "Delete clip", "backspace"),
    ("ripple", "Timeline", "Delete clip and close the gap", "shift-backspace"),
    ("type", "Timeline", "Type tool", "t"),
    ("rectangle", "Timeline", "Rectangle tool", "r"),
    ("comment", "Timeline", "Comment tool", "c"),
    ("duplicate", "Timeline", "Duplicate clip", "cmd-d"),
    ("dissolve", "Timeline", "Dissolve into next clip", "cmd-t"),
    ("save", "Editor", "Save", "cmd-s"),
    ("find", "Editor", "Find in script", "cmd-f"),
    ("fold", "Editor", "Fold at caret", "alt-cmd-["),
    ("unfold", "Editor", "Unfold at caret", "alt-cmd-]"),
    ("bigger", "Editor", "Bigger code text", "cmd-="),
    ("smaller", "Editor", "Smaller code text", "cmd--"),
    ("reset", "Editor", "Reset layout and text size", "cmd-0"),
    ("new", "App", "New project", "cmd-n"),
    ("open", "App", "Open\u{2026}", "cmd-o"),
    ("import", "App", "Import\u{2026}", "cmd-i"),
    ("export", "App", "Export\u{2026}", "shift-cmd-e"),
    ("history", "App", "History\u{2026}", "cmd-y"),
    ("settings", "App", "Settings\u{2026}", "cmd-,"),
];

pub const TAKEN: [(&str, &str); 13] = [
    ("cmd-q", "Quit"),
    ("cmd-h", "Hide"),
    ("alt-cmd-h", "Hide Others"),
    ("cmd-w", "Close Window"),
    ("cmd-m", "Minimize"),
    ("cmd-z", "Undo"),
    ("shift-cmd-z", "Redo"),
    ("cmd-x", "Cut"),
    ("cmd-c", "Copy"),
    ("cmd-v", "Paste"),
    ("alt-cmd-v", "Paste look"),
    ("cmd-a", "Select All"),
    ("cmd-g", "Find Next"),
];

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    pub updates: bool,
    pub folder: String,
    pub fps: u32,
    pub layout: bool,
    pub window: (f32, f32),
    pub spot: Option<(f32, f32)>,
    pub side: f32,
    pub panel: bool,
    pub dock: f32,
    pub vim: bool,
    pub font: f32,
    pub tab: usize,
    pub numbers: bool,
    pub complete: bool,
    pub fold: bool,
    pub snap: bool,
    pub looping: bool,
    pub pans: bool,
    pub thumbs: bool,
    pub waves: bool,
    pub text: f64,
    pub quality: String,
    pub proxy: bool,
    pub cache: usize,
    pub output: String,
    pub mic: String,
    pub codec: usize,
    pub grade: u8,
    pub height: u32,
    pub audio: bool,
    pub ffmpeg: String,
    pub reload: bool,
    pub merge: bool,
    pub history: u64,
    pub port: u16,
    pub keys: BTreeMap<String, String>,
    pub swatches: Vec<u32>,
    pub assets: usize,
    pub controls: BTreeMap<String, bool>,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            updates: true,
            folder: String::new(),
            fps: 30,
            layout: true,
            window: (1512., 900.),
            spot: None,
            side: 520.,
            panel: true,
            dock: 214.,
            vim: false,
            font: 13.,
            tab: 2,
            numbers: true,
            complete: true,
            fold: true,
            snap: true,
            looping: false,
            pans: false,
            thumbs: true,
            waves: true,
            text: 3.,
            quality: "auto".into(),
            proxy: true,
            cache: 0,
            output: String::new(),
            mic: String::new(),
            codec: 0,
            grade: 80,
            height: 0,
            audio: true,
            ffmpeg: String::new(),
            reload: true,
            merge: true,
            history: 50,
            port: 47600,
            keys: BTreeMap::new(),
            swatches: vec![],
            assets: 0,
            controls: BTreeMap::new(),
        }
    }
}

pub fn file() -> PathBuf {
    let home = crash::home();
    #[cfg(test)]
    let home = home.join(format!("{:?}", std::thread::current().id()));
    home.join("Library/Application Support/Origami/settings.json")
}

pub fn chord(k: &Keystroke) -> String {
    let m = k.modifiers;
    let held = [(m.control, "ctrl-"), (m.alt, "alt-"), (m.shift, "shift-"), (m.platform, "cmd-")];
    held.iter().filter(|h| h.0).map(|h| h.1).chain([k.key.as_str()]).collect()
}

pub fn chorded(key: &str) -> bool {
    key.contains("cmd-")
}

pub fn caps(key: &str) -> Vec<String> {
    let cap = |part: &str| match part {
        "cmd" => "\u{2318}".into(),
        "alt" => "\u{2325}".into(),
        "shift" => "\u{21e7}".into(),
        "ctrl" => "\u{2303}".into(),
        "space" => "Space".into(),
        "backspace" => "\u{232b}".into(),
        "delete" => "\u{2326}".into(),
        "left" => "\u{2190}".into(),
        "right" => "\u{2192}".into(),
        "up" => "\u{2191}".into(),
        "down" => "\u{2193}".into(),
        "home" => "Home".into(),
        "end" => "End".into(),
        "enter" => "\u{21b5}".into(),
        "tab" => "\u{21e5}".into(),
        part if chorded(key) => part.to_uppercase(),
        part => part.to_string(),
    };
    match key.strip_suffix("--") {
        Some(held) => held.split('-').map(cap).chain(["-".to_string()]).collect(),
        None if chorded(key) || key.starts_with("shift-") => key.split('-').map(cap).collect(),
        None => vec![cap(key)],
    }
}

impl Prefs {
    fn read(text: &str) -> Option<Self> {
        let told: Map<String, Value> = serde_json::from_str(text).ok()?;
        let mut kept = to_value(Self::default()).ok()?;
        for (name, value) in told {
            let mut tried = kept.clone();
            tried[&name] = value;
            if from_value::<Self>(tried.clone()).is_ok() {
                kept = tried;
            }
        }
        let mut p: Self = from_value(kept).ok()?;
        p.font = p.font.clamp(9., 28.);
        p.tab = p.tab.clamp(1, 8);
        p.fps = p.fps.clamp(1, 240);
        p.text = p.text.clamp(0.5, 60.);
        p.port = p.port.max(1024);
        (p.side, p.dock) = (p.side.max(260.), p.dock.max(70.));
        p.history = p.history.clamp(1, 4096);
        p.keys.retain(|id, _| COMMANDS.iter().any(|c| c.0 == id));
        Some(p)
    }

    pub fn disk() -> Option<Self> {
        Self::read(&origami_lang::load(&file()).ok()?)
    }

    pub fn load() -> Self {
        let Ok(text) = origami_lang::load(&file()) else {
            return Self::default();
        };
        Self::read(&text).unwrap_or_else(|| {
            let _ = fs::rename(file(), file().with_extension("broken.json"));
            Self::default()
        })
    }

    pub fn moved(&self) -> Option<String> {
        let told = |c: &(&str, &str, &str, &str)| match self.key(c.0) {
            "" => format!("{} not set", c.2.trim_end_matches('\u{2026}')),
            key => format!("{} {}", c.2.trim_end_matches('\u{2026}'), caps(key).concat()),
        };
        let all: Vec<String> = COMMANDS.iter().filter(|c| self.keys.contains_key(c.0)).map(told).collect();
        (!all.is_empty()).then(|| format!("changed in settings: {}", all.join("     ")))
    }

    pub fn save(&self) {
        let _ = file().parent().map(fs::create_dir_all);
        let _ = origami_lang::save(&file(), serde_json::to_string_pretty(self).unwrap_or_default());
    }

    pub fn apply(&self) {
        origami_engine::output(&self.output);
        shelf::CAP.store(self.history << 20, Relaxed);
    }

    pub fn key<'a>(&'a self, id: &str) -> &'a str {
        let default = COMMANDS.iter().find(|c| c.0 == id).map_or("", |c| c.3);
        let claimed = || self.keys.values().any(|k| k == default);
        match self.keys.get(id) {
            Some(key) => key,
            None if claimed() => "",
            None => default,
        }
    }

    pub fn said(&self, id: &str) -> String {
        match self.key(id) {
            key if key.chars().count() == 1 => key.to_uppercase(),
            key => caps(key).concat(),
        }
    }

    pub fn plain<'a>(&self, k: &'a str) -> &'a str {
        let plain = || COMMANDS.iter().filter(|c| !chorded(c.3));
        match plain().find(|c| !k.is_empty() && self.key(c.0) == k) {
            Some(c) if c.3.is_empty() => c.0,
            Some(c) => c.3,
            None if plain().any(|c| c.3 == k && self.keys.contains_key(c.0)) => "",
            None => k,
        }
    }

    pub fn orphan(&self, k: &Keystroke) -> bool {
        let pressed = chord(k);
        chorded(&pressed) && COMMANDS.iter().any(|c| c.3 == pressed && self.keys.contains_key(c.0))
    }

    pub fn holder(&self, id: &str, key: &str) -> Option<&'static str> {
        let taken = TAKEN.iter().find(|t| t.0 == key).map(|t| t.1);
        let held = COMMANDS.iter().find(|c| c.0 != id && self.key(c.0) == key).map(|c| c.2);
        taken.or(held)
    }

    pub fn assign(&mut self, id: &str, key: &str) {
        let held = |c: &&(&str, &str, &str, &str)| c.0 != id && !key.is_empty() && self.key(c.0) == key;
        let others: Vec<_> = COMMANDS.iter().filter(held).collect();
        for other in others {
            match other.3.is_empty() {
                true => drop(self.keys.remove(other.0)),
                false => drop(self.keys.insert(other.0.into(), String::new())),
            }
        }
        match COMMANDS.iter().any(|c| c.0 == id && c.3 == key) {
            true => drop(self.keys.remove(id)),
            false => drop(self.keys.insert(id.into(), key.into())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // an old or hand-edited settings file keeps what it names and uses defaults for the rest,
    // and out-of-range numbers are pulled back in
    #[test]
    fn reads_partial_and_odd_files() {
        let some = Prefs::read(r#"{ "vim": true, "tab": 4, "keys": { "save": "cmd-e" } }"#).unwrap();
        assert!(some.vim && some.tab == 4 && some.numbers && some.font == 13. && some.port == 47600);
        assert_eq!((some.key("save"), some.key("find")), ("cmd-e", "cmd-f"));
        let odd = Prefs::read(r#"{ "font": 400, "port": 80, "fps": 0, "side": 50, "dock": -5 }"#).unwrap();
        assert_eq!((odd.font, odd.port, odd.fps, odd.side, odd.dock), (28., 1024, 1, 260., 70.));
        let part = Prefs::read(r#"{ "vim": "yes", "tab": 8, "later": 1, "spot": [10, 20] }"#).unwrap();
        assert_eq!((part.vim, part.tab, part.spot), (false, 8, Some((10., 20.))));
        let odd = Prefs::read(r#"{ "tab": 8, "controls": { "blur": "yes" } }"#).unwrap();
        assert!(odd.tab == 8 && odd.controls.is_empty());
        let kept = Prefs::read(r#"{ "controls": { "blur": true, "gone": true } }"#).unwrap();
        assert!(kept.controls["blur"] && kept.controls["gone"]);
        assert!(Prefs::read("not json").is_none() && Prefs::read("[1]").is_none());
    }

    // the help sheet lists every shortcut changed in settings
    #[test]
    fn help_names_changed_keys() {
        let mut p = Prefs::default();
        assert_eq!(p.moved(), None);
        p.assign("split", "t");
        p.assign("export", "shift-cmd-x");
        let said = "changed in settings: Split at playhead t     Type tool not set     Export \u{21e7}\u{2318}X";
        assert_eq!(p.moved().as_deref(), Some(said));
    }

    // a key someone gave to a command before Origami had a use for it stays with that command
    #[test]
    fn older_choices_keep_their_keys() {
        let p = Prefs::read(r#"{ "keys": { "split": "home" } }"#).unwrap();
        assert_eq!((p.key("split"), p.key("start"), p.key("finish")), ("home", "", "end"));
        assert_eq!((p.plain("home"), p.plain("end")), ("s", "end"));
        assert_eq!(p.holder("finish", "home"), Some("Split at playhead"));
    }

    // a settings file that still names a command Origami no longer has opens as before, and the key it held is free
    #[test]
    fn removed_commands_are_dropped() {
        let p = Prefs::read(r#"{ "tab": 4, "keys": { "cut": "cmd-i", "blade": "", "save": "cmd-e" } }"#).unwrap();
        assert_eq!((p.tab, p.key("import"), p.key("save")), (4, "cmd-i", "cmd-e"));
        assert_eq!(p.keys.len(), 1);
    }

    // giving a command a key that another command has takes it from that command,
    // and setting a key back to its default forgets the change
    #[test]
    fn keys_move_between_commands() {
        let mut p = Prefs::default();
        assert_eq!(
            (p.holder("split", "t"), p.holder("save", "cmd-q")),
            (Some("Type tool"), Some("Quit"))
        );
        assert_eq!((p.holder("split", "s"), p.holder("split", "p")), (None, None));
        p.assign("split", "t");
        assert_eq!((p.key("split"), p.key("type")), ("t", ""));
        assert_eq!(
            (p.plain("t"), p.plain("s"), p.plain("space"), p.plain("x")),
            ("s", "", "space", "x")
        );
        p.assign("type", "t");
        p.assign("split", "s");
        assert!(p.keys.is_empty());
        let save = Keystroke::parse("cmd-s").unwrap();
        assert!(!p.orphan(&save));
        p.assign("save", "shift-cmd-s");
        assert!(p.orphan(&save) && chord(&Keystroke::parse("shift-cmd-s").unwrap()) == "shift-cmd-s");
        assert_eq!(caps("alt-cmd-["), ["\u{2325}", "\u{2318}", "["]);
        assert_eq!(
            (caps("cmd--"), caps("space"), caps("D")),
            (
                vec!["\u{2318}".to_string(), "-".into()],
                vec!["Space".to_string()],
                vec!["D".to_string()]
            )
        );
    }

    // the two trims start without a key and say so nowhere as a change; each takes any single key, also one swapped with the
    // other or taken from split, and losing it or a reset leaves it empty again without touching other commands
    #[test]
    fn trims_start_without_a_key() {
        let mut p = Prefs::default();
        assert_eq!((p.key("head"), p.key("tail"), p.said("head").as_str()), ("", "", ""));
        assert_eq!((p.plain("q"), p.plain("w"), p.plain("")), ("q", "w", ""));
        assert_eq!((p.holder("split", "q"), p.holder("split", "w")), (None, None));
        p.assign("head", "q");
        p.assign("tail", "w");
        assert_eq!((p.plain("q"), p.plain("w"), p.plain("s")), ("head", "tail", "s"));
        assert_eq!(p.holder("split", "q"), Some("Trim start to playhead"));
        p.assign("head", "w");
        assert_eq!((p.plain("q"), p.plain("w"), p.key("tail")), ("q", "head", ""));
        assert!(!p.keys.contains_key("tail"));
        p.assign("tail", "q");
        assert_eq!((p.plain("q"), p.plain("w")), ("tail", "head"));
        p.assign("split", "w");
        assert_eq!((p.plain("w"), p.plain("s"), p.key("head")), ("s", "", ""));
        p.assign("head", "s");
        assert_eq!((p.plain("w"), p.plain("s")), ("s", "head"));
        p.assign("play", "s");
        p.assign("split", "s");
        p.assign("head", "x");
        p.assign("head", "");
        assert_eq!((p.key("play"), p.key("tail"), p.keys.contains_key("head")), ("", "q", false));
        p.assign("tail", "");
        p.assign("play", "space");
        assert!(p.keys.is_empty() && p.moved().is_none());
        let mut lent = Prefs::read(r#"{ "keys": { "play": "s" } }"#).unwrap();
        lent.assign("head", "");
        assert!(!lent.keys.contains_key("split"));
        let old = Prefs::read(r#"{ "keys": { "split": "q" } }"#).unwrap();
        assert_eq!((old.plain("q"), old.plain("s"), old.key("head"), old.keys.len()), ("s", "", "", 1));
    }
}
