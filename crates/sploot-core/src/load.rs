use std::fmt;
use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};

use image::error::{DecodingError, ImageError, LimitError, LimitErrorKind};
use image::{DynamicImage, ImageFormat, ImageReader, ImageResult};

use crate::{ChannelLayout, ColorSpace, SampleType, StorageFormat, srgb_to_linear_rgba};

/// A file that couldn't be read or decoded. Remembers the path, because the image crate's own
/// errors don't name the file ("No such file or directory").
#[derive(Debug)]
pub struct LoadError {
    pub path: PathBuf,
    pub source: image::ImageError,
}

impl LoadError {
    fn new(path: &Path, source: impl Into<image::ImageError>) -> Self {
        Self {
            path: path.to_path_buf(),
            source: source.into(),
        }
    }
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}: {}", self.path.display(), self.source)
    }
}

impl std::error::Error for LoadError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.source)
    }
}

#[derive(Debug, Clone)]
pub struct LoadedImage {
    pub width: u32,
    pub height: u32,
    pub format: StorageFormat,
    pub color_space: ColorSpace,
    pub pixels: Vec<[f32; 4]>,
}

// TODO: assess sRGB or linear from the file itself (PNG sRGB / gAMA / iCCP chunks, DDS *_SRGB formats;
//       EXR / HDR are linear). Use it when neither --srgb nor --linear is given, print which was used,
//       and let an explicit flag always win (the CLI's ColorSpaceArgs group then stops being required).
// TODO: DDS: route .dds files through image_dds and keep every stored mip level
//       (Vec of mips instead of one pixel list), with StorageFormat::Block(..) for BC files.
//       Needed by `sploot mips` and the compression preview.
/// Longest side that `sploot luma` measures; larger images are reduced to it (see `load_capped`).
pub const STATS_MAX_SIDE: u32 = 4096;

/// Decoded images up to this size are accepted: 16K x 16K RGBA float. The image crate's default
/// (512 MiB) rejects an 8K RGB float image.
const MAX_DECODE_BYTES: u64 = 4 * 1024 * 1024 * 1024;

/// Every pixel at full resolution.
pub fn load(path: &Path, color_space: ColorSpace) -> Result<LoadedImage, LoadError> {
    load_capped(path, color_space, None)
}

/// Like `load`, but an image whose longest side is over `max_side` comes back reduced to it, and
/// `width` / `height` are the reduced size. Only for statistics: mips and compression need every
/// pixel.
///
/// Pixels are decoded to linear first and then averaged with a box filter, so the average stays
/// the same. Min, max, median and std dev do change a little: small highlights get averaged down.
/// The full image is never expanded to 32-bit float, which is what saves the memory.
pub fn load_capped(
    path: &Path,
    color_space: ColorSpace,
    max_side: Option<u32>,
) -> Result<LoadedImage, LoadError> {
    let (img, format) = decode(path).map_err(|e| LoadError::new(path, e))?;
    let (width, height) = capped_size(img.width(), img.height(), max_side);

    let pixels = if (width, height) == (img.width(), img.height()) {
        to_linear(img, color_space).collect()
    } else {
        box_downsample(&img, color_space, width, height)
    };

    Ok(LoadedImage {
        width,
        height,
        format,
        color_space,
        pixels,
    })
}

/// The reader with its format taken from the file's content (or the extension, if that fails).
fn open(path: &Path) -> ImageResult<ImageReader<BufReader<File>>> {
    Ok(ImageReader::open(path)?.with_guessed_format()?)
}

fn decode(path: &Path) -> ImageResult<(DynamicImage, StorageFormat)> {
    let mut reader = open(path)?;
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(MAX_DECODE_BYTES);
    reader.limits(limits);

    match reader.format() {
        Some(ImageFormat::Hdr) => decode_hdr(reader.into_inner()),
        Some(ImageFormat::OpenExr) => {
            let info = ExrInfo::read(open(path)?.into_inner())?;
            let img = match &info.gray {
                Some(channel) => decode_gray_exr(reader.into_inner(), &info, channel)?,
                None => reader.decode()?,
            };
            Ok((img, info.format))
        }
        _ => {
            let img = reader.decode()?;
            let format = storage_format(img.color());
            Ok((img, format))
        }
    }
}

