use fontdue::{
    Font, FontSettings,
    layout::{CoordinateSystem, GlyphPosition, Layout, TextStyle},
};
use lru::LruCache;
use origami_lang::{Clip, Kind};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    num::NonZeroUsize,
    os::unix::fs::MetadataExt,
    sync::{Arc, LazyLock, Mutex},
};
use ttf_parser::Face;

const SPARE: &str = "/System/Library/Fonts/Supplemental/Arial Unicode.ttf";

type Kept = (Arc<Font>, BTreeSet<char>);

static FONTS: LazyLock<Mutex<LruCache<Option<(u64, u64)>, Kept>>> =
    LazyLock::new(|| Mutex::new(LruCache::new(NonZeroUsize::new(16).unwrap())));

fn few(mut data: Vec<u8>, asked: &BTreeSet<char>) -> Option<Font> {
    let (mut map, mut fits) = (BTreeMap::new(), true);
    let face = Face::parse(&data, 0).ok()?;
    for sub in face.tables().cmap.iter().flat_map(|t| t.subtables) {
        sub.codepoints(|cp| {
            if let (Some(g), Some(c)) = (sub.glyph_index(cp).filter(|g| g.0 > 0), char::from_u32(cp)) {
                fits &= g.0 < face.number_of_glyphs();
                if asked.contains(&c) {
                    map.insert(cp, g.0 as u32);
                }
            }
        });
    }
    let at = if data.starts_with(b"ttcf") {
        u32::from_be_bytes(data[12..16].try_into().unwrap()) as usize
    } else {
        0
    };
    let mut rows = (0..u16::from_be_bytes([data[at + 4], data[at + 5]]) as usize).map(|i| at + 12 + 16 * i);
    if let Some(row) = rows.find(|r| &data[*r..*r + 4] == b"cmap") {
        let (n, to) = (map.len() as u32, data.len() as u32);
        let head = [1, 0x3_000a, 12, 0xc_0000, 16 + 12 * n, 0, n];
        let groups = map.into_iter().flat_map(|(cp, g)| [cp, cp, g]);
        data.extend(head.into_iter().chain(groups).flat_map(u32::to_be_bytes));
        data[row + 8..row + 12].copy_from_slice(&to.to_be_bytes());
        data[row + 12..row + 16].copy_from_slice(&(28 + 12 * n).to_be_bytes());
    }
    let settings = FontSettings {
        load_substitutions: false,
        ..Default::default()
    };
    Font::from_bytes(data, settings).ok().filter(|_| fits)
}

fn face(path: &str, text: &str) -> Arc<Font> {
    let id = fs::metadata(path)
        .ok()
        .filter(|m| m.is_file() && m.len() < 1 << 27)
        .map(|m| (m.dev(), m.ino()));
    let plain = "/System/Library/Fonts/HelveticaNeue.ttc";
    let mut fonts = FONTS.lock().unwrap();
    let mut asked = fonts.get(&id).map_or_else(|| (' '..='~').collect(), |f| f.1.clone());
    if let Some(f) = fonts.get(&id).filter(|_| text.chars().all(|c| asked.contains(&c))) {
        return f.0.clone();
    }
    asked.extend(text.chars());
    let load = |p: &str| few(fs::read(p).ok()?, &asked).map(Arc::new);
    let font = id.and_then(|_| load(path)).or_else(|| load(plain)).unwrap();
    fonts.put(id, (font.clone(), asked));
    font
}

fn lacks(font: &Font, text: &str) -> String {
    text.chars().filter(|ch| font.lookup_glyph_index(*ch) == 0).collect()
}

pub fn learn(all: &[Clip]) {
    let mut said: BTreeMap<&str, String> = BTreeMap::new();
    for c in all.iter().filter(|c| c.kind == Kind::Text) {
        *said.entry(&c.font).or_default() += &c.src;
    }
    let odd: String = said.iter().map(|(font, text)| lacks(&face(font, text), text)).collect();
    if !odd.is_empty() {
        face(SPARE, &odd);
    }
}

pub fn tone(s: &str) -> Option<[u8; 4]> {
    let hex = s.strip_prefix('#').unwrap_or(s);
    let wide: String = match hex.len() {
        3 | 4 => hex.chars().flat_map(|c| [c, c]).collect(),
        _ => hex.into(),
    };
    let v = u32::from_str_radix(&wide, 16)
        .ok()
        .filter(|_| !wide.starts_with('+'))?
        .to_be_bytes();
    match wide.len() {
        6 => Some([v[1], v[2], v[3], 255]),
        8 => Some(v),
        _ => None,
    }
}

pub fn rgba(s: &str) -> [u8; 4] {
    tone(s).unwrap_or([0, 0, 0, 255])
}

