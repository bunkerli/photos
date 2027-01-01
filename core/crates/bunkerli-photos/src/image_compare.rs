//! How two pictures differ (`image_compare.dart`): a pixel difference, a signed one, structural
//! similarity, the spectrum of detail, noise maps, and what a picture says about its own noise
//! and compression. The pictures arrive decoded (RGBA), because the platform's codecs read more
//! formats than this crate does.

use std::f64::consts::PI;

/// A picture read from a file: its pixels and what is known about how it is stored.
#[derive(Clone)]
pub struct Picture {
    pub rgba: Vec<u8>,
    pub width: usize,
    pub height: usize,
    pub file_bytes: u64,
    /// The JPEG quality its quantisation tables correspond to (1 to 100); none for other formats.
    pub jpeg_quality: Option<u8>,
}

impl Picture {
    pub fn bits_per_pixel(&self) -> f64 {
        self.file_bytes as f64 * 8.0 / (self.width * self.height).max(1) as f64
    }

    fn luma(&self) -> Vec<u8> {
        self.rgba.chunks_exact(4).map(|p| luma_of(p[0], p[1], p[2]) as u8).collect()
    }
}

fn luma_of(r: u8, g: u8, b: u8) -> i64 {
    (i64::from(r) * 299 + i64::from(g) * 587 + i64::from(b) * 114) / 1000
}

/// What a picture shows of its own noise and compression, measured on its brightness.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quality {
    /// The standard deviation of the noise, estimated with Immerkaer's method (a Laplacian that
    /// ignores edges). Edges and texture still add a little, so compare it between photos of the
    /// same scene, not across scenes.
    pub noise: f64,
    /// How much stronger brightness steps are on the borders of the 8x8 blocks of JPEG coding than
    /// inside them: 1.0 means no visible grid, more means blockier.
    pub blockiness: f64,
    /// The variance of the Laplacian: more means more fine detail (or more noise).
    pub detail: f64,
}

pub fn quality(picture: &Picture) -> Quality {
    let (w, h) = (picture.width, picture.height);
    let luma = picture.luma();
    let (mut immerkaer, mut laplacian, mut laplacian_squared) = (0i64, 0i64, 0i64);
    for y in 1..h.saturating_sub(1) {
        for x in 1..w.saturating_sub(1) {
            let i = y * w + x;
            let at = |j: usize| i64::from(luma[j]);
            let (c, up, down, left, right) = (at(i), at(i - w), at(i + w), at(i - 1), at(i + 1));
            let corners = at(i - w - 1) + at(i - w + 1) + at(i + w - 1) + at(i + w + 1);
            immerkaer += (corners - 2 * (up + down + left + right) + 4 * c).abs();
            let l = 4 * c - up - down - left - right;
            laplacian += l;
            laplacian_squared += l * l;
        }
    }
    let n = (w.saturating_sub(2) * h.saturating_sub(2)).max(1) as f64;
    let noise = (PI / 2.0).sqrt() / (6.0 * n) * immerkaer as f64;
    let mean = laplacian as f64 / n;
    let detail = laplacian_squared as f64 / n - mean * mean;

    let (mut edge, mut edges, mut inner, mut inners) = (0i64, 0i64, 0i64, 0i64);
    for y in 0..h.saturating_sub(1) {
        for x in 0..w.saturating_sub(1) {
            let i = y * w + x;
            let dx = (i64::from(luma[i + 1]) - i64::from(luma[i])).abs();
            let dy = (i64::from(luma[i + w]) - i64::from(luma[i])).abs();
            if x % 8 == 7 {
                edge += dx;
                edges += 1;
            } else {
                inner += dx;
                inners += 1;
            }
            if y % 8 == 7 {
                edge += dy;
                edges += 1;
            } else {
                inner += dy;
                inners += 1;
            }
        }
    }
    let blockiness = if inner == 0 || edges == 0 { 1.0 } else { (edge as f64 / edges as f64) / (inner as f64 / inners as f64) };
    Quality { noise, blockiness, detail }
}

