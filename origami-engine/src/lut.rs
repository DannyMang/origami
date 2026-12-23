use lru::LruCache;
use std::{
    array, fs,
    num::NonZeroUsize,
    os::unix::fs::MetadataExt,
    sync::{Arc, LazyLock, Mutex, OnceLock},
    thread,
    time::SystemTime,
};

pub type Stamp = (u64, u64, u64, Option<SystemTime>);
type Files = LruCache<Stamp, Option<Arc<Lut>>>;

static FILES: LazyLock<Mutex<Files>> = LazyLock::new(|| Mutex::new(LruCache::new(NonZeroUsize::new(32).unwrap())));

pub type Rgb = [f64; 3];

#[derive(Debug)]
pub struct Lut {
    pub n: usize,
    pub cube: bool,
    pub t: Vec<[f32; 3]>,
    faces: OnceLock<Vec<[[f32; 4]; 4]>>,
}

impl PartialEq for Lut {
    fn eq(&self, other: &Self) -> bool {
        (self.n, self.cube, &self.t) == (other.n, other.cube, &other.t)
    }
}

fn mix<const N: usize>(a: [f32; N], b: [f32; N], f: f32) -> [f32; N] {
    array::from_fn(|i| a[i] + (b[i] - a[i]) * f)
}

pub fn spread<T: Send>(out: &mut [T], unit: usize, f: impl Fn(usize, &mut [T]) + Sync) {
    bands(out, unit, 64, f)
}

pub fn bands<T: Send>(out: &mut [T], unit: usize, most: usize, f: impl Fn(usize, &mut [T]) + Sync) {
    let band = out.len().div_ceil(unit).div_ceil(64).max(1) * unit;
    let (count, parts) = (out.len().div_ceil(band), Mutex::new(out.chunks_mut(band).enumerate()));
    let next = || parts.lock().unwrap().next();
    thread::scope(|s| {
        for _ in 0..thread::available_parallelism().map_or(1, usize::from).min(count).min(most) {
            s.spawn(|| {
                while let Some((i, part)) = next() {
                    f(i * band, part)
                }
            });
        }
    });
}

pub fn stamp(path: &str) -> Option<Stamp> {
    let m = fs::metadata(path).ok()?;
    Some((m.dev(), m.ino(), m.len(), m.modified().ok()))
}

impl Lut {
    pub fn bake(n: usize, f: impl Fn(Rgb) -> Rgb + Sync) -> Self {
        let at = |i: usize| (i % n) as f64 / (n - 1) as f64;
        let mut t = vec![[0.; 3]; n * n * n];
        spread(&mut t, 1, |from, part| {
            for (i, c) in (from..).zip(part) {
                *c = f([at(i), at(i / n), at(i / n / n)]).map(|v| v as f32);
            }
        });
        Self {
            n,
            cube: true,
            t,
            faces: OnceLock::new(),
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        origami_lang::table(text).map(|(n, cube, t)| Self {
            n,
            cube,
            t,
            faces: OnceLock::new(),
        })
    }

    pub fn read(path: &str) -> Option<Arc<Self>> {
        let key = stamp(path)?;
        let load = || Self::parse(&origami_lang::load(path.as_ref()).ok()?).map(Arc::new);
        FILES.lock().unwrap().get_or_insert(key, load).clone()
    }

    pub fn text(&self) -> String {
        let head = format!("LUT_{}D_SIZE {}\n", if self.cube { 3 } else { 1 }, self.n);
        self.t.iter().fold(head, |s, [r, g, b]| s + &format!("{r:.6} {g:.6} {b:.6}\n"))
    }

    fn cell(&self, v: f64) -> (usize, f32) {
        let x = v.clamp(0., 1.) * (self.n - 1) as f64;
        let i = (x as usize).min(self.n - 2);
        (i, (x - i as f64) as f32)
    }

    fn blend(&self, [(r, fr), (g, fg), (b, fb)]: [(usize, f32); 3]) -> [f32; 3] {
        let (n, t) = (self.n, &self.t);
        let row = |i: usize| mix(t[i], t[i + 1], fr);
        let face = |i: usize| mix(row(i), row(i + n), fg);
        let i = r + (g + b * n) * n;
        mix(face(i), face(i + n * n), fb)
    }

    pub fn sample(&self, c: Rgb) -> Rgb {
        let at = c.map(|v| self.cell(v));
        if self.cube {
            return self.blend(at).map(f64::from);
        }
        array::from_fn(|k| {
            let (i, f) = at[k];
            (self.t[i][k] + (self.t[i + 1][k] - self.t[i][k]) * f) as f64
        })
    }

    pub fn apply(&self, px: &[u8], mut out: Vec<u8>) -> Vec<u8> {
        let n = self.n;
        let faces = self.faces.get_or_init(|| {
            let at = |i: usize| {
                let [r, g, b] = self.t[i];
                [b, g, r, 1.]
            };
            let corner = |c: usize| c % n * n * n + c / n % (n - 1) + c / n / (n - 1) * n;
            (0..(n - 1) * (n - 1) * n)
                .map(|c| [0, 1, n, n + 1].map(|d| at(corner(c) + d)))
                .collect()
        });
        let [b, g, r] = [1, (n - 1) * n, n]
            .map(|step| -> [(usize, f32); 256] { array::from_fn(|v| self.cell(v as f64 / 255.)).map(|(i, f)| (i * step, f)) });
        out.resize(px.len(), 0);
        spread(&mut out, 4, |from, part| {
            for (p, s) in part.chunks_exact_mut(4).zip(px[from..].chunks_exact(4)) {
                let [(i, fb), (j, fg), (k, fr)] = [b[s[0] as usize], g[s[1] as usize], r[s[2] as usize]];
                let [near, far] = faces[i + j + k..][..2] else { unreachable!() };
                let face = |q: [[f32; 4]; 4]| mix(mix(q[0], q[1], fr), mix(q[2], q[3], fr), fg);
                let (c, scale) = (mix(face(near), face(far), fb), [255., 255., 255., s[3] as f32]);
                p.copy_from_slice(&array::from_fn::<_, 4, _>(|k| (c[k] * scale[k]) as u8));
            }
        });
        out
    }
}
