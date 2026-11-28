//! Statistics over one image: average color, luminance stats (average, log-average,
//! min / max / median), histogram, optional alpha mask.
//! Input is always linear; decoding happens before anything reaches this module.
//!
//! TODO:
//! 1. histogram: done (histogram, Histograms), shown by `sploot luma`.
//! 2. noise_residual: estimate_noise_sigma needs a residual as input; the function that
//!    makes one is commented out at the bottom, so there's no noise number from an image yet.
//! 3. Image dimensions: ImageStats::from_pixels only gets a flat pixel list. Noise needs
//!    width / height (which pixels are neighbours); pass them in once noise joins the report.
//! 4. White balance: compare rgb.average[0..3], e.g. red / green and blue / green.
//! 5. Tests: done in tests/stats.rs.
//! 6. Bit-depth-aware alpha cutoff: desaturate_visible_pixels hard-codes 1/255,
//!    too coarse for 16-bit alpha.
//! 7. Compare: difference between two ImageStats (luminance, average color, per channel),
//!    for side-by-side output across images or mips.
//!
//! Optional:
//! - Percentiles (1st / 99th): a robust min / max that ignores hot or dead pixels (HDR).
//! - Separate infinity count: nan_count counts NaN and infinity together today.
use crate::color::{ColorSpace, LinearColor, LinearToSrgb};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize)]
pub struct LuminanceStats {
    pub average: f64, // Average luminance
    pub log_average: f64,
    pub min: f64,
    pub max: f64,
    pub median: f64,
    pub std_dev: f64,
    /// NaN or infinite values, left out of the other numbers.
    pub nan_count: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize)]
pub struct RgbStats {
    pub average: [f64; 3], // Average color
    pub log_average: [f64; 3],
    pub min: [f64; 3],
    pub max: [f64; 3],
    pub median: [f64; 3],
    pub std_dev: [f64; 3],
    /// NaN or infinite values per channel, left out of the other numbers.
    pub nan_count: [usize; 3],
}

#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize)]
pub struct AlphaStats {
    // The three counts always add up to the number of pixels.
    pub opaque_count: usize,      // alpha >= 1.0 (and above the cutoff)
    pub partial_count: usize,     // everything else: cutoff < alpha < 1, or NaN alpha
    pub transparent_count: usize, // alpha <= cutoff; 0 without a cutoff
    pub coverage: f64,            // fraction of pixels that count in the stats
    pub min: f64,
    pub max: f64,
}

// --- Layer 1: statistics of a list of numbers ---

pub trait Stats {
    fn average(&self) -> Option<f64>;
    fn log_average(&self, epsilon: f64) -> Option<f64>;
    fn min_value(&self) -> Option<f64>;
    fn max_value(&self) -> Option<f64>;
    fn median(&self) -> Option<f64>;
    fn variance(&self) -> Option<f64>;
    fn std_dev(&self) -> Option<f64> {
        self.variance().map(f64::sqrt)
    }
    /// NaN and infinite values: the ones every other method leaves out.
    fn count_nan(&self) -> usize;
}

/// The values as f64, without NaN / infinity (one NaN pixel in an EXR would make the
/// average NaN). Allocates; fine for now, as each method is called once per channel.
fn finite_values<T: Copy + Into<f64>>(values: &[T]) -> Vec<f64> {
    values
        .iter()
        .map(|&v| v.into())
        .filter(|v| v.is_finite())
        .collect()
}

/// Works on any numeric slice: f32 pixels (0-1), or raw u8 / u16 data.
/// Results are on the input's own scale: 0-1 for f32, 0-255 for u8, 0-65535 for u16.
/// NaN and infinity are skipped everywhere (counted by `count_nan`); a slice with no finite
/// values gives None, like an empty one.
impl<T: Copy + Into<f64>> Stats for [T] {
    fn average(&self) -> Option<f64> {
        let v = finite_values(self);
        if v.is_empty() {
            return None;
        }
        Some(v.iter().sum::<f64>() / v.len() as f64)
    }