/// What comparing two copies of one picture at their common scale (the smaller one's size) showed.
/// The arrays are in the order the copies were given.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PairMeasures {
    pub scale: (usize, usize),
    /// How visible the block grid of each copy is once both are at the common scale (0 is none).
    pub artifacts: [f64; 2],
    /// How much detail each copy has beyond the common scale, with its own compression artifacts
    /// taken out (0 for a copy that is at the common scale).
    pub extra_detail: [f64; 2],
}

impl PairMeasures {
    pub fn swapped(self) -> PairMeasures {
        PairMeasures { scale: self.scale, artifacts: [self.artifacts[1], self.artifacts[0]], extra_detail: [self.extra_detail[1], self.extra_detail[0]] }
    }
}

/// Copies closer than this in grid excess are as clean as each other. Set from the test ladder in
/// `keeper_verdict.rs`: an upscale and a clean copy differ by 0.05 at most (resampling blurs the
/// grid it measures), a q70 and a q95 export by 0.14, a q70 re-saved at q100 by 0.001.
pub const FIDELITY_BAND: f64 = 0.09;
/// A copy has real extra detail when its loss on being brought to the common scale and back, less
/// its own artifacts, is at least this. The ladder: an upscale reads 0.008 and a heavily
/// compressed upscale 0.006, real detail 0.027 (heavily compressed) and 0.074 (clean).
pub const DETAIL_MIN: f64 = 0.016;
/// How much each unit of a copy's own grid excess counts as loss that is not detail; the ladder
/// puts it between 0.004 (a heavily compressed upscale must not read as detail) and 0.014.
pub const ARTIFACT_LOSS_WEIGHT: f64 = 0.008;

fn gray_of(luma: &[u8], width: usize, height: usize) -> image::GrayImage {
    image::GrayImage::from_raw(width as u32, height as u32, luma.to_vec()).unwrap_or_else(|| image::GrayImage::new(width as u32, height as u32))
}

fn resized_gray(img: &image::GrayImage, width: usize, height: usize) -> image::GrayImage {
    image::imageops::resize(img, width.max(1) as u32, height.max(1) as u32, image::imageops::FilterType::Lanczos3)
}

/// How much stronger brightness steps are where a block grid of the given periods has its borders
/// than half a block away from them, so detail that happens to line up is not read as a grid.
fn grid_excess(luma: &[u8], w: usize, h: usize, period_x: f64, period_y: f64) -> f64 {
    if w < 3 || h < 3 || period_x < 1.5 || period_y < 1.5 {
        return 0.0;
    }
    let border = |i: usize, period: f64, shift: f64| (((i + 1) as f64 + shift) / period).floor() > ((i as f64 + shift) / period).floor();
    let mut sums = [(0i64, 0i64); 2];
    let (mut inner, mut inners) = (0i64, 0i64);
    for y in 0..h - 1 {
        for x in 0..w - 1 {
            let i = y * w + x;
            let dx = (i64::from(luma[i + 1]) - i64::from(luma[i])).abs();
            let dy = (i64::from(luma[i + w]) - i64::from(luma[i])).abs();
            let mut on_border = false;
            for (k, shift) in [(0, 0.0), (1, 0.5)] {
                if border(x, period_x, shift * period_x) {
                    sums[k].0 += dx;
                    sums[k].1 += 1;
                    on_border = true;
                }
                if border(y, period_y, shift * period_y) {
                    sums[k].0 += dy;
                    sums[k].1 += 1;
                    on_border = true;
                }
            }
            if !on_border {
                inner += dx + dy;
                inners += 2;
            }
        }
    }
    if inner == 0 || inners == 0 || sums[0].1 == 0 || sums[1].1 == 0 {
        return 0.0;
    }
    let base = inner as f64 / inners as f64;
    let ratio = |k: usize| (sums[k].0 as f64 / sums[k].1 as f64) / base;
    (ratio(0) - ratio(1)).max(0.0)
}

