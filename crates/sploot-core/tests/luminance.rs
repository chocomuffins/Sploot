//! Integration tests: luminance and color stats on sample images with known answers.
//! Loads through sploot-core's public API (load::load + ImageStats::from_pixels), like the CLI.
use sploot_core::load;
use sploot_core::stats::ImageStats;
use sploot_core::{ChannelLayout, ColorSpace, SampleType, StorageFormat};
use std::path::{Path, PathBuf};

/// A file in samples/, from any machine and in CI.
fn sample(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../samples")
        .join(name)
}

/// Pure black and white decode the same in sRGB and linear, so the average is 0.5 either way.
#[test]
fn checker_average_luminance_is_half() {
    for space in [ColorSpace::Srgb, ColorSpace::Linear] {
        let img = load::load(&sample("sploot_checker.png"), space).expect("sample loads");
        let stats = ImageStats::from_pixels(&img.pixels, None).expect("image has pixels");
        let luminance = stats.luminance.expect("every pixel is visible");
        assert!(
            (luminance.average - 0.5).abs() < 1e-6,
            "{space}: {}",
            luminance.average
        );
    }
}

#[test]
fn checker_average_rgb() {
    let img = load::load(&sample("sploot_uv.png"), ColorSpace::Linear).expect("sample loads");
    let stats = ImageStats::from_pixels(&img.pixels, None).expect("image has pixels");
    let color = stats.rgb.expect("every pixel is visible");

    for (idx, val) in [0.5, 0.5, 0.0].iter().enumerate() {
        assert!(
            (color.average[idx] - val).abs() < 1e-6,
            "{}: {}",
            ColorSpace::Linear,
            color.average[idx]
        );
    }
}

#[test]
fn checker_average_rgb_16bit() {
    let img = load::load(&sample("sploot_uv_16bit.png"), ColorSpace::Linear).expect("sample loads");
    let stats = ImageStats::from_pixels(&img.pixels, None).expect("image has pixels");
    let color = stats.rgb.expect("every pixel is visible");

    for (idx, val) in [0.5, 0.5, 0.0].iter().enumerate() {
        println!("{:?}: {:?}", idx, val);
        assert!(
            (color.average[idx] - val).abs() < 1e-6,
            "{}: {}",
            ColorSpace::Linear,
            color.average[idx]
        );
    }
}

/// Expected value measured from the sample with numpy (sRGB decode, Rec. 709 weights):
/// 0.43700314. "0.437" alone is 3e-6 off, more than the tolerance.
#[test]
fn rainbow_average_luminance() {
    let img = load::load(&sample("sploot_rainbow.png"), ColorSpace::Srgb).expect("sample loads");
    let stats = ImageStats::from_pixels(&img.pixels, None).expect("image has pixels");
    let luminance = stats.luminance.expect("every pixel is visible");
    assert!(
        (luminance.average - 0.437003).abs() < 1e-6,
        "{}: {}",
        ColorSpace::Srgb,
        luminance.average
    );
}

#[test]
fn uv_16bit_format_is_16bit_rgb() {
    let path = sample("sploot_uv_16bit.png");
    let expected = StorageFormat::Uncompressed {
        sample_type: SampleType::U16,
        channels: ChannelLayout::Rgb,
    };

    let (width, height, format) = load::header(&path).expect("sample header reads");
    assert_eq!((width, height), (512, 512));
    assert_eq!(format, expected);
    assert_eq!(format.to_string(), "16-bit RGB");

    let img = load::load(&path, ColorSpace::Linear).expect("sample loads");
    assert_eq!(img.format, expected);
}