/// Fails when `width` x `height` pixels of `bytes_per_pixel` would go over MAX_DECODE_BYTES.
fn check_decoded_size(width: u32, height: u32, bytes_per_pixel: u64) -> ImageResult<()> {
    let pixels = u64::from(width) * u64::from(height);
    if pixels.saturating_mul(bytes_per_pixel) > MAX_DECODE_BYTES {
        let kind = LimitErrorKind::InsufficientMemory;
        return Err(ImageError::Limits(LimitError::from_kind(kind)));
    }
    Ok(())
}

// --- Radiance .hdr ---

type HdrDecoder = image::codecs::hdr::HdrDecoder<BufReader<File>>;

/// The image crate only accepts the "#?RADIANCE" signature. "#?RGBE" is just as common, and its
/// non-strict mode reads those.
fn hdr_decoder(mut file: BufReader<File>) -> ImageResult<HdrDecoder> {
    use std::io::BufRead;

    if file.fill_buf()?.starts_with(b"#?RGBE") {
        HdrDecoder::new_nonstrict(file)
    } else {
        HdrDecoder::new(file)
    }
}

/// Stored values were already multiplied by EXPOSURE (all of them, if there are several lines);
/// dividing gives the original radiance back.
fn decode_hdr(file: BufReader<File>) -> ImageResult<(DynamicImage, StorageFormat)> {
    use image::ImageDecoder;

    let decoder = hdr_decoder(file)?;
    let (width, height) = decoder.dimensions();
    check_decoded_size(width, height, 12)?;
    let exposure = decoder.metadata().exposure.unwrap_or(1.0);

    let mut img = DynamicImage::from_decoder(decoder)?;
    // An exposure of 0, below 0 or NaN can't be undone: leave the values as stored.
    if exposure > 0.0
        && exposure.is_finite()
        && let Some(rgb) = img.as_mut_rgb32f()
    {
        rgb.iter_mut().for_each(|v| *v /= exposure);
    }
    let format = storage_format(img.color());
    Ok((img, format))
}

// --- EXR ---

/// What the EXR header says about the layer that gets loaded: the first one with R, G and B, or
/// else the first with a single channel (height, mask), whatever that channel is called.
struct ExrInfo {
    width: u32,
    height: u32,
    format: StorageFormat,
    /// Top-left of the stored pixels inside the frame (the display window).
    offset: (i32, i32),
    /// The channel to read for a gray image; None for RGB.
    gray: Option<exr::meta::attribute::Text>,
}

fn exr_error(error: exr::error::Error) -> ImageError {
    match error {
        exr::error::Error::Io(e) => ImageError::IoError(e),
        e => ImageError::Decoding(DecodingError::new(ImageFormat::OpenExr.into(), e)),
    }
}

