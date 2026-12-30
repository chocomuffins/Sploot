//! Integration tests: EXR and Radiance HDR files (load, header and stats).
//!
//! The files in samples/hdr come from tools/make_test_hdr.py: 16 x 8 pixels, four 4 px wide bands
//! of 0.25, 1, 4 and 64 in red (green is half of it, blue a quarter), and a black top row.
use sploot_core::load::{self, LoadedImage};
use sploot_core::stats::{DEFAULT_BINS, Histograms, ImageStats};
use sploot_core::{ColorSpace, linear_to_stored_u8};
use std::path::{Path, PathBuf};

fn sample(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../samples/hdr")
        .join(name)
}

fn load_linear(name: &str) -> LoadedImage {
    load::load(&sample(name), ColorSpace::Linear).unwrap_or_else(|e| panic!("{e}"))
}

/// The color the generator wrote at x, y.
fn expected(x: usize, y: usize) -> [f32; 3] {
    let v = if y == 0 {
        0.0
    } else {
        [0.25, 1.0, 4.0, 64.0][x / 4]
    };
    [v, v / 2.0, v / 4.0]
}

/// Checks every pixel. The values are exact in half, float and RGBE, so no tolerance.
fn assert_bands(name: &str) {
    let img = load_linear(name);
    assert_eq!((img.width, img.height), (16, 8), "{name}");
    for (i, p) in img.pixels.iter().enumerate() {
        let (x, y) = (i % 16, i / 16);
        assert_eq!(p[..3], expected(x, y), "{name} at {x}, {y}");
    }
}

#[test]
fn exr_values_are_exact_including_above_one() {
    for name in [
        "sploot_half_rgb.exr",
        "sploot_half_rgba.exr",
        "sploot_float_rgb.exr",
        "sploot_float_uncompressed.exr",
    ] {
        assert_bands(name);
    }
}

#[test]
fn hdr_values_are_exact_including_above_one() {
    assert_bands("sploot_rle.hdr");
    assert_bands("sploot_flat.hdr");
}

#[test]
fn exr_alpha_is_read_and_defaults_to_one() {
    let rgba = load_linear("sploot_half_rgba.exr");
    assert_eq!(rgba.format.to_string(), "16-bit float RGBA");
    assert_eq!(rgba.pixels[0][3], 1.0);
    assert_eq!(rgba.pixels[15][3], 0.5);

    let rgb = load_linear("sploot_half_rgb.exr");
    assert!(rgb.pixels.iter().all(|p| p[3] == 1.0));
}

#[test]
fn header_matches_load() {
    for name in [
        "sploot_half_rgba.exr",
        "sploot_float_rgb.exr",
        "sploot_crop.exr",
        "sploot_gray.exr",
        "sploot_gray_alpha_crop.exr",
        "sploot_rle.hdr",
        "sploot_rgbe_signature.hdr",
    ] {
        let img = load_linear(name);
        let header = load::header(&sample(name)).unwrap();
        assert_eq!(header, (img.width, img.height, img.format), "{name}");
    }
}

/// The display window is the frame: a smaller data window is padded with black, and pixels
/// outside the frame (overscan, 1000.0 in this file) are dropped.
#[test]
fn exr_display_window_is_the_frame() {
    assert_bands("sploot_overscan.exr");

    let crop = load_linear("sploot_crop.exr");
    assert_eq!((crop.width, crop.height), (16, 8));
    for (i, p) in crop.pixels.iter().enumerate() {
        let (x, y) = (i % 16, i / 16);
        let want = if x < 8 { [0.0; 3] } else { expected(x, y) };
        assert_eq!(p[..3], want, "at {x}, {y}");
    }
}

/// Average red = (0.25 + 1 + 4 + 64) / 4 * 7 / 8 = 15.1484375 (the top row is black).
#[test]
fn stats_keep_values_above_one() {
    for name in ["sploot_half_rgb.exr", "sploot_rle.hdr"] {
        let img = load_linear(name);
        let stats = ImageStats::from_pixels(&img.pixels, None).unwrap();
        let rgb = stats.rgb.unwrap();
        assert_eq!(rgb.average, [15.1484375, 7.57421875, 3.787109375], "{name}");
        assert_eq!(rgb.max, [64.0, 32.0, 16.0], "{name}");
        assert_eq!(rgb.min, [0.0; 3], "{name}");

        // Rec. 709: 0.2126 + 0.7152 / 2 + 0.0722 / 4 = 0.58825 per unit of red.
        let luminance = stats.luminance.unwrap();
        assert!((luminance.average - 15.1484375 * 0.58825).abs() < 1e-4);
        assert!((luminance.max - 64.0 * 0.58825).abs() < 1e-4);

        // The 8-bit column can only clamp.
        assert_eq!(linear_to_stored_u8(64.0, ColorSpace::Linear), 255);

        // Red is above 1 in two of the four bands, on 7 of 8 rows.
        let h = Histograms::from_pixels(&img.pixels, None, ColorSpace::Linear, DEFAULT_BINS);
        assert_eq!(h.rgb_outside, [56, 56, 28], "{name}");
    }
}