/// [`PairMeasures`] of two copies of one picture.
pub fn measure_pair(a: &Picture, b: &Picture) -> PairMeasures {
    let scale = if a.width * a.height <= b.width * b.height { (a.width, a.height) } else { (b.width, b.height) };
    let mut artifacts = [0.0; 2];
    let mut extra_detail = [0.0; 2];
    for (k, p) in [a, b].into_iter().enumerate() {
        let luma = p.luma();
        let own = grid_excess(&luma, p.width, p.height, 8.0, 8.0);
        if (p.width, p.height) == scale {
            artifacts[k] = own;
            continue;
        }
        let full = gray_of(&luma, p.width, p.height);
        let down = resized_gray(&full, scale.0, scale.1);
        artifacts[k] = grid_excess(down.as_raw(), scale.0, scale.1, 8.0 * scale.0 as f64 / p.width as f64, 8.0 * scale.1 as f64 / p.height as f64);
        let up = resized_gray(&down, p.width, p.height);
        let loss = 1.0 - ssim(&luma, up.as_raw(), p.width, p.height).mean;
        extra_detail[k] = (loss - ARTIFACT_LOSS_WEIGHT * own).max(0.0);
    }
    PairMeasures { scale, artifacts, extra_detail }
}

/// How two pictures differ, pixel by pixel in luma, with the second resampled to the first's size
/// when they are not the same size.
pub struct Difference {
    pub deltas: Vec<u8>,
    /// A's brightness minus B's, plus 128, clamped to 0 to 255.
    pub signed: Vec<u8>,
    /// The brightness of each picture on A's pixel grid (B resampled when the sizes differ).
    pub luma_a: Vec<u8>,
    pub luma_b: Vec<u8>,
    pub width: usize,
    pub height: usize,
    pub mean_difference: f64,
    /// The share of pixels that differ by more than a few levels.
    pub changed_share: f64,
    /// Peak signal to noise ratio in dB over the colour channels; higher is more alike.
    pub psnr: f64,
    pub peak: u8,
    pub resampled: bool,
}

pub const CHANGED_THRESHOLD: i64 = 8;

pub fn difference(a: &Picture, b: &Picture) -> Difference {
    let (wa, ha, wb, hb) = (a.width, a.height, b.width, b.height);
    let same = wa == wb && ha == hb;
    let n = wa * ha;
    let (mut deltas, mut signed, mut luma_a, mut luma_b) = (vec![0u8; n], vec![0u8; n], vec![0u8; n], vec![0u8; n]);
    let (mut sum, mut changed, mut peak, mut squared) = (0i64, 0usize, 0i64, 0i64);
    for y in 0..ha {
        let by = if same { y } else { y * hb / ha };
        for x in 0..wa {
            let bx = if same { x } else { x * wb / wa };
            let (i, j) = ((y * wa + x) * 4, (by * wb + bx) * 4);
            let (pa, pb) = (&a.rgba[i..i + 3], &b.rgba[j..j + 3]);
            let (dr, dg, db) = (i64::from(pa[0]) - i64::from(pb[0]), i64::from(pa[1]) - i64::from(pb[1]), i64::from(pa[2]) - i64::from(pb[2]));
            let (la, lb) = (luma_of(pa[0], pa[1], pa[2]), luma_of(pb[0], pb[1], pb[2]));
            let d = (la - lb).abs();
            let k = y * wa + x;
            luma_a[k] = la as u8;
            luma_b[k] = lb as u8;
            signed[k] = (128 + (la - lb)).clamp(0, 255) as u8;
            deltas[k] = d as u8;
            sum += d;
            if d > CHANGED_THRESHOLD {
                changed += 1;
            }
            peak = peak.max(d);
            squared += dr * dr + dg * dg + db * db;
        }
    }
    let count = n.max(1) as f64;
    let mse = squared as f64 / (count * 3.0);
    Difference {
        deltas,
        signed,
        luma_a,
        luma_b,
        width: wa,
        height: ha,
        mean_difference: sum as f64 / count,
        changed_share: changed as f64 / count,
        psnr: if mse == 0.0 { f64::INFINITY } else { 10.0 * (255.0 * 255.0 / mse).log10() },
        peak: peak as u8,
        resampled: !same,
    }
}