    /// Geometric mean: exp(mean(ln(v + epsilon))). Epsilon keeps black pixels from giving ln(0) = -inf.
    /// Epsilon is in the input's units: 1e-4 suits 0-1 data; scale it for raw data
    /// (1e-4 * 255 for u8, 1e-4 * 65535 for u16), or the black pixels weigh far too much.
    fn log_average(&self, epsilon: f64) -> Option<f64> {
        let v = finite_values(self);
        if v.is_empty() {
            return None;
        }
        let sum_ln: f64 = v.iter().map(|&v| (v.max(0.0) + epsilon).ln()).sum();
        Some((sum_ln / v.len() as f64).exp())
    }

    fn min_value(&self) -> Option<f64> {
        finite_values(self).into_iter().reduce(f64::min)
    }

    fn max_value(&self) -> Option<f64> {
        finite_values(self).into_iter().reduce(f64::max)
    }

    /// Uses select_nth_unstable on an f64 copy (no full sort).
    fn median(&self) -> Option<f64> {
        let mut v = finite_values(self);
        if v.is_empty() {
            return None;
        }
        let odd = v.len() % 2 == 1;
        let mid = v.len() / 2;
        let (lower_half, upper_mid, _) = v.select_nth_unstable_by(mid, f64::total_cmp);
        let upper_mid = *upper_mid;
        if odd {
            return Some(upper_mid);
        }
        let lower_mid = lower_half.iter().copied().reduce(f64::max)?;
        Some((lower_mid + upper_mid) / 2.0)
    }

    fn variance(&self) -> Option<f64> {
        let v = finite_values(self);
        let mean = v.average()?;
        Some(
            v.iter()
                .map(|&v| {
                    let d = v - mean;
                    d * d
                })
                .sum::<f64>()
                / v.len() as f64,
        )
    }

    fn count_nan(&self) -> usize {
        self.iter().filter(|&&v| !v.into().is_finite()).count()
    }
}

// --- Layer 2: statistics of an image ---

impl LuminanceStats {
    pub fn from_values(values: &[f32]) -> Option<Self> {
        Some(Self {
            average: values.average()?,
            log_average: values.log_average(1e-4)?,
            min: values.min_value()?,
            max: values.max_value()?,
            median: values.median()?,
            std_dev: values.std_dev()?,
            nan_count: values.count_nan(),
        })
    }
}

/// Runs `f` on each of the three channels; None if any channel has no answer.
fn per_channel<T>(ch: [&[f32]; 3], f: impl Fn(&[f32]) -> Option<T>) -> Option<[T; 3]> {
    Some([f(ch[0])?, f(ch[1])?, f(ch[2])?])
}

impl RgbStats {
    pub fn from_channels(r: &[f32], g: &[f32], b: &[f32]) -> Option<Self> {
        let ch = [r, g, b];
        Some(Self {
            average: per_channel(ch, |c| c.average())?,
            log_average: per_channel(ch, |c| c.log_average(1e-4))?,
            min: per_channel(ch, |c| c.min_value())?,
            max: per_channel(ch, |c| c.max_value())?,
            median: per_channel(ch, |c| c.median())?,
            std_dev: per_channel(ch, |c| c.std_dev())?,
            nan_count: ch.map(|c| c.count_nan()),
        })
    }

    /// Average linear color (the channel averages).
    pub fn average_color(&self) -> LinearColor {
        LinearColor(self.average.map(|a| a as f32))
    }
}

