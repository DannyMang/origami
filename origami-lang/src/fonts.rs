use crate::{busy, find, inside};
use std::{
    collections::{BTreeMap, BTreeSet},
    env, fs,
    os::unix::fs::FileExt,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, PoisonError},
    time::SystemTime,
};
use ttf_parser::{
    PlatformId,
    name::{self, Name, name_id},
    os2::{self, Style},
};

const KINDS: [&str; 3] = ["ttf", "otf", "ttc"];

pub type Font = (String, PathBuf, u32);
type Rank = (bool, bool, bool, u16, u16);
type Known = BTreeMap<String, (Rank, Font, bool)>;

pub fn bare(name: &str) -> bool {
    !name.contains('/') && Path::new(name).extension().is_none()
}

pub fn kind(path: &Path) -> Option<usize> {
    KINDS
        .iter()
        .position(|k| path.extension().is_some_and(|e| e.eq_ignore_ascii_case(k)))
}

fn installed() -> impl Iterator<Item = PathBuf> {
    let home = PathBuf::from(env::var("HOME").unwrap_or_default()).join("Library/Fonts");
    let system = ["/System/Library/Fonts", "/System/Library/Fonts/Supplemental", "/Library/Fonts"].map(PathBuf::from);
    [home].into_iter().chain(system)
}

pub fn face(dir: &Path, name: &str) -> Option<(PathBuf, u32)> {
    if !bare(name) {
        return Some((find(dir, name)?, 0));
    }
    let places = [dir.to_path_buf(), dir.join("fonts")].into_iter().chain(installed());
    let mut files = places.flat_map(|p| KINDS.map(|e| p.join(format!("{name}.{e}"))));
    files.find(|p| p.is_file()).map(|p| (p, 0)).or_else(|| {
        let (_, (_, path, at), _) = known().get(&name.to_lowercase())?.clone();
        Some((path, at))
    })
}

pub fn lineage(dir: &Path, name: &str) -> Option<(PathBuf, String, u16, bool)> {
    let (path, face) = face(dir, name)?;
    let own = owns(&path)?;
    let (_, family, _) = own.into_iter().find(|((family, ..), _, at)| *family && *at == face)?;
    let file = fs::File::open(&path).ok()?;
    let start = long(&starts(&file)?, 4 * face as usize)?;
    let (slant, _, weight) = build(table(&file, start as u64, b"OS/2").as_deref());
    Some((path, family, weight, slant))
}

pub fn fonts() -> Vec<Font> {
    listed(&known())
}

fn listed(known: &Known) -> Vec<Font> {
    let plain = known.values().filter(|(.., styled)| !styled);
    let drawn: BTreeSet<_> = plain.map(|(_, (_, path, at), _)| (path, at)).collect();
    let shown = known
        .values()
        .filter(|(_, (_, path, at), styled)| !styled || !drawn.contains(&(path, at)));
    shown.map(|(_, font, _)| font.clone()).collect()
}

pub fn close(name: &str) -> Option<String> {
    let typed: Vec<char> = name.to_lowercase().chars().take(100).collect();
    let near = |key: &str| {
        let key: Vec<char> = key.chars().collect();
        let part = key.len().min(typed.len()) > 3 && (key.starts_with(&typed) || typed.starts_with(&key));
        let far = gap(&typed, &key);
        (part || far <= (typed.len() / 3).min(3)).then_some(far)
    };
    let known = known();
    let found = known.iter().filter_map(|(key, (_, font, _))| Some((near(key)?, &font.0)));
    found.min().map(|f| f.1.clone())
}

fn gap(a: &[char], b: &[char]) -> usize {
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.iter().enumerate() {
        let mut slant = i;
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let next = (slant + (x != y) as usize).min(row[j] + 1).min(row[j + 1] + 1);
            slant = row[j + 1];
            row[j + 1] = next;
        }
    }
    row[b.len()]
}

fn known() -> Arc<Known> {
    type Seen = (Vec<(Option<SystemTime>, PathBuf)>, Arc<Known>);
    static KEPT: Mutex<Option<Seen>> = Mutex::new(None);
    let changed = |p: &Path| fs::metadata(p).and_then(|m| m.modified()).ok();
    let places: Vec<_> = installed().map(|p| (changed(&p), p)).collect();
    let mut kept = KEPT.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((_, all)) = kept.as_ref().filter(|k| k.0 == places) {
        return all.clone();
    }
    busy();
    let all = Arc::new(gather(places.iter().map(|p| p.1.as_path())));
    *kept = Some((places, all.clone()));
    all
}