/// The heat map's colours from no difference up: each is `HEAT_LEVELS_PER_STOP / gain` levels more
/// than the one before.
pub const HEAT_STOPS: [[u8; 3]; 5] = [[0, 0, 0], [20, 30, 200], [190, 40, 190], [250, 140, 30], [255, 240, 80]];
pub const HEAT_LEVELS_PER_STOP: u32 = 16;

fn blend(from: [u8; 3], to: [u8; 3], f: f64, out: &mut [u8]) {
    for c in 0..3 {
        out[c] = (f64::from(from[c]) + (f64::from(to[c]) - f64::from(from[c])) * f).round() as u8;
    }
    out[3] = 255;
}

/// `deltas` as a heat map: black where nothing changed, then blue, magenta, orange and yellow as
/// the difference grows; `gain` multiplies the difference first, and a difference of 64 levels
/// (after the gain) is the hottest.
pub fn heatmap(deltas: &[u8], gain: u32) -> Vec<u8> {
    let mut out = vec![0u8; deltas.len() * 4];
    for (i, &d) in deltas.iter().enumerate() {
        let t = (f64::from(d) * f64::from(gain) / 64.0).clamp(0.0, 1.0) * (HEAT_STOPS.len() - 1) as f64;
        let k = (t.floor() as usize).min(HEAT_STOPS.len() - 2);
        blend(HEAT_STOPS[k], HEAT_STOPS[k + 1], t - k as f64, &mut out[i * 4..i * 4 + 4]);
    }
    out
}

pub const SIGNED_POSITIVE: [[u8; 3]; 3] = [[0, 0, 0], [230, 40, 40], [255, 215, 90]];
pub const SIGNED_NEGATIVE: [[u8; 3]; 3] = [[0, 0, 0], [40, 90, 235], [90, 225, 255]];

/// `signed` (128 where equal) as a map with no colour where the pictures agree, red and then
/// yellow where A is brighter, blue and then cyan where B is; `gain` multiplies the difference
/// and 64 levels (after the gain) is the strongest colour.
pub fn signed_heatmap(signed: &[u8], gain: u32) -> Vec<u8> {
    let mut out = vec![0u8; signed.len() * 4];
    for (i, &s) in signed.iter().enumerate() {
        let d = (i64::from(s) - 128) * i64::from(gain);
        let stops = if d >= 0 { &SIGNED_POSITIVE } else { &SIGNED_NEGATIVE };
        let t = (d.abs() as f64 / 64.0).clamp(0.0, 1.0) * 2.0;
        let k = (t.floor() as usize).min(1);
        blend(stops[k], stops[k + 1], t - k as f64, &mut out[i * 4..i * 4 + 4]);
    }
    out
}

/// Local structural similarity of two brightness pictures of one size, over 8x8 windows every 4
/// pixels. `map` holds `255 * (1 - ssim)` per window (clamped), `mean` the average SSIM.
pub struct Ssim {
    pub map: Vec<u8>,
    pub width: usize,
    pub height: usize,
    pub mean: f64,
}