/// Row 1 starts with a NaN red, an infinite green, a -infinite blue and a red of -0.5.
#[test]
fn nan_inf_and_negative_values_survive_loading() {
    let img = load_linear("sploot_nan_inf.exr");
    let row = &img.pixels[16..];
    assert!(row[0][0].is_nan());
    assert_eq!(row[1][1], f32::INFINITY);
    assert_eq!(row[2][2], f32::NEG_INFINITY);
    assert_eq!(row[3][0], -0.5);

    let stats = ImageStats::from_pixels(&img.pixels, None).unwrap();
    let rgb = stats.rgb.unwrap();
    assert_eq!(rgb.nan_count, [1, 1, 1]);
    assert_eq!(rgb.min, [-0.5, 0.0, 0.0]);
    assert_eq!(rgb.max, [64.0, 32.0, 16.0]);
    assert!(rgb.average.iter().all(|v| v.is_finite()));

    let luminance = stats.luminance.unwrap();
    assert_eq!(luminance.nan_count, 3);
    assert!(luminance.average.is_finite() && luminance.log_average.is_finite());
}

#[test]
fn exr_reports_half_and_float() {
    let format = |name: &str| load::header(&sample(name)).unwrap().2.to_string();
    assert_eq!(format("sploot_half_rgb.exr"), "16-bit float RGB");
    assert_eq!(format("sploot_float_rgb.exr"), "32-bit float RGB");
    assert_eq!(format("sploot_gray.exr"), "16-bit float gray");
    assert_eq!(
        format("sploot_gray_alpha_crop.exr"),
        "32-bit float gray + alpha"
    );
}

/// One channel, copied to R, G and B; the average luminance is the average value.
#[test]
fn gray_exr_loads() {
    let img = load_linear("sploot_gray.exr");
    assert_eq!((img.width, img.height), (16, 8));
    for (i, p) in img.pixels.iter().enumerate() {
        let v = expected(i % 16, i / 16)[0];
        assert_eq!(*p, [v, v, v, 1.0], "pixel {i}");
    }
    let stats = ImageStats::from_pixels(&img.pixels, None).unwrap();
    assert!((stats.luminance.unwrap().average - 15.1484375).abs() < 1e-4);
}

/// A channel called "height" with alpha, stored for the right half of the frame only.
#[test]
fn gray_exr_with_alpha_and_crop_loads() {
    let img = load_linear("sploot_gray_alpha_crop.exr");
    assert_eq!((img.width, img.height), (16, 8));
    for (i, p) in img.pixels.iter().enumerate() {
        let (x, y) = (i % 16, i / 16);
        let v = expected(x, y)[0];
        let want = if x < 8 { [0.0; 4] } else { [v, v, v, 0.5] };
        assert_eq!(*p, want, "at {x}, {y}");
    }
}

/// Without an alpha channel the whole frame is opaque, like an RGB file.
#[test]
fn cropped_exr_without_alpha_is_opaque() {
    for name in ["sploot_gray_crop.exr", "sploot_crop.exr"] {
        let img = load_linear(name);
        assert!(img.pixels.iter().all(|p| p[3] == 1.0), "{name}");
        assert_eq!(img.pixels[16][0], 0.0, "{name}");
        assert_eq!(img.pixels[16 + 15][0], 64.0, "{name}");
    }
}

/// Luminance / chroma EXRs aren't supported: an error that names the channels, not a wrong image.
#[test]
fn exr_with_other_channels_is_a_clear_error() {
    let path = sample("sploot_luma_chroma.exr");
    let load_error = load::load(&path, ColorSpace::Linear).unwrap_err();
    let header_error = load::header(&path).unwrap_err();
    for error in [load_error, header_error] {
        assert!(error.to_string().contains("BY, RY, Y"), "{error}");
    }
}

/// Written by Bruce Walter's widely copied rgbe.c, among others.
#[test]
fn hdr_with_rgbe_signature_loads() {
    assert_bands("sploot_rgbe_signature.hdr");
}

/// EXPOSURE=2 means the stored values were already multiplied by 2.
#[test]
fn hdr_exposure_is_undone() {
    let img = load_linear("sploot_exposure2.hdr");
    for (i, p) in img.pixels.iter().enumerate() {
        let want = expected(i % 16, i / 16).map(|v| v / 2.0);
        assert_eq!(p[..3], want, "pixel {i}");
    }
}
