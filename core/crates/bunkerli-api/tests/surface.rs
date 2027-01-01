//! The parts of the API that need no server: comparing two pictures, the store handle the hosts
//! use for live queries and leadership, logging, and error conversion.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use bunkerli_api::*;
use bunkerli_store::{Dep, KeyRange};

fn rgba(width: u32, height: u32, shift: u8) -> Vec<u8> {
    (0..width * height).flat_map(|i| [(i % 251) as u8 ^ shift, (i % 13) as u8 * 9, (i / width) as u8, 255]).collect()
}

fn file(dir: &std::path::Path, name: &str, quality: u8) -> String {
    let path = dir.join(name);
    let picture = image::RgbImage::from_fn(64, 64, |x, y| image::Rgb([x as u8 * 4, y as u8 * 4, 128]));
    let mut bytes = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, quality).encode_image(&picture).unwrap();
    std::fs::write(&path, bytes).unwrap();
    path.to_string_lossy().into_owned()
}

#[test]
fn two_pictures_are_compared_view_by_view() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = (file(dir.path(), "a.jpg", 90), file(dir.path(), "b.jpg", 40));
    let c = PictureComparison::new(a.clone(), rgba(64, 64, 0), 64, 64, b.clone(), rgba(64, 64, 7), 64, 64).wait().unwrap();
    let (pa, pb) = (c.picture_a(), c.picture_b());
    assert_eq!((pa.width, pa.height), (64, 64));
    assert!(pa.file_bytes > 0 && pa.jpeg_quality.is_some() && pb.jpeg_quality.is_some());
    let d = c.clone().difference().wait();
    assert!(d.mean_difference > 0.0 && d.ssim_mean.is_some() && !d.resampled);
    assert!(c.fine_shares().is_none(), "not until the spectrum is worked out");
    for (mode, pictures) in [("diff", 1), ("signed", 1), ("ssim", 1), ("spectrum", 2), ("noise", 2), ("other", 0)] {
        let shown = c.clone().view(mode.into(), 4).wait();
        assert_eq!(shown.len(), pictures, "{mode}");
        for p in shown {
            assert_eq!(p.rgba.len(), (p.width * p.height * 4) as usize, "{mode}");
        }
    }
    assert_eq!(c.fine_shares().unwrap().len(), 2);

    let resized = PictureComparison::new(a.clone(), rgba(64, 64, 0), 64, 64, b.clone(), rgba(32, 32, 0), 32, 32).wait().unwrap();
    assert!(resized.clone().difference().wait().resampled);
    let tiny = PictureComparison::new(a.clone(), rgba(4, 4, 0), 4, 4, b.clone(), rgba(4, 4, 1), 4, 4).wait().unwrap();
    assert!(tiny.clone().view("ssim".into(), 1).wait().is_empty(), "too small for the structure map");
    assert!(PictureComparison::new(a.clone(), vec![0; 3], 1, 1, b.clone(), rgba(1, 1, 0), 1, 1).wait().is_err());
    assert!(PictureComparison::new(a, rgba(1, 1, 0), 0, 1, b, rgba(1, 1, 0), 1, 1).wait().is_err());
    assert!(PictureComparison::new("/nonexistent".into(), rgba(1, 1, 0), 1, 1, "/nonexistent".into(), rgba(1, 1, 0), 1, 1).wait().is_err());
}

#[derive(Default)]
struct Heard(AtomicUsize);

impl ChangeListener for Heard {
    fn changed(&self) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}

#[test]
fn the_store_handle_follows_tables_and_takes_the_lead() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().to_string_lossy().into_owned();
    let store = BunkerliStore::open(path.clone()).unwrap();
    assert!(!store.is_read_only());
    let heard = Arc::new(Heard::default());
    let sub = store.subscribe(vec![Dep::Table { table: "t".into(), range: KeyRange { from: None, to: None } }, Dep::Summary], heard.clone());
    let before = store.data_version().unwrap();
    store.touch_table("t".into(), "k".into()).unwrap();
    store.catch_up().unwrap();
    assert!(heard.0.load(Ordering::SeqCst) > 0);
    let _ = before;
    sub.cancel();
    sub.cancel();

    assert!(store.try_lead("sync".into()).unwrap());
    assert!(store.try_lead("sync".into()).unwrap(), "already leading");
    let other = BunkerliStore::open(path).unwrap();
    assert!(!other.try_lead("sync".into()).unwrap(), "one leader per kind");
    store.stop_leading("sync".into());
    assert!(other.try_lead("sync".into()).unwrap());
    assert!(BunkerliStore::open("/nonexistent/dir".into()).is_err());
}

#[test]
fn logging_goes_to_stderr_by_level() {
    init_logging(9);
    init_logging(4);
    log::info!(target: "bunkerli_api::surface", "a bunkerli record");
    log::trace!(target: "bunkerli_api::surface", "too detailed");
    log::warn!(target: "hyper", "from the http stack");
    log::info!(target: "hyper", "left out");
    log::logger().flush();
}

#[test]
fn errors_convert() {
    assert!(matches!(ApiError::from(bunkerli_store::Error::Cancelled), ApiError::Cancelled));
    let failed = ApiError::from(bunkerli_store::Error::Format("bad".into()));
    assert_eq!(failed.to_string(), "format error: bad");
    assert_eq!(ApiError::Cancelled.to_string(), "cancelled");
}