pub fn ssim(a: &[u8], b: &[u8], w: usize, h: usize) -> Ssim {
    const WINDOW: usize = 8;
    const STRIDE: usize = 4;
    const C1: f64 = 6.5025;
    const C2: f64 = 58.5225;
    if w < WINDOW || h < WINDOW {
        return Ssim { map: Vec::new(), width: 0, height: 0, mean: 1.0 };
    }
    let (mw, mh) = ((w - WINDOW) / STRIDE + 1, (h - WINDOW) / STRIDE + 1);
    let mut map = vec![0u8; mw * mh];
    let mut total = 0.0;
    let n = (WINDOW * WINDOW) as f64;
    for by in 0..mh {
        for bx in 0..mw {
            let (mut sa, mut sb, mut saa, mut sbb, mut sab) = (0i64, 0i64, 0i64, 0i64, 0i64);
            for y in 0..WINDOW {
                let row = (by * STRIDE + y) * w + bx * STRIDE;
                for x in 0..WINDOW {
                    let (p, q) = (i64::from(a[row + x]), i64::from(b[row + x]));
                    sa += p;
                    sb += q;
                    saa += p * p;
                    sbb += q * q;
                    sab += p * q;
                }
            }
            let (ma, mb) = (sa as f64 / n, sb as f64 / n);
            let (va, vb, cov) = (saa as f64 / n - ma * ma, sbb as f64 / n - mb * mb, sab as f64 / n - ma * mb);
            let value = ((2.0 * ma * mb + C1) * (2.0 * cov + C2)) / ((ma * ma + mb * mb + C1) * (va + vb + C2));
            total += value;
            map[by * mw + bx] = ((1.0 - value) * 255.0).round().clamp(0.0, 255.0) as u8;
        }
    }
    Ssim { map, width: mw, height: mh, mean: total / (mw * mh) as f64 }
}

/// The detail of two pictures by scale: the average power spectrum of 256x256 tiles of the
/// brightness (Hann window), the middle being the coarsest scales and the edges the finest, drawn
/// on one shared scale so the two can be compared. `fine_share` is the share of the energy beyond
/// half the finest scale.
pub struct Spectra {
    pub rgba_a: Vec<u8>,
    pub rgba_b: Vec<u8>,
    pub fine_share_a: f64,
    pub fine_share_b: f64,
}

pub const SPECTRUM_SIDE: usize = 256;

pub fn spectra(a: &Picture, b: &Picture) -> Spectra {
    let (pa, pb) = (log_spectrum(a), log_spectrum(b));
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for v in pa.iter().chain(pb.iter()).flat_map(|s| s.0.iter()) {
        lo = lo.min(*v);
        hi = hi.max(*v);
    }
    let draw = |s: &Option<(Vec<f64>, f64)>| -> Vec<u8> {
        let mut out = vec![0u8; SPECTRUM_SIDE * SPECTRUM_SIDE * 4];
        for i in 0..SPECTRUM_SIDE * SPECTRUM_SIDE {
            let v = match s {
                Some((logs, _)) if hi > lo => (logs[i] - lo) / (hi - lo),
                _ => 0.0,
            };
            let t = v.clamp(0.0, 1.0) * (HEAT_STOPS.len() - 1) as f64;
            let k = (t.floor() as usize).min(HEAT_STOPS.len() - 2);
            blend(HEAT_STOPS[k], HEAT_STOPS[k + 1], t - k as f64, &mut out[i * 4..i * 4 + 4]);
        }
        out
    };
    Spectra { rgba_a: draw(&pa), rgba_b: draw(&pb), fine_share_a: pa.as_ref().map_or(0.0, |s| s.1), fine_share_b: pb.as_ref().map_or(0.0, |s| s.1) }
}

