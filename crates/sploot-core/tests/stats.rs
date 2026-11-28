//! Integration tests: the Stats trait and ImageStats, on small hand-made pixel lists.
//! No files needed; the expected answers can be worked out by hand.
//!
use sploot_core::ColorSpace;
use sploot_core::LinearColor;
use sploot_core::stats::{
    AlphaStats, ChannelMean, Histograms, ImageStats, RgbStats, Stats, count_outside,
    desaturate_mean, desaturate_mean_visible, desaturate_visible_pixels, estimate_noise_sigma,
    histogram,
};

/// Compare floats within a tolerance.
fn assert_close(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-6, "{a} != {b}");
}

#[test]
fn median_odd_length_is_the_middle_value() {
    let values: &[f32] = &[3.0, 1.0, 2.0];
    assert_eq!(values.median(), Some(2.0));
}

#[test]
fn median_even_length_is_the_mean_of_the_two_middle_values() {
    let values: &[f32] = &[4.0, 1.0, 3.0, 2.0];
    assert_eq!(values.median(), Some(2.5));
}

#[test]
fn median_of_empty_is_none() {
    let values: &[f32] = &[];
    assert_eq!(values.median(), None);
}

/// Two pixels above a 0.5 cutoff (red, white), two at or below it (green, blue).
const MIXED: [[f32; 4]; 4] = [
    [1.0, 0.0, 0.0, 1.0],  // red, opaque
    [0.0, 1.0, 0.0, 0.25], // green, mostly transparent
    [0.0, 0.0, 1.0, 0.0],  // blue, fully transparent
    [1.0, 1.0, 1.0, 0.75], // white, mostly opaque
];

#[test]
fn alpha_cutoff_keeps_only_visible_pixels() {
    let stats = ImageStats::from_pixels(&MIXED, Some(0.5)).expect("pixels are not empty");
    assert_eq!(stats.visible_count, 2);

    // Average of red and white.
    let rgb = stats.rgb.expect("two pixels are visible");
    assert_close(rgb.average[0], 1.0);
    assert_close(rgb.average[1], 0.5);
    assert_close(rgb.average[2], 0.5);

    // Red's luminance is its Rec. 709 weight, white's is 1.0.
    let luminance = stats.luminance.expect("two pixels are visible");
    assert_close(luminance.average, (0.2126 + 1.0) / 2.0);

    // Alpha is measured over every pixel.
    assert_eq!(stats.alpha.opaque_count, 1);
    assert_eq!(stats.alpha.transparent_count, 2);
    assert_close(stats.alpha.coverage, 0.5);
}

#[test]
fn fully_transparent_image_has_no_color_stats() {
    let pixels: [[f32; 4]; 2] = [[1.0, 1.0, 1.0, 0.0], [0.5, 0.5, 0.5, 0.0]];
    let stats = ImageStats::from_pixels(&pixels, Some(0.0)).expect("pixels are not empty");
    assert_eq!(stats.visible_count, 0);
    assert!(stats.rgb.is_none());
    assert!(stats.luminance.is_none());
    assert_close(stats.alpha.coverage, 0.0);
}

// --- Stats trait ---

#[test]
fn stats_of_one_to_four() {
    let values: &[f32] = &[1.0, 2.0, 3.0, 4.0];
    assert_eq!(values.average(), Some(2.5));
    assert_eq!(values.min_value(), Some(1.0));
    assert_eq!(values.max_value(), Some(4.0));
    assert_eq!(values.variance(), Some(1.25));
    assert_close(values.std_dev().unwrap(), 1.25f64.sqrt());
}

#[test]
fn empty_input_gives_none_everywhere() {
    let values: &[f32] = &[];
    assert_eq!(values.average(), None);
    assert_eq!(values.log_average(1e-4), None);
    assert_eq!(values.min_value(), None);
    assert_eq!(values.max_value(), None);
    assert_eq!(values.median(), None);
    assert_eq!(values.variance(), None);
    assert_eq!(values.std_dev(), None);
    assert_eq!(values.count_nan(), 0);
}

#[test]
fn log_average_of_ones() {
    let values: &[f32] = &[1.0, 1.0];
    assert_close(values.log_average(0.0).unwrap(), 1.0);
    assert_close(values.log_average(1e-4).unwrap(), 1.0001);
}

/// Epsilon keeps ln(0) = -inf out of the sum, so a black pixel doesn't wipe out the result.
#[test]
fn log_average_with_black_is_finite() {
    let values: &[f32] = &[0.0, 1.0];
    let log_average = values.log_average(1e-4).unwrap();
    assert!(log_average.is_finite());
    assert!(log_average > 0.0);
}

/// Integer input keeps its own scale: 0-255 for u8, 0-65535 for u16.
#[test]
fn integer_input_keeps_its_scale() {
    let bytes: &[u8] = &[0, 255];
    assert_eq!(bytes.average(), Some(127.5));
    assert_eq!(bytes.max_value(), Some(255.0));

    let words: &[u16] = &[0, 65535];
    assert_eq!(words.average(), Some(32767.5));
    assert_eq!(words.max_value(), Some(65535.0));
}