impl AlphaStats {
    /// Measured over all pixels, including transparent ones. Same rule as `ImageStats`:
    /// with no cutoff every pixel counts (coverage 1.0, no transparent pixels); min / max
    /// still show whether the alpha channel has zeros.
    pub fn from_pixels(pixels: &[[f32; 4]], alpha_cutoff: Option<f32>) -> Option<Self> {
        let alpha: Vec<f32> = pixels.iter().map(|p| p[3]).collect();
        let visible = |a: f32| alpha_cutoff.is_none_or(|c| is_visible(a, c));
        let transparent_count = alpha
            .iter()
            .filter(|&&a| !a.is_nan() && !visible(a))
            .count();
        // `visible` too: with a cutoff of 1.0 or more, alpha 1.0 is transparent, not both.
        let opaque_count = alpha.iter().filter(|&&a| a >= 1.0 && visible(a)).count();
        Some(Self {
            opaque_count,
            partial_count: alpha.len() - opaque_count - transparent_count,
            transparent_count,
            coverage: (alpha.len() - transparent_count) as f64 / alpha.len() as f64,
            min: alpha.min_value()?,
            max: alpha.max_value()?,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub struct ImageStats {
    pub visible_count: usize, // pixels that passed the alpha cutoff; shared by rgb and luminance
    pub rgb: Option<RgbStats>, // None if every pixel was masked out
    pub luminance: Option<LuminanceStats>, // None if every pixel was masked out
    pub alpha: AlphaStats,
}

impl ImageStats {
    /// `alpha_cutoff`: pixels with alpha at or below it are left out of rgb / luminance.
    /// With `alpha_cutoff` None every pixel counts, alpha 0 included.
    // TODO(3): take width / height once noise is part of the report.
    pub fn from_pixels(pixels: &[[f32; 4]], alpha_cutoff: Option<f32>) -> Option<Self> {
        let kept: Vec<&[f32; 4]> = pixels
            .iter()
            .filter(|p| alpha_cutoff.is_none_or(|c| is_visible(p[3], c)))
            .collect();
        let channel = |i: usize| kept.iter().map(|p| p[i]).collect::<Vec<f32>>();
        let lum: Vec<f32> = kept
            .iter()
            .map(|p| LinearColor([p[0], p[1], p[2]]).luminance())
            .collect();
        Some(Self {
            visible_count: kept.len(),
            rgb: RgbStats::from_channels(&channel(0), &channel(1), &channel(2)),
            luminance: LuminanceStats::from_values(&lum),
            alpha: AlphaStats::from_pixels(pixels, alpha_cutoff)?,
        })
    }
}

/// Mean of the channels of *one* pixel, e.g. [r, g, b] -> one number.
/// For a whole list of values (an image), use `Stats::average`.
pub trait ChannelMean {
    fn channel_mean(self) -> f32;
}

impl<const N: usize> ChannelMean for [f32; N] {
    fn channel_mean(self) -> f32 {
        (self.iter().map(|&v| v as f64).sum::<f64>() / N as f64) as f32
    }
}

/// Noise sigma from a high-pass residual: MAD * 1.4826, corrected for the 8-neighbour filter.
/// None for an empty residual, like the Stats methods.
// TODO(2): needs noise_residual (commented out at the bottom) to be usable on an image.
pub fn estimate_noise_sigma(residual: &[f32]) -> Option<f32> {
    if residual.is_empty() {
        return None;
    }
    let mut v: Vec<f32> = residual.to_vec();
    v.sort_by(f32::total_cmp);
    let med = v[v.len() / 2];
    let mut dev: Vec<f32> = v.iter().map(|x| (x - med).abs()).collect();
    dev.sort_by(f32::total_cmp);
    Some(dev[dev.len() / 2] * 1.4826 / (9.0f32 / 8.0).sqrt())
}

/// True if a pixel's alpha is above the cutoff, i.e. it counts in the statistics.
pub fn is_visible(alpha: f32, cutoff: f32) -> bool {
    alpha > cutoff
}

/// Grey pixel from the plain mean of R, G, B (alpha kept). `luminance()` is the weighted version.
pub fn desaturate_mean([r, g, b, a]: [f32; 4]) -> [f32; 4] {
    let avg = [r, g, b].channel_mean();
    [avg, avg, avg, a]
}

/// Like `desaturate_mean`, but None for pixels that aren't visible, so callers can skip them.
pub fn desaturate_mean_visible([r, g, b, a]: [f32; 4], alpha_cutoff: f32) -> Option<[f32; 4]> {
    if !is_visible(a, alpha_cutoff) {
        return None;
    }
    let avg = [r, g, b].channel_mean();
    Some([avg, avg, avg, a])
}

/// `desaturate_mean` for every visible pixel; alpha at or below one 8-bit step (1/255) is dropped.
// TODO(6): derive the cutoff from the source bit depth (1/255 for 8-bit, 1/65535 for 16-bit).
pub fn desaturate_visible_pixels(pixels: &[[f32; 4]]) -> Vec<[f32; 4]> {
    let kept: Vec<[f32; 4]> = pixels
        .iter()
        .filter_map(|&p| desaturate_mean_visible(p, 1.0 / 255.0))
        .collect();
    kept
}

/// Luminance and per-channel histograms of one image, sharing the same bins and range.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Histograms {
    pub bins: usize,
    pub lo: f32,
    pub hi: f32,
    pub luminance: Vec<u64>,
    pub rgb: [Vec<u64>; 3],
    /// Values outside lo..hi (HDR above 1.0, negative floats), left out of the bins.
    pub luminance_outside: u64,
    pub rgb_outside: [u64; 3],
}

pub const DEFAULT_BINS: usize = 256;

/// Counts values into `bins` equal buckets between `lo` and `hi` (both included; `hi` goes in
/// the last bin). NaN / infinity and values outside the range are skipped: count those with
/// `count_outside`. Skipping them keeps an HDR from showing a fake spike at 1.0.
pub fn histogram(values: impl IntoIterator<Item = f32>, bins: usize, lo: f32, hi: f32) -> Vec<u64> {
    let mut counts = vec![0u64; bins];
    if bins == 0 || hi <= lo {
        return counts;
    }

    let scale = bins as f32 / (hi - lo);
    let last = bins - 1;

    for v in values.into_iter().filter(|&v| (lo..=hi).contains(&v)) {
        let i = ((v - lo) * scale) as usize;
        counts[i.min(last)] += 1;
    }
    counts
}

/// Finite values outside `lo..=hi`: the ones `histogram` leaves out (NaN / infinity aren't
/// counted here; `Stats::count_nan` has those).
pub fn count_outside(values: impl IntoIterator<Item = f32>, lo: f32, hi: f32) -> u64 {
    values
        .into_iter()
        .filter(|&v| v.is_finite() && !(lo..=hi).contains(&v))
        .count() as u64
}

impl Histograms {
    /// Histograms of the visible pixels over 0..1, using the same alpha rule as `ImageStats`.
    /// `Srgb` bins sRGB-encoded values (like Photoshop); `Linear` bins the values as stored.
    pub fn from_pixels(
        pixels: &[[f32; 4]],
        alpha_cutoff: Option<f32>,
        space: ColorSpace,
        bins: usize,
    ) -> Self {
        let visible = |p: &&[f32; 4]| alpha_cutoff.is_none_or(|c| is_visible(p[3], c));
        let encode = |v: f32| match space {
            ColorSpace::Srgb => v.linear_to_srgb(),
            ColorSpace::Linear => v,
        };

        let channel_values = |i: usize| pixels.iter().filter(visible).map(move |p| encode(p[i]));
        let luminance_values = || {
            pixels
                .iter()
                .filter(visible)
                .map(|p| encode(LinearColor([p[0], p[1], p[2]]).luminance()))
        };

        Self {
            bins,
            lo: 0.0,
            hi: 1.0,
            luminance: histogram(luminance_values(), bins, 0.0, 1.0),
            rgb: [0, 1, 2].map(|i| histogram(channel_values(i), bins, 0.0, 1.0)),
            luminance_outside: count_outside(luminance_values(), 0.0, 1.0),
            rgb_outside: [0, 1, 2].map(|i| count_outside(channel_values(i), 0.0, 1.0)),
        }
    }
}

// /// High-pass residual: each pixel minus the mean of its 8 neighbours (edges skipped).
// pub fn noise_residual(values: &[f32], width: usize, height: usize) -> Vec<f32> {
//     let mut out = Vec::with_capacity(width * height);
//     for y in 1..height - 1 {
//         for x in 1..width - 1 {
//             let mut sum = 0.0f32;
//             for dy in [-1isize, 0, 1] {
//                 for dx in [-1isize, 0, 1] {
//                     if dx != 0 || dy != 0 {
//                         sum += values[(y as isize + dy) as usize * width + (x as isize + dx) as usize];
//                     }
//                 }
//             }
//             out.push(values[y * width + x] - sum / 8.0);
//         }
//     }
//     out
// }