fn log_spectrum(picture: &Picture) -> Option<(Vec<f64>, f64)> {
    const N: usize = SPECTRUM_SIDE;
    let (w, h) = (picture.width, picture.height);
    if w < N || h < N {
        return None;
    }
    let (nx, ny) = ((w / N).min(4), (h / N).min(4));
    let mut power = vec![0f64; N * N];
    let hann: Vec<f64> = (0..N).map(|i| 0.5 - 0.5 * (2.0 * PI * i as f64 / (N - 1) as f64).cos()).collect();
    let (mut re, mut im) = (vec![0f64; N * N], vec![0f64; N * N]);
    let (mut line_re, mut line_im) = (vec![0f64; N], vec![0f64; N]);
    for ty in 0..ny {
        for tx in 0..nx {
            let x0 = if nx == 1 { 0 } else { tx * (w - N) / (nx - 1) };
            let y0 = if ny == 1 { 0 } else { ty * (h - N) / (ny - 1) };
            let mut mean = 0.0;
            for y in 0..N {
                for x in 0..N {
                    let i = ((y0 + y) * w + x0 + x) * 4;
                    let l = (f64::from(picture.rgba[i]) * 299.0 + f64::from(picture.rgba[i + 1]) * 587.0 + f64::from(picture.rgba[i + 2]) * 114.0) / 1000.0;
                    re[y * N + x] = l;
                    mean += l;
                }
            }
            mean /= (N * N) as f64;
            for y in 0..N {
                for x in 0..N {
                    re[y * N + x] = (re[y * N + x] - mean) * hann[x] * hann[y];
                    im[y * N + x] = 0.0;
                }
            }
            for y in 0..N {
                for x in 0..N {
                    line_re[x] = re[y * N + x];
                    line_im[x] = im[y * N + x];
                }
                fft(&mut line_re, &mut line_im);
                for x in 0..N {
                    re[y * N + x] = line_re[x];
                    im[y * N + x] = line_im[x];
                }
            }
            for x in 0..N {
                for y in 0..N {
                    line_re[y] = re[y * N + x];
                    line_im[y] = im[y * N + x];
                }
                fft(&mut line_re, &mut line_im);
                for y in 0..N {
                    power[y * N + x] += line_re[y] * line_re[y] + line_im[y] * line_im[y];
                }
            }
        }
    }
    let mut logs = vec![0f64; N * N];
    let (mut total, mut fine) = (0.0, 0.0);
    for y in 0..N {
        for x in 0..N {
            let (sx, sy) = ((x + N / 2) % N, (y + N / 2) % N);
            let p = power[y * N + x] / (nx * ny) as f64;
            logs[sy * N + sx] = (1.0 + p).ln();
            let fx = (if x < N / 2 { x as i64 } else { x as i64 - N as i64 }).abs();
            let fy = (if y < N / 2 { y as i64 } else { y as i64 - N as i64 }).abs();
            if fx == 0 && fy == 0 {
                continue;
            }
            total += p;
            if ((fx * fx + fy * fy) as f64).sqrt() > N as f64 / 4.0 {
                fine += p;
            }
        }
    }
    Some((logs, if total == 0.0 { 0.0 } else { fine / total }))
}

fn fft(re: &mut [f64], im: &mut [f64]) {
    let n = re.len();
    let mut j = 0usize;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j ^= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let angle = -2.0 * PI / len as f64;
        let (wr, wi) = (angle.cos(), angle.sin());
        let half = len / 2;
        for i in (0..n).step_by(len) {
            let (mut cr, mut ci) = (1.0, 0.0);
            for k in 0..half {
                let (ur, ui) = (re[i + k], im[i + k]);
                let vr = re[i + k + half] * cr - im[i + k + half] * ci;
                let vi = re[i + k + half] * ci + im[i + k + half] * cr;
                re[i + k] = ur + vr;
                im[i + k] = ui + vi;
                re[i + k + half] = ur - vr;
                im[i + k + half] = ui - vi;
                let next = cr * wr - ci * wi;
                ci = cr * wi + ci * wr;
                cr = next;
            }
        }
        len <<= 1;
    }
}

/// Where a picture is noisy: the Immerkaer noise estimate (the standard deviation, in levels) per
/// 16x16 block, as `16 * sigma` bytes so the heat map's scale applies.
pub struct NoiseMap {
    pub map: Vec<u8>,
    pub width: usize,
    pub height: usize,
}