/// `f64::min` / `f64::max` skip NaN, so min / max still find the real values.
#[test]
fn nans_are_counted_and_skipped_by_min_max() {
    let values: &[f32] = &[f32::NAN, 1.0, 3.0, f32::NAN];
    assert_eq!(values.count_nan(), 2);
    assert_eq!(values.min_value(), Some(1.0));
    assert_eq!(values.max_value(), Some(3.0));
}

#[test]
fn nan_does_not_poison_average() {
    let values: &[f32] = &[1.0, f32::NAN, 3.0, f32::INFINITY];
    assert_eq!(values.count_nan(), 2);
    assert_eq!(values.average(), Some(2.0));
    assert_eq!(values.variance(), Some(1.0));
    assert_eq!(values.median(), Some(2.0));
    assert_close(values.log_average(0.0).unwrap(), 3.0f64.sqrt());
}

#[test]
fn only_nan_is_like_empty() {
    let values: &[f32] = &[f32::NAN, f32::NEG_INFINITY];
    assert_eq!(values.average(), None);
    assert_eq!(values.median(), None);
    assert_eq!(values.min_value(), None);
    assert_eq!(values.count_nan(), 2);
}

/// An image with a NaN pixel still gets real luminance numbers, and reports the NaN.
#[test]
fn nan_pixel_is_reported_not_spread() {
    let pixels = [[0.5, 0.5, 0.5, 1.0], [f32::NAN, 0.5, 0.5, 1.0]];
    let stats = ImageStats::from_pixels(&pixels, None).unwrap();
    let luminance = stats.luminance.unwrap();
    assert_close(luminance.average, 0.5);
    assert_eq!(luminance.nan_count, 1);
    assert_eq!(stats.rgb.unwrap().nan_count, [1, 0, 0]);
}

/// Epsilon is in the input's units: scaled by 255, u8 data gives the 0-1 answer times 255.
#[test]
fn log_average_epsilon_scales_with_the_data() {
    let unit: &[f32] = &[0.0, 1.0];
    let bytes: &[u8] = &[0, 255];
    let expected = unit.log_average(1e-4).unwrap() * 255.0;
    assert_close(bytes.log_average(1e-4 * 255.0).unwrap(), expected);
}

// --- ImageStats / AlphaStats / RgbStats ---

#[test]
fn image_stats_of_no_pixels_is_none() {
    assert!(ImageStats::from_pixels(&[], None).is_none());
    assert!(ImageStats::from_pixels(&[], Some(0.5)).is_none());
}

/// alpha 0.5 with cutoff 0.0: visible, but neither opaque (== 1.0) nor transparent (<= cutoff).
#[test]
fn semi_transparent_is_neither_opaque_nor_transparent() {
    let alpha = AlphaStats::from_pixels(&[[0.5, 0.5, 0.5, 0.5]], Some(0.0)).unwrap();
    assert_eq!(alpha.opaque_count, 0);
    assert_eq!(alpha.partial_count, 1);
    assert_eq!(alpha.transparent_count, 0);
    assert_close(alpha.coverage, 1.0);
    assert_close(alpha.min, 0.5);
    assert_close(alpha.max, 0.5);
}

/// Without a cutoff every pixel counts in rgb / luminance, so coverage should say so too.
#[test]
fn no_cutoff_coverage_matches_visible_count() {
    let stats = ImageStats::from_pixels(&MIXED, None).unwrap();
    assert_eq!(stats.visible_count, 4);
    assert_close(stats.alpha.coverage, 1.0);
    assert_eq!(stats.alpha.transparent_count, 0);
    // min still shows the alpha channel has zeros.
    assert_close(stats.alpha.min, 0.0);
}

/// opaque + partial + transparent is every pixel, whatever the cutoff.
#[test]
fn alpha_counts_add_up() {
    let mut pixels = MIXED.to_vec();
    pixels.push([0.0, 0.0, 0.0, f32::NAN]);
    for cutoff in [None, Some(0.0), Some(0.5), Some(1.0)] {
        let alpha = AlphaStats::from_pixels(&pixels, cutoff).unwrap();
        let total = alpha.opaque_count + alpha.partial_count + alpha.transparent_count;
        assert_eq!(total, pixels.len(), "{cutoff:?}");
    }

    let alpha = AlphaStats::from_pixels(&MIXED, Some(0.5)).unwrap();
    assert_eq!(alpha.opaque_count, 1); // red
    assert_eq!(alpha.partial_count, 1); // white, 0.75
    assert_eq!(alpha.transparent_count, 2); // green, blue
}

#[test]
fn rgb_stats_average_color() {
    let rgb = RgbStats::from_channels(&[0.0, 1.0], &[0.5, 0.5], &[1.0, 0.0]).unwrap();
    assert_eq!(rgb.average_color(), LinearColor([0.5, 0.5, 0.5]));
}

#[test]
fn rgb_stats_need_every_channel() {
    assert!(RgbStats::from_channels(&[1.0], &[1.0], &[]).is_none());
}

