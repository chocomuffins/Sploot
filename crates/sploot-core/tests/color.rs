//! Integration tests: sRGB <-> linear conversion, through sploot-core's public API.
use sploot_core::{
    ColorSpace, LinearColor, LinearToSrgb, REC709_LUMINANCE, REC709_TO_ACESCG, REC709_TO_XYZ,
    SrgbColor, SrgbToLinear, dot3, linear_to_srgb_rgba, linear_to_srgb_u8, linear_to_stored_u8,
    rgb_to_hex, srgb_to_linear_rgba,
};

/// Compare floats within a tolerance.
fn assert_close(a: f32, b: f32) {
    assert!((a - b).abs() < 1e-5, "{a} != {b}");
}

/// Compare every channel of two pixels within a tolerance.
fn assert_close_rgba(a: [f32; 4], b: [f32; 4]) {
    for (x, y) in a.into_iter().zip(b) {
        assert_close(x, y);
    }
}

#[test]
fn luminance() {
    assert_close(LinearColor([1.0f32; 3]).luminance(), 1.0); // white
    assert_close(LinearColor([0.0, 1.0, 0.0]).luminance(), 0.7152); // pure green
    assert_close(LinearColor([0.5f32; 3]).luminance(), 0.5); // linear grey
    assert_close(SrgbColor([0.5f32; 3]).to_linear().luminance(), 0.214041); // decoded sRGB grey
}

#[test]
fn srgb_color_to_linear_matches_each_channel() {
    let linear = SrgbColor([0.5f32; 3]).to_linear();
    for v in linear.0 {
        assert_close(v, 0.5f32.srgb_to_linear());
    }
}

#[test]
fn srgb_to_linear_rgba_test() {
    assert_close_rgba(
        srgb_to_linear_rgba([0.5, 0.5, 0.5, 0.75]),
        [0.214041, 0.214041, 0.214041, 0.75],
    );
}

#[test]
fn linear_to_srgb_rgba_test() {
    assert_close_rgba(
        linear_to_srgb_rgba([0.214041, 0.214041, 0.214041, 0.75]),
        [0.5, 0.5, 0.5, 0.75],
    );
}

#[test]
fn eight_bit() {
    assert_eq!(linear_to_srgb_u8(0.0), 0);
    assert_eq!(linear_to_srgb_u8(0.1), 89);
    assert_eq!(linear_to_srgb_u8(0.333), 156);
    assert_eq!(linear_to_srgb_u8(1.0), 255);
}

#[test]
fn eight_bit_clamps() {
    assert_eq!(linear_to_srgb_u8(4.0), 255); // HDR
    assert_eq!(linear_to_srgb_u8(-1.0), 0);
    assert_eq!(linear_to_srgb_u8(f32::NAN), 0);
}

/// Linear sources show the number stored in the file; sRGB sources are re-encoded.
#[test]
fn stored_eight_bit_follows_the_color_space() {
    for stored in 0..=255u8 {
        let raw = f32::from(stored) / 255.0;
        assert_eq!(linear_to_stored_u8(raw, ColorSpace::Linear), stored);
        assert_eq!(
            linear_to_stored_u8(raw.srgb_to_linear(), ColorSpace::Srgb),
            stored
        );
    }
    assert_eq!(linear_to_stored_u8(4.0, ColorSpace::Linear), 255); // HDR
    assert_eq!(linear_to_stored_u8(-1.0, ColorSpace::Linear), 0);
}

#[test]
fn dot3_test() {
    assert_eq!(dot3([1.0, 2.0, 3.0], [4.0, 5.0, 6.0]), 32.0);
}

#[test]
fn srgb_endpoints() {
    assert_close(0.0f32.srgb_to_linear(), 0.0);
    assert_close(1.0f32.srgb_to_linear(), 1.0);
}

#[test]
fn srgb_mid_grey() {
    assert_close(0.5f32.srgb_to_linear(), 0.214041f32);
}

#[test]
fn linear_mid_grey() {
    assert_close(0.214041f32.linear_to_srgb(), 0.5);
}

#[test]
fn hex_from_srgb8() {
    assert_eq!(rgb_to_hex([125, 78, 48]), "#7d4e30");
    assert_eq!(rgb_to_hex([0, 0, 0]), "#000000");
    assert_eq!(rgb_to_hex([255, 255, 255]), "#ffffff");
}

#[test]
fn array_versions_convert_each_channel() {
    for v in [0.5f32; 3].srgb_to_linear() {
        assert_close(v, 0.214041);
    }
    for v in [0.214041f32; 3].linear_to_srgb() {
        assert_close(v, 0.5);
    }
}

#[test]
fn luminance_weights_sum_to_one() {
    assert_close(REC709_LUMINANCE.iter().sum(), 1.0);
}

/// The weights are REC709_TO_XYZ's Y row, rounded to 4 decimals.
#[test]
fn luminance_weights_match_xyz() {
    for (weight, y) in REC709_LUMINANCE.into_iter().zip(REC709_TO_XYZ[1]) {
        assert!((weight - y).abs() < 1e-4, "{weight} != {y}");
    }
}

/// Each row sums to 1, so white stays white.
#[test]
fn white_stays_white_through_acescg() {
    for row in REC709_TO_ACESCG {
        assert_close(dot3(row, [1.0; 3]), 1.0);
    }
}

#[test]
fn color_space_display() {
    assert_eq!(ColorSpace::Srgb.to_string(), "sRGB");
    assert_eq!(ColorSpace::Linear.to_string(), "linear");
    assert_eq!(format!("{:<8}|", ColorSpace::Linear), "linear  |");
    assert_eq!(format!("{:>6}", ColorSpace::Srgb), "  sRGB");
}

/// Below 0.04045, sRGB decoding is a straight line: v / 12.92.
#[test]
fn srgb_linear_segment() {
    assert_close(0.01f32.srgb_to_linear(), 0.01 / 12.92);
}

/// The two halves of each curve meet at the threshold: no jump across it.
#[test]
fn no_jump_at_thresholds() {
    let step = 1e-7;
    assert_close(
        0.04045f32.srgb_to_linear(),
        (0.04045f32 + step).srgb_to_linear(),
    );
    assert_close(
        0.0031308f32.linear_to_srgb(),
        (0.0031308f32 + step).linear_to_srgb(),
    );
}