pub fn noise_map(picture: &Picture) -> NoiseMap {
    const BLOCK: usize = 16;
    let (w, h) = (picture.width, picture.height);
    let luma = picture.luma();
    let (mw, mh) = (w / BLOCK, h / BLOCK);
    let mut map = vec![0u8; mw * mh];
    let scale = (PI / 2.0).sqrt() / 6.0;
    for by in 0..mh {
        for bx in 0..mw {
            let (mut sum, mut count) = (0i64, 0i64);
            for y in (by * BLOCK).max(1)..((by + 1) * BLOCK).min(h - 1) {
                for x in (bx * BLOCK).max(1)..((bx + 1) * BLOCK).min(w - 1) {
                    let i = y * w + x;
                    let at = |j: usize| i64::from(luma[j]);
                    sum += (at(i - w - 1) + at(i - w + 1) + at(i + w - 1) + at(i + w + 1) - 2 * (at(i - w) + at(i + w) + at(i - 1) + at(i + 1)) + 4 * at(i)).abs();
                    count += 1;
                }
            }
            let sigma = if count == 0 { 0.0 } else { scale * sum as f64 / count as f64 };
            map[by * mw + bx] = (sigma * 16.0).round().clamp(0.0, 255.0) as u8;
        }
    }
    NoiseMap { map, width: mw, height: mh }
}

const STANDARD_LUMA: [i64; 64] = [
    16, 11, 10, 16, 24, 40, 51, 61, 12, 12, 14, 19, 26, 58, 60, 55, 14, 13, 16, 24, 40, 57, 69, 56, 14, 17, 22, 29, 51, 87, 80, 62, 18, 22, 37, 56, 68, 109, 103, 77, 24, 35, 55, 64, 81, 104, 113, 92, 49, 64,
    78, 87, 103, 121, 120, 101, 72, 92, 95, 98, 112, 100, 103, 99,
];

const ZIGZAG: [usize; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20, 13, 6, 7, 14, 21, 28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59, 52, 45, 38, 31,
    39, 46, 53, 60, 61, 54, 47, 55, 62, 63,
];

