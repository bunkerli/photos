//! Flat, cartoon-like scenes for the synthetic photos: the same `n` always draws the same
//! picture at any size, and neighbouring numbers draw different kinds of scene. Only `+ - * /`,
//! `sqrt` and `floor` are used on floats, so pictures match across platforms.

use image::RgbImage;

type C = [f32; 3];
type Scene = fn(&mut Canvas, &mut Rng);

const SCENES: [Scene; 13] = [mountains, hills, beach, lake, forest, night, desert, city, birds, sailboat, balloons, flowers, lighthouse];

pub(super) fn render(n: usize, width: u32, height: u32) -> RgbImage {
    let mut r = Rng(n as u64 ^ 0x5EED_5CE7_E5);
    let mut c = Canvas::new(width, height);
    SCENES[n % SCENES.len()](&mut c, &mut r);
    if r.chance(0.5) {
        image::imageops::flip_horizontal_in_place(&mut c.img);
    }
    c.img
}

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let z = (self.0 ^ (self.0 >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        let z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn f(&mut self) -> f32 {
        (self.next() >> 40) as f32 / 16_777_216.0
    }
    fn range(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.f()
    }
    fn count(&mut self, a: usize, b: usize) -> usize {
        a + (self.next() % (b - a + 1) as u64) as usize
    }
    fn chance(&mut self, p: f32) -> bool {
        self.f() < p
    }
}

fn hsv(h: f32, s: f32, v: f32) -> C {
    let h = (h % 360.0 + 360.0) % 360.0 / 60.0;
    let c = v * s;
    let x = c * (1.0 - (h % 2.0 - 1.0).abs());
    let (r, g, b) = match h as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = v - c;
    [(r + m) * 255.0, (g + m) * 255.0, (b + m) * 255.0]
}

fn mix(a: C, b: C, t: f32) -> C {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

fn mul(a: C, k: f32) -> C {
    [a[0] * k, a[1] * k, a[2] * k]
}

const WHITE: C = [255.0, 255.0, 255.0];

/// Sine of `t` turns (Bhaskara's approximation), the same on every platform.
fn sin_t(t: f32) -> f32 {
    let f = t - t.floor();
    let (x, sign) = if f < 0.5 { (f, 1.0) } else { (f - 0.5, -1.0) };
    let q = x * (1.0 - 2.0 * x);
    sign * 32.0 * q / (5.0 - 8.0 * q)
}

fn dir(t: f32) -> (f32, f32) {
    (sin_t(t + 0.25), sin_t(t))
}

fn len(x: f32, y: f32) -> f32 {
    (x * x + y * y).sqrt()
}

fn seg(px: f32, py: f32, s: &[f32; 5]) -> f32 {
    let (dx, dy) = (s[2] - s[0], s[3] - s[1]);
    let t = (((px - s[0]) * dx + (py - s[1]) * dy) / (dx * dx + dy * dy).max(1e-6)).clamp(0.0, 1.0);
    len(px - s[0] - dx * t, py - s[1] - dy * t) - s[4]
}

fn ell(x: f32, y: f32, rx: f32, ry: f32) -> f32 {
    let k = len(x / rx, y / ry);
    let g = len(x / (rx * rx), y / (ry * ry));
    if g < 1e-6 { -rx.min(ry) } else { k * (k - 1.0) / g }
}

fn rbox(px: f32, py: f32, b: [f32; 4], rad: f32) -> f32 {
    let qx = (px - (b[0] + b[2]) * 0.5).abs() - (b[2] - b[0]) * 0.5 + rad;
    let qy = (py - (b[1] + b[3]) * 0.5).abs() - (b[3] - b[1]) * 0.5 + rad;
    len(qx.max(0.0), qy.max(0.0)) + qx.max(qy).min(0.0) - rad
}

struct Poly {
    edges: Vec<[f32; 3]>,
    bounds: [f32; 4],
}

impl Poly {
    fn new(p: &[(f32, f32)]) -> Poly {
        let n = p.len() as f32;
        let (cx, cy) = p.iter().fold((0.0, 0.0), |a, q| (a.0 + q.0 / n, a.1 + q.1 / n));
        let mut edges = Vec::with_capacity(p.len());
        let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
        for (i, &a) in p.iter().enumerate() {
            let q = p[(i + 1) % p.len()];
            b = [b[0].min(a.0), b[1].min(a.1), b[2].max(a.0), b[3].max(a.1)];
            let l = len(q.0 - a.0, q.1 - a.1);
            if l < 1e-6 {
                continue;
            }
            let (mut nx, mut ny) = ((q.1 - a.1) / l, (a.0 - q.0) / l);
            if nx * (cx - a.0) + ny * (cy - a.1) > 0.0 {
                (nx, ny) = (-nx, -ny);
            }
            edges.push([nx, ny, nx * a.0 + ny * a.1]);
        }
        Poly { edges, bounds: b }
    }
    fn d(&self, x: f32, y: f32) -> f32 {
        if self.edges.len() < 3 {
            return f32::MAX;
        }
        self.edges.iter().fold(f32::MIN, |m, e| m.max(e[0] * x + e[1] * y - e[2]))
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Time {
    Day,
    Dusk,
    Night,
}

struct Look {
    time: Time,
    top: C,
    bottom: C,
}

impl Look {
    fn pick(r: &mut Rng, day: f32, dusk: f32) -> Look {
        let t = r.f();
        let time = if t < day { Time::Day } else if t < day + dusk { Time::Dusk } else { Time::Night };
        let (top, bottom) = match time {
            Time::Day => (hsv(r.range(195.0, 215.0), r.range(0.45, 0.7), r.range(0.8, 0.95)), hsv(r.range(180.0, 205.0), r.range(0.1, 0.28), 0.98)),
            Time::Dusk => (hsv(r.range(235.0, 290.0), r.range(0.35, 0.6), r.range(0.42, 0.62)), hsv(r.range(8.0, 42.0), r.range(0.45, 0.7), 1.0)),
            Time::Night => (hsv(r.range(220.0, 250.0), r.range(0.6, 0.8), r.range(0.1, 0.2)), hsv(r.range(210.0, 265.0), r.range(0.4, 0.6), r.range(0.3, 0.45))),
        };
        Look { time, top, bottom }
    }
    fn lit(&self, c: C) -> C {
        match self.time {
            Time::Day => c,
            Time::Dusk => mix([c[0], c[1] * 0.8, c[2] * 0.82], [110.0, 60.0, 100.0], 0.18),
            Time::Night => mix([c[0] * 0.45, c[1] * 0.5, c[2] * 0.7], [20.0, 25.0, 60.0], 0.2),
        }
    }
    fn haze(&self, c: C, t: f32) -> C {
        mix(self.lit(c), self.bottom, t)
    }
}

struct Canvas {
    img: RgbImage,
    w: f32,
    h: f32,
    u: f32,
    top: u32,
    bottom: u32,
    mirror: Option<f32>,
    tint: Option<(C, f32)>,
    look: Look,
    hz: f32,
}

impl Canvas {
    fn new(width: u32, height: u32) -> Canvas {
        let look = Look { time: Time::Day, top: WHITE, bottom: WHITE };
        Canvas { img: RgbImage::new(width, height), w: width as f32, h: height as f32, u: width.min(height).max(1) as f32, top: 0, bottom: height, mirror: None, tint: None, look, hz: 0.5 }
    }
    fn x(&self, f: f32) -> f32 {
        f * self.w
    }
    fn y(&self, f: f32) -> f32 {
        f * self.h
    }
    fn s(&self, f: f32) -> f32 {
        f * self.u
    }
    fn lit(&self, c: C) -> C {
        self.look.lit(c)
    }
    fn sky_at(&self, y: f32) -> C {
        mix(self.look.top, self.look.bottom, (y / (self.hz * self.h).max(1.0)).min(1.0))
    }
    fn my(&self, y: f32) -> f32 {
        match self.mirror {
            Some(m) => 2.0 * m - y,
            None => y,
        }
    }
    fn reflect(&mut self, at: f32, until: f32, water: C, amount: f32) {
        self.mirror = Some(self.y(at));
        self.top = self.y(at).max(0.0) as u32;
        self.bottom = (self.y(until).max(0.0) as u32).min(self.img.height());
        self.tint = Some((water, amount));
    }
    fn unreflect(&mut self) {
        (self.mirror, self.tint, self.top, self.bottom) = (None, None, 0, self.img.height());
    }

    fn plot(&mut self, i: usize, c: C, a: f32) {
        let buf: &mut [u8] = &mut self.img;
        let p = &mut buf[i * 3..i * 3 + 3];
        for k in 0..3 {
            let o = p[k] as f32;
            p[k] = (o + (c[k] - o) * a + 0.5) as u8;
        }
    }

    fn sky(&mut self, hz: f32) {
        self.hz = hz;
        let w = self.img.width() as usize;
        for y in 0..self.img.height() as usize {
            let c = self.sky_at(y as f32 + 0.5).map(|v| (v + 0.5) as u8);
            let buf: &mut [u8] = &mut self.img;
            for p in buf[y * w * 3..(y + 1) * w * 3].chunks_exact_mut(3) {
                p.copy_from_slice(&c);
            }
        }
    }

    fn shape(&mut self, b: [f32; 4], col: C, d: impl Fn(f32, f32) -> f32) {
        let col = match self.tint {
            Some((t, a)) => mix(col, t, a),
            None => col,
        };
        let (y0, y1) = match self.mirror {
            Some(m) => (2.0 * m - b[3], 2.0 * m - b[1]),
            None => (b[1], b[3]),
        };
        let xa = (b[0] - 1.0).floor().max(0.0) as u32;
        let xb = ((b[2] + 1.0).ceil().max(0.0) as u32).min(self.img.width());
        let ya = ((y0 - 1.0).floor().max(0.0) as u32).max(self.top);
        let yb = ((y1 + 1.0).ceil().max(0.0) as u32).min(self.bottom);
        let w = self.img.width() as usize;
        for y in ya..yb {
            let py = self.my(y as f32 + 0.5);
            for x in xa..xb {
                let dist = d(x as f32 + 0.5, py);
                if dist < 0.5 {
                    self.plot(y as usize * w + x as usize, col, (0.5 - dist).min(1.0));
                }
            }
        }
    }

    /// Fills everything below the line `y = f(x)`, both in fractions of the picture.
    fn below(&mut self, col: C, f: impl Fn(f32) -> f32) {
        let col = match self.tint {
            Some((t, a)) => mix(col, t, a),
            None => col,
        };
        let (w, h) = (self.w, self.h);
        let g = |x: f32| f(x / w) * h;
        let wpx = self.img.width() as usize;
        let mut edge = Vec::with_capacity(wpx);
        let (mut least, mut kmax) = (f32::MAX, 1.0f32);
        for x in 0..wpx {
            let fx = x as f32 + 0.5;
            let e = g(fx);
            let s = g(fx + 0.5) - g(fx - 0.5);
            let k = (1.0 + s * s).sqrt();
            edge.push((e, 1.0 / k));
            least = least.min(e);
            kmax = kmax.max(k);
        }
        let (ya, yb) = match self.mirror {
            None => (((least - kmax).floor().max(0.0) as u32).max(self.top), self.bottom),
            Some(m) => (self.top, ((2.0 * m - least + kmax).ceil().max(0.0) as u32).min(self.bottom)),
        };
        for y in ya..yb {
            let py = self.my(y as f32 + 0.5);
            let row = y as usize * wpx;
            for (x, &(e, ik)) in edge.iter().enumerate() {
                let a = 0.5 + (py - e) * ik;
                if a > 0.0 {
                    self.plot(row + x, col, a.min(1.0));
                }
            }
        }
    }

    fn circle(&mut self, x: f32, y: f32, r: f32, col: C) {
        self.shape([x - r, y - r, x + r, y + r], col, |px, py| len(px - x, py - y) - r);
    }
    fn ellipse(&mut self, x: f32, y: f32, rx: f32, ry: f32, col: C) {
        let (rx, ry) = (rx.max(0.01), ry.max(0.01));
        self.shape([x - rx, y - ry, x + rx, y + ry], col, |px, py| ell(px - x, py - y, rx, ry));
    }
    fn leaf(&mut self, x: f32, y: f32, d: (f32, f32), a: f32, b: f32, col: C) {
        let (a, b) = (a.max(0.01), b.max(0.01));
        self.shape([x - a, y - a, x + a, y + a], col, |px, py| {
            let (dx, dy) = (px - x, py - y);
            ell(dx * d.0 + dy * d.1, dy * d.0 - dx * d.1, a, b)
        });
    }
    fn rect(&mut self, b: [f32; 4], rad: f32, col: C) {
        self.shape(b, col, |px, py| rbox(px, py, b, rad));
    }
    fn poly(&mut self, p: &[(f32, f32)], col: C) {
        let poly = Poly::new(p);
        self.shape(poly.bounds, col, |x, y| poly.d(x, y));
    }
    fn strokes(&mut self, s: &[[f32; 5]], col: C) {
        let b = s.iter().fold([f32::MAX, f32::MAX, f32::MIN, f32::MIN], |b, q| {
            [b[0].min(q[0].min(q[2]) - q[4]), b[1].min(q[1].min(q[3]) - q[4]), b[2].max(q[0].max(q[2]) + q[4]), b[3].max(q[1].max(q[3]) + q[4])]
        });
        self.shape(b, col, |x, y| s.iter().fold(f32::MAX, |m, q| m.min(seg(x, y, q))));
    }
}

fn ridge(r: &mut Rng, base: f32, amp: f32, points: usize) -> impl Fn(f32) -> f32 + use<> {
    let step = 1.2 / (points - 1) as f32;
    let pts: Vec<(f32, f32)> = (0..points).map(|i| (-0.1 + i as f32 * step + r.range(-0.3, 0.3) * step, base - amp * r.f())).collect();
    move |x| {
        let i = pts.iter().position(|p| p.0 > x).unwrap_or(pts.len() - 1).max(1);
        let (a, b) = (pts[i - 1], pts[i]);
        a.1 + (b.1 - a.1) * ((x - a.0) / (b.0 - a.0).max(1e-6)).clamp(0.0, 1.0)
    }
}

fn rolling(r: &mut Rng, base: f32, amp: f32) -> impl Fn(f32) -> f32 + Copy + use<> {
    let (f1, p1, f2, p2) = (r.range(0.5, 1.4), r.f(), r.range(1.8, 3.2), r.f());
    move |x| base + amp * (sin_t(x * f1 + p1) * 0.75 + sin_t(x * f2 + p2) * 0.25)
}

fn backdrop(c: &mut Canvas, r: &mut Rng, hz: f32, day: f32, dusk: f32) -> (f32, f32) {
    c.look = Look::pick(r, day, dusk);
    c.sky(hz);
    let x = r.range(0.12, 0.88);
    let y = r.range(0.1, (hz - 0.18).max(0.12));
    let size = r.range(0.055, 0.1);
    match c.look.time {
        Time::Night => {
            stars(c, r, hz);
            moon(c, r, x, y, size);
        }
        Time::Dusk => {
            let y = r.range(hz - 0.2, hz - 0.06);
            sun(c, x, y, size * 1.5);
            return (x, y);
        }
        Time::Day => sun(c, x, y, size),
    }
    (x, y)
}

fn sun(c: &mut Canvas, x: f32, y: f32, size: f32) {
    let col = if c.look.time == Time::Dusk { [255.0, 150.0, 95.0] } else { [255.0, 226.0, 110.0] };
    let (px, py, pr) = (c.x(x), c.y(y), c.s(size));
    let halo = mix(c.sky_at(py), if c.look.time == Time::Dusk { col } else { WHITE }, 0.3);
    c.circle(px, py, pr * 1.45, halo);
    c.circle(px, py, pr, col);
}

fn moon(c: &mut Canvas, r: &mut Rng, x: f32, y: f32, size: f32) {
    let col = [246.0, 240.0, 212.0];
    let (px, py, pr) = (c.x(x), c.y(y), c.s(size));
    let halo = mix(c.sky_at(py), col, 0.12);
    c.circle(px, py, pr * 1.6, halo);
    if r.chance(0.5) {
        let (ox, oy) = (pr * r.range(0.35, 0.55), -pr * r.range(0.1, 0.35));
        c.shape([px - pr, py - pr, px + pr, py + pr], col, |a, b| (len(a - px, b - py) - pr).max(pr * 0.85 - len(a - px - ox, b - py - oy)));
    } else {
        c.circle(px, py, pr, col);
        let crater = mix(col, [200.0, 196.0, 180.0], 0.7);
        for (dx, dy, k) in [(-0.35, -0.2, 0.22), (0.3, 0.25, 0.17), (0.1, -0.45, 0.12)] {
            c.circle(px + dx * pr, py + dy * pr, k * pr, crater);
        }
    }
}

fn stars(c: &mut Canvas, r: &mut Rng, hz: f32) {
    for _ in 0..r.count(30, 80) {
        let (x, y, s, fade, sparkle) = (r.range(0.0, 1.0), r.range(0.0, hz * 0.95), r.range(0.002, 0.006), r.range(0.0, 0.5), r.chance(0.15));
        let (px, py, ps) = (c.x(x), c.y(y), c.s(s).max(0.6));
        let col = mix(WHITE, c.sky_at(py), fade);
        if sparkle {
            c.ellipse(px, py, ps * 3.5, ps * 0.6, col);
            c.ellipse(px, py, ps * 0.6, ps * 3.5, col);
        }
        c.circle(px, py, ps, col);
    }
}

fn clouds(c: &mut Canvas, r: &mut Rng, count: usize, y0: f32, y1: f32) {
    for _ in 0..count {
        let (x, y, s, k) = (r.range(-0.05, 1.05), r.range(y0, y1.max(y0)), r.range(0.06, 0.14), r.range(0.0, 0.15));
        let py = c.y(y);
        let col = match c.look.time {
            Time::Day => mix(WHITE, c.sky_at(py), k),
            Time::Dusk => mix(c.sky_at(py), [255.0, 200.0, 205.0], 0.55),
            Time::Night => mix(c.sky_at(py), WHITE, 0.15),
        };
        cloud(c, x, y, s, col);
    }
}

fn cloud(c: &mut Canvas, x: f32, y: f32, s: f32, col: C) {
    let (px, py, s) = (c.x(x), c.y(y), c.s(s));
    let base = [px - 0.75 * s, py + 0.05 * s, px + 0.8 * s, py + 0.05 * s, 0.2 * s];
    c.shape([px - 1.1 * s, py - 0.9 * s, px + 1.1 * s, py + 0.3 * s], col, |a, b| {
        let d = (len(a - px + 0.5 * s, b - py + 0.05 * s) - 0.38 * s)
            .min(len(a - px - 0.02 * s, b - py + 0.28 * s) - 0.52 * s)
            .min(len(a - px - 0.55 * s, b - py + 0.02 * s) - 0.36 * s)
            .min(seg(a, b, &base));
        d.max(b - py - 0.22 * s)
    });
}

fn pine(c: &mut Canvas, x: f32, base: f32, height: f32, col: C) {
    let (px, py, h) = (c.x(x), c.y(base), c.s(height));
    c.rect([px - 0.04 * h, py - 0.15 * h, px + 0.04 * h, py], 0.0, mix(col, c.lit([70.0, 45.0, 30.0]), 0.5));
    let dark = mul(col, 0.8);
    for i in 0..3 {
        let i = i as f32;
        let (bottom, half) = (py - 0.1 * h - i * 0.24 * h, 0.3 * h * (1.0 - i * 0.24));
        let top = bottom - 0.42 * h;
        c.poly(&[(px - half, bottom), (px, top), (px + half, bottom)], col);
        c.poly(&[(px + 0.08 * half, bottom), (px, top), (px + half, bottom)], dark);
    }
}

fn tree(c: &mut Canvas, x: f32, base: f32, size: f32, col: C) {
    let (px, py, s) = (c.x(x), c.y(base), c.s(size));
    c.strokes(&[[px, py, px, py - 0.55 * s, 0.06 * s]], mix(col, c.lit([90.0, 60.0, 40.0]), 0.6));
    c.circle(px, py - 0.75 * s, 0.38 * s, col);
    c.circle(px - 0.1 * s, py - 0.86 * s, 0.2 * s, mix(col, WHITE, 0.15));
}

fn house(c: &mut Canvas, x: f32, base: f32, size: f32, wall: C, roof: C) {
    let (px, py, s) = (c.x(x), c.y(base), c.s(size));
    c.rect([px - 0.5 * s, py - 0.7 * s, px + 0.5 * s, py], 0.0, wall);
    c.poly(&[(px - 0.62 * s, py - 0.66 * s), (px, py - 1.15 * s), (px + 0.62 * s, py - 0.66 * s)], roof);
    let window = if c.look.time == Time::Day { [170.0, 210.0, 235.0] } else { [255.0, 215.0, 120.0] };
    c.rect([px - 0.36 * s, py - 0.52 * s, px - 0.12 * s, py - 0.3 * s], 0.0, window);
    c.rect([px + 0.1 * s, py - 0.42 * s, px + 0.32 * s, py], 0.0, mul(roof, 0.7));
}

fn bird(c: &mut Canvas, x: f32, y: f32, size: f32, lift: f32, col: C) {
    let (px, py, s) = (c.x(x), c.y(y), c.s(size));
    let t = (0.045 * s).max(0.5);
    let wings: Vec<[f32; 5]> = [-1.0, 1.0]
        .iter()
        .flat_map(|&side| {
            let (ex, ey) = (px + side * 0.22 * s, py - 0.1 * s - lift * s * 0.6);
            [[px, py, ex, ey, t], [ex, ey, px + side * 0.5 * s, py - lift * s + 0.06 * s, t * 0.6]]
        })
        .collect();
    c.strokes(&wings, col);
    c.ellipse(px, py + 0.01 * s, 0.07 * s, 0.045 * s, col);
}

fn flock(c: &mut Canvas, r: &mut Rng, count: usize, y0: f32, y1: f32, col: C) {
    let (cx, cy, size, vee) = (r.range(0.2, 0.8), r.range(y0, y1), r.range(0.07, 0.12), r.chance(0.5));
    for i in 0..count {
        let (x, y) = if vee {
            let k = ((i + 1) / 2) as f32 * if i % 2 == 0 { 1.0 } else { -1.0 };
            (cx + k * 0.08, cy + k.abs() * 0.05 + r.range(-0.01, 0.01))
        } else {
            (cx + r.range(-0.3, 0.3), cy + r.range(-0.12, 0.12))
        };
        let (s, lift) = (size * r.range(0.7, 1.3), r.range(-0.1, 0.3));
        bird(c, x, y, s, lift, col);
    }
}

fn sea(c: &mut Canvas, r: &mut Rng, hz: f32, light: (f32, f32)) -> C {
    let col = c.lit(hsv(r.range(180.0, 210.0), r.range(0.55, 0.8), r.range(0.6, 0.85)));
    c.below(mul(col, 0.85), |_| hz);
    c.below(col, |_| hz + 0.06);
    if light.1 < hz {
        let glint = mix(col, if c.look.time == Time::Night { [246.0, 240.0, 212.0] } else { [255.0, 230.0, 160.0] }, 0.5);
        for i in 0..6 {
            let (y, w) = (hz + 0.015 + i as f32 * 0.025, 0.08 - i as f32 * 0.01 + r.range(-0.01, 0.01));
            let (py, t) = (c.y(y), c.s(0.006));
            c.strokes(&[[c.x(light.0 - w / 2.0), py, c.x(light.0 + w / 2.0), py, t]], glint);
        }
    }
    waves(c, r, hz + 0.03, 1.0, mix(col, WHITE, 0.3));
    col
}

fn waves(c: &mut Canvas, r: &mut Rng, y0: f32, y1: f32, col: C) {
    for _ in 0..r.count(6, 14) {
        let (x, y, l) = (r.range(0.0, 1.0), r.range(y0, y1), r.range(0.03, 0.08));
        let (py, t) = (c.y(y), c.s(0.004 + 0.006 * (y - y0) / (1.0 - y0).max(0.1)));
        c.strokes(&[[c.x(x), py, c.x(x + l), py, t]], col);
    }
}

fn palm(c: &mut Canvas, r: &mut Rng, x: f32, base: f32, height: f32) {
    let (bx, by, h) = (c.x(x), c.y(base), c.s(height));
    let lean = r.range(-0.35, 0.35) * h;
    let trunk = c.lit(hsv(r.range(22.0, 34.0), 0.5, 0.58));
    let at = |t: f32| (bx + lean * t * t, by - h * t);
    for k in 0..7 {
        let (t0, t1) = (k as f32 / 7.0, (k + 1) as f32 / 7.0);
        let (a, b) = (at(t0), at(t1));
        c.strokes(&[[a.0, a.1, b.0, b.1, h * (0.05 - 0.022 * t0)]], if k % 2 == 0 { trunk } else { mul(trunk, 0.86) });
    }
    let crown = at(1.0);
    let green = c.lit(hsv(r.range(95.0, 135.0), r.range(0.55, 0.7), r.range(0.5, 0.65)));
    let n = r.count(6, 8);
    for i in 0..n {
        let a = -0.49 + 0.48 * i as f32 / (n - 1) as f32 + r.range(-0.02, 0.02);
        let (d, l) = (dir(a), h * r.range(0.38, 0.52));
        let p = |t: f32| (crown.0 + d.0 * l * t, crown.1 + d.1 * l * t + 0.45 * l * t * t);
        let s: Vec<[f32; 5]> = (0..5).map(|k| { let (t0, t1) = (k as f32 / 5.0, (k + 1) as f32 / 5.0); let (a, b) = (p(t0), p(t1)); [a.0, a.1, b.0, b.1, l * 0.09 * (1.0 - 0.75 * t0)] }).collect();
        c.strokes(&s, if i % 2 == 0 { green } else { mul(green, 0.82) });
    }
    let nut = c.lit([110.0, 70.0, 40.0]);
    for k in 0..r.count(2, 3) {
        c.circle(crown.0 + (k as f32 - 1.0) * 0.06 * h, crown.1 + 0.05 * h, 0.04 * h, nut);
    }
}

fn peak(c: &mut Canvas, x: f32, top: f32, base: f32, half: f32, rock: C, cap: f32) {
    let (px, pt, pb, ph) = (c.x(x), c.y(top), c.y(base), c.x(half));
    let shade = mul(rock, 0.75);
    c.poly(&[(px - ph, pb), (px, pt), (px + ph, pb)], rock);
    c.poly(&[(px + ph * 0.12, pb), (px, pt), (px + ph, pb)], shade);
    let (cy, cw, ch) = (pt + (pb - pt) * cap, ph * cap, (pb - pt) * cap);
    let snow = c.lit([250.0, 252.0, 255.0]);
    let cap_poly = Poly::new(&[(px - cw, cy), (px, pt), (px + cw, cy)]);
    let drips = [Poly::new(&[(px - cw * 0.9, cy - 1.0), (px - cw * 0.4, cy - 1.0), (px - cw * 0.62, cy + ch * 0.22)]), Poly::new(&[(px - cw * 0.2, cy - 1.0), (px + cw * 0.5, cy - 1.0), (px + cw * 0.12, cy + ch * 0.3)])];
    let snow_d = |x: f32, y: f32| cap_poly.d(x, y).min(drips[0].d(x, y)).min(drips[1].d(x, y));
    c.shape([px - cw, pt, px + cw, cy + ch * 0.3], snow, snow_d);
    let side = Poly::new(&[(px + ph * 0.12, pb), (px, pt), (px + ph, pb)]);
    c.shape([px, pt, px + cw, cy + ch * 0.3], mix(snow, c.lit([150.0, 170.0, 215.0]), 0.35), |x, y| snow_d(x, y).max(side.d(x, y)));
}

fn mountains(c: &mut Canvas, r: &mut Rng) {
    let hz = r.range(0.58, 0.75);
    backdrop(c, r, hz, 0.65, 0.25);
    let k = r.count(0, 3);
    clouds(c, r, k, 0.08, hz - 0.35);
    let far = hsv(r.range(200.0, 240.0), r.range(0.15, 0.35), r.range(0.55, 0.7));
    let top = hz - r.range(0.1, 0.2);
    let line = ridge(r, top, 0.12, 8);
    c.below(c.look.haze(far, 0.5), line);
    let rock = if r.chance(0.6) { hsv(r.range(205.0, 250.0), r.range(0.15, 0.35), r.range(0.45, 0.62)) } else { hsv(r.range(15.0, 35.0), r.range(0.25, 0.4), r.range(0.45, 0.6)) };
    let mut peaks: Vec<(f32, f32, f32, f32)> = (0..r.count(2, 4)).map(|_| (r.range(0.05, 0.95), r.range(0.1, hz - 0.25), r.range(0.22, 0.42), r.range(0.28, 0.4))).collect();
    peaks.sort_by(|a, b| a.1.total_cmp(&b.1));
    for (i, &(x, top, half, cap)) in peaks.iter().enumerate() {
        peak(c, x, top, hz + 0.08, half, c.look.lit(mul(rock, 0.92 + 0.08 * i as f32)), cap);
    }
    let grass = c.lit(hsv(r.range(75.0, 125.0), r.range(0.45, 0.65), r.range(0.5, 0.7)));
    let meadow = rolling(r, hz + 0.05, 0.025);
    c.below(grass, meadow);
    for _ in 0..r.count(0, 6) {
        let x = r.range(0.0, 1.0);
        let (y, s) = (meadow(x) + 0.03 + r.range(0.0, 0.2), r.range(0.07, 0.14));
        pine(c, x, y, s, c.look.lit(hsv(140.0, 0.5, 0.35)));
    }
    if c.look.time != Time::Night && r.chance(0.4) {
        let n = r.count(3, 7);
        flock(c, r, n, 0.1, hz - 0.3, c.lit([40.0, 45.0, 60.0]));
    }
}

fn hills(c: &mut Canvas, r: &mut Rng) {
    let hz = r.range(0.42, 0.62);
    backdrop(c, r, hz, 0.65, 0.27);
    let k = r.count(1, 4);
    clouds(c, r, k, 0.06, hz - 0.12);
    let hue = r.range(75.0, 135.0);
    let mut base = hz;
    for i in 0..3 {
        let fi = i as f32;
        let amp = r.range(0.03, 0.07);
        let line = rolling(r, base, amp);
        let col = c.look.haze(hsv(hue + r.range(-14.0, 14.0), r.range(0.45, 0.65), 0.55 + 0.1 * fi), 0.35 - 0.17 * fi);
        c.below(col, line);
        let tree_col = c.lit(hsv(hue + r.range(-20.0, 10.0), r.range(0.5, 0.7), 0.35 + 0.08 * fi));
        for _ in 0..r.count(0, 2 + 2 * i) {
            let x = r.range(0.0, 1.0);
            let (y, s) = (line(x) + 0.015, (0.07 + 0.07 * fi) * r.range(0.8, 1.2));
            if r.chance(0.6) {
                tree(c, x, y, s, tree_col);
            } else {
                pine(c, x, y, s * 1.2, mul(tree_col, 0.85));
            }
        }
        if i == 1 && r.chance(0.4) {
            let x = r.range(0.2, 0.8);
            house(c, x, line(x) + 0.02, 0.1, c.lit([240.0, 230.0, 210.0]), c.lit(hsv(r.range(0.0, 25.0), 0.65, 0.7)));
        }
        base += r.range(0.1, 0.17);
    }
}

fn beach(c: &mut Canvas, r: &mut Rng) {
    let hz = r.range(0.38, 0.55);
    let light = backdrop(c, r, hz, 0.7, 0.22);
    let k = r.count(0, 3);
    clouds(c, r, k, 0.05, hz - 0.12);
    sea(c, r, hz, light);
    let at = hz + r.range(0.14, 0.26);
    let shore = rolling(r, at, 0.02);
    c.below(c.lit([245.0, 250.0, 255.0]), move |x| shore(x) - 0.015);
    let sand = c.lit(hsv(r.range(36.0, 46.0), r.range(0.3, 0.45), r.range(0.9, 0.97)));
    c.below(sand, shore);
    if r.chance(0.5) {
        let (x, y, s) = (r.range(0.25, 0.75), shore(0.5) + r.range(0.12, 0.25), c.s(r.range(0.12, 0.18)));
        let (px, py) = (c.x(x), c.y(y));
        c.strokes(&[[px, py, px + 0.1 * s, py - 1.1 * s, 0.03 * s]], c.lit([90.0, 80.0, 70.0]));
        let (cx, cy) = (px + 0.1 * s, py - 1.0 * s);
        let (a, b) = (bright(c, r, 1)[0], c.lit(WHITE));
        c.shape([cx - s, cy - s, cx + s, cy], a, |x, y| (len(x - cx, y - cy) - s).max(y - cy));
        for k in [-0.5f32, 0.5] {
            c.shape([cx - s, cy - s, cx + s, cy], b, |x, y| (len(x - cx, y - cy) - s).max(y - cy).max((x - cx - k * s).abs() - 0.17 * s));
        }
    }
    for _ in 0..r.count(1, 2) {
        let (x, y, s) = (r.range(0.08, 0.92), shore(0.5) + r.range(0.1, 0.3), r.range(0.4, 0.6));
        palm(c, r, x, y, s);
    }
}

fn lake(c: &mut Canvas, r: &mut Rng) {
    let hz = r.range(0.5, 0.65);
    backdrop(c, r, hz, 0.6, 0.32);
    let k = r.count(0, 3);
    clouds(c, r, k, 0.06, hz - 0.25);
    let rock = hsv(r.range(205.0, 245.0), r.range(0.15, 0.35), r.range(0.45, 0.62));
    let peaks: Vec<(f32, f32, f32, f32)> = (0..r.count(1, 3)).map(|_| (r.range(0.1, 0.9), r.range(0.12, hz - 0.18), r.range(0.2, 0.38), r.range(0.28, 0.4))).collect();
    let trees: Vec<(f32, f32)> = (0..r.count(5, 16)).map(|_| (r.range(0.0, 1.0), r.range(0.05, 0.12))).collect();
    let (pine_col, rock_col) = (c.lit(hsv(r.range(120.0, 160.0), 0.5, 0.33)), c.look.haze(rock, 0.15));
    let draw = |c: &mut Canvas| {
        for &(x, top, half, cap) in &peaks {
            peak(c, x, top, hz + 0.01, half, rock_col, cap);
        }
        c.below(mul(pine_col, 1.1), |_| hz - 0.012);
        for &(x, s) in &trees {
            pine(c, x, hz, s, pine_col);
        }
    };
    draw(c);
    let water = c.lit(mix(c.look.bottom, hsv(r.range(195.0, 215.0), 0.6, 0.65), 0.5));
    c.below(water, |_| hz);
    c.reflect(hz, 1.0, water, 0.45);
    draw(c);
    c.unreflect();
    waves(c, r, hz + 0.02, 1.0, mix(water, WHITE, 0.25));
    let (by, slope) = (r.range(0.78, 0.92), r.range(0.4, 0.9));
    let grass = c.lit(hsv(r.range(80.0, 120.0), r.range(0.45, 0.6), 0.55));
    c.below(grass, move |x| by + slope * x);
    for i in 0..r.count(3, 7) {
        let x = 0.02 + i as f32 * 0.035;
        let (px, py, t) = (c.x(x), c.y(by + slope * x + 0.04), c.s(0.006));
        c.strokes(&[[px, py, px + c.s(0.01), py - c.s(0.12 + 0.02 * (i % 3) as f32), t]], mul(grass, 0.75));
    }
}

fn forest(c: &mut Canvas, r: &mut Rng) {
    let hz = r.range(0.42, 0.6);
    backdrop(c, r, hz, 0.6, 0.28);
    let hue = r.range(105.0, 165.0);
    for layer in 0..4 {
        let fl = layer as f32;
        let at = hz + fl * r.range(0.07, 0.11);
        let ground = rolling(r, at, 0.02);
        let col = c.look.haze(hsv(hue + r.range(-10.0, 10.0), r.range(0.4, 0.6), 0.32 + 0.08 * fl), 0.55 * (1.0 - fl / 3.0));
        let size = [0.12, 0.2, 0.3, 0.48][layer];
        let mut xs: Vec<f32> = (0..[14, 10, 6, 3][layer] + r.count(0, 4)).map(|_| r.range(-0.03, 1.03)).collect();
        xs.sort_by(f32::total_cmp);
        for x in xs {
            let s = size * r.range(0.75, 1.25);
            pine(c, x, ground(x) + 0.02, s, col);
        }
        c.below(mul(col, 0.9), ground);
    }
    if r.chance(0.6) {
        let cap = c.lit(hsv(r.range(0.0, 20.0), 0.75, 0.85));
        for _ in 0..r.count(1, 3) {
            let (x, y, s) = (r.range(0.1, 0.9), r.range(0.88, 0.97), c.s(r.range(0.04, 0.07)));
            let (px, py) = (c.x(x), c.y(y));
            c.rect([px - 0.25 * s, py - 0.8 * s, px + 0.25 * s, py], 0.1 * s, c.lit([240.0, 230.0, 210.0]));
            c.shape([px - s, py - 1.6 * s, px + s, py - 0.7 * s], cap, |x, y| (len(x - px, y - py + 0.7 * s) - 0.8 * s).max(y - py + 0.7 * s));
            for (dx, dy) in [(-0.35, -1.0), (0.25, -1.2), (0.45, -0.85)] {
                c.circle(px + dx * s, py + dy * s, 0.1 * s, c.lit(WHITE));
            }
        }
    }
}

fn night(c: &mut Canvas, r: &mut Rng) {
    let hz = r.range(0.5, 0.75);
    c.look = Look::pick(r, 0.0, 0.0);
    c.sky(hz);
    stars(c, r, hz);
    let (mx, my, ms) = (r.range(0.1, 0.9), r.range(0.08, hz - 0.15), r.range(0.06, 0.14));
    moon(c, r, mx, my, ms);
    if r.chance(0.5) {
        let (x, y, l) = (r.range(0.1, 0.7), r.range(0.05, 0.3), r.range(0.1, 0.2));
        let (px, py) = (c.x(x), c.y(y));
        c.strokes(&[[px, py, px + c.x(l), py + c.x(l) * 0.35, c.s(0.003).max(0.5)]], mix(c.look.top, WHITE, 0.7));
    }
    let hue = r.range(200.0, 290.0);
    let far = rolling(r, hz - 0.03, 0.06);
    c.below(mix(c.look.bottom, hsv(hue, 0.45, 0.3), 0.5), far);
    if r.chance(0.4) {
        let water = mix(c.look.bottom, hsv(hue, 0.6, 0.25), 0.4);
        c.below(water, |_| hz);
        let glint = mix(water, [246.0, 240.0, 212.0], 0.6);
        for i in 0..6 {
            let (y, w) = (hz + 0.02 + i as f32 * 0.03, 0.1 - i as f32 * 0.012);
            let (py, t) = (c.y(y), c.s(0.006));
            c.strokes(&[[c.x(mx - w / 2.0), py, c.x(mx + w / 2.0), py, t]], glint);
        }
    }
    let at = r.range(hz + 0.08, hz + 0.2);
    let near = rolling(r, at, 0.07);
    let land = hsv(hue, 0.45, r.range(0.14, 0.24));
    c.below(land, near);
    let x = r.range(0.2, 0.8);
    match r.count(0, 2) {
        0 => house(c, x, near(x) + 0.03, r.range(0.14, 0.22), hsv(hue, 0.25, 0.38), hsv(hue + 20.0, 0.4, 0.22)),
        1 => {
            let (px, py, s) = (c.x(x), c.y(near(x) + 0.04), c.s(r.range(0.14, 0.22)));
            c.poly(&[(px - 0.6 * s, py), (px, py - 0.75 * s), (px + 0.6 * s, py)], hsv(r.range(0.0, 40.0), 0.6, 0.5));
            c.poly(&[(px - 0.15 * s, py), (px, py - 0.5 * s), (px + 0.15 * s, py)], [255.0, 200.0, 110.0]);
            let fx = px + 0.9 * s;
            let flame = Poly::new(&[(fx - 0.12 * s, py - 0.12 * s), (fx, py - 0.45 * s), (fx + 0.12 * s, py - 0.12 * s)]);
            c.shape([fx - 0.2 * s, py - 0.45 * s, fx + 0.2 * s, py], [255.0, 160.0, 60.0], |a, b| (len(a - fx, b - py + 0.12 * s) - 0.12 * s).min(flame.d(a, b)));
        }
        _ => {
            for _ in 0..r.count(3, 8) {
                let x = r.range(0.0, 1.0);
                let s = r.range(0.12, 0.3);
                pine(c, x, near(x) + 0.04, s, mul(land, 0.8));
            }
        }
    }
}

fn desert(c: &mut Canvas, r: &mut Rng) {
    let hz = r.range(0.5, 0.65);
    backdrop(c, r, hz, 0.55, 0.38);
    let hue = r.range(18.0, 40.0);
    for _ in 0..r.count(1, 2) {
        let (x, w, top) = (r.range(0.1, 0.9), r.range(0.1, 0.22), hz - r.range(0.06, 0.15));
        let (px, pw, pt, pb) = (c.x(x), c.x(w), c.y(top), c.y(hz + 0.02));
        let col = c.look.haze(hsv(hue - 8.0, 0.55, 0.65), 0.3);
        let mesa = Poly::new(&[(px - pw, pb), (px - pw * 0.65, pt), (px + pw * 0.65, pt), (px + pw, pb)]);
        c.shape(mesa.bounds, col, |x, y| mesa.d(x, y));
        let band = pt + (pb - pt) * 0.4;
        c.shape(mesa.bounds, mul(col, 0.88), |x, y| mesa.d(x, y).max((y - band).abs() - (pb - pt) * 0.08));
    }
    let mut cacti = Vec::new();
    for layer in 0..3 {
        let fl = layer as f32;
        let at = hz + 0.02 + fl * r.range(0.08, 0.14);
        let dune = rolling(r, at, 0.04);
        let col = c.look.haze(hsv(hue + r.range(-5.0, 5.0), r.range(0.4, 0.6), 0.8 + 0.06 * fl), 0.25 - 0.12 * fl);
        c.below(col, dune);
        c.below(mul(col, 0.92), move |x| dune(x) + 0.05 + 0.02 * sin_t(x * 2.0 + fl));
        if layer > 0 {
            for _ in 0..r.count(0, layer) {
                let x = r.range(0.08, 0.92);
                cacti.push((x, dune(x) + 0.04 + 0.05 * fl, 0.12 + 0.12 * fl * r.range(0.8, 1.2)));
            }
        }
    }
    if cacti.is_empty() {
        cacti.push((r.range(0.2, 0.8), 0.9, 0.3));
    }
    let green = c.lit(hsv(r.range(95.0, 140.0), r.range(0.45, 0.6), r.range(0.45, 0.6)));
    for (x, y, size) in cacti {
        let (px, py, s) = (c.x(x), c.y(y), c.s(size));
        let (t, la, ra) = (0.09 * s, r.range(0.35, 0.55), r.range(0.45, 0.65));
        c.strokes(&[[px, py, px, py - s, t], [px, py - la * s, px - 0.25 * s, py - la * s, t * 0.75], [px - 0.25 * s, py - la * s, px - 0.25 * s, py - (la + 0.25) * s, t * 0.75], [px, py - ra * s, px + 0.25 * s, py - ra * s, t * 0.75], [px + 0.25 * s, py - ra * s, px + 0.25 * s, py - (ra + 0.2) * s, t * 0.75]], green);
        c.strokes(&[[px + t * 0.35, py - 0.1 * s, px + t * 0.35, py - 0.9 * s, t * 0.25]], mix(green, WHITE, 0.2));
    }
}

fn city(c: &mut Canvas, r: &mut Rng) {
    let hz = r.range(0.62, 0.8);
    backdrop(c, r, hz, 0.3, 0.4);
    let mut buildings = Vec::new();
    for layer in 0..2 {
        let mut x = r.range(-0.08, 0.0);
        while x < 1.0 {
            let w = if layer == 0 { r.range(0.05, 0.12) } else { r.range(0.07, 0.16) };
            let top = hz - if layer == 0 { r.range(0.15, 0.45) } else { r.range(0.05, 0.32) };
            let col = hsv(r.range(190.0, 270.0), r.range(0.1, 0.3), r.range(0.3, 0.55));
            buildings.push((layer, x, x + w, top, col, r.next(), r.count(0, 4)));
            x += w + r.range(-0.01, 0.015);
        }
    }
    let draw = |c: &mut Canvas| {
        for &(layer, x0, x1, top, col, seed, roof) in &buildings {
            let col = if layer == 0 { c.look.haze(col, 0.45) } else { c.lit(col) };
            let (px0, px1, pt, pb) = (c.x(x0), c.x(x1), c.y(top), c.y(hz + 0.01));
            c.rect([px0, pt, px1, pb], 0.0, col);
            let mid = (px0 + px1) / 2.0;
            match roof {
                0 => c.strokes(&[[mid, pt, mid, pt - c.s(0.08), c.s(0.004).max(0.5)]], col),
                1 => c.poly(&[(px0, pt + 1.0), (mid, pt - (px1 - px0) * 0.4), (px1, pt + 1.0)], col),
                _ => {}
            }
            if layer == 1 {
                let mut wr = Rng(seed);
                let p = match c.look.time {
                    Time::Day => 0.0,
                    Time::Dusk => 0.35,
                    Time::Night => 0.55,
                };
                let (cols, rows) = (((x1 - x0) / 0.03) as usize, ((hz - top) / 0.05) as usize);
                let (cw, rh) = ((px1 - px0) / cols.max(1) as f32, (pb - pt) / rows.max(1) as f32);
                for i in 0..cols {
                    for j in 0..rows.saturating_sub(1) {
                        let on = wr.chance(p);
                        let wx = px0 + cw * (i as f32 + 0.3);
                        let wy = pt + rh * (j as f32 + 0.35);
                        c.rect([wx, wy, wx + cw * 0.4, wy + rh * 0.4], 0.0, if on { [255.0, 214.0, 120.0] } else { mix(col, c.look.top, 0.35) });
                    }
                }
            }
        }
    };
    draw(c);
    if r.chance(0.5) {
        let water = c.lit(mix(c.look.bottom, hsv(220.0, 0.5, 0.4), 0.5));
        c.below(water, |_| hz + 0.01);
        c.reflect(hz + 0.01, 1.0, water, 0.5);
        draw(c);
        c.unreflect();
        waves(c, r, hz + 0.03, 1.0, mix(water, WHITE, 0.2));
    } else {
        c.below(c.lit([70.0, 72.0, 80.0]), |_| hz + 0.01);
        c.below(c.lit([110.0, 150.0, 90.0]), |_| hz + 0.05);
        for _ in 0..r.count(2, 6) {
            let x = r.range(0.0, 1.0);
            tree(c, x, r.range(0.82, 0.98), r.range(0.1, 0.16), c.lit(hsv(r.range(90.0, 140.0), 0.55, 0.45)));
        }
    }
}

fn birds(c: &mut Canvas, r: &mut Rng) {
    let hz = r.range(0.62, 0.85);
    let light = backdrop(c, r, hz, 0.7, 0.26);
    let k = r.count(1, 4);
    clouds(c, r, k, 0.05, hz - 0.1);
    match r.count(0, 2) {
        0 => {
            sea(c, r, hz, light);
        }
        1 => {
            let hue = r.range(80.0, 130.0);
            let (a, b) = (rolling(r, hz, 0.04), rolling(r, hz + 0.08, 0.04));
            c.below(c.look.haze(hsv(hue, 0.45, 0.6), 0.3), a);
            c.below(c.lit(hsv(hue, 0.55, 0.5)), b);
        }
        _ => {
            let line = ridge(r, hz, 0.15, 7);
            c.below(c.look.haze(hsv(r.range(200.0, 240.0), 0.25, 0.5), 0.35), line);
            c.below(c.lit(hsv(r.range(80.0, 120.0), 0.5, 0.5)), |_| hz + 0.05);
        }
    }
    let col = match (c.look.time, r.chance(0.5)) {
        (Time::Night, _) => [200.0, 205.0, 225.0],
        (_, true) => [35.0, 40.0, 55.0],
        _ => [250.0, 250.0, 250.0],
    };
    let n = r.count(4, 12);
    flock(c, r, n, 0.12, hz - 0.2, col);
    if r.chance(0.4) {
        let (x, y, lift) = (r.range(0.2, 0.8), r.range(0.15, hz - 0.2), r.range(0.0, 0.3));
        bird(c, x, y, 0.3, lift, col);
    }
}

fn sailboat(c: &mut Canvas, r: &mut Rng) {
    let hz = r.range(0.48, 0.66);
    let light = backdrop(c, r, hz, 0.65, 0.27);
    let k = r.count(0, 4);
    clouds(c, r, k, 0.05, hz - 0.12);
    if r.chance(0.5) {
        let (x, rx, ry) = (r.range(0.1, 0.9), r.range(0.1, 0.22), r.range(0.03, 0.07));
        c.ellipse(c.x(x), c.y(hz), c.x(rx), c.y(ry), c.look.haze(hsv(r.range(90.0, 130.0), 0.5, 0.45), 0.3));
    }
    let water = sea(c, r, hz, light);
    let mut boats: Vec<(f32, f32, f32)> = (0..r.count(1, 2)).map(|i| (r.range(0.15, 0.85), if i == 0 { r.range(hz + 0.15, 0.85) } else { r.range(hz + 0.03, hz + 0.08) }, if i == 0 { r.range(0.25, 0.4) } else { r.range(0.08, 0.12) })).collect();
    boats.sort_by(|a, b| a.1.total_cmp(&b.1));
    for (x, y, size) in boats {
        let hull = c.lit(hsv(r.range(0.0, 360.0), r.range(0.5, 0.8), r.range(0.45, 0.85)));
        let sail = c.lit(if r.chance(0.7) { [250.0, 248.0, 240.0] } else { hsv(r.range(0.0, 60.0), 0.6, 0.95) });
        let draw = |c: &mut Canvas| {
            let (px, py, l) = (c.x(x), c.y(y), c.s(size));
            c.strokes(&[[px, py - 0.1 * l, px, py - 1.1 * l, 0.014 * l]], c.lit([90.0, 70.0, 50.0]));
            c.poly(&[(px - 0.03 * l, py - 1.05 * l), (px - 0.03 * l, py - 0.2 * l), (px - 0.48 * l, py - 0.2 * l)], sail);
            c.poly(&[(px + 0.03 * l, py - 0.95 * l), (px + 0.03 * l, py - 0.22 * l), (px + 0.5 * l, py - 0.22 * l)], mul(sail, 0.92));
            c.poly(&[(px, py - 1.12 * l), (px + 0.15 * l, py - 1.07 * l), (px, py - 1.02 * l)], c.lit([230.0, 60.0, 60.0]));
            let body = Poly::new(&[(px - 0.5 * l, py - 0.12 * l), (px + 0.58 * l, py - 0.15 * l), (px + 0.38 * l, py + 0.06 * l), (px - 0.42 * l, py + 0.06 * l)]);
            c.shape(body.bounds, hull, |a, b| body.d(a, b));
            c.shape(body.bounds, c.lit(WHITE), |a, b| body.d(a, b).max((b - py + 0.06 * l).abs() - 0.02 * l));
        };
        draw(c);
        c.reflect(y + 0.06 * size * c.u / c.h, y + 0.4 * size * c.u / c.h, water, 0.55);
        draw(c);
        c.unreflect();
    }
    if c.look.time != Time::Night && r.chance(0.5) {
        let n = r.count(2, 5);
        flock(c, r, n, 0.1, hz - 0.15, [250.0, 250.0, 250.0]);
    }
}

const BRIGHT: [(f32, f32, f32); 8] = [(4.0, 0.75, 0.95), (28.0, 0.8, 1.0), (48.0, 0.75, 1.0), (140.0, 0.55, 0.75), (195.0, 0.65, 0.9), (225.0, 0.55, 0.85), (280.0, 0.45, 0.8), (330.0, 0.55, 0.95)];

fn bright(c: &Canvas, r: &mut Rng, count: usize) -> Vec<C> {
    let (start, step) = (r.count(0, BRIGHT.len() - 1), [1, 3, 5][r.count(0, 2)]);
    (0..count)
        .map(|k| {
            let (h, s, v) = BRIGHT[(start + k * step) % BRIGHT.len()];
            c.lit(hsv(h + r.range(-6.0, 6.0), s, v))
        })
        .collect()
}

fn balloons(c: &mut Canvas, r: &mut Rng) {
    let hz = r.range(0.72, 0.88);
    backdrop(c, r, hz, 0.7, 0.3);
    let k = r.count(2, 5);
    clouds(c, r, k, 0.05, hz - 0.1);
    let hue = r.range(70.0, 130.0);
    let (a, b) = (rolling(r, hz, 0.04), rolling(r, hz + 0.08, 0.03));
    c.below(c.look.haze(hsv(hue, 0.45, 0.65), 0.3), a);
    c.below(c.lit(hsv(hue + 10.0, 0.55, 0.55)), b);
    let mut list: Vec<(f32, f32, f32)> = (0..r.count(1, 4)).map(|_| (r.range(0.12, 0.88), r.range(0.15, hz - 0.2), r.range(0.07, 0.18))).collect();
    list.sort_by(|a, b| a.2.total_cmp(&b.2));
    for (x, y, size) in list {
        let (px, py, rad) = (c.x(x), c.y(y), c.s(size));
        let colours = bright(c, r, 3);
        let (one, two, three) = (colours[0], colours[1], colours[2]);
        let taper = Poly::new(&[(px - 0.93 * rad, py + 0.35 * rad), (px + 0.93 * rad, py + 0.35 * rad), (px + 0.28 * rad, py + 1.3 * rad), (px - 0.28 * rad, py + 1.3 * rad)]);
        let env = |a: f32, b: f32| (len(a - px, b - py) - rad).min(taper.d(a, b));
        let bounds = [px - rad, py - rad, px + rad, py + 1.3 * rad];
        c.shape(bounds, one, env);
        c.shape(bounds, two, |a, b| env(a, b).max(ell(a - px, b - py - 0.3 * rad, 0.5 * rad, 1.4 * rad)));
        c.shape(bounds, three, |a, b| env(a, b).max(ell(a - px, b - py - 0.3 * rad, 0.17 * rad, 1.4 * rad)));
        c.shape(bounds, mul(one, 0.85), |a, b| env(a, b).max((b - py - 0.75 * rad).abs() - 0.08 * rad));
        let rope = c.lit([90.0, 70.0, 50.0]);
        let t = (0.015 * rad).max(0.4);
        c.strokes(&[[px - 0.27 * rad, py + 1.3 * rad, px - 0.16 * rad, py + 1.55 * rad, t], [px + 0.27 * rad, py + 1.3 * rad, px + 0.16 * rad, py + 1.55 * rad, t]], rope);
        c.rect([px - 0.18 * rad, py + 1.52 * rad, px + 0.18 * rad, py + 1.8 * rad], 0.04 * rad, c.lit([150.0, 100.0, 60.0]));
    }
}

fn flower(c: &mut Canvas, r: &mut Rng, x: f32, y: f32, size: f32, petal: C, stem: C) {
    let (px, py, s) = (c.x(x), c.y(y), c.s(size));
    c.strokes(&[[px, py, px + 0.1 * s, py + 2.6 * s, (0.07 * s).max(0.5)]], stem);
    let side = if r.chance(0.5) { 1.0 } else { -1.0 };
    let d = dir(if side > 0.0 { -0.1 } else { -0.4 });
    c.leaf(px + side * 0.35 * s, py + 1.5 * s, d, 0.4 * s, 0.14 * s, stem);
    match r.count(0, 2) {
        0 => {
            let n = r.count(5, 8);
            let turn = r.f();
            for i in 0..n {
                let d = dir(turn + i as f32 / n as f32);
                c.leaf(px + d.0 * 0.5 * s, py + d.1 * 0.5 * s, d, 0.45 * s, 0.22 * s, petal);
            }
            c.circle(px, py, 0.3 * s, c.lit([250.0, 200.0, 60.0]));
        }
        1 => {
            c.ellipse(px, py, 0.4 * s, 0.45 * s, petal);
            for (a, b, t) in [(-0.4, -0.08, -0.3), (0.08, 0.4, 0.3), (-0.16, 0.16, 0.0)] {
                c.poly(&[(px + a * s, py), (px + t * s, py - 0.7 * s), (px + b * s, py)], petal);
            }
        }
        _ => {
            for i in 0..5 {
                let d = dir(i as f32 / 5.0 - 0.25);
                c.circle(px + d.0 * 0.38 * s, py + d.1 * 0.38 * s, 0.3 * s, petal);
            }
            c.circle(px, py, 0.22 * s, mix(petal, WHITE, 0.6));
        }
    }
}

fn flowers(c: &mut Canvas, r: &mut Rng) {
    let hz = r.range(0.3, 0.48);
    backdrop(c, r, hz, 0.8, 0.17);
    let k = r.count(0, 3);
    clouds(c, r, k, 0.05, hz - 0.1);
    let hue = r.range(80.0, 130.0);
    let far = rolling(r, hz, 0.04);
    c.below(c.look.haze(hsv(hue, 0.4, 0.6), 0.35), far);
    let field = rolling(r, hz + 0.05, 0.02);
    let grass = c.lit(hsv(hue + r.range(-10.0, 10.0), r.range(0.5, 0.65), r.range(0.55, 0.7)));
    c.below(grass, field);
    let k = r.count(2, 3);
    let palette = bright(c, r, k);
    let pick = |r: &mut Rng| palette[r.count(0, palette.len() - 1)];
    for _ in 0..r.count(60, 140) {
        let y = r.range(hz + 0.08, hz + 0.45);
        let depth = (y - hz) / (1.0 - hz);
        let (x, col) = (r.range(0.0, 1.0), pick(r));
        c.circle(c.x(x), c.y(y), c.s(0.004 + 0.02 * depth), col);
    }
    let mut big: Vec<(f32, f32)> = (0..r.count(6, 14)).map(|_| (r.range(0.03, 0.97), r.range(hz + 0.3, 0.95))).collect();
    big.sort_by(|a, b| a.1.total_cmp(&b.1));
    let stem = mul(grass, 0.75);
    for (x, y) in big {
        let size = 0.02 + 0.09 * (y - hz) / (1.0 - hz);
        let col = pick(r);
        let size = size * r.range(0.85, 1.15);
        flower(c, r, x, y, size, col, stem);
    }
    if c.look.time == Time::Day {
        for _ in 0..r.count(0, 2) {
            let (px, py, s, col) = (c.x(r.range(0.1, 0.9)), c.y(r.range(0.1, 0.8)), c.s(r.range(0.02, 0.035)), bright(c, r, 1)[0]);
            for side in [-1.0, 1.0] {
                c.circle(px + side * 0.55 * s, py - 0.3 * s, 0.55 * s, col);
                c.circle(px + side * 0.45 * s, py + 0.45 * s, 0.38 * s, mul(col, 0.85));
            }
            c.strokes(&[[px, py - 0.6 * s, px, py + 0.7 * s, 0.1 * s]], [40.0, 35.0, 45.0]);
        }
    }
}

fn lighthouse(c: &mut Canvas, r: &mut Rng) {
    let hz = r.range(0.48, 0.62);
    let light = backdrop(c, r, hz, 0.4, 0.3);
    let k = r.count(0, 3);
    clouds(c, r, k, 0.05, hz - 0.15);
    sea(c, r, hz, light);
    let (edge, top, p) = (r.range(0.35, 0.55), hz + r.range(0.0, 0.14), r.f());
    let cliff = move |x: f32| top + 0.012 * sin_t(x * 3.0 + p) + if x > edge { (x - edge) * 2.5 } else { 0.0 };
    c.below(c.lit(hsv(r.range(85.0, 120.0), 0.5, 0.55)), cliff);
    c.below(c.lit(hsv(r.range(20.0, 40.0), 0.2, r.range(0.4, 0.55))), move |x| cliff(x) + 0.035);
    let x = r.range(0.12, edge - 0.08);
    let (px, pb, s) = (c.x(x), c.y(cliff(x) + 0.015), c.s(r.range(0.45, 0.6)));
    let lamp_y = pb - 1.0 * s;
    let lamp = [255.0, 236.0, 150.0];
    if c.look.time != Time::Day {
        let beam = mix(c.sky_at(lamp_y), lamp, 0.35);
        let spread = c.s(0.12);
        c.poly(&[(px, lamp_y), (c.x(1.2), lamp_y - spread), (c.x(1.2), lamp_y + spread)], beam);
        c.poly(&[(px, lamp_y), (c.x(-0.2), lamp_y - spread * 0.7), (c.x(-0.2), lamp_y + spread * 0.7)], beam);
    }
    let (white, red) = (c.lit([245.0, 245.0, 240.0]), c.lit(hsv(r.range(350.0, 365.0), 0.75, 0.85)));
    let body = Poly::new(&[(px - 0.11 * s, pb), (px - 0.07 * s, pb - 0.85 * s), (px + 0.07 * s, pb - 0.85 * s), (px + 0.11 * s, pb)]);
    c.shape(body.bounds, white, |a, b| body.d(a, b));
    for i in 0..3 {
        let mid = pb - (0.12 + 0.27 * i as f32) * s;
        c.shape(body.bounds, red, |a, b| body.d(a, b).max((b - mid).abs() - 0.07 * s));
    }
    c.shape(body.bounds, mul(white, 0.85), |a, b| body.d(a, b).max(px + 0.02 * s - a));
    c.rect([px - 0.11 * s, pb - 0.9 * s, px + 0.11 * s, pb - 0.85 * s], 0.0, red);
    c.rect([px - 0.06 * s, lamp_y - 0.07 * s, px + 0.06 * s, pb - 0.9 * s], 0.0, if c.look.time == Time::Day { c.lit([200.0, 225.0, 235.0]) } else { lamp });
    c.shape([px - 0.08 * s, lamp_y - 0.16 * s, px + 0.08 * s, lamp_y - 0.07 * s], red, |a, b| (len(a - px, b - lamp_y + 0.07 * s) - 0.08 * s).max(b - lamp_y + 0.07 * s));
    c.rect([px - 0.03 * s, pb - 0.12 * s, px + 0.03 * s, pb], 0.01 * s, c.lit([90.0, 60.0, 50.0]));
    if r.chance(0.5) {
        let hx = (x + if x < edge / 2.0 { 0.12 } else { -0.12 }).clamp(0.05, edge);
        house(c, hx, cliff(hx) + 0.02, 0.12, white, red);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_scene_draws_the_same_at_any_size() {
        for n in 0..2 * SCENES.len() {
            for (w, h) in [(0, 0), (1, 1), (3, 2), (48, 64), (160, 120)] {
                let a = render(n, w, h);
                assert_eq!((a.width(), a.height()), (w, h));
                assert_eq!(a, render(n, w, h), "picture {n} at {w}x{h} is the same each time");
            }
            assert_ne!(render(n, 160, 120), render(n + 1, 160, 120));
        }
    }
}
