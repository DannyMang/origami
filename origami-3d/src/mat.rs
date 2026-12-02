pub type Mat = [f32; 16];

pub const SAME: Mat = [1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.];

pub fn mul(a: &Mat, b: &Mat) -> Mat {
    std::array::from_fn(|i| (0..4).map(|k| a[k * 4 + i % 4] * b[i / 4 * 4 + k]).sum())
}

pub fn trs(t: [f32; 3], [x, y, z, w]: [f32; 4], s: [f32; 3]) -> Mat {
    [
        (1. - 2. * (y * y + z * z)) * s[0],
        2. * (x * y + z * w) * s[0],
        2. * (x * z - y * w) * s[0],
        0.,
        2. * (x * y - z * w) * s[1],
        (1. - 2. * (x * x + z * z)) * s[1],
        2. * (y * z + x * w) * s[1],
        0.,
        2. * (x * z + y * w) * s[2],
        2. * (y * z - x * w) * s[2],
        (1. - 2. * (x * x + y * y)) * s[2],
        0.,
        t[0],
        t[1],
        t[2],
        1.,
    ]
}

pub fn view(v: &[f32; 12]) -> Mat {
    std::array::from_fn(|i| if i % 4 == 3 { (i == 15) as u8 as f32 } else { v[i % 4 * 4 + i / 4] })
}

pub fn lens(zoom: f32, (w, h): (u32, u32)) -> Mat {
    let mut lens = [0.; 16];
    (lens[0], lens[5], lens[11], lens[14]) = (2. * zoom / w as f32, -2. * zoom / h as f32, 1., 1.);
    lens
}

pub fn flat(span: f32, near: f32, far: f32) -> Mat {
    let mut lens = [0.; 16];
    (lens[0], lens[5], lens[15]) = (2. / span, -2. / span, 1.);
    (lens[10], lens[14]) = (-1. / (far - near), far / (far - near));
    lens
}

pub fn back(m: &Mat) -> Mat {
    let (turned, size, mut out) = (normal(m), det(m).abs(), SAME);
    for i in 0..9 {
        out[i % 3 * 4 + i / 3] = turned[i / 3 * 4 + i % 3] / size;
    }
    let moved = point(&out, [m[12], m[13], m[14]]);
    out[12..15].copy_from_slice(&moved.map(|v| -v));
    out
}

pub fn point(m: &Mat, p: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|i| m[i] * p[0] + m[4 + i] * p[1] + m[8 + i] * p[2] + m[12 + i])
}

fn cross(m: &Mat, a: usize, b: usize) -> [f32; 3] {
    std::array::from_fn(|i| {
        let (j, k) = ((i + 1) % 3, (i + 2) % 3);
        m[a * 4 + j] * m[b * 4 + k] - m[a * 4 + k] * m[b * 4 + j]
    })
}

pub fn det(m: &Mat) -> f32 {
    let c = cross(m, 1, 2);
    m[0] * c[0] + m[1] * c[1] + m[2] * c[2]
}

pub fn size(m: &Mat) -> f32 {
    det(m).abs().cbrt()
}

pub fn normal(m: &Mat) -> Mat {
    let (sign, mut out) = (det(m).signum(), [0.; 16]);
    for (col, (a, b)) in [(1, 2), (2, 0), (0, 1)].into_iter().enumerate() {
        out[col * 4..col * 4 + 3].copy_from_slice(&cross(m, a, b).map(|v| v * sign));
    }
    out
}

pub fn slerp(a: [f32; 4], mut b: [f32; 4], f: f32) -> [f32; 4] {
    let mut dot: f32 = (0..4).map(|i| a[i] * b[i]).sum();
    if dot < 0. {
        (dot, b) = (-dot, b.map(|v| -v));
    }
    let angle = dot.min(1.).acos();
    let (p, q) = if angle < 1e-4 {
        (1. - f, f)
    } else {
        (((1. - f) * angle).sin(), (f * angle).sin())
    };
    let mixed: [f32; 4] = std::array::from_fn(|i| a[i] * p + b[i] * q);
    let len = mixed.iter().map(|v| v * v).sum::<f32>().sqrt();
    mixed.map(|v| v / len)
}
