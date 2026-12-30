//! `--json` output: a JSON file written next to the image it describes.

use crate::{
    ColorSpace, SPLOOT_VERSION,
    stats::{Histograms, ImageStats},
};
use serde::{Deserialize, Serialize};
use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// Everything `sploot luma` measured for one image, as written to the JSON file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LumaReport {
    pub image: String,
    pub width: u32,
    pub height: u32,
    /// Size the stats were measured at: smaller than width / height when the 4K cap applied.
    pub measured_width: u32,
    pub measured_height: u32,
    pub format: String,
    pub color_space: ColorSpace,
    pub alpha_cutoff: Option<f32>,
    pub sploot_version: String,
    pub stats: ImageStats,
    pub histograms: Histograms,
}

impl LumaReport {
    /// A report measured at full size; set `measured_width` / `measured_height` if it wasn't.
    pub fn new(
        image: &Path,
        (width, height): (u32, u32),
        format: impl ToString,
        color_space: ColorSpace,
        alpha_cutoff: Option<f32>,
        stats: ImageStats,
        histograms: Histograms,
    ) -> Self {
        Self {
            image: image
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            width,
            height,
            measured_width: width,
            measured_height: height,
            format: format.to_string(),
            color_space,
            alpha_cutoff,
            sploot_version: SPLOOT_VERSION.to_string(),
            stats,
            histograms,
        }
    }
}

/// Where the JSON for `image` goes: same folder, full file name plus `.json`.
/// `textures/rock.png` -> `textures/rock.png.json`.
pub fn json_path(image: &Path) -> PathBuf {
    let mut name = OsString::from(image.file_name().unwrap_or_default());
    name.push(".json");
    image.with_file_name(name)
}

pub fn write_json(image: &Path, report: &LumaReport) -> std::io::Result<PathBuf> {
    let path = json_path(image);
    let mut tmp = path.clone().into_os_string();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);

    let text = serde_json::to_string_pretty(report)?;
    let result = std::fs::write(&tmp, text).and_then(|()| std::fs::rename(&tmp, &path));
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result.map(|()| path)
}
