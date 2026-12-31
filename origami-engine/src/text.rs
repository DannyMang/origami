use fontdue::{
    Font, FontSettings, Metrics,
    layout::{CoordinateSystem, GlyphPosition, Layout, LayoutSettings, TextStyle},
};
use lru::LruCache;
use origami_lang::{Clip, Kind};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    num::NonZeroUsize,
    os::unix::fs::MetadataExt,
    sync::{Arc, LazyLock, Mutex},
};
use ttf_parser::{Face, GlyphId, OutlineBuilder, PlatformId, cmap};

pub const LARGEST_FONT: u64 = 1 << 27;
const SPARE: &str = "/System/Library/Fonts/Supplemental/Arial Unicode.ttf";
const PLAIN: &str = "/System/Library/Fonts/HelveticaNeue.ttc";
const TYPED: [char; 7] = ['\n', '\r', '\u{b}', '\u{c}', '\u{85}', '\u{2028}', '\u{2029}'];

type Edges = HashMap<u16, Vec<Vec<(f64, f64)>>>;
type Type = (Arc<Font>, Option<Arc<Edges>>);
type Kept = (Type, BTreeSet<char>, HashMap<u64, (usize, usize)>);
type Id = Option<(u64, u64, u32)>;

static FILES: LazyLock<Mutex<HashMap<String, Option<(u64, u64)>>>> = LazyLock::new(Mutex::default);
static FONTS: LazyLock<Mutex<LruCache<Id, Kept>>> = LazyLock::new(|| Mutex::new(LruCache::new(NonZeroUsize::new(16).unwrap())));

struct Pen(f64, Vec<Vec<(f64, f64)>>);

impl Pen {
    fn last(&self) -> (f64, f64) {
        self.1.last().and_then(|line| line.last()).copied().unwrap_or_default()
    }

    fn add(&mut self, p: (f64, f64)) {
        if let Some(line) = self.1.last_mut() {
            line.push(p);
        }
    }

    fn bend(&mut self, b: (f64, f64), c: (f64, f64), d: (f64, f64)) {
        let a = self.last();
        let off = |a: (f64, f64), b: (f64, f64), c: (f64, f64)| (a.0 - 2. * b.0 + c.0).hypot(a.1 - 2. * b.1 + c.1);
        let n = (0.75 * 4096. * off(a, b, c).max(off(b, c, d))).sqrt().ceil().clamp(1., 32.) as usize;
        for t in (1..=n).map(|i| i as f64 / n as f64) {
            let s = 1. - t;
            let mix = |a: f64, b: f64, c: f64, d: f64| s * s * s * a + 3. * s * s * t * b + 3. * s * t * t * c + t * t * t * d;
            self.add((mix(a.0, b.0, c.0, d.0), mix(a.1, b.1, c.1, d.1)));
        }
    }

    fn em(&self, x: f32, y: f32) -> (f64, f64) {
        (x as f64 / self.0, y as f64 / self.0)
    }
}

impl OutlineBuilder for Pen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.1.push(vec![self.em(x, y)]);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.add(self.em(x, y));
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let (a, b, c) = (self.last(), self.em(x1, y1), self.em(x, y));
        let near = |a: (f64, f64)| ((a.0 + 2. * b.0) / 3., (a.1 + 2. * b.1) / 3.);
        self.bend(near(a), near(c), c);
    }

    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.bend(self.em(x1, y1), self.em(x2, y2), self.em(x, y));
    }

    fn close(&mut self) {
        if let Some(first) = self.1.last().map(|line| line[0]) {
            self.add(first);
        }
    }
}

fn edges(face: &Face, all: impl Iterator<Item = u16>) -> Edges {
    let one = |g| {
        let mut pen = Pen(face.units_per_em() as f64, vec![]);
        face.outline_glyph(GlyphId(g), &mut pen);
        (g, pen.1)
    };
    all.map(one).collect()
}

fn mapped(cmap: Option<cmap::Table>, asked: &BTreeSet<char>, glyphs: u16) -> Option<BTreeMap<u32, u32>> {
    let (mut map, mut fits) = (BTreeMap::new(), true);
    let all: Vec<_> = cmap.iter().flat_map(|t| t.subtables).collect();
    let unicode = all.iter().any(|s| s.is_unicode());
    let symbol = all.iter().filter(|s| s.platform_id == PlatformId::Windows && s.encoding_id == 0);
    let mac = all.iter().filter(|s| s.platform_id == PlatformId::Macintosh);
    for (sub, wide) in symbol
        .chain(all.iter().filter(|s| s.is_unicode()))
        .map(|s| (s, true))
        .chain(mac.map(|s| (s, false)))
    {
        sub.codepoints(|cp| {
            let c = char::from_u32(cp).filter(|c| wide || !unicode || c.is_ascii());
            if let (Some(g), Some(c)) = (sub.glyph_index(cp).filter(|g| g.0 > 0), c) {
                fits &= g.0 < glyphs;
                if asked.contains(&c) && (wide || !map.contains_key(&cp)) {
                    map.insert(cp, g.0 as u32);
                }
            }
        });
    }
    fits.then_some(map)
}

fn few(mut data: Vec<u8>, at: u32, asked: &BTreeSet<char>, lined: bool) -> Option<Type> {
    let face = Face::parse(&data, at).ok()?;
    let map = mapped(face.tables().cmap, asked, face.number_of_glyphs())?;
    let edges = lined.then(|| Arc::new(edges(&face, map.values().map(|g| *g as u16).chain([0]))));
    let from = if data.starts_with(b"ttcf") {
        let row = 12 + 4 * at as usize;
        u32::from_be_bytes(data[row..row + 4].try_into().unwrap()) as usize
    } else {
        0
    };
    let mut rows = (0..u16::from_be_bytes([data[from + 4], data[from + 5]]) as usize).map(|i| from + 12 + 16 * i);
    if let Some(row) = rows.find(|r| &data[*r..*r + 4] == b"cmap") {
        let (n, to) = (map.len() as u32, data.len() as u32);
        let head = [1, 0x3_000a, 12, 0xc_0000, 16 + 12 * n, 0, n];
        let groups = map.into_iter().flat_map(|(cp, g)| [cp, cp, g]);
        data.extend(head.into_iter().chain(groups).flat_map(u32::to_be_bytes));
        data[row + 8..row + 12].copy_from_slice(&to.to_be_bytes());
        data[row + 12..row + 16].copy_from_slice(&(28 + 12 * n).to_be_bytes());
    }
    let settings = FontSettings {
        collection_index: at,
        load_substitutions: false,
        ..Default::default()
    };
    Some((Arc::new(Font::from_bytes(data, settings).ok()?), edges))
}

fn face(path: &str, at: u32, text: &str, lined: bool) -> Option<Type> {
    found(path, at, text, lined, PLAIN)
}

fn id(path: &str, at: u32) -> Id {
    let mut files = FILES.lock().unwrap();
    if let Some(file) = files.get(path) {
        return file.map(|(dev, ino)| (dev, ino, at));
    }
    let meta = fs::metadata(path).ok().filter(|m| m.is_file() && m.len() < LARGEST_FONT);
    let file = meta.map(|m| (m.dev(), m.ino()));
    files.insert(path.into(), file);
    file.map(|(dev, ino)| (dev, ino, at))
}

pub fn recheck() {
    FILES.lock().unwrap().clear();
}