// --- Histograms ---

#[test]
fn histogram_ends_land_in_first_and_last_bin() {
    let counts = histogram([0.0, 0.5, 1.0], 4, 0.0, 1.0);
    assert_eq!(counts, vec![1, 0, 1, 1]);
}

#[test]
fn histogram_skips_nan_and_infinity() {
    let counts = histogram(
        [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 0.25],
        4,
        0.0,
        1.0,
    );
    assert_eq!(counts, vec![0, 1, 0, 0]);
}

#[test]
fn histogram_with_no_bins_or_no_range_is_empty() {
    assert!(histogram([0.5], 0, 0.0, 1.0).is_empty());
    assert_eq!(histogram([0.5], 4, 1.0, 1.0), vec![0; 4]);
    assert_eq!(histogram([0.5], 4, 1.0, 0.0), vec![0; 4]);
}

#[test]
fn histogram_leaves_out_values_outside_range() {
    let values = [0.1, 2.0, 50.0, -0.5];
    assert_eq!(histogram(values, 4, 0.0, 1.0), vec![1, 0, 0, 0]);
    assert_eq!(count_outside(values, 0.0, 1.0), 3);
    assert_eq!(count_outside([f32::NAN, 0.5], 0.0, 1.0), 0);
}

/// An HDR pixel (linear 4.0) is counted as outside, and white still lands in the last bin.
#[test]
fn histograms_report_hdr_values() {
    let pixels = [[4.0, 0.0, 0.0, 1.0], [1.0, 1.0, 1.0, 1.0]];
    for space in [ColorSpace::Srgb, ColorSpace::Linear] {
        let h = Histograms::from_pixels(&pixels, None, space, 4);
        assert_eq!(h.rgb_outside, [1, 0, 0], "{space}");
        assert_eq!(h.rgb[0], vec![0, 0, 0, 1], "{space}");
        assert_eq!(h.rgb[1], vec![1, 0, 0, 1], "{space}");
        assert_eq!(h.luminance_outside, 0, "{space}");
    }
}

/// Same alpha rule as ImageStats: two of the four MIXED pixels are above 0.5.
#[test]
fn histograms_use_the_alpha_cutoff() {
    let histograms = Histograms::from_pixels(&MIXED, Some(0.5), ColorSpace::Linear, 8);
    assert_eq!(histograms.luminance.iter().sum::<u64>(), 2);
    for channel in &histograms.rgb {
        assert_eq!(channel.iter().sum::<u64>(), 2);
    }

    let all = Histograms::from_pixels(&MIXED, None, ColorSpace::Linear, 8);
    assert_eq!(all.luminance.iter().sum::<u64>(), 4);
}

/// Linear 0.1 is sRGB 0.35: the Srgb histogram puts it in the second quarter, Linear in the first.
#[test]
fn srgb_histograms_bin_encoded_values() {
    let grey = [[0.1, 0.1, 0.1, 1.0]];

    let srgb = Histograms::from_pixels(&grey, None, ColorSpace::Srgb, 4);
    assert_eq!(srgb.luminance, vec![0, 1, 0, 0]);
    assert_eq!(srgb.rgb[0], vec![0, 1, 0, 0]);

    let linear = Histograms::from_pixels(&grey, None, ColorSpace::Linear, 4);
    assert_eq!(linear.luminance, vec![1, 0, 0, 0]);
}

// --- Other helpers ---

#[test]
fn channel_mean_of_one_pixel() {
    assert_close([1.0f32, 2.0, 3.0].channel_mean() as f64, 2.0);
    assert_close([0.5f32; 4].channel_mean() as f64, 0.5);
}

#[test]
fn desaturate_mean_keeps_alpha() {
    let [r, g, b, a] = desaturate_mean([0.3, 0.6, 0.9, 0.25]);
    for v in [r, g, b] {
        assert_close(v as f64, 0.6);
    }
    assert_eq!(a, 0.25);
}

#[test]
fn desaturate_mean_visible_skips_hidden_pixels() {
    assert!(desaturate_mean_visible([1.0, 1.0, 1.0, 0.5], 0.5).is_none());
    assert!(desaturate_mean_visible([1.0, 1.0, 1.0, 0.6], 0.5).is_some());
}

/// The cutoff is one 8-bit step: alpha 1/255 is dropped, 2/255 is kept.
#[test]
fn desaturate_visible_pixels_drops_near_zero_alpha() {
    let pixels = [
        [1.0, 0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0, 1.0 / 255.0],
        [1.0, 0.0, 0.0, 2.0 / 255.0],
        [1.0, 0.0, 0.0, 1.0],
    ];
    assert_eq!(desaturate_visible_pixels(&pixels).len(), 2);
}

#[test]
fn noise_sigma_of_flat_residual_is_zero() {
    assert_eq!(estimate_noise_sigma(&[0.25; 9]), Some(0.0));
}

#[test]
fn noise_sigma_of_empty_input_is_none() {
    assert_eq!(estimate_noise_sigma(&[]), None);
}