pub fn flat(color: &str, n: usize) -> Vec<u8> {
    let [r, g, b, a] = rgba(color);
    [b, g, r, a].repeat(n)
}

fn over(d: &mut [u8], s: &[u8]) {
    let (sa, da) = (s[3] as f64 / 255., d[3] as f64 / 255.);
    let a = sa + da * (1. - sa);
    for i in 0..3 {
        d[i] = ((s[i] as f64 * sa + d[i] as f64 * da * (1. - sa)) / a.max(1e-9)).round() as u8;
    }
    d[3] = (a * 255.).round() as u8;
}

pub struct Glyph {
    pub i: usize,
    pub x: usize,
    pub y: usize,
    pub w: usize,
    pub h: usize,
    pub px: Arc<Vec<u8>>,
}

pub fn glyphs(c: &Clip, k: f64, ink: bool) -> (Vec<Glyph>, usize, usize) {
    let mut layout = Layout::new(CoordinateSystem::PositiveYDown);
    let (main, size) = (face(&c.font, &c.src), c.size * c.scale.max() * k);
    let odd = lacks(&main, &c.src);
    let fonts: Vec<Arc<Font>> = [main].into_iter().chain((!odd.is_empty()).then(|| face(SPARE, &odd))).collect();
    let pick = |ch| (fonts[0].lookup_glyph_index(ch) == 0 && fonts.get(1).is_some_and(|f| f.lookup_glyph_index(ch) != 0)) as usize;
    let mut runs: Vec<(usize, usize)> = vec![];
    for (i, ch) in c.src.char_indices() {
        if runs.last().is_none_or(|r| r.1 != pick(ch)) {
            runs.push((i, pick(ch)));
        }
    }
    for (n, &(a, f)) in runs.iter().enumerate() {
        let b = runs.get(n + 1).map_or(c.src.len(), |r| r.0);
        layout.append(&fonts, &TextStyle::with_user_data(&c.src[a..b], size as f32, f, a));
    }
    let rows: Vec<(usize, usize)> = layout.lines().into_iter().flatten().map(|l| (l.glyph_start, l.glyph_end)).collect();
    let wide = |r: &(usize, usize)| {
        let row = layout.glyphs().get(r.0..=r.1).into_iter().flatten();
        row.map(|g| g.x as usize + g.width).max().unwrap_or(0)
    };
    let widths: Vec<usize> = rows.iter().map(wide).collect();
    let (w, [r, g, b, a]) = (widths.iter().copied().max().unwrap_or(0), rgba(&c.color));
    let (lean, pad) = (
        ["left", "", "right"].iter().position(|a| *a == c.align).unwrap_or(1),
        if c.background.is_empty() {
            (0, 0)
        } else {
            ((size * 0.3) as usize, (size * 0.12) as usize)
        },
    );
    let starts: Vec<usize> = c.src.char_indices().map(|(i, _)| i).collect();
    let glyph = |(n, p): (usize, &GlyphPosition<usize>)| Glyph {
        i: starts.partition_point(|i| *i < p.user_data + p.byte_offset),
        x: p.x as usize + pad.0 + widths.get(rows.partition_point(|r| r.1 < n)).map_or(0, |rw| (w - rw) * lean / 2),
        y: p.y as usize + pad.1,
        w: p.width,
        h: p.height,
        px: Arc::new(
            ink.then(|| fonts[p.font_index].rasterize_config(p.key).1)
                .into_iter()
                .flatten()
                .flat_map(|v| [b, g, r, (v as u32 * a as u32 / 255) as u8])
                .collect(),
        ),
    };
    (
        layout.glyphs().iter().enumerate().map(glyph).collect(),
        w + 2 * pad.0,
        layout.height().ceil() as usize + 2 * pad.1,
    )
}