fn found(path: &str, at: u32, text: &str, lined: bool, plain: &str) -> Option<Type> {
    let seen = id(path, at);
    let mut fonts = FONTS.lock().unwrap();
    let holds = |f: &&Kept| (!lined || f.0.1.is_some()) && text.chars().all(|c| f.1.contains(&c));
    if let Some(f) = fonts.get(&seen).filter(holds) {
        return Some(f.0.clone());
    }
    FILES.lock().unwrap().remove(path);
    let id = id(path, at);
    let (mut asked, had) = fonts
        .get(&id)
        .map_or_else(|| ((' '..='~').chain(['\n']).collect(), false), |f| (f.1.clone(), f.0.1.is_some()));
    drop(fonts);
    asked.extend(text.chars());
    let load = |p: &str, at| few(fs::read(p).ok()?, at, &asked, lined || had);
    let vetted = id.filter(|_| origami_lang::vet(path, at, asked.iter().collect(), lined || had));
    let font = vetted.and_then(|_| load(path, at)).or_else(|| load(plain, 0))?;
    FONTS.lock().unwrap().put(id, (font.clone(), asked, HashMap::new()));
    Some(font)
}

pub fn fontless(all: &[Clip]) -> Option<String> {
    recheck();
    let bare = all
        .iter()
        .any(|c| c.kind == Kind::Text && face(&c.font, c.face, "", false).is_none());
    bare.then(|| format!("text cannot be drawn: the system font {PLAIN} is missing or unreadable"))
}

fn lacks(font: &Font, text: &str) -> String {
    text.chars().filter(|ch| font.lookup_glyph_index(*ch) == 0).collect()
}

