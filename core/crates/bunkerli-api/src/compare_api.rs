//! The Compare screen (`ComparePhotosScreen`): two decoded pictures and the views of how they
//! differ. The platform decodes the pictures (its codecs read more formats), this works them out.

use std::io::Read;
use std::sync::{Arc, OnceLock};

use bunkerli_photos::image_compare::{self as compare, Difference, NoiseMap, Picture, Spectra, Ssim};

use crate::ApiError;

/// What is known about one picture and how it is stored.
#[derive(Clone, Debug, uniffi::Record)]
pub struct ComparedPictureInfo {
    pub width: u32,
    pub height: u32,
    pub file_bytes: u64,
    pub bits_per_pixel: f64,
    /// The JPEG quality its quantisation tables correspond to.
    pub jpeg_quality: Option<u32>,
    pub noise: f64,
    pub blockiness: f64,
    pub detail: f64,
}

/// How far apart the two pictures are.
#[derive(Clone, Debug, uniffi::Record)]
pub struct ComparedDifferenceInfo {
    pub mean_difference: f64,
    pub changed_share: f64,
    /// Infinite when they are identical.
    pub psnr: f64,
    /// B was resized to match A.
    pub resampled: bool,
    /// None when the pictures are too small to measure.
    pub ssim_mean: Option<f64>,
    pub changed_threshold: u32,
}

/// A map to draw: RGBA pixels.
#[derive(Clone, Debug, uniffi::Record)]
pub struct CompareImageInfo {
    pub rgba: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

/// Two pictures read from files, compared lazily: each view is worked out on first use.
#[derive(uniffi::Object)]
pub struct PictureComparison {
    a: Picture,
    b: Picture,
    difference: OnceLock<Difference>,
    ssim: OnceLock<Ssim>,
    spectra: OnceLock<Spectra>,
    noise: OnceLock<(NoiseMap, NoiseMap)>,
}

/// The size of the file and, from its start, the JPEG quality it was stored at.
fn stored(path: &str) -> Result<(u64, Option<u8>), ApiError> {
    let failed = |e: std::io::Error| ApiError::Failed { message: e.to_string() };
    let file = std::fs::File::open(path).map_err(failed)?;
    let size = file.metadata().map_err(failed)?.len();
    let mut head = Vec::new();
    file.take(1 << 20).read_to_end(&mut head).map_err(failed)?;
    Ok((size, compare::jpeg_quality_of(&head)))
}

fn picture(path: &str, rgba: Vec<u8>, width: u32, height: u32) -> Result<Picture, ApiError> {
    if rgba.len() != width as usize * height as usize * 4 || width == 0 || height == 0 {
        return Err(ApiError::Failed { message: "the picture's pixels do not match its size".into() });
    }
    let (file_bytes, jpeg_quality) = stored(path)?;
    Ok(Picture { rgba, width: width as usize, height: height as usize, file_bytes, jpeg_quality })
}

fn image(rgba: Vec<u8>, width: usize, height: usize) -> CompareImageInfo {
    CompareImageInfo { rgba, width: width as u32, height: height as u32 }
}

impl PictureComparison {
    fn diff(&self) -> &Difference {
        self.difference.get_or_init(|| compare::difference(&self.a, &self.b))
    }

    fn structure(&self) -> &Ssim {
        self.ssim.get_or_init(|| {
            let d = self.diff();
            compare::ssim(&d.luma_a, &d.luma_b, d.width, d.height)
        })
    }
}

fn info_of(p: &Picture) -> ComparedPictureInfo {
    let q = compare::quality(p);
    ComparedPictureInfo {
        width: p.width as u32,
        height: p.height as u32,
        file_bytes: p.file_bytes,
        bits_per_pixel: p.bits_per_pixel(),
        jpeg_quality: p.jpeg_quality.map(u32::from),
        noise: q.noise,
        blockiness: q.blockiness,
        detail: q.detail,
    }
}

#[uniffi::export]
impl PictureComparison {
    /// Takes two pictures: the path of each file (for its size and how it was compressed) and its
    /// decoded RGBA pixels, orientation applied.
    #[uniffi::constructor]
    pub async fn new(a_path: String, a_rgba: Vec<u8>, a_width: u32, a_height: u32, b_path: String, b_rgba: Vec<u8>, b_width: u32, b_height: u32) -> Result<Arc<PictureComparison>, ApiError> {
        crate::blocking(move || {
            Ok(Arc::new(PictureComparison {
                a: picture(&a_path, a_rgba, a_width, a_height)?,
                b: picture(&b_path, b_rgba, b_width, b_height)?,
                difference: OnceLock::new(),
                ssim: OnceLock::new(),
                spectra: OnceLock::new(),
                noise: OnceLock::new(),
            }))
        })
        .await
    }

    pub fn picture_a(&self) -> ComparedPictureInfo {
        info_of(&self.a)
    }

    pub fn picture_b(&self) -> ComparedPictureInfo {
        info_of(&self.b)
    }

    pub async fn difference(self: Arc<Self>) -> ComparedDifferenceInfo {
        crate::blocking(move || {
            let d = self.diff();
            let s = self.structure();
            ComparedDifferenceInfo {
                mean_difference: d.mean_difference,
                changed_share: d.changed_share,
                psnr: d.psnr,
                resampled: d.resampled,
                ssim_mean: (s.width > 0).then_some(s.mean),
                changed_threshold: compare::CHANGED_THRESHOLD as u32,
            }
        })
        .await
    }

    /// The share of the energy in the finest detail of A and of B, once the spectrum has been
    /// worked out.
    pub fn fine_shares(&self) -> Option<Vec<f64>> {
        self.spectra.get().map(|s| vec![s.fine_share_a, s.fine_share_b])
    }

    /// The picture or pictures a view draws: "diff", "signed", "ssim" (all one picture), "spectrum"
    /// or "noise" (A's, then B's). `gain` makes differences stronger. Empty when the pictures are
    /// too small for the view.
    pub async fn view(self: Arc<Self>, mode: String, gain: u32) -> Vec<CompareImageInfo> {
        crate::blocking(move || {
            match mode.as_str() {
                "diff" => {
                    let d = self.diff();
                    vec![image(compare::heatmap(&d.deltas, gain), d.width, d.height)]
                }
                "signed" => {
                    let d = self.diff();
                    vec![image(compare::signed_heatmap(&d.signed, gain), d.width, d.height)]
                }
                "ssim" => {
                    let s = self.structure();
                    if s.width == 0 { Vec::new() } else { vec![image(compare::heatmap(&s.map, gain), s.width, s.height)] }
                }
                "spectrum" => {
                    let s = self.spectra.get_or_init(|| compare::spectra(&self.a, &self.b));
                    vec![image(s.rgba_a.clone(), compare::SPECTRUM_SIDE, compare::SPECTRUM_SIDE), image(s.rgba_b.clone(), compare::SPECTRUM_SIDE, compare::SPECTRUM_SIDE)]
                }
                "noise" => {
                    let (na, nb) = self.noise.get_or_init(|| (compare::noise_map(&self.a), compare::noise_map(&self.b)));
                    vec![image(compare::heatmap(&na.map, gain), na.width, na.height), image(compare::heatmap(&nb.map, gain), nb.width, nb.height)]
                }
                _ => Vec::new(),
            }
        })
        .await
    }
}