fn gather<'a>(places: impl Iterator<Item = &'a Path>) -> Known {
    let mut files: Vec<_> = places
        .enumerate()
        .flat_map(|(n, dir)| inside(dir).map(move |p| (n, p)))
        .filter_map(|(n, p)| Some((n, kind(&p)?, p)))
        .filter(|f| f.2.is_file())
        .collect();
    files.sort();
    let plain = |s: &str| s.to_lowercase().replace([' ', '-', '_'], "");
    let styled = |own: &[(Rank, String, u32)], name: &str, face: u32| {
        own.iter()
            .any(|((family, odd, ..), full, at)| *at == face && !family && *odd && !full.eq_ignore_ascii_case(name))
    };
    let (mut all, mut owned) = (Known::new(), vec![]);
    for (.., path) in files {
        let own = owns(&path).unwrap_or_default();
        let stem = path.file_stem().and_then(|s| s.to_str()).filter(|s| usable(s));
        let spelled = |s: &&str| {
            own.iter()
                .any(|(_, n, _)| plain(n) == plain(s) && n.to_lowercase() != s.to_lowercase())
        };
        if let Some(stem) = stem.filter(|s| !spelled(s)) {
            let font = (stem.into(), path.clone(), 0);
            all.entry(stem.to_lowercase())
                .or_insert((Rank::default(), font, styled(&own, stem, 0)));
        }
        let named = own
            .iter()
            .map(|(rank, name, at)| (*rank, (name.clone(), path.clone(), *at), styled(&own, name, *at)));
        owned.extend(named);
    }
    for (rank, font, styled) in owned {
        let key = font.0.to_lowercase();
        if all.get(&key).is_none_or(|had| rank < had.0) {
            all.insert(key, (rank, font, styled));
        }
    }
    all
}

fn usable(name: &str) -> bool {
    bare(name) && !name.is_empty() && !name.starts_with('.') && !name.contains(char::is_control)
}

fn part(file: &fs::File, at: u64, len: usize) -> Option<Vec<u8>> {
    let mut out = vec![0; len];
    file.read_exact_at(&mut out, at).ok().map(|_| out)
}

fn long(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(data.get(at..at + 4)?.try_into().ok()?))
}

fn starts(file: &fs::File) -> Option<Vec<u8>> {
    let head = part(file, 0, 12)?;
    match head.starts_with(b"ttcf") {
        true => part(file, 12, 4 * long(&head, 8)?.min(256) as usize),
        false => Some(vec![0; 4]),
    }
}

fn table(file: &fs::File, at: u64, tag: &[u8]) -> Option<Vec<u8>> {
    let count = u16::from_be_bytes(part(file, at + 4, 2)?.try_into().ok()?);
    let rows = part(file, at + 12, 16 * count as usize)?;
    let row = rows.chunks_exact(16).find(|r| r.starts_with(tag))?;
    part(file, long(row, 8)? as u64, long(row, 12)?.min(1 << 18) as usize)
}

fn build(look: Option<&[u8]>) -> (bool, u16, u16) {
    look.and_then(os2::Table::parse).map_or((false, 5, 400), |l| {
        (l.style() != Style::Normal, l.width().to_number(), l.weight().to_number())
    })
}

fn owns(path: &Path) -> Option<Vec<(Rank, String, u32)>> {
    let file = fs::File::open(path).ok()?;
    let starts = starts(&file)?;
    let faces = (0..starts.len() / 4).filter_map(|i| {
        let names = named(&file, long(&starts, 4 * i)? as u64)?;
        Some(names.into_iter().map(move |(rank, name)| (rank, name, i as u32)))
    });
    Some(faces.flatten().collect())
}

fn named(file: &fs::File, at: u64) -> Option<Vec<(Rank, String)>> {
    let (names, look) = (table(file, at, b"name")?, table(file, at, b"OS/2"));
    let names = name::Table::parse(&names)?.names;
    let (slant, wide, weight) = build(look.as_deref());
    let (wide, heavy) = (wide.abs_diff(5), weight.abs_diff(400));
    let pick = |id: u16| {
        let all = || names.into_iter().filter(move |n| n.name_id == id && n.name.len() <= 256);
        let said = || all().filter_map(|n| Some((english(&n), spell(&n)?)));
        said().find(|n| n.0).or_else(|| said().next()).map(|n| n.1)
    };
    let style = pick(name_id::TYPOGRAPHIC_SUBFAMILY).or_else(|| pick(name_id::SUBFAMILY));
    let odd = style.is_none_or(|s| s.trim() != "Regular");
    let ids = [name_id::FULL_NAME, name_id::TYPOGRAPHIC_FAMILY, name_id::FAMILY];
    let found = ids.into_iter().filter_map(|id| {
        let name = pick(id)?.trim().to_string();
        usable(&name).then_some(((id != name_id::FULL_NAME, odd, slant, wide, heavy), name))
    });
    Some(found.collect())
}