pub fn learn(all: &[Clip]) {
    recheck();
    let mut said: BTreeMap<(&str, u32), (String, bool)> = BTreeMap::new();
    for c in all.iter().filter(|c| c.kind == Kind::Text) {
        let (text, lined) = said.entry((&c.font, c.face)).or_default();
        *text += &c.src;
        *lined |= !c.outline.is_empty();
    }
    let odd: String = said
        .iter()
        .filter_map(|((font, at), (text, lined))| Some(lacks(&face(font, *at, text, *lined)?.0, text)))
        .collect();
    if !odd.is_empty() {
        face(SPARE, 0, &odd, said.values().any(|s| s.1));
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

#[cfg(test)]
thread_local!(pub static LAID: std::cell::Cell<usize> = const { std::cell::Cell::new(0) });

fn laid(
    c: &Clip,
    k: f64,
    mut make: impl FnMut(usize, (usize, usize), (&Font, Option<&Edges>), &GlyphPosition<usize>) -> Glyph,
) -> (Vec<Glyph>, usize, usize) {
    #[cfg(test)]
    LAID.set(LAID.get() + 1);
    let mut layout = Layout::new(CoordinateSystem::PositiveYDown);
    let lined = !c.outline.is_empty();
    let Some(main) = face(&c.font, c.face, &c.src, lined) else {
        return (vec![], 0, 0);
    };
    let (odd, size) = (lacks(&main.0, &c.src), c.size * c.scale.max().max(0.) * k);
    let (fonts, edges): (Vec<Arc<Font>>, Vec<Option<Arc<Edges>>>) = [main]
        .into_iter()
        .chain(Some(&odd).filter(|o| !o.is_empty()).and_then(|o| face(SPARE, 0, o, lined)))
        .unzip();
    let pick = |ch| (fonts[0].lookup_glyph_index(ch) == 0 && fonts.get(1).is_some_and(|f| f.lookup_glyph_index(ch) != 0)) as usize;
    let mut runs: Vec<(usize, usize)> = vec![];
    for (i, ch) in c.src.char_indices() {
        if runs.last().is_none_or(|r| r.1 != pick(ch)) {
            runs.push((i, pick(ch)));
        }
    }
    let mut cuts = vec![];
    if c.wrap > 0. {
        let (edge, em) = (
            if c.background.is_empty() { 0. } else { (c.size * 0.3).floor() },
            fonts[0].units_per_em(),
        );
        let room = ((c.wrap - 2. * edge) * em as f64 / c.size) as f32;
        let typed = |at: usize| c.src[..at].ends_with(TYPED) || c.src[at..].starts_with(TYPED);
        let past = |at: usize| {
            c.src.len()
                - c.src[at..]
                    .trim_start_matches(|ch: char| ch.is_whitespace() && !TYPED.contains(&ch))
                    .len()
        };
        let adv = |ch: char| match ch.is_ascii_control() {
            true => 0.,
            false => fonts[pick(ch)].metrics(ch, em).advance_width.ceil(),
        };
        let mut row = |at: usize, max: f32| {
            layout.reset(&LayoutSettings {
                max_width: Some(max),
                ..Default::default()
            });
            let mut from = at;
            for (to, ch) in c.src[at..].char_indices().map(|(i, ch)| (at + i + ch.len_utf8(), ch)) {
                if to - from < 32 && to < c.src.len() && runs.binary_search_by_key(&to, |r| r.0).is_err() {
                    continue;
                }
                layout.append(&fonts, &TextStyle::with_user_data(&c.src[from..to], em, pick(ch), from));
                from = to;
                let lines = layout.lines()?;
                if let Some(g) = lines.get(1).and_then(|l| layout.glyphs().get(l.glyph_start)) {
                    return Some((g.user_data + g.byte_offset, lines[0].padding));
                }
            }
            None
        };
        let mut at = 0;
        while let Some((mut head, pad)) = row(at, room) {
            let word = c.src[head..]
                .char_indices()
                .try_fold(0., |sum, (i, ch)| match (ch.is_whitespace(), sum + adv(ch)) {
                    (true, _) => Err(Some(head + i)),
                    (false, sum) if sum > pad => Err(None),
                    (false, sum) => Ok(sum),
                });
            if let Some(word) = word.err().flatten().filter(|_| !typed(head)) {
                match row(at, room - pad + c.src[head..past(word)].chars().map(adv).sum::<f32>()) {
                    Some((far, _)) => head = head.max(far),
                    None => break,
                }
            }
            at = match typed(head) {
                true => head,
                false => past(head),
            };
            if !typed(at) {
                cuts.push(at);
            }
        }
        layout.reset(&LayoutSettings::default());
    }
    for (n, &(a, f)) in runs.iter().enumerate() {
        let (b, mut from) = (runs.get(n + 1).map_or(c.src.len(), |r| r.0), a);
        for &cut in cuts.iter().filter(|cut| (a..b).contains(*cut)) {
            layout.append(&fonts, &TextStyle::with_user_data(&c.src[from..cut], size as f32, f, from));
            layout.append(&fonts, &TextStyle::with_user_data("\n", size as f32, f, usize::MAX));
            from = cut;
        }
        layout.append(&fonts, &TextStyle::with_user_data(&c.src[from..b], size as f32, f, from));
    }
    let all = layout.glyphs().iter();
    if all.clone().map(|g| g.width as u64 * g.height as u64).sum::<u64>() > 1 << 28 {
        let most = all.fold((0, 0), |m, g| (g.width.max(m.0), g.height.max(m.1)));
        return (vec![], most.0, most.1);
    }
    let rows: Vec<(usize, usize)> = layout.lines().into_iter().flatten().map(|l| (l.glyph_start, l.glyph_end)).collect();
    let (mut pen, mut xs) = (0f32, vec![]);
    for (n, p) in layout.glyphs().iter().enumerate() {
        let m = match p.char_data.is_control() {
            true => Metrics::default(),
            false => fonts[p.font_index].metrics_indexed(p.key.glyph_index, p.key.px),
        };
        if rows.binary_search_by_key(&n, |r| r.0).is_ok() {
            pen = 0.;
        }
        xs.push(pen.round() + m.xmin as f32);
        pen += m.advance_width;
    }
    let wide = |r: &(usize, usize)| {
        let row = layout.glyphs().get(r.0..=r.1).unwrap_or_default();
        let end = match c.wrap > 0. {
            true => row.iter().rposition(|g| g.width > 0).map_or(0, |i| i + 2),
            false => row.len(),
        };
        row.iter()
            .zip(&xs[r.0..])
            .take(end)
            .map(|(g, x)| *x as usize + g.width)
            .max()
            .unwrap_or(0)
    };
    let widths: Vec<usize> = rows.iter().map(wide).collect();
    let w = widths.iter().copied().max().unwrap_or(0);
    let (lean, pad) = (
        ["left", "", "right"].iter().position(|a| *a == c.align).unwrap_or(1),
        if c.background.is_empty() {
            (0, 0)
        } else {
            ((size * 0.3) as usize, (size * 0.12) as usize)
        },
    );
    let starts: Vec<usize> = c.src.char_indices().map(|(i, _)| i).collect();
    let glyph = |(n, p): (usize, &GlyphPosition<usize>)| {
        let x = xs[n] as usize + pad.0 + widths.get(rows.partition_point(|r| r.1 < n)).map_or(0, |rw| (w - rw) * lean / 2);
        let i = starts.partition_point(|i| *i < p.user_data + p.byte_offset);
        make(
            i,
            (x, p.y as usize + pad.1),
            (&fonts[p.font_index], edges[p.font_index].as_deref()),
            p,
        )
    };
    (
        layout
            .glyphs()
            .iter()
            .enumerate()
            .filter(|(_, p)| p.user_data != usize::MAX)
            .map(glyph)
            .collect(),
        w + 2 * pad.0,
        layout.height().ceil() as usize + 2 * pad.1,
    )
}

pub fn half(c: &Clip, k: f64) -> f64 {
    match c.outline.is_empty() {
        true => 0.,
        false => c.outline_width.min(c.size / 2.).max(0.) * c.scale.max().max(0.) * k,
    }
}

pub fn spill(c: &Clip, k: f64) -> usize {
    half(c, k).ceil() as usize
}

fn chord((a, b): ((f64, f64), (f64, f64)), r: f64, y: f64) -> Option<(f64, f64)> {
    let long = (b.0 - a.0).hypot(b.1 - a.1).max(1e-9);
    let (nx, ny) = ((a.1 - b.1) / long * r, (b.0 - a.0) / long * r);
    let ends = [a, b].map(|p| {
        let wide = r * r - (y - p.1) * (y - p.1);
        (r > 0. && wide >= 0.).then(|| (p.0 - wide.sqrt(), p.0 + wide.sqrt()))
    });
    let sides = [1., -1.].map(|s| {
        let (p, q) = ((a.0 + s * nx, a.1 + s * ny), (b.0 + s * nx, b.1 + s * ny));
        let x = p.0 + (y - p.1) / (q.1 - p.1) * (q.0 - p.0);
        (r > 0. && (p.1 <= y) != (q.1 <= y)).then_some((x, x))
    });
    let all = ends.into_iter().chain(sides).flatten();
    all.reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
}

fn sides(lines: &[Vec<(f64, f64)>], em: f64) -> Vec<[(f64, f64); 2]> {
    let mut near = 1. / 16. / em;
    loop {
        let mut all = vec![];
        for line in lines {
            let (mut a, from) = (line[0], all.len());
            for (n, &b) in line.iter().enumerate().skip(1) {
                let far = (b.0 - a.0).hypot(b.1 - a.1) >= near;
                if far || n + 1 == line.len() && all.len() > from {
                    all.push([a, b]);
                    a = b;
                }
            }
        }
        if all.len() <= 4096 {
            return all;
        }
        near *= 2.;
    }
}

fn rim((font, edges): (&Font, Option<&Edges>), (glyph, px): (u16, f32), half: f64, pad: usize) -> Vec<u8> {
    let (m, em) = (font.metrics_indexed(glyph, px), px as f64);
    let (w, h, thin) = (m.width + 2 * pad, m.height + 2 * pad, (2. * half).min(1.));
    let (left, base) = (pad as f64 - m.xmin as f64, pad as f64 + (m.ymin + m.height as i32) as f64);
    let to = |p: &(f64, f64)| (left + p.0 * em, base - p.1 * em);
    let (mut cover, mut held) = (vec![0; w * h], vec![0..0; h]);
    for s in sides(edges.and_then(|e| e.get(&glyph)).map_or(&[], |lines| lines), em) {
        let [a, b] = s.map(|p| to(&p));
        let (top, low) = (a.1.min(b.1) - half - 0.5, a.1.max(b.1) + half + 0.5);
        for y in top.max(0.) as usize..(low.ceil().max(0.) as usize).min(h) {
            let at = y as f64 + 0.5;
            let Some((from, till)) = chord((a, b), half + 0.5, at) else {
                continue;
            };
            let within = |from: f64, till: f64| {
                let from = (from - 0.5).ceil().clamp(0., w as f64) as usize;
                from..((till + 0.5).floor().clamp(0., w as f64) as usize).max(from)
            };
            let all = within(from, till);
            let full = chord((a, b), half - 0.5, at).map_or(all.end..all.end, |c| within(c.0, c.1));
            let (row, old) = (&mut cover[y * w..][..w], held[y].clone());
            for x in (all.start..full.start).chain(full.end..all.end).filter(|x| !old.contains(x)) {
                let (dx, dy, ex, ey) = (x as f64 + 0.5 - a.0, at - a.1, b.0 - a.0, b.1 - a.1);
                let t = ((dx * ex + dy * ey) / (ex * ex + ey * ey).max(1e-9)).clamp(0., 1.);
                let ink = (half + 0.5 - (dx - t * ex).hypot(dy - t * ey)).clamp(0., 1.) * thin;
                row[x] = row[x].max((ink * 255.).round() as u8);
            }
            if full.start <= old.end && old.start <= full.end {
                row[full.start..old.start.max(full.start)].fill(255);
                row[old.end.min(full.end)..full.end].fill(255);
                held[y] = full.start.min(old.start)..full.end.max(old.end);
            } else {
                row[full.clone()].fill(255);
                held[y] = if full.len() > old.len() { full } else { old };
            }
        }
    }
    cover
}

fn inked([r, g, b, a]: [u8; 4], cover: Vec<u8>) -> Arc<Vec<u8>> {
    let px = cover.into_iter().flat_map(|v| [b, g, r, (v as u32 * a as u32 / 255) as u8]);
    Arc::new(px.collect())
}

pub fn glyphs(c: &Clip, k: f64, ink: bool) -> (Vec<Glyph>, usize, usize) {
    let color = rgba(&c.color);
    laid(c, k, |i, (x, y), (font, _), p| Glyph {
        i,
        x,
        y,
        w: p.width,
        h: p.height,
        px: inked(color, if ink { font.rasterize_config(p.key).1 } else { vec![] }),
    })
}

pub fn letters(c: &Clip, k: f64) -> (Vec<Glyph>, usize, usize) {
    let (half, pad, mut rims, mut made) = (half(c, k), spill(c, k), vec![], HashMap::new());
    if pad == 0 {
        return glyphs(c, k, true);
    }
    let ([r, g, b, _], color) = (rgba(&c.outline), rgba(&c.color));
    let (fills, w, h) = laid(c, k, |i, (x, y), (font, edges), p| {
        let seen = p.width > 0;
        let make = || inked([r, g, b, 255], rim((font, edges), (p.key.glyph_index, p.key.px), half, pad));
        rims.push(Glyph {
            i,
            x,
            y,
            w: if seen { p.width + 2 * pad } else { 0 },
            h: p.height + 2 * pad,
            px: if seen {
                made.entry(p.key).or_insert_with(make).clone()
            } else {
                Arc::default()
            },
        });
        Glyph {
            i,
            x: x + pad,
            y: y + pad,
            w: p.width,
            h: p.height,
            px: inked(color, font.rasterize_config(p.key).1),
        }
    });
    rims.extend(fills);
    (rims, w + 2 * pad, h + 2 * pad)
}

pub fn behind(rim: &Glyph, fill: &Glyph, alpha: f64) -> Vec<u8> {
    let pad = (rim.w - fill.w) / 2;
    let mut px = rim.px.to_vec();
    for (y, row) in px.chunks_exact_mut(rim.w * 4).skip(pad).take(fill.h).enumerate() {
        for (p, s) in row[pad * 4..]
            .chunks_exact_mut(4)
            .zip(fill.px[y * fill.w * 4..][..fill.w * 4].chunks_exact(4))
        {
            let ink = s[3] as f64 / 255.;
            p[3] = (p[3] as f64 * (1. - ink) / (1. - alpha * ink)).round() as u8;
        }
    }
    px
}

pub fn size(c: &Clip, k: f64) -> (usize, usize) {
    let (seen, mut key) = (id(&c.font, c.face), DefaultHasher::new());
    let sides = [c.size, c.scale.max(), k, c.wrap].map(f64::to_bits);
    (&c.src, c.background.is_empty(), sides).hash(&mut key);
    let key = key.finish();
    if let Some(size) = FONTS.lock().unwrap().get_mut(&seen).and_then(|f| f.2.get(&key)) {
        return *size;
    }
    let (_, w, h) = glyphs(c, k, false);
    if id(&c.font, c.face) == seen
        && let Some(font) = FONTS.lock().unwrap().peek_mut(&seen)
    {
        if font.2.len() >= 1 << 16 {
            font.2.clear();
        }
        font.2.insert(key, (w, h));
    }
    (w, h)
}

pub fn fine(c: &Clip, k: f64) -> (Vec<Glyph>, usize, usize) {
    let (a, mut big, mut made) = (rgba(&c.color)[3] as u32, false, HashMap::new());
    let (half, pad, mut rims) = (half(c, k), spill(c, k), vec![]);
    let runs = |cover: &[u8], wide: usize, a: u32| {
        let rows = cover.chunks_exact(wide.max(1));
        let runs = rows.flat_map(|row| row.chunk_by(|a, b| a == b)).flat_map(|run| run.chunks(255));
        let px = runs.flat_map(|run| [(run[0] as u32 * a / 255) as u8, run.len() as u8]);
        Arc::new(px.collect::<Vec<u8>>())
    };
    let (fills, w, h) = laid(c, k, |i, (x, y), (font, edges), p| {
        big |= (p.width + 2 * pad) * (p.height + 2 * pad) > 1 << 18;
        let (m, px, low) = match big || p.width == 0 {
            true => Default::default(),
            false => made
                .entry(p.key)
                .or_insert_with(|| {
                    let (m, cover) = font.rasterize_indexed(p.key.glyph_index, p.key.px * 4.);
                    let low = (pad > 0).then(|| rim((font, edges), (p.key.glyph_index, p.key.px * 4.), 4. * half, 4 * pad));
                    let low = runs(&low.unwrap_or_default(), m.width + 8 * pad, 255);
                    (m, runs(&cover, m.width, a), low)
                })
                .clone(),
        };
        let one = font.metrics_indexed(p.key.glyph_index, p.key.px);
        let top = 4 * (one.ymin + one.height as i32) - m.ymin - m.height as i32;
        let (x, y) = (4 * x + (m.xmin - 4 * one.xmin).max(0) as usize, 4 * y + top.max(0) as usize);
        rims.extend((pad > 0).then(|| Glyph {
            i,
            x,
            y,
            w: if m.width > 0 { m.width + 8 * pad } else { 0 },
            h: m.height + 8 * pad,
            px: low,
        }));
        Glyph {
            i,
            x: x + 4 * pad,
            y: y + 4 * pad,
            w: m.width,
            h: m.height,
            px,
        }
    });
    rims.extend(fills);
    if big { (vec![], 0, 0) } else { (rims, w + 2 * pad, h + 2 * pad) }
}

pub fn shifted(c: &Clip, (glyphs, w, h): &(Vec<Glyph>, usize, usize), cut: [usize; 4], by: [f64; 2], out: Vec<u8>) -> Vec<u8> {
    let (rims, fills) = glyphs.split_at(if spill(c, 1.) > 0 { glyphs.len() / 2 } else { 0 });
    let top = slid(rgba(&c.color), (fills, *w, *h), cut, by, out);
    if rims.is_empty() {
        return top;
    }
    let ink = rgba(&c.outline);
    let mut low = slid(ink, (rims, *w, *h), cut, by, vec![0; top.len()]);
    for (d, s) in low.chunks_exact_mut(4).zip(top.chunks_exact(4)) {
        d[3] = (d[3] as u32 * ink[3] as u32 / 255) as u8;
        over(d, s);
    }
    low
}

fn slid(
    [r, g, b, _]: [u8; 4],
    (glyphs, w, h): (&[Glyph], usize, usize),
    [left, top, cw, ch]: [usize; 4],
    [mx, my]: [f64; 2],
    mut out: Vec<u8>,
) -> Vec<u8> {
    let taps = |m: f64| {
        let (whole, part) = ((m * 4.) as usize, (m * 4.).fract() as f32 / 4.);
        (whole + 1, [part, 0.25, 0.25, 0.25, 0.25 - part])
    };
    let ((ox, across), (oy, down)) = (taps(mx), taps(my));
    let from = 4 * left as i64 - ox as i64;
    let within = |v: i64| (v - from).clamp((-from).max(0), (4 * w as i64 - from).min(4 * cw as i64 + 1)) as usize;
    let seen = |g: &&Glyph| within(g.x as i64) < within((g.x + g.w) as i64) && g.y + g.h + oy > 4 * top && g.y < 4 * (top + ch) + 4;
    let mut live: Vec<_> = glyphs.iter().filter(seen).map(|g| (g, g.y, g.px.chunks_exact(2))).collect();
    let (mut line, mut held) = (vec![0; 4 * cw + 1], (usize::MAX, false));
    let (mut sums, mut row) = (vec![0f32; cw], vec![0f32; cw]);
    for (y, px) in (top..).zip(out.chunks_exact_mut(cw * 4)) {
        row.fill(0.);
        for (j, v) in down.iter().enumerate().filter(|(_, v)| **v > 0.) {
            let Some(at) = (4 * y + j).checked_sub(oy).filter(|at| *at < 4 * h) else {
                continue;
            };
            if held.0 != at {
                line.fill(0);
                held = (at, false);
                for (g, next, runs) in &mut live {
                    while *next <= at && *next < g.y + g.h {
                        let mut x = g.x;
                        while x < g.x + g.w
                            && let Some(&[ink, long]) = runs.next()
                        {
                            let run = within(x as i64)..within((x + long as usize) as i64);
                            x += long as usize;
                            if *next < at || ink == 0 || run.is_empty() {
                                continue;
                            }
                            held.1 = true;
                            match ink {
                                255 => line[run].fill(255),
                                _ => line[run]
                                    .iter_mut()
                                    .for_each(|d| *d += (ink as u32 * (255 - *d as u32) / 255) as u8),
                            }
                        }
                        *next += 1;
                    }
                }
                if held.1 {
                    for (x, d) in sums.iter_mut().enumerate() {
                        *d = line[4 * x..][..5].iter().zip(&across).map(|(s, u)| *s as f32 * u).sum();
                    }
                }
            }
            if held.1 {
                row.iter_mut().zip(&sums).for_each(|(d, s)| *d += v * s);
            }
        }
        px.chunks_exact_mut(4)
            .zip(&row)
            .for_each(|(p, v)| p.copy_from_slice(&[b, g, r, v.round() as u8]));
    }
    out
}

pub fn raster(c: &Clip, k: f64) -> (Vec<u8>, usize, usize) {
    let ((glyphs, w, h), pad) = (letters(c, k), spill(c, k));
    let (rims, fills) = glyphs.split_at(if pad > 0 { glyphs.len() / 2 } else { 0 });
    let (ink, mut px, mut low) = (
        rgba(&c.outline)[3] as u32,
        vec![0; w * h * 4],
        vec![0; if pad > 0 { w * h * 4 } else { 0 }],
    );
    if !c.background.is_empty() {
        let line = flat(&c.background, w - 2 * pad);
        for row in px.chunks_exact_mut((w * 4).max(4)).skip(pad).take(h - 2 * pad) {
            row[pad * 4..][..line.len()].copy_from_slice(&line);
        }
    }
    for g in rims.iter().filter(|g| g.w > 0) {
        for (y, row) in g.px.chunks_exact(g.w * 4).enumerate().take_while(|(y, _)| g.y + y < h) {
            for (d, s) in low[((g.y + y) * w + g.x) * 4..(g.y + y + 1) * w * 4]
                .chunks_exact_mut(4)
                .zip(row.chunks_exact(4))
            {
                if s[3] > d[3] {
                    d.copy_from_slice(s);
                }
            }
        }
    }
    for (d, s) in px.chunks_exact_mut(4).zip(low.chunks_exact(4)).filter(|(_, s)| s[3] > 0) {
        over(d, &[s[0], s[1], s[2], (s[3] as u32 * ink / 255) as u8]);
    }
    for g in fills.iter().filter(|g| g.w > 0) {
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
    use crate::{
        place::place,
        tests::{scratch, script},
    };
    use origami_lang::Val;
    use std::fs;

    fn face(path: &str, at: u32, text: &str) -> Arc<Font> {
        super::face(path, at, text, false).unwrap().0
    }

    // hex colours like #f80 or #ff880080 are understood, with or without transparency, and bad ones rejected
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

    // accented letters draw correctly, and letters the font lacks (like chinese) come from a backup font
    #[test]
    fn accents_and_fallback() {
        let c = Clip {
            src: "eé日b".into(),
            size: 50.,
            ..crate::tests::clip("text", "")
        };
        let (g, ..) = glyphs(&c, 1., true);
        let wide = face(SPARE, 0, "日").metrics('日', 50.);
        assert_eq!(g.iter().map(|g| g.i).collect::<Vec<_>>(), [0, 1, 2, 3]);
        assert!(g[1].w == g[0].w && g[1].h > g[0].h);
        assert_eq!((g[2].w, g[2].h), (wide.width, wide.height));
    }

    fn said(src: &str, wrap: f64) -> Clip {
        Clip {
            src: src.into(),
            size: 40.,
            wrap,
            ..crate::tests::clip("text", "")
        }
    }

    fn rows(c: &Clip, k: f64) -> Vec<String> {
        let (g, said) = (glyphs(c, k, false).0, c.src.chars().collect::<Vec<_>>());
        let mut rows: Vec<String> = vec![];
        for (n, p) in g.iter().enumerate() {
            if n == 0 || p.x < g[n - 1].x {
                rows.push(String::new());
            }
            rows.last_mut().unwrap().push(said[p.i]);
        }
        rows.iter().map(|r| r.trim_end().to_string()).collect()
    }

    // text drawn part of a pixel along sits exactly that far from the plain text, with the same letters and nothing
    // where a line breaks, and a window on it holds the same pixels as the whole
    #[test]
    fn parts_of_a_pixel_move_the_letters() {
        let mass = |px: &[u8], n: usize| {
            let at = |(i, p): (usize, &[u8])| (p[3] as f64, (i % n) as f64, (i / n) as f64);
            px.chunks(4)
                .enumerate()
                .map(at)
                .fold([0.; 3], |s, (a, x, y)| [s[0] + a, s[1] + a * x, s[2] + a * y])
        };
        for font in ["", "Georgia"] {
            let c = Clip {
                font: font.into(),
                ..said("Wavy fox,\n\tjig", 0.)
            };
            let ((px, w, h), fine) = (raster(&c, 1.), fine(&c, 1.));
            let (n, whole) = (w + 1, [0, 0, w + 1, h + 1]);
            let same = shifted(&c, &fine, whole, [0., 0.], vec![9; n * (h + 1) * 4]);
            assert!((0..w * h).all(|i| px[i * 4 + 3].abs_diff(same[(i / w * n + i % w) * 4 + 3]) <= 3));
            let plain = mass(&same, n);
            for m in [[0.02, 0.], [0.25, 0.], [0.5, 0.61], [0.99, 0.37]] {
                let all = shifted(&c, &fine, whole, m, vec![9; n * (h + 1) * 4]);
                let [a, x, y] = mass(&all, n);
                let off = [x / a - plain[1] / plain[0], y / a - plain[2] / plain[0]];
                assert!(
                    (a / plain[0] - 1.).abs() < 0.01 && off.iter().zip(m).all(|(o, m)| (o - m).abs() < 0.01),
                    "{m:?} {off:?}"
                );
                let part = shifted(&c, &fine, [30, 40, 50, 33], m, vec![9; 50 * 33 * 4]);
                let rows = part.chunks_exact(200).zip(all.chunks_exact(n * 4).skip(40));
                assert!(rows.fold(0, |k, (a, b)| k + (a == &b[120..320]) as usize) == 33);
            }
        }
    }

    // an outline reaches its width past every letter on all sides, with round corners, and leaves the letters, the box and
    // the plate where they were, over several rows, letters from a backup font and emoji
    #[test]
    fn an_outline_goes_around_the_letters() {
        let edge = |px: &[u8], w: usize| {
            let on = |i: &usize| px[i * 4 + 3] > 127;
            let all: Vec<usize> = (0..px.len() / 4).filter(on).collect();
            let xs = || all.iter().map(|i| i % w);
            [xs().min(), all.first().map(|i| i / w), xs().max(), all.last().map(|i| i / w)].map(|v| v.unwrap() as i64)
        };
        for (src, k, size) in [
            ("Wavy.\nfox", 1., 40.),
            ("Wavy.\nfox", 0.5, 40.),
            ("\u{65e5}\u{1f600}\u{e9}", 1., 40.),
            ("I", 3., 90.),
        ] {
            let plain = Clip {
                size,
                color: "#ffffff".into(),
                ..said(src, 0.)
            };
            let c = Clip {
                outline: "#000000".into(),
                outline_width: 6.,
                ..plain.clone()
            };
            let ((a, aw, ah), (b, bw, bh)) = (raster(&plain, k), raster(&c, k));
            let pad = (6. * k) as usize;
            assert_eq!((bw, bh), (aw + 2 * pad, ah + 2 * pad));
            assert_eq!((super::size(&c, k), spill(&c, k)), ((aw, ah), pad));
            let full = (0..aw * ah).filter(|i| a[i * 4 + 3] == 255);
            assert!(
                full.fold(0, |n, i| {
                    assert_eq!(b[((i / aw + pad) * bw + i % aw + pad) * 4..][..4], [255; 4], "{src}");
                    n + 1
                }) > 50
            );
            let (inner, outer) = (edge(&a, aw), edge(&b, bw));
            let want = [inner[0], inner[1], inner[2] + 2 * pad as i64, inner[3] + 2 * pad as i64];
            assert!(outer.iter().zip(want).all(|(a, b)| (a - b).abs() <= 1), "{src} {outer:?} {want:?}");
            if src == "I" {
                let at = |x: i64, y: i64| b[(y as usize * bw + x as usize) * 4 + 3];
                assert_eq!((at(outer[0] + 1, outer[1] + 40), at(outer[0] + 3, outer[1] + 3)), (255, 0));
            }
            let plate = |c: &Clip| {
                let c = Clip {
                    background: "#00ff00".into(),
                    ..c.clone()
                };
                edge(&raster(&c, k).0, raster(&c, k).1)
            };
            let (bare, lined) = (plate(&plain), plate(&c));
            assert_eq!(lined, bare.map(|v| v + pad as i64));
        }
        let wide = Clip {
            outline: "#000".into(),
            outline_width: 1e300,
            ..said("a", 0.)
        };
        assert_eq!(spill(&wide, 1.), 20);
    }

    // the points of the letters are read from a font only once a text with an outline uses it, and are then kept
    #[test]
    fn plain_text_reads_no_edges() {
        let _tidy = crate::tests::TIDY.read();
        let font = scratch("outline-lazy").join("a.ttf");
        fs::copy("/System/Library/Fonts/Supplemental/Georgia.ttf", &font).unwrap();
        let mut c = Clip {
            font: font.to_string_lossy().into(),
            ..said("Way", 0.)
        };
        let held = |c: &Clip, text: &str| super::face(&c.font, 0, text, false).unwrap().1.is_some();
        raster(&c, 1.);
        assert!(!held(&c, "Way"));
        c.outline = "#000".into();
        learn(std::slice::from_ref(&c));
        assert!(held(&c, "Way") && held(&c, "Way\u{e9}"));
    }

    // a letter with far more points than it can show is outlined from few of them, in the same place, however small they are
    #[test]
    fn outlines_of_busy_letters_are_bounded() {
        let ring = |n: usize, r: f64| -> Vec<(f64, f64)> {
            let at = |i: usize| (i % n) as f64 / n as f64 * std::f64::consts::TAU;
            (0..=n).map(|i| (0.5 + r * at(i).cos(), 0.5 + r * at(i).sin())).collect()
        };
        let long = |all: &[[(f64, f64); 2]]| all.iter().map(|[a, b]| (a.0 - b.0).hypot(a.1 - b.1)).sum::<f64>();
        for (lines, em) in [
            (vec![ring(60000, 0.4)], 2600.),
            (vec![ring(60000, 0.4)], 20.),
            (vec![ring(200, 0.4); 80], 300.),
        ] {
            let got = sides(&lines, em);
            assert!(got.len() <= 4096 && got.len() > 50, "{}", got.len());
            assert!((long(&got) / lines.len() as f64 - 0.8 * std::f64::consts::PI).abs() < 0.01);
            assert!(got.windows(2).all(|s| lines.len() > 1 || s[0][1] == s[1][0]) && got[0][0] == got[got.len() - 1][1]);
        }
        let ring = vec![ring(100, 0.4)];
        assert_eq!(sides(&ring, 300.).len(), 100);
        assert!(sides(&vec![ring[0].clone(); 9000], 300.).len() <= 4096);
    }

    // a see-through outline has one strength where two letters overlap, and text drawn part of a pixel along looks the same
    #[test]
    fn a_drifting_outline_looks_the_same() {
        let c = Clip {
            outline: "#00000080".into(),
            outline_width: 7.,
            color: "#ffffff".into(),
            ..said("Wavy fox,\njig", 0.)
        };
        let ((px, w, h), fine) = (raster(&c, 1.), fine(&c, 1.));
        let moved = shifted(&c, &fine, [0, 0, w, h], [0., 0.], vec![9; w * h * 4]);
        let off = px.chunks(4).zip(moved.chunks(4)).filter(|(a, b)| a[3].abs_diff(b[3]) > 6);
        assert!(off.count() * 500 < w * h);
        assert!(px.chunks(4).all(|p| p[3] <= 128 || p[0] > 0));
        assert!(px.chunks(4).filter(|p| **p == [0, 0, 0, 128]).count() > 500);
    }

    // a clip that follows an outlined text, and captions stacked over each other, sit where they do without the outline
    #[test]
    fn an_outline_moves_no_other_clip() {
        let dir = scratch("outline-follow");
        fs::write(
            dir.join("a.srt"),
            "1\n00:00:00,000 --> 00:00:02,000\none\n\n2\n00:00:01,000 --> 00:00:03,000\ntwo\n",
        )
        .unwrap();
        let places = |more: &str| {
            let src = format!(
                "const a = text('Way', {{ size: 60{more} }}).centered().pos(0.4, 0.4).for(3)\nstack(a, rect(9, 9).pos(a.pos.x, a.pos.y).for(3), captions('a.srt', {{ size: 60{more} }}))"
            );
            let all = script(&dir, &src).clips;
            all.iter().map(|c| c.pos.clone()).collect::<Vec<_>>()
        };
        assert_eq!(places(""), places(", outline: '#000', outlineWidth: 20"));
    }

    // text given a width breaks at its spaces into rows no wider than that, and text that already fits
    // is drawn exactly as it is without a width
    #[test]
    fn long_text_wraps_at_spaces() {
        let long = "the quick brown fox jumps over the lazy dog";
        let (broken, w, _) = (rows(&said(long, 300.), 1.), glyphs(&said(long, 300.), 1., false).1, 0);
        assert!(
            broken.len() > 2 && broken.join(" ") == long && w <= 300 && w > 150,
            "{broken:?} {w}"
        );
        assert!(raster(&said(long, 5000.), 1.) == raster(&said(long, 0.), 1.));
        assert!(raster(&said("fox", 300.), 1.) == raster(&said("fox", 0.), 1.));
    }

    // a line break typed into wrapped text still starts a new row, without adding an empty one
    #[test]
    fn typed_breaks_still_start_a_row() {
        let broken = rows(&said("one\ntwo three four five six seven", 220.), 1.);
        assert!(broken.len() > 2 && broken[0] == "one" && broken[1].starts_with("two"), "{broken:?}");
        assert!(raster(&said("one\ntwo", 220.), 1.) == raster(&said("one\ntwo", 0.), 1.));
        let (_, _, wrapped) = glyphs(&said("a b\nc", 30.), 1., false);
        assert_eq!(wrapped, glyphs(&said("a\nb\nc", 0.), 1., false).2);
    }

    // one word wider than the width is cut between letters, loses nothing and never passes the width
    #[test]
    fn over_wide_words_are_broken() {
        let word = "Donaudampfschifffahrtsgesellschaft";
        let (broken, w) = (rows(&said(word, 200.), 1.), glyphs(&said(word, 200.), 1., false).1);
        assert!(broken.len() > 2 && broken.concat() == word && w <= 200, "{broken:?} {w}");
        let mixed = rows(&said(&format!("a {word} b"), 200.), 1.);
        assert!(mixed[0] == "a" && mixed.last().unwrap().ends_with(" b"), "{mixed:?}");
    }

    // chinese text, which has no spaces, wraps between its characters
    #[test]
    fn chinese_wraps_between_characters() {
        let text = "这是一个没有空格的很长的中文句子需要换行";
        let (broken, w) = (rows(&said(text, 200.), 1.), glyphs(&said(text, 200.), 1., false).1);
        assert!(broken.len() > 2 && broken.concat() == text && w <= 200, "{broken:?} {w}");
    }

    // a smaller preview, a larger export and a scaled-up clip all break their rows at the same words
    #[test]
    fn rows_break_alike_at_every_size() {
        let c = said(
            "the quick brown fox jumps over the lazy dog and then keeps on running far away",
            333.,
        );
        let grown = Clip {
            scale: origami_lang::Val::Fixed(1.7),
            ..c.clone()
        };
        let full = rows(&c, 1.);
        assert!(full.len() > 3, "{full:?}");
        for (other, k) in [(&c, 0.5), (&c, 0.25), (&c, 2.), (&grown, 1.), (&grown, 0.5)] {
            assert_eq!(rows(other, k), full, "{k}");
        }
    }

    // letters sit at the font's own advances, each rounded to a pixel once, and a row breaks only where
    // those advances pass the width
    #[test]
    fn letters_keep_the_font_advances() {
        let pen = |ch| face(PLAIN, 0, "").metrics(ch, 40.).advance_width as f64;
        let (src, line) = ("ii ".repeat(10), 20. * pen('i') + 9. * pen(' '));
        let g = glyphs(&said(src.trim_end(), 0.), 1., false).0;
        assert_eq!(g[28].x - g[0].x, (line - pen('i')).round() as usize);
        let wrapped = |wrap: f64| rows(&said(src.trim_end(), wrap), 1.).len();
        assert_eq!([wrapped(line + 0.5), wrapped(line - 0.5)], [1, 2]);
    }

    // captions whose times overlap sit above one another without touching, one that starts when another ends goes back
    // to the usual place, and captions moved by the script stay where it puts them
    #[test]
    fn overlapping_captions_stack() {
        let dir = scratch("cue-stack");
        let cue = |a: u32, z: u32, s: &str| format!("00:00:0{a},000 --> 00:00:0{z},000\n{s}\n\n");
        let srt = [
            cue(1, 4, "one"),
            cue(2, 5, "two\nrows"),
            cue(3, 4, "three"),
            cue(4, 6, "four"),
            cue(6, 7, "five"),
        ];
        fs::write(dir.join("a.srt"), srt.concat()).unwrap();
        let tl = script(&dir, "captions('a.srt', { background: '#000' })");
        let box_ = |i: usize| {
            let (_, h, _, y) = place(&tl.clips[i], (1920., 1080.), 1.);
            (y, y + h)
        };
        let [one, two, three, four, five] = [0, 1, 2, 3, 4].map(box_);
        assert_eq!([one.0, four.0, five.0], [0.84 * 1080.; 3].map(|y: f64| y.round()));
        assert!(
            (two.1 - one.0).abs() <= 1. && (three.1 - two.0).abs() <= 1.,
            "{one:?} {two:?} {three:?}"
        );
        let tl = script(&dir, "captions('a.srt').pos(null, 0.1)");
        assert!(tl.clips.iter().all(|c| c.pos.1 == Some(Val::Fixed(0.1))));
    }

    // each row takes every word that fits, and the space after its last word does not count against the width
    #[test]
    fn rows_take_every_word_that_fits() {
        let font = face(PLAIN, 0, "");
        let em = font.units_per_em();
        let wide = |s: &str| s.chars().map(|ch| font.metrics(ch, em).advance_width).sum::<f32>();
        let src = "aaaa bbbb cccc dd e ffffff gg hhh i jjjj kk l mmmmm";
        for wrap in (180..700).step_by(3) {
            let mut want: Vec<String> = vec![];
            for word in src.split(' ') {
                match want.last_mut() {
                    Some(row) if wide(&format!("{row} {word}")) <= (wrap as f64 * em as f64 / 40.) as f32 => *row = format!("{row} {word}"),
                    _ => want.push(word.into()),
                }
            }
            assert_eq!(rows(&said(src, wrap as f64), 1.), want, "{wrap}");
        }
    }

    // spaces left at the end of a wrapped row do not widen its box
    #[test]
    fn trailing_spaces_leave_wrapped_boxes_alone() {
        let w = |src: &str| glyphs(&said(src, 300.), 1., false).1;
        assert_eq!(w("aaaa bbbb            "), w("aaaa bbbb "));
        assert_eq!(w("aaaa bbbb            \ncc"), w("aaaa bbbb \ncc"));
    }

    // right-aligned wrapped rows end at the same edge and left-aligned rows start at the same edge
    #[test]
    fn aligned_rows_share_an_edge() {
        let edges = |align: &str| {
            let c = Clip {
                align: align.into(),
                ..said("mmm iii mmmmm ii mmmm i mm iiii", 200.)
            };
            let (g, w, _) = glyphs(&c, 1., false);
            let mut rows: Vec<(usize, usize)> = vec![];
            for (n, p) in g.iter().enumerate().filter(|(_, p)| p.w > 0) {
                match rows.last_mut().filter(|_| n > 0 && p.x > g[n - 1].x) {
                    Some(row) => row.1 = p.x + p.w,
                    None => rows.push((p.x, p.x + p.w)),
                }
            }
            (rows, w)
        };
        let ((right, w), (left, _)) = (edges("right"), edges("left"));
        assert!(right.len() > 2 && right.iter().all(|r| w - r.1 < 5), "{right:?} {w}");
        assert!(left.iter().all(|r| r.0 < 5), "{left:?}");
        assert!(right.iter().map(|r| r.0).max() > right.iter().map(|r| r.0).min().map(|x| x + 20));
    }

    // wrapped text with a background has one plate around all its rows, and the plate with its side
    // padding stays inside the width
    #[test]
    fn plates_stay_inside_the_width() {
        let long = "the quick brown fox jumps over the lazy dog";
        let plain = said(long, 300.);
        let plated = Clip {
            background: "#000000".into(),
            ..plain.clone()
        };
        let ((px, w, h), bare) = (raster(&plated, 1.), glyphs(&plain, 1., false));
        assert!(w <= 300 && w > 150 && h > bare.2 && rows(&plated, 1.).len() >= rows(&plain, 1.).len());
        assert!(px.chunks(4).all(|p| p[3] == 255));
    }

    // a text is measured once for each way it is set, and measured again when anything that changes its size changes
    #[test]
    fn sizes_are_kept_until_the_text_changes() {
        let _tidy = crate::tests::TIDY.read();
        let plain = said("a long title 日 wraps", 0.);
        let all = [
            plain.clone(),
            said("a long title 日 wrap", 0.),
            said(&plain.src, 200.),
            Clip {
                wrap: 200.,
                background: "#fff".into(),
                ..plain.clone()
            },
            Clip {
                size: 41.,
                ..plain.clone()
            },
            Clip {
                scale: Val::Frames(1, vec![1., 3.], vec![]),
                ..plain.clone()
            },
            Clip {
                font: "/System/Library/Fonts/Supplemental/Georgia.ttf".into(),
                ..plain.clone()
            },
            Clip {
                font: "/System/Library/Fonts/Menlo.ttc".into(),
                face: 1,
                ..plain
            },
        ];
        learn(&all);
        let sizes = |k| all.each_ref().map(|c| size(c, k));
        let fresh = |k| all.each_ref().map(|c| glyphs(c, k, false)).map(|(_, w, h)| (w, h));
        let (one, half) = (sizes(1.), sizes(0.5));
        assert!(one == fresh(1.) && half == fresh(0.5) && one != half);
        assert!((1..all.len()).all(|i| one[i] != one[0]));
        LAID.set(0);
        assert_eq!((sizes(1.), sizes(0.5), LAID.get()), (one, half, 0));
    }

    // text set in a font file that was replaced is measured in the new font from the next frame, export or loaded script on
    #[test]
    fn replaced_fonts_are_measured_again() {
        let _tidy = crate::tests::TIDY.read();
        let dir = scratch("swapped-font");
        let (font, next) = (dir.join("a.ttf"), dir.join("b.ttf"));
        let put = |name: &str| {
            fs::copy(format!("/System/Library/Fonts/Supplemental/{name}.ttf"), &next).unwrap();
            fs::rename(&next, &font).unwrap();
        };
        put("Georgia");
        let c = Clip {
            font: font.to_string_lossy().into(),
            ..said("a title", 0.)
        };
        let mut was = size(&c, 1.);
        let frame = || drop(crate::Preview::default().frame(&crate::tests::timeline(30, (64, 36), 1., vec![]), 0., (64, 36)));
        let export = || assert_eq!(fontless(std::slice::from_ref(&c)), None);
        let load = || learn(std::slice::from_ref(&c));
        for (name, again) in [("Impact", &frame as &dyn Fn()), ("Courier New", &export), ("Georgia", &load)] {
            put(name);
            again();
            let now = size(&c, 1.);
            assert!(now != was && now == (glyphs(&c, 1., false).1, glyphs(&c, 1., false).2), "{name}");
            was = now;
        }
    }

    // a font moved to a new name, with another font put in its place, is still itself when the other one is read before
    // the next frame
    #[test]
    fn moved_fonts_stay_themselves() {
        let _tidy = crate::tests::TIDY.read();
        for round in 0..8 {
            let dir = scratch(&format!("moved-font-{round}"));
            let [old, new, next] = ["a.ttf", "b.ttf", "c.ttf"].map(|n| dir.join(n));
            for (name, to) in [("Georgia", &old), ("Impact", &next)] {
                fs::copy(format!("/System/Library/Fonts/Supplemental/{name}.ttf"), to).unwrap();
            }
            let set = |font: &std::path::Path, src: &str| Clip {
                font: font.to_string_lossy().into(),
                ..said(src, 0.)
            };
            let (first, more) = (set(&old, "a title"), set(&old, "a titl\u{e9}"));
            let was = size(&first, 1.);
            fs::rename(&old, &new).unwrap();
            fs::rename(&next, &old).unwrap();
            let late = size(&more, 1.);
            recheck();
            assert_eq!(size(&set(&new, "a title"), 1.), was);
            for (font, same) in [(&old, true), (&new, false)] {
                let c = set(font, "a titl\u{e9}");
                let (kept, (_, w, h)) = (size(&c, 1.), glyphs(&c, 1., false));
                assert!(kept == (w, h) && (late == kept) == same);
            }
        }
    }

    // the sizes kept for a font are dropped once there are very many
    #[test]
    fn kept_sizes_are_bounded() {
        let _tidy = crate::tests::TIDY.read();
        let font = scratch("many-sizes").join("a.ttf");
        fs::copy("/System/Library/Fonts/Supplemental/Georgia.ttf", &font).unwrap();
        let c = Clip {
            font: font.to_string_lossy().into(),
            ..said("a title", 0.)
        };
        let (was, id) = (size(&c, 1.), id(&c.font, c.face));
        let kept = |more: u64| {
            let mut fonts = FONTS.lock().unwrap();
            let sizes = &mut fonts.get_mut(&id).unwrap().2;
            sizes.extend((0..more).map(|i| (i, (0, 0))));
            sizes.len()
        };
        assert!(kept(0) == 1 && kept(1 << 16) > 1 << 16);
        assert!(size(&c, 2.) != was && kept(0) == 1 && size(&c, 1.) == was);
    }

    // a script that asks where a wrapped text sits before the frame size is known still puts the clip
    // that follows it in the right place
    #[test]
    fn early_reads_are_measured_again() {
        let dir = crate::tests::scratch("early");
        let followed = |early: &str| {
            let title = "text('a long title wraps onto as many rows as it needs', { size: 40, width: 0.6 })";
            let rest = "stack(a, text('x').for(3).pos(0.5, add(a.pos.y, 0)))";
            let tl = crate::tests::script(
                &dir,
                &format!("settings({{ size: [640, 360] }})\nconst a = {title}.for(3)\n{early}\n{rest}"),
            );
            tl.clips[1].pos.1.as_ref().map(|y| y.at(0))
        };
        let plain = followed("");
        assert!(
            plain.is_some_and(|y| y > 0. && y < 0.5) && followed("add(a.pos.y, 0)(0, 3, 0)") == plain,
            "{plain:?}"
        );
    }

    // invisible control characters in a text() take no space and draw nothing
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

    // the same font file is loaded only once, and a missing font falls back to the default font
    #[test]
    fn fonts_are_kept_once() {
        let _tidy = crate::tests::TIDY.read();
        let (bold, spelled) = (
            "/System/Library/Fonts/Supplemental/Georgia Bold.ttf",
            "/System/Library/Fonts//Supplemental/./Georgia Bold.ttf",
        );
        assert!(Arc::ptr_eq(&face(bold, 0, ""), &face(spelled, 0, "")));
        let a = |path| face(path, 0, "").metrics('a', 40.);
        assert_eq!([a("/nowhere.ttf"), a("")], [a("/System/Library/Fonts/HelveticaNeue.ttc"); 2]);
    }

    // each face of a font collection is drawn with its own letters, and a face the file does not have falls back to
    // the default font
    #[test]
    fn collections_draw_the_asked_face() {
        let _tidy = crate::tests::TIDY.read();
        let path = "/System/Library/Fonts/Menlo.ttc";
        let whole = |at| {
            let settings = FontSettings {
                collection_index: at,
                ..Default::default()
            };
            Font::from_bytes(fs::read(path).unwrap(), settings).unwrap().rasterize('a', 40.)
        };
        let drawn = |at| face(path, at, "a").rasterize('a', 40.);
        assert_eq!([drawn(0), drawn(1)], [whole(0), whole(1)]);
        assert_ne!(whole(0), whole(1));
        assert_eq!(drawn(u32::MAX), face(PLAIN, 0, "a").rasterize('a', 40.));
    }

    // when neither the asked font nor the system's own can be read, text is left out and a message says why,
    // rather than the app closing
    #[test]
    fn a_missing_system_font_is_reported() {
        let _tidy = crate::tests::TIDY.write();
        assert!(found("/nowhere.ttf", 0, "\u{f8fe}", false, "/nowhere.ttc").is_none());
        assert!(found("/nowhere.ttf", 0, "a", false, PLAIN).is_some() && fontless(&[crate::tests::clip("text", "")]).is_none());
    }

    // only the letters actually used are loaded from a font, and they look exactly like the full font's letters
    #[test]
    fn fonts_read_what_is_asked() {
        let _tidy = crate::tests::TIDY.read();
        let path = "/System/Library/Fonts/Supplemental/Georgia.ttf";
        let whole = Font::from_bytes(fs::read(path).unwrap(), FontSettings::default()).unwrap();
        let few = face(path, 0, "é");
        assert!(few.chars().len() < 100 && whole.chars().len() > 500 && !few.has_glyph('Ж'));
        let said = |src: &str| Clip {
            src: src.into(),
            font: path.into(),
            ..crate::tests::clip("text", "")
        };
        learn(&[said("Ж"), said("ω")]);
        let more = face(path, 0, "Ж");
        assert!(Arc::ptr_eq(&more, &face(path, 0, "éω")));
        for ch in "géЖω".chars() {
            assert_eq!(more.rasterize(ch, 40.), whole.rasterize(ch, 40.));
        }
    }

    // letters come from a font's Unicode tables, and its Mac tables give only the plain ASCII letters the Unicode
    // ones lack, never their other byte codes read as Unicode; a symbol font with no Unicode table keeps every code
    // of its symbol and Mac tables
    #[test]
    fn unicode_tables_come_first() {
        let map = |tables: &[(u16, u16, u16, &[u16])], glyphs| {
            let (mut records, mut body) = (vec![], vec![]);
            for (platform, encoding, first, ids) in tables {
                let at = 4 + 8 * tables.len() + 2 * body.len();
                records.extend([*platform, *encoding, (at >> 16) as u16, at as u16]);
                body.extend([6, 10 + 2 * ids.len() as u16, 0, *first, ids.len() as u16]);
                body.extend(*ids);
            }
            let head = [0, tables.len() as u16];
            let bytes: Vec<u8> = head.into_iter().chain(records).chain(body).flat_map(u16::to_be_bytes).collect();
            mapped(cmap::Table::parse(&bytes), &"a·éü\u{f0fc}".chars().collect(), glyphs)
        };
        let text = [(0, 3, 0xb7, &[5][..]), (1, 0, 0x61, &[7]), (1, 0, 0xe9, &[8]), (1, 29, 0xb7, &[9])];
        assert_eq!(map(&text, 10), Some(BTreeMap::from([(0x61, 7), (0xb7, 5)])));
        assert_eq!(map(&text, 7), None);
        let symbol = [(1, 0, 0x61, &[6][..]), (1, 0, 0xfc, &[3]), (3, 0, 0x61, &[2]), (3, 0, 0xf0fc, &[4])];
        assert_eq!(map(&symbol, 10), Some(BTreeMap::from([(0x61, 2), (0xfc, 3), (0xf0fc, 4)])));
    }

    // trying many different fonts in a row does not keep using more and more memory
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
        let last = names.iter().map(|n| face(n, 0, "")).last().unwrap();
        assert!(names.len() == 24 && FONTS.lock().unwrap().len() <= 16 && Arc::ptr_eq(&last, &face(&names[23], 0, "")));
    }
}