/// The libjpeg quality setting that gives the luminance quantisation table in `bytes`, or none if
/// it is not a JPEG with one. A table that is not libjpeg's own scaling gives a rough figure.
pub fn jpeg_quality_of(bytes: &[u8]) -> Option<u8> {
    if bytes.len() < 4 || bytes[0] != 0xFF || bytes[1] != 0xD8 {
        return None;
    }
    let mut i = 2;
    while i + 4 < bytes.len() {
        if bytes[i] != 0xFF {
            i += 1;
            continue;
        }
        let marker = bytes[i + 1];
        if marker == 0xFF {
            i += 1;
            continue;
        }
        if marker == 0xD9 || marker == 0xDA {
            return None;
        }
        let length = (usize::from(bytes[i + 2]) << 8) | usize::from(bytes[i + 3]);
        if marker == 0xDB {
            let mut p = i + 4;
            let end = i + 2 + length;
            while p < end && p < bytes.len() {
                let precision = bytes[p] >> 4;
                let id = bytes[p] & 15;
                p += 1;
                let size = if precision == 0 { 64 } else { 128 };
                if p + size > bytes.len() {
                    return None;
                }
                if id == 0 {
                    let (mut scale_sum, mut counted) = (0.0, 0);
                    for k in 0..64 {
                        let t = if precision == 0 { i64::from(bytes[p + k]) } else { (i64::from(bytes[p + 2 * k]) << 8) | i64::from(bytes[p + 2 * k + 1]) };
                        if t <= 1 || t >= 255 {
                            continue;
                        }
                        scale_sum += (t * 100 - 50) as f64 / STANDARD_LUMA[ZIGZAG[k]] as f64;
                        counted += 1;
                    }
                    if counted == 0 {
                        return Some(100);
                    }
                    let scale = scale_sum / f64::from(counted);
                    let quality = if scale <= 100.0 { (200.0 - scale) / 2.0 } else { 5000.0 / scale };
                    return Some(quality.round().clamp(1.0, 100.0) as u8);
                }
                p += size;
            }
        }
        i += 2 + length;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(width: usize, height: usize, f: impl Fn(usize, usize) -> [u8; 3]) -> Picture {
        let mut rgba = Vec::with_capacity(width * height * 4);
        for y in 0..height {
            for x in 0..width {
                let [r, g, b] = f(x, y);
                rgba.extend([r, g, b, 255]);
            }
        }
        Picture { rgba, width, height, file_bytes: 1000, jpeg_quality: None }
    }

    #[test]
    fn identical_pictures_do_not_differ() {
        let a = picture(40, 30, |x, y| [(x * 6) as u8, (y * 8) as u8, 90]);
        let d = difference(&a, &a);
        assert_eq!((d.mean_difference, d.changed_share, d.peak, d.resampled), (0.0, 0.0, 0, false));
        assert!(d.psnr.is_infinite());
        assert!(d.signed.iter().all(|&s| s == 128));
        let s = ssim(&d.luma_a, &d.luma_b, d.width, d.height);
        assert!((s.mean - 1.0).abs() < 1e-9 && s.map.iter().all(|&v| v == 0));
    }

    #[test]
    fn a_brighter_picture_is_signed_and_resampled() {
        let a = picture(40, 30, |_, _| [200, 200, 200]);
        let b = picture(20, 15, |_, _| [100, 100, 100]);
        let d = difference(&a, &b);
        assert!(d.resampled && d.deltas.iter().all(|&v| v == 100) && d.signed.iter().all(|&v| v == 228));
        assert!((d.changed_share - 1.0).abs() < 1e-9 && d.psnr.is_finite());
    }

    #[test]
    fn heat_maps_run_from_black_to_yellow() {
        let map = heatmap(&[0, 64, 255], 1);
        assert_eq!(&map[0..4], &[0, 0, 0, 255]);
        assert_eq!(&map[4..8], &[255, 240, 80, 255]);
        assert_eq!(&map[8..12], &[255, 240, 80, 255]);
        let faint = heatmap(&[4], 16);
        assert_eq!(&faint[0..4], &heatmap(&[64], 1)[0..4]);
        let signed = signed_heatmap(&[128, 192, 64], 1);
        assert_eq!(&signed[0..4], &[0, 0, 0, 255]);
        assert_eq!(&signed[4..8], &[255, 215, 90, 255]);
        assert_eq!(&signed[8..12], &[90, 225, 255, 255]);
    }

    #[test]
    fn noise_shows_in_the_estimate_and_the_map() {
        let flat = picture(64, 64, |_, _| [120, 120, 120]);
        let noisy = picture(64, 64, |x, y| {
            let v = ((x * 7 + y * 13) % 17) as u8 * 6;
            [v, v, v]
        });
        assert_eq!(quality(&flat).noise, 0.0);
        assert!(quality(&noisy).noise > 5.0);
        assert!(noise_map(&noisy).map.iter().all(|&v| v > 0) && noise_map(&flat).map.iter().all(|&v| v == 0));
        assert_eq!((noise_map(&noisy).width, noise_map(&noisy).height), (4, 4));
    }

    #[test]
    fn a_fine_pattern_has_more_energy_in_fine_detail() {
        let smooth = picture(256, 256, |x, _| [(x as f64 / 256.0 * 255.0) as u8; 3]);
        let fine = picture(256, 256, |x, y| [if (x + y) % 2 == 0 { 255 } else { 0 }; 3]);
        let s = spectra(&smooth, &fine);
        assert!(s.fine_share_b > 0.9 && s.fine_share_a < 0.1, "{} {}", s.fine_share_a, s.fine_share_b);
        let small = picture(100, 100, |_, _| [0, 0, 0]);
        assert_eq!(spectra(&small, &small).fine_share_a, 0.0);
    }

    #[test]
    fn jpeg_quality_is_read_from_the_tables() {
        let jpeg = |quality: u8| {
            let mut bytes = Vec::new();
            let image = image::RgbImage::from_fn(32, 32, |x, y| image::Rgb([(x * 8) as u8, (y * 8) as u8, 50]));
            image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, quality).encode_image(&image).unwrap();
            bytes
        };
        for quality in [50u8, 75, 92] {
            let found = jpeg_quality_of(&jpeg(quality)).unwrap();
            assert!((i32::from(found) - i32::from(quality)).abs() <= 2, "{quality} read as {found}");
        }
        assert_eq!(jpeg_quality_of(b"not a jpeg"), None);
    }
}
