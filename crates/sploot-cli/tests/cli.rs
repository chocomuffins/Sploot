//! Integration tests: run the real `sploot` binary and check what it prints.
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn sample(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../samples")
        .join(name)
}

/// Runs `sploot luma <input> <flag>`, with the cache kept out of the real cache folder
/// (HOME on macOS, XDG_CACHE_HOME on Linux; Windows has no variable for it).
fn luma(input: &Path, flag: &str) -> Output {
    Command::new(env!("CARGO_BIN_EXE_sploot"))
        .arg("luma")
        .arg(input)
        .arg(flag)
        .arg("--no-cache")
        .env("HOME", env!("CARGO_TARGET_TMPDIR"))
        .env("XDG_CACHE_HOME", env!("CARGO_TARGET_TMPDIR"))
        .output()
        .expect("sploot runs")
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[test]
fn missing_file_prints_a_readable_error_with_the_path() {
    let output = luma(&sample("does_not_exist.png"), "--srgb");
    let error = stderr(&output);

    assert_eq!(output.status.code(), Some(1));
    assert!(error.starts_with("error: "), "{error}");
    assert!(error.contains("does_not_exist.png"), "{error}");
    assert!(!error.contains("IoError"), "Debug form: {error}");
}

#[test]
fn folder_says_it_is_a_folder() {
    let output = luma(&sample("dds"), "--srgb");
    let error = stderr(&output);

    assert_eq!(output.status.code(), Some(1));
    assert!(error.contains("is a folder"), "{error}");
}

/// The checker averages 0.5 linear: 188 once sRGB-encoded, 128 when shown as stored.
#[test]
fn eight_bit_column_follows_the_color_space() {
    let input = sample("sploot_checker.png");
    let srgb = stdout(&luma(&input, "--srgb"));
    let linear = stdout(&luma(&input, "--linear"));

    assert!(srgb.contains("sRGB 8-bit"), "{srgb}");
    assert!(srgb.contains("#bcbcbc"), "{srgb}");
    assert!(!linear.contains("sRGB"), "{linear}");
    assert!(linear.contains("#808080"), "{linear}");
}

/// The sample is 8192 x 4: one pixel of 64 in gray 1.0, averaged down to 16.75 by the 4K cap.
#[test]
fn large_images_are_measured_at_4k_unless_full_res() {
    let input = sample("hdr/sploot_wide.hdr");
    let capped = stdout(&luma(&input, "--linear"));
    assert!(
        capped.contains("8192 x 4, measured at 4096 x 2"),
        "{capped}"
    );
    assert!(capped.contains("8,192 pixels"), "{capped}");
    assert!(capped.contains("16.7500"), "{capped}");

    let output = Command::new(env!("CARGO_BIN_EXE_sploot"))
        .args(["luma", "--linear", "--no-cache", "--full-res"])
        .arg(&input)
        .env("HOME", env!("CARGO_TARGET_TMPDIR"))
        .env("XDG_CACHE_HOME", env!("CARGO_TARGET_TMPDIR"))
        .output()
        .expect("sploot runs");
    let full = stdout(&output);
    assert!(!full.contains("measured at"), "{full}");
    assert!(full.contains("32,768 pixels"), "{full}");
    assert!(full.contains("64.0000"), "{full}");
}