impl ExrInfo {
    fn read(file: BufReader<File>) -> ImageResult<Self> {
        use exr::meta::attribute::{ChannelDescription, SampleType as ExrSample};
        use exr::meta::header::Header;

        let meta = exr::meta::MetaData::read_from_buffered(file, false).map_err(exr_error)?;
        let find = |header: &Header, name: &str| {
            let list = &header.channels.list;
            list.iter().find(|c| c.name.eq(name)).cloned()
        };
        let rgb = |header: &Header| -> Option<Vec<ChannelDescription>> {
            ["R", "G", "B"].iter().map(|c| find(header, c)).collect()
        };
        // Not for subsampled channels, and luminance / chroma files (Y, RY, BY) have three.
        let gray = |header: &Header| -> Option<Vec<ChannelDescription>> {
            let list = header.channels.list.iter();
            let color: Vec<_> = list.filter(|c| !c.name.eq("A")).cloned().collect();
            let full_size = color
                .iter()
                .all(|c| c.sampling.x() == 1 && c.sampling.y() == 1);
            (color.len() == 1 && full_size).then_some(color)
        };

        let flat = || meta.headers.iter().filter(|h| !h.deep);
        let (header, color, is_gray) = flat()
            .find_map(|h| Some((h, rgb(h)?, false)))
            .or_else(|| flat().find_map(|h| Some((h, gray(h)?, true))))
            .ok_or_else(|| {
                let names = meta.headers.iter().flat_map(|h| &h.channels.list);
                let names: Vec<String> = names.map(|c| c.name.to_string()).collect();
                let message = format!(
                    "needs R, G and B channels or a single gray one (this file has: {})",
                    names.join(", ")
                );
                ImageError::Decoding(DecodingError::new(ImageFormat::OpenExr.into(), message))
            })?;

        let alpha = find(header, "A");
        let all_half = color
            .iter()
            .chain(&alpha)
            .all(|c| c.sample_type == ExrSample::F16);
        let format = StorageFormat::Uncompressed {
            sample_type: if all_half {
                SampleType::F16
            } else {
                SampleType::F32
            },
            channels: match (is_gray, alpha.is_some()) {
                (true, false) => ChannelLayout::Gray,
                (true, true) => ChannelLayout::GrayAlpha,
                (false, false) => ChannelLayout::Rgb,
                (false, true) => ChannelLayout::Rgba,
            },
        };

        let frame = header.shared_attributes.display_window;
        let offset = header.own_attributes.layer_position - frame.position;
        Ok(Self {
            width: frame.size.width() as u32,
            height: frame.size.height() as u32,
            format,
            offset: (offset.x(), offset.y()),
            gray: is_gray.then(|| color[0].name.clone()),
        })
    }
}

/// Reads one channel into R, G and B alike. Same frame rules as the image crate has for RGB:
/// pixels outside the display window are dropped, and missing ones are black.
fn decode_gray_exr(
    file: BufReader<File>,
    info: &ExrInfo,
    channel: &exr::meta::attribute::Text,
) -> ImageResult<DynamicImage> {
    use exr::prelude::*;

    let (width, height) = (info.width, info.height);
    let (dx, dy) = info.offset;
    check_decoded_size(width, height, 16)?;
    // A file without alpha is opaque everywhere, also where no pixels are stored.
    let opaque = matches!(
        info.format,
        StorageFormat::Uncompressed {
            channels: ChannelLayout::Gray,
            ..
        }
    );
    let outside = image::Rgba([0.0, 0.0, 0.0, if opaque { 1.0 } else { 0.0 }]);

    let image = read()
        .no_deep_data()
        .largest_resolution_level()
        .specific_channels()
        .required(channel.clone())
        .optional("A", 1.0f32)
        .collect_pixels(
            move |_, _| image::Rgba32FImage::from_pixel(width, height, outside),
            move |frame, position, (v, a): (f32, f32)| {
                let x = i64::try_from(position.x()).map(|x| x + i64::from(dx));
                let y = i64::try_from(position.y()).map(|y| y + i64::from(dy));
                if let (Ok(x), Ok(y)) = (x, y)
                    && let (Ok(x), Ok(y)) = (u32::try_from(x), u32::try_from(y))
                    && let Some(pixel) = frame.get_pixel_mut_checked(x, y)
                {
                    pixel.0 = [v, v, v, a];
                }
            },
        )
        .first_valid_layer()
        .all_attributes()
        .from_buffered(file)
        .map_err(exr_error)?;

    Ok(DynamicImage::ImageRgba32F(
        image.layer_data.channel_data.pixels,
    ))
}

fn to_linear(img: image::DynamicImage, space: ColorSpace) -> impl Iterator<Item = [f32; 4]> {
    let raw = img.into_rgba32f().into_raw();
    (0..raw.len() / 4).map(move |i| {
        let p = [raw[i * 4], raw[i * 4 + 1], raw[i * 4 + 2], raw[i * 4 + 3]];
        match space {
            ColorSpace::Srgb => srgb_to_linear_rgba(p),
            ColorSpace::Linear => p,
        }
    })
}

/// The size after limiting the longest side to `max_side`, keeping the aspect ratio.
/// Images that already fit (or `None`) keep their size; nothing is ever enlarged.
pub fn capped_size(width: u32, height: u32, max_side: Option<u32>) -> (u32, u32) {
    let longest = width.max(height);
    match max_side {
        Some(max) if longest > max => {
            let scale = f64::from(max) / f64::from(longest);
            let fit = |side: u32| ((f64::from(side) * scale).round() as u32).max(1);
            (fit(width), fit(height))
        }
        _ => (width, height),
    }
}

