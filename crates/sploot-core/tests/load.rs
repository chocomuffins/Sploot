//! Integration tests: loading files from samples/ (load::load, load::header, storage_format).
//!
//! TODO: once DDS loading exists, every samples/dds file:
//! - mip count (9 for 256 x 256, 8 for the 200 x 120 npot file),
//! - StorageFormat (BC1 / BC3 / BC4 / BC5 / BC7, RGBA8, RGBA16F),
//! - legacy DXT1 header loads the same pixels as the DX10 BC1 file.
//!
//! The 16-bit sample (sploot_uv_16bit.png) is covered in tests/luminance.rs.
use sploot_core::load::{self, storage_format};
use sploot_core::{ChannelLayout, ColorSpace, Compression, SampleType, StorageFormat};
use std::path::{Path, PathBuf};

/// A file in samples/, from any machine and in CI.
fn sample(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../samples")
        .join(name)
}

#[test]
fn checker_is_512_8bit_rgb() {
    let img = load::load(&sample("sploot_checker.png"), ColorSpace::Srgb).expect("sample loads");
    assert_eq!((img.width, img.height), (512, 512));
    assert_eq!(img.format.to_string(), "8-bit RGB");
    assert_eq!(img.pixels.len(), 262_144);
    assert_eq!(img.color_space, ColorSpace::Srgb);
}

/// The header gives the same size and format as a full load, without decoding the pixels.
#[test]
fn header_matches_load() {
    let path = sample("sploot_checker.png");
    let (width, height, format) = load::header(&path).expect("header reads");
    let img = load::load(&path, ColorSpace::Linear).expect("sample loads");
    assert_eq!((width, height, format), (img.width, img.height, img.format));
}

/// sRGB decoding lowers every value between 0 and 1; pure black and white stay the same.
#[test]
fn srgb_and_linear_differ_except_black_and_white() {
    let path = sample("sploot_uv.png");
    let srgb = load::load(&path, ColorSpace::Srgb).expect("sample loads");
    let linear = load::load(&path, ColorSpace::Linear).expect("sample loads");

    for (s, l) in srgb.pixels.iter().zip(&linear.pixels) {
        for c in 0..3 {
            if l[c] == 0.0 || l[c] == 1.0 {
                assert_eq!(s[c], l[c]);
            } else {
                assert!(s[c] < l[c], "sRGB {} should decode below {}", s[c], l[c]);
            }
        }
    }
}

/// Alpha is stored linearly in every format, so `--srgb` must leave it alone.
#[test]
fn alpha_is_never_decoded() {
    let path = sample("dds/sploot_albedo_source.png");
    let srgb = load::load(&path, ColorSpace::Srgb).expect("sample loads");
    let linear = load::load(&path, ColorSpace::Linear).expect("sample loads");
    assert_eq!(srgb.format.to_string(), "8-bit RGBA");

    // Pixel (100, 100) has a raw alpha of 221.
    let index = 100 * srgb.width as usize + 100;
    assert_eq!(srgb.pixels[index][3], 221.0 / 255.0);

    for (s, l) in srgb.pixels.iter().zip(&linear.pixels) {
        assert_eq!(s[3], l[3]);
    }
}

#[test]
fn missing_file_is_an_error_not_a_panic() {
    let path = sample("does_not_exist.png");
    assert!(load::load(&path, ColorSpace::Srgb).is_err());
    assert!(load::header(&path).is_err());
}

/// The image crate's IO error only says "No such file or directory". To fix: wrap the
/// error in load() with the path (e.g. a SplootError, or `anyhow::Context` in the CLI).
#[test]
#[ignore = "known gap: the load error doesn't name the file"]
fn missing_file_error_names_the_path() {
    let path = sample("does_not_exist.png");
    let error = load::load(&path, ColorSpace::Srgb).unwrap_err();
    assert!(error.to_string().contains("does_not_exist.png"), "{error}");
}

#[test]
fn storage_format_from_color_type() {
    use image::ColorType as C;

    let cases = [
        (C::L8, SampleType::U8, ChannelLayout::Gray),
        (C::La8, SampleType::U8, ChannelLayout::GrayAlpha),
        (C::Rgb8, SampleType::U8, ChannelLayout::Rgb),
        (C::Rgba16, SampleType::U16, ChannelLayout::Rgba),
        (C::Rgb32F, SampleType::F32, ChannelLayout::Rgb),
        (C::Rgba32F, SampleType::F32, ChannelLayout::Rgba),
    ];
    for (color, sample_type, channels) in cases {
        assert_eq!(
            storage_format(color),
            StorageFormat::Uncompressed {
                sample_type,
                channels,
            },
            "{color:?}"
        );
    }
}

#[test]
fn storage_format_display() {
    let float = StorageFormat::Uncompressed {
        sample_type: SampleType::F32,
        channels: ChannelLayout::GrayAlpha,
    };
    assert_eq!(float.to_string(), "32-bit float gray + alpha");
    assert_eq!(StorageFormat::Block(Compression::Bc7).to_string(), "Bc7");
    assert_eq!(format!("{:>6}|", SampleType::U8), " 8-bit|");
}
