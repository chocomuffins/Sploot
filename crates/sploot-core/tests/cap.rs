//! Integration tests: reducing large images for stats (load::load_capped, load::capped_size).
use sploot_core::ColorSpace;
use sploot_core::load::{self, STATS_MAX_SIDE, capped_size};
use sploot_core::stats::{ImageStats, LuminanceStats, RgbStats};
use std::path::{Path, PathBuf};

fn sample(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../samples")
        .join(name)
}

fn stats(name: &str, space: ColorSpace, max_side: Option<u32>) -> (RgbStats, LuminanceStats) {
    let img = load::load_capped(&sample(name), space, max_side).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(img.pixels.len(), img.width as usize * img.height as usize);
    let stats = ImageStats::from_pixels(&img.pixels, None).unwrap();
    (stats.rgb.unwrap(), stats.luminance.unwrap())
}

#[test]
fn capped_size_keeps_the_aspect_ratio() {
    let cap = Some(STATS_MAX_SIDE);
    assert_eq!(capped_size(8192, 8192, cap), (4096, 4096));
    assert_eq!(capped_size(8192, 4096, cap), (4096, 2048));
    assert_eq!(capped_size(4096, 16384, cap), (1024, 4096));
    assert_eq!(capped_size(5000, 3000, cap), (4096, 2458));
    assert_eq!(capped_size(100_000, 2, cap), (4096, 1), "never 0");
}

#[test]
fn small_images_and_no_cap_keep_their_size() {
    assert_eq!(capped_size(4096, 4096, Some(STATS_MAX_SIDE)), (4096, 4096));
    assert_eq!(capped_size(16, 8, Some(STATS_MAX_SIDE)), (16, 8));
    assert_eq!(capped_size(8192, 8192, None), (8192, 8192));
}

/// Averaging in linear space keeps the average, also when the sizes don't divide evenly
/// (512 to 300 or 511). Averaging the sRGB-encoded values instead would shift it.
#[test]
fn average_is_the_same_after_reducing() {
    for name in ["sploot_rainbow.png", "dds/sploot_albedo_source.png"] {
        let (full, full_luminance) = stats(name, ColorSpace::Srgb, None);
        for max_side in [255, 200, 128, 100, 1] {
            let (small, small_luminance) = stats(name, ColorSpace::Srgb, Some(max_side));
            for c in 0..3 {
                let difference = (small.average[c] - full.average[c]).abs();
                assert!(difference < 1e-6, "{name} at {max_side}: {difference}");
            }
            assert!((small_luminance.average - full_luminance.average).abs() < 1e-6);
        }
    }
}

/// 8192 x 4 gray 1.0 with one pixel of 64: the average is kept, the highlight is averaged down
/// to (3 * 1 + 64) / 4 = 16.75.
#[test]
fn a_single_hot_pixel_is_averaged_down() {
    let name = "hdr/sploot_wide.hdr";
    let average = 1.0 + 63.0 / (8192.0 * 4.0);

    let (full, _) = stats(name, ColorSpace::Linear, None);
    assert_eq!(full.max, [64.0; 3]);
    assert!((full.average[0] - average).abs() < 1e-9);

    let (capped, _) = stats(name, ColorSpace::Linear, Some(STATS_MAX_SIDE));
    assert_eq!(capped.max, [16.75; 3]);
    assert!((capped.average[0] - average).abs() < 1e-9);
}

/// 16 x 8 to 8 x 4: the NaN and the infinite green share a block, the -infinite blue is in the next.
#[test]
fn bad_pixels_are_still_reported_after_reducing() {
    let (rgb, luminance) = stats("hdr/sploot_nan_inf.exr", ColorSpace::Linear, Some(8));
    assert_eq!(rgb.nan_count, [1, 1, 1]);
    assert_eq!(luminance.nan_count, 2);
    assert!(luminance.average.is_finite());
}
