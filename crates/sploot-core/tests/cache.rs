use sploot_core::cache::{self, CacheKey};
use sploot_core::stats::{DEFAULT_BINS, Histograms, ImageStats};
use sploot_core::{ColorSpace, Compression, Quality, SPLOOT_VERSION};
use std::path::{Path, PathBuf};

const CHECKER_TEXTURE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../samples/sploot_checker.png"
);

fn checker_key() -> CacheKey {
    let (path, file_size, modified) =
        CacheKey::fingerprint(Path::new(CHECKER_TEXTURE)).expect("sample missing");

    CacheKey {
        path,
        file_size,
        modified,
        width: 512,
        height: 512,
        measured_width: 512,
        measured_height: 512,
        sploot_version: SPLOOT_VERSION.to_string(),
        color_space: ColorSpace::Srgb,
        compression: None,
        quality: None,
        mip_level: 0,
        bins: DEFAULT_BINS,
        alpha_cutoff: None,
    }
}

const PIXELS: [[f32; 4]; 3] = [
    [0.2, 0.4, 0.6, 1.0],
    [0.8, 0.1, 0.3, 1.0],
    [0.5, 0.5, 0.5, 1.0],
];

fn some_stats() -> ImageStats {
    ImageStats::from_pixels(&PIXELS, None).expect("pixels are not empty")
}

fn some_histograms() -> Histograms {
    Histograms::from_pixels(&PIXELS, None, ColorSpace::Srgb, DEFAULT_BINS)
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("cache")
        .join(name);

    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn file_stem_is_stable_hex() {
    let stem = checker_key().file_stem();
    assert_eq!(stem.len(), 64);
    assert!(stem.chars().all(|c| c.is_ascii_hexdigit()));
    assert_eq!(stem, checker_key().file_stem(), "same key, same name");
}

#[test]
fn file_stem_changes_with_settings() {
    let a = checker_key();
    let b = CacheKey {
        color_space: ColorSpace::Linear,
        ..a.clone()
    };
    let c = CacheKey {
        mip_level: 1,
        ..a.clone()
    };
    let d = CacheKey {
        bins: 64,
        ..a.clone()
    };
    let e = CacheKey {
        compression: Some(Compression::Bc7),
        quality: Some(Quality::Slow),
        ..a.clone()
    };
    let f = CacheKey {
        measured_width: 256,
        measured_height: 256,
        ..a.clone()
    };
    assert_ne!(a.file_stem(), f.file_stem());
    assert_ne!(a.file_stem(), b.file_stem());
    assert_ne!(a.file_stem(), c.file_stem());
    assert_ne!(a.file_stem(), d.file_stem());
    assert_ne!(a.file_stem(), e.file_stem());
}

#[test]
fn save_then_load_round_trips() {
    let dir = temp_dir("round_trip");
    let (key, stats, histograms) = (checker_key(), some_stats(), some_histograms());
    key.save(&dir, &stats, &histograms).unwrap();
    assert_eq!(key.load(&dir), Some((stats, histograms)));
}

#[test]
fn save_leaves_no_tmp_file() {
    let dir = temp_dir("no_tmp");
    checker_key()
        .save(&dir, &some_stats(), &some_histograms())
        .unwrap();
    let names: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(names.len(), 1);
    assert!(names[0].to_string_lossy().ends_with(".json"));
}

#[test]
fn load_misses() {
    let dir = temp_dir("misses");
    let key = checker_key();
    assert_eq!(key.load(&dir), None, "empty folder");

    key.save(&dir, &some_stats(), &some_histograms()).unwrap();
    let other = CacheKey {
        color_space: ColorSpace::Linear,
        ..key
    };
    assert_eq!(other.load(&dir), None, "different settings");
}

#[test]
fn fingerprint_changes_when_file_changes() {
    let file = temp_dir("fingerprint").join("texture.bin");
    std::fs::write(&file, b"one").unwrap();
    let before = CacheKey::fingerprint(&file).unwrap();
    std::fs::write(&file, b"three").unwrap();
    let after = CacheKey::fingerprint(&file).unwrap();
    assert_eq!(before.0, after.0, "same path");
    assert_ne!(before.1, after.1, "different size");
}

#[test]
fn remove_old_versions_keeps_the_current_one() {
    let parent = temp_dir("old_versions");
    for name in ["0.1.50", "0.1.51", "notes"] {
        std::fs::create_dir(parent.join(name)).unwrap();
    }
    std::fs::write(parent.join("0.1.49"), b"a file, not a folder").unwrap();

    cache::remove_old_versions(&parent.join("0.1.51"));

    assert!(!parent.join("0.1.50").exists(), "old version removed");
    assert!(parent.join("0.1.51").exists(), "current version kept");
    assert!(
        parent.join("notes").exists(),
        "folder that isn't a version kept"
    );
    assert!(parent.join("0.1.49").exists(), "files kept");
}

#[test]
fn for_stats_fills_in_the_stats_settings() {
    let key = CacheKey::for_stats(
        Path::new(CHECKER_TEXTURE),
        ColorSpace::Srgb,
        Some(0.5),
        (512, 512),
        (256, 128),
    )
    .unwrap();
    assert_eq!(key.alpha_cutoff, Some(0.5f32.to_bits()));
    assert_eq!((key.width, key.height), (512, 512));
    assert_eq!((key.measured_width, key.measured_height), (256, 128));
    assert_eq!(key.compression, None);
    assert_eq!(key.quality, None);
    assert_eq!(key.mip_level, 0);
    assert_eq!(key.bins, DEFAULT_BINS);
    assert_eq!(key.sploot_version, SPLOOT_VERSION);
    assert!(key.path.is_absolute(), "path is canonicalized");
}

#[test]
fn for_stats_on_a_missing_file_is_an_error() {
    let missing = Path::new(CHECKER_TEXTURE).with_file_name("does_not_exist.png");
    assert!(CacheKey::for_stats(&missing, ColorSpace::Srgb, None, (1, 1), (1, 1)).is_err());
}

/// A half-written or hand-edited cache file is a miss, not a crash.
#[test]
fn corrupt_cache_file_is_a_miss() {
    let dir = temp_dir("corrupt");
    let key = checker_key();
    std::fs::write(dir.join(format!("{}.json", key.file_stem())), "{ not json").unwrap();
    assert_eq!(key.load(&dir), None);
}