fn english(name: &Name) -> bool {
    match name.platform_id {
        PlatformId::Windows => name.language_id & 0x3ff == 9,
        _ => name.language_id == 0,
    }
}

fn spell(name: &Name) -> Option<String> {
    if name.is_unicode() {
        let units = name.name.chunks_exact(2).map(|b| u16::from_be_bytes([b[0], b[1]]));
        return String::from_utf16(&units.collect::<Vec<_>>()).ok();
    }
    let plain = name.platform_id == PlatformId::Macintosh && name.encoding_id == 0 && name.name.is_ascii();
    plain.then(|| String::from_utf8_lossy(name.name).into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::scratch;

    type Look<'a> = (&'a [(u16, u16, u16, &'a str)], u16, bool);

    fn made(faces: &[Look]) -> Vec<u8> {
        let mut out = [b"ttcf\0\x01\0\0".to_vec(), (faces.len() as u32).to_be_bytes().to_vec()].concat();
        out.resize(12 + 4 * faces.len(), 0);
        for (i, (said, weight, slant)) in faces.iter().enumerate() {
            let text = |platform: u16, s: &str| match platform {
                1 => s.as_bytes().to_vec(),
                _ => s.encode_utf16().flat_map(u16::to_be_bytes).collect(),
            };
            let (mut rows, mut words) = (vec![], vec![]);
            for &(platform, language, id, s) in *said {
                let (word, code) = (text(platform, s), (platform == 3) as u16);
                let row = [platform, code, language, id, word.len() as u16, words.len() as u16];
                rows.extend(row.into_iter().flat_map(u16::to_be_bytes));
                words.extend(word);
            }
            let n = said.len() as u16;
            let names = [[0, n, 6 + 12 * n].into_iter().flat_map(u16::to_be_bytes).collect(), rows, words].concat();
            let mut look = vec![0; 78];
            look[4..6].copy_from_slice(&weight.to_be_bytes());
            (look[7], look[63]) = (5, *slant as u8);
            let at = out.len() as u32;
            out[12 + 4 * i..16 + 4 * i].copy_from_slice(&at.to_be_bytes());
            out.extend(b"\0\x01\0\0\0\x02\0\0\0\0\0\0");
            for (tag, from, len) in [(b"OS/2", at + 44, 78), (b"name", at + 122, names.len() as u32)] {
                out.extend([&tag[..], &[0; 4], &from.to_be_bytes(), &len.to_be_bytes()].concat());
            }
            out.extend([look, names].concat());
        }
        out
    }

    fn list(dir: &Path) -> Vec<(String, String, u32)> {
        let file = |p: &Path| p.file_name().unwrap().to_string_lossy().to_string();
        gather([dir].into_iter())
            .into_values()
            .map(|(_, (n, p, at), _)| (n, file(&p), at))
            .collect()
    }

    // a font is found by its family's name, which gives the regular face, and by each face's full name, but a file's
    // name comes first, and names in other languages or for the system's own use are left out
    #[test]
    fn fonts_are_named_by_their_own_names() {
        let dir = scratch("own-names");
        let ttc = made(&[
            (&[(3, 0x409, 1, "Gale Sans"), (3, 0x409, 4, "Gale Sans Bold")], 700, false),
            (&[(3, 0x409, 1, "Gale Sans"), (3, 0x409, 4, "Gale Sans Italic")], 400, true),
            (
                &[
                    (3, 0x40c, 4, "Gale Sans Normal"),
                    (3, 0x409, 4, "Gale Sans Regular"),
                    (1, 0, 1, "Gale Sans"),
                ],
                400,
                false,
            ),
            (
                &[
                    (3, 0x409, 1, "Gale Sans Light"),
                    (3, 0x409, 16, "Gale Sans"),
                    (3, 0x409, 4, "Gale Sans Light"),
                ],
                300,
                false,
            ),
        ]);
        fs::write(dir.join("GaleSans.ttc"), ttc).unwrap();
        fs::write(
            dir.join("Pine.ttf"),
            made(&[(&[(3, 0x409, 1, "Oak"), (3, 0x409, 4, "Oak Bold")], 700, false)]),
        )
        .unwrap();
        fs::write(
            dir.join("Oak.TTF"),
            made(&[(&[(3, 0x409, 4, ".Hidden"), (3, 0x409, 1, "a\"/b")], 400, false)]),
        )
        .unwrap();
        let elm = |style, full| [(3, 0x409, 1, "Elm"), (3, 0x409, 2, style), (3, 0x409, 4, full)];
        let (light, regular) = (elm("Light", "Elm Light"), elm("Regular", "Elm Regular"));
        fs::write(dir.join("Trees.ttc"), made(&[(&light, 400, false), (&regular, 400, false)])).unwrap();
        fs::write(dir.join("notes.txt"), "").unwrap();
        let want = [
            ("Elm", "Trees.ttc", 1),
            ("Elm Light", "Trees.ttc", 0),
            ("Elm Regular", "Trees.ttc", 1),
            ("Gale Sans", "GaleSans.ttc", 2),
            ("Gale Sans Bold", "GaleSans.ttc", 0),
            ("Gale Sans Italic", "GaleSans.ttc", 1),
            ("Gale Sans Light", "GaleSans.ttc", 3),
            ("Gale Sans Regular", "GaleSans.ttc", 2),
            ("Oak", "Oak.TTF", 0),
            ("Oak Bold", "Pine.ttf", 0),
            ("Pine", "Pine.ttf", 0),
            ("Trees", "Trees.ttc", 0),
        ];
        assert_eq!(list(&dir), want.map(|(n, f, at)| (n.into(), f.into(), at)));
    }

    // a font's family, weight and slant are read from its own file, for the project's fonts and for each face of a file
    #[test]
    fn faces_know_their_family() {
        let dir = scratch("families");
        let ttc = made(&[
            (&[(3, 0x409, 4, "Gale Sans Regular"), (3, 0x409, 1, "Gale Sans")], 400, false),
            (&[(3, 0x409, 4, "Gale Sans Bold"), (3, 0x409, 1, "Gale Sans")], 700, true),
        ]);
        fs::write(dir.join("Gale.ttc"), ttc).unwrap();
        let gale = |weight| Some((dir.join("Gale.ttc"), "Gale Sans".into(), weight, false));
        assert_eq!((lineage(&dir, "Gale"), lineage(&dir, "Gale.ttc")), (gale(400), gale(400)));
        let menlo = lineage(&dir, "Menlo Bold").unwrap();
        assert_eq!((menlo.1.as_str(), menlo.2, menlo.3), ("Menlo", 700, false));
        assert!(lineage(&dir, "Menlo Italic").unwrap().3 && lineage(&dir, "Nothing").is_none());
    }

    // a name that hides the style it draws gives way to that style's full name, but only where the full name draws the
    // same file, so no font is lost from the list
    #[test]
    fn listed_names_tell_the_style() {
        let dir = scratch("styles");
        let oak: Look = (&[(3, 0x409, 1, "Oak"), (3, 0x409, 4, "Oak Bold")], 700, false);
        fs::write(dir.join("One.ttf"), made(&[oak])).unwrap();
        fs::write(dir.join("Two.ttf"), made(&[oak])).unwrap();
        let all = listed(&gather([dir.as_path()].into_iter()));
        assert_eq!(all.into_iter().map(|f| f.0).collect::<Vec<_>>(), ["Oak Bold", "Two"]);
        let all = fonts();
        for path in installed().flat_map(|p| inside(&p)).filter(|p| p.is_file()) {
            let stem = path.file_stem().and_then(|s| s.to_str()).filter(|s| usable(s));
            if let Some(name) = stem.filter(|_| KINDS.iter().any(|k| path.extension().is_some_and(|e| e == *k))) {
                let drawn = face(Path::new("/nowhere"), name).unwrap();
                assert!(all.iter().any(|f| (&f.1, f.2) == (&drawn.0, drawn.1)), "{name}");
            }
        }
    }

    // a font file cut short at any point, or with any byte wrong, is read without a crash and keeps its file's name
    #[test]
    fn damaged_fonts_keep_their_file_name() {
        let dir = scratch("bad-fonts");
        let gale: Look = (&[(3, 0x409, 1, "Gale"), (1, 0, 4, "Gale Bold")], 700, false);
        let whole = made(&[gale, gale]);
        for i in 0..whole.len() {
            let mut wrong = whole.clone();
            wrong[i] = 255;
            for data in [&whole[..i], &wrong] {
                fs::write(dir.join("Pine.ttc"), data).unwrap();
                assert!(list(&dir).contains(&("Pine".into(), "Pine.ttc".into(), 0)), "{i}");
            }
        }
    }

    // a misspelt or half-written name is answered with the closest installed font, and an unrelated one with nothing
    #[test]
    fn close_names_are_offered() {
        for (typed, near) in [
            ("Helvetica Nueu", Some("Helvetica Neue")),
            ("menlo2", Some("Menlo")),
            ("Snell", Some("Snell Roundhand")),
            ("Xqzwvk", None),
            ("", None),
        ] {
            assert_eq!(close(typed).as_deref(), near, "{typed}");
        }
        let from = std::time::Instant::now();
        close(&"a".repeat(1 << 20));
        assert!(from.elapsed().as_secs() < 1);
    }
}