pub fn raster(c: &Clip, k: f64) -> (Vec<u8>, usize, usize) {
    let (glyphs, w, h) = glyphs(c, k, true);
    let mut px = flat(&c.background, w * h);
    if c.background.is_empty() {
        px.fill(0);
    }
    for g in glyphs.into_iter().filter(|g| g.w > 0) {
        for (i, s) in g.px.chunks_exact(4).enumerate() {
            let (x, y) = (g.x + i % g.w, g.y + i / g.w);
            if x < w && y < h {
                over(&mut px[(y * w + x) * 4..][..4], s);
            }
        }
    }
    (px, w, h)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Hex colours with or without transparency are read correctly and anything else rejected, and a
    // see-through colour drawn over another mixes the two properly.
    #[test]
    fn colours_carry_alpha() {
        let all = [
            "#fff",
            "#000000",
            "#f80",
            "#f808",
            "#ff8800",
            "#ff880080",
            "ff8800",
            "red",
            "#12",
            "",
        ]
        .map(tone);
        let (o, half) = ([255, 136, 0, 255], [255, 136, 0, 136]);
        assert_eq!(all[..5], [[255; 4], [0, 0, 0, 255], o, half, o].map(Some));
        assert_eq!(all[5..], [Some([255, 136, 0, 128]), Some(o), None, None, None]);
        assert_eq!((rgba("red"), flat("#0008", 2)), ([0, 0, 0, 255], vec![0, 0, 0, 136, 0, 0, 0, 136]));
        let mut d = [0, 0, 0, 128];
        over(&mut d, &[255, 255, 255, 255]);
        assert_eq!(d, [255; 4]);
        over(&mut d, &[9, 9, 9, 0]);
        assert_eq!(d, [255; 4]);
        let mut clear = [7, 7, 7, 0];
        over(&mut clear, &[10, 20, 30, 51]);
        assert_eq!(clear, [10, 20, 30, 51]);
    }

    // The default font should draw accented letters as themselves, and a letter it lacks (Chinese)
    // should be drawn from a second font, with every glyph still pointing at its own character.
    #[test]
    fn accents_and_fallback() {
        let c = Clip {
            src: "eé日b".into(),
            size: 50.,
            ..crate::tests::clip("text", "")
        };
        let (g, ..) = glyphs(&c, 1., true);
        let wide = face(SPARE, "日").metrics('日', 50.);
        assert_eq!(g.iter().map(|g| g.i).collect::<Vec<_>>(), [0, 1, 2, 3]);
        assert!(g[1].w == g[0].w && g[1].h > g[0].h);
        assert_eq!((g[2].w, g[2].h), (wide.width, wide.height));
    }

    // A control character in a text, such as a bell or an escape, takes no room and draws nothing, and
    // never stops the drawing.
    #[test]
    fn control_characters_draw_nothing() {
        let text = |src: &str| {
            raster(
                &Clip {
                    src: src.into(),
                    ..crate::tests::clip("text", "")
                },
                1.,
            )
        };
        for odd in ["x\u{1}", "x\u{7}", "x\u{1b}", "x\u{7f}"] {
            assert_eq!(text(odd), text("x"), "{odd:?}");
        }
    }

    // A font named through different spellings of its path is read and kept once, and a missing font
    // falls back to the default one.
    #[test]
    fn fonts_are_kept_once() {
        let _tidy = crate::tests::TIDY.read();
        let (bold, spelled) = (
            "/System/Library/Fonts/Supplemental/Georgia Bold.ttf",
            "/System/Library/Fonts//Supplemental/./Georgia Bold.ttf",
        );
        assert!(Arc::ptr_eq(&face(bold, ""), &face(spelled, "")));
        let a = |path| face(path, "").metrics('a', 40.);
        assert_eq!([a("/nowhere.ttf"), a("")], [a("/System/Library/Fonts/HelveticaNeue.ttc"); 2]);
    }

    // A font is read only for the letters asked of it, texts measured together are all read at once, and
    // each letter is drawn exactly as the whole font draws it.
    #[test]
    fn fonts_read_what_is_asked() {
        let _tidy = crate::tests::TIDY.read();
        let path = "/System/Library/Fonts/Supplemental/Georgia.ttf";
        let whole = Font::from_bytes(fs::read(path).unwrap(), FontSettings::default()).unwrap();
        let few = face(path, "é");
        assert!(few.chars().len() < 100 && whole.chars().len() > 500 && !few.has_glyph('Ж'));
        let said = |src: &str| Clip {
            src: src.into(),
            font: path.into(),
            ..crate::tests::clip("text", "")
        };
        learn(&[said("Ж"), said("ω")]);
        let more = face(path, "Ж");
        assert!(Arc::ptr_eq(&more, &face(path, "éω")));
        for ch in "géЖω".chars() {
            assert_eq!(more.rasterize(ch, 40.), whole.rasterize(ch, 40.));
        }
    }

    // Titles in many different fonts keep only the 16 fonts used last read in memory, so trying font after
    // font for hours does not keep growing memory (a large font takes hundreds of megabytes once read).
    #[test]
    fn fonts_stay_bounded() {
        let _tidy = crate::tests::TIDY.write();
        let dir = fs::read_dir("/System/Library/Fonts/Supplemental")
            .unwrap()
            .flatten()
            .map(|e| e.path());
        let mut small: Vec<_> = dir
            .filter(|p| p.extension().is_some_and(|e| e == "ttf") && p.metadata().unwrap().len() < 200_000)
            .collect();
        small.sort();
        let names: Vec<String> = small.iter().take(24).map(|p| p.to_string_lossy().into()).collect();
        let last = names.iter().map(|n| face(n, "")).last().unwrap();
        assert!(names.len() == 24 && FONTS.lock().unwrap().len() <= 16 && Arc::ptr_eq(&last, &face(&names[23], "")));
    }
}