/// For each output pixel along one axis: the first source pixel it covers, and how much of each
/// source pixel (0-1) falls inside it. The parts of a source pixel add up to 1, so none counts
/// more than another, also when the sizes don't divide evenly.
fn box_weights(source: u32, target: u32) -> Vec<(u32, Vec<f64>)> {
    let edge = |i: u32| f64::from(i) * f64::from(source) / f64::from(target);
    (0..target)
        .map(|i| {
            let (lo, hi) = (edge(i), edge(i + 1));
            let first = lo.floor() as u32;
            let last = (hi.ceil() as u32).min(source);
            let weights = (first..last)
                .map(|s| (hi.min(f64::from(s + 1)) - lo.max(f64::from(s))).max(0.0))
                .collect();
            (first, weights)
        })
        .collect()
}

/// Box filter in linear space, a few source rows at a time. A NaN or infinite source pixel makes
/// its output pixel NaN / infinite, so bad pixels still show up in the report.
fn box_downsample(
    img: &image::DynamicImage,
    space: ColorSpace,
    width: u32,
    height: u32,
) -> Vec<[f32; 4]> {
    let columns = box_weights(img.width(), width);
    let mut out = Vec::with_capacity(width as usize * height as usize);

    for (first_row, row_weights) in box_weights(img.height(), height) {
        let mut sums = vec![[0.0f64; 4]; width as usize];
        let mut area = 0.0;
        for (y, &wy) in (first_row..).zip(&row_weights) {
            // Skip rows with no weight: 0 * infinity would be NaN.
            if wy == 0.0 {
                continue;
            }
            let row = img.crop_imm(0, y, img.width(), 1);
            let row: Vec<[f32; 4]> = to_linear(row, space).collect();
            for (sum, (first, weights)) in sums.iter_mut().zip(&columns) {
                for (p, &wx) in row[*first as usize..].iter().zip(weights) {
                    if wx > 0.0 {
                        for c in 0..4 {
                            sum[c] += f64::from(p[c]) * wx * wy;
                        }
                    }
                }
            }
            area += wy;
        }
        let area = area * f64::from(img.width()) / f64::from(width);
        out.extend(sums.iter().map(|s| s.map(|v| (v / area) as f32)));
    }
    out
}

/// Width, height and storage format from the file header, without decoding the pixels.
pub fn header(path: &Path) -> Result<(u32, u32, StorageFormat), LoadError> {
    read_header(path).map_err(|e| LoadError::new(path, e))
}

fn read_header(path: &Path) -> ImageResult<(u32, u32, StorageFormat)> {
    use image::ImageDecoder;

    let reader = open(path)?;
    let (dimensions, color) = match reader.format() {
        Some(ImageFormat::OpenExr) => {
            let info = ExrInfo::read(reader.into_inner())?;
            return Ok((info.width, info.height, info.format));
        }
        Some(ImageFormat::Hdr) => {
            let decoder = hdr_decoder(reader.into_inner())?;
            (decoder.dimensions(), decoder.color_type())
        }
        _ => {
            let decoder = reader.into_decoder()?;
            (decoder.dimensions(), decoder.color_type())
        }
    };
    Ok((dimensions.0, dimensions.1, storage_format(color)))
}

/// For everything but EXR, whose half-float files the image crate reports as 32-bit float.
pub fn storage_format(color: image::ColorType) -> StorageFormat {
    use image::ColorType as C;
    let sample_type = match color {
        C::L8 | C::La8 | C::Rgb8 | C::Rgba8 => SampleType::U8,
        C::L16 | C::La16 | C::Rgb16 | C::Rgba16 => SampleType::U16,
        _ => SampleType::F32,
    };

    let channels = match color.channel_count() {
        1 => ChannelLayout::Gray,
        2 => ChannelLayout::GrayAlpha,
        3 => ChannelLayout::Rgb,
        _ => ChannelLayout::Rgba,
    };

    StorageFormat::Uncompressed {
        sample_type,
        channels,
    }
}
