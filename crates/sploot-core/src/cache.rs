//! Result cache: one JSON file per key, written via `.tmp` + rename.
//!
//! TODO:
//! - Pixel results (mips, BC encodes) as DDS.

use crate::{
    ColorSpace, Compression, Quality, SPLOOT_VERSION,
    stats::{DEFAULT_BINS, Histograms, ImageStats},
};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct CacheKey {
    pub path: PathBuf,
    pub file_size: u64,
    pub modified: SystemTime,
    pub width: u32,
    pub height: u32,
    /// Size the stats were measured at: smaller than width / height when the 4K cap applied.
    /// Images under the cap give the same key with and without --full-res.
    pub measured_width: u32,
    pub measured_height: u32,
    pub sploot_version: String,
    pub color_space: ColorSpace,
    /// None for results that aren't encoded (stats).
    pub compression: Option<Compression>,
    /// None for results that aren't encoded (stats).
    pub quality: Option<Quality>,
    pub mip_level: u8,
    pub bins: usize,
    /// Alpha cutoff as `f32::to_bits`, or None; f32 can't be Eq / Hash.
    pub alpha_cutoff: Option<u32>,
}

/// The default cache folder for this version, or None if the OS doesn't have one.
pub fn default_dir() -> Option<PathBuf> {
    let dirs = directories::ProjectDirs::from("com", "chocomuffins", "Sploot")?;

    Some(dirs.cache_dir().join(SPLOOT_VERSION))
}

/// Deletes the cache folders other sploot versions left next to `current` (e.g. `0.1.50` when
/// running 0.1.51). Only folders named like a version are touched. Errors are ignored: the
/// cache is optional.
pub fn remove_old_versions(current: &Path) {
    let Some(parent) = current.parent() else {
        return;
    };
    let Ok(entries) = std::fs::read_dir(parent) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let is_dir = entry.file_type().is_ok_and(|t| t.is_dir());
        let is_version = entry.file_name().to_str().is_some_and(looks_like_version);
        if is_dir && is_version && path != current {
            let _ = std::fs::remove_dir_all(&path);
        }
    }
}

/// "0.1.51" -> true, "notes" -> false.
fn looks_like_version(name: &str) -> bool {
    !name.is_empty() && name.chars().all(|c| c.is_ascii_digit() || c == '.')
}

/// On-disk file: key + results.
#[derive(Serialize, Deserialize)]
struct CacheEntry {
    key: CacheKey,
    stats: ImageStats,
    histograms: Histograms,
}

impl CacheKey {
    /// Canonical path, size and modified time, without opening the image.
    pub fn fingerprint(path: &Path) -> std::io::Result<(PathBuf, u64, SystemTime)> {
        let path = std::fs::canonicalize(path)?;
        let meta = std::fs::metadata(&path)?;
        Ok((path, meta.len(), meta.modified()?))
    }

    /// BLAKE3 of the key's JSON, as hex.
    pub fn file_stem(&self) -> String {
        let json = serde_json::to_vec(self).expect("CacheKey serializes");
        blake3::hash(&json).to_hex().to_string()
    }

    /// Key for `sploot luma` stats of a whole image (mip 0, default histogram bins).
    pub fn for_stats(
        path: &Path,
        color_space: ColorSpace,
        alpha_cutoff: Option<f32>,
        (width, height): (u32, u32),
        (measured_width, measured_height): (u32, u32),
    ) -> std::io::Result<Self> {
        let (path, file_size, modified) = Self::fingerprint(path)?;

        Ok(Self {
            path,
            file_size,
            modified,
            width,
            height,
            measured_width,
            measured_height,
            sploot_version: SPLOOT_VERSION.to_string(),
            color_space,
            compression: None,
            quality: None,
            mip_level: 0,
            bins: DEFAULT_BINS,
            alpha_cutoff: alpha_cutoff.map(f32::to_bits),
        })
    }

    pub fn save(
        &self,
        dir: &Path,
        stats: &ImageStats,
        histograms: &Histograms,
    ) -> std::io::Result<()> {
        std::fs::create_dir_all(dir)?;
        let path = dir.join(format!("{}.json", self.file_stem()));
        let tmp = path.with_extension("json.tmp");
        let entry = CacheEntry {
            key: self.clone(),
            stats: stats.clone(),
            histograms: histograms.clone(),
        };
        std::fs::write(&tmp, serde_json::to_string_pretty(&entry)?)?;
        std::fs::rename(tmp, path)
    }

    pub fn load(&self, dir: &Path) -> Option<(ImageStats, Histograms)> {
        let path = dir.join(format!("{}.json", self.file_stem()));
        let text = std::fs::read_to_string(path).ok()?;
        let entry: CacheEntry = serde_json::from_str(&text).ok()?;
        (entry.key == *self).then_some((entry.stats, entry.histograms))
    }
}

// Unit tests live next to the code, so they can reach private items like `looks_like_version`.
// `#[cfg(test)]` means this module is only compiled for `cargo test`, never into the binary.
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_names() {
        assert!(looks_like_version("0.1.51"));
        assert!(looks_like_version("1"));
        assert!(!looks_like_version(""));
        assert!(!looks_like_version("notes"));
        assert!(!looks_like_version("v0.1.51"));
        assert!(!looks_like_version("0.1.51-beta"));
    }
}
