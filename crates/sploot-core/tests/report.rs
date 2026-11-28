use sploot_core::report::{LumaReport, json_path, write_json};
use sploot_core::stats::{DEFAULT_BINS, Histograms, ImageStats};
use sploot_core::{ColorSpace, SPLOOT_VERSION};
use std::path::{Path, PathBuf};

const PIXELS: [[f32; 4]; 3] = [
    [0.2, 0.4, 0.6, 1.0],
    [0.8, 0.1, 0.3, 1.0],
    [0.5, 0.5, 0.5, 1.0],
];

fn some_report(image: &Path) -> LumaReport {
    let stats = ImageStats::from_pixels(&PIXELS, None).expect("pixels are not empty");
    let histograms = Histograms::from_pixels(&PIXELS, None, ColorSpace::Srgb, DEFAULT_BINS);
    LumaReport::new(
        image,
        (3, 1),
        "8-bit RGBA",
        ColorSpace::Srgb,
        None,
        stats,
        histograms,
    )
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .join("report")
        .join(name);

    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn json_path_keeps_the_extension() {
    let dir = Path::new("textures");
    assert_eq!(json_path(&dir.join("rock.png")), dir.join("rock.png.json"));
    assert_eq!(
        json_path(&dir.join("rock.tga")),
        dir.join("rock.tga.json"),
        "rock.png and rock.tga don't share a JSON file"
    );
    assert_eq!(json_path(&dir.join("noext")), dir.join("noext.json"));
    assert_eq!(json_path(Path::new("rock.png")), Path::new("rock.png.json"));
}

#[test]
fn report_stores_file_name_only() {
    let report = some_report(&Path::new("some").join("folder").join("rock.png"));
    assert_eq!(report.image, "rock.png");
    assert_eq!(report.sploot_version, SPLOOT_VERSION);
}

#[test]
fn write_json_next_to_image_and_read_back() {
    let dir = temp_dir("round_trip");
    let image = dir.join("rock.png");
    let report = some_report(&image);

    let written = write_json(&image, &report).expect("write");
    assert_eq!(written, dir.join("rock.png.json"));

    let text = std::fs::read_to_string(&written).unwrap();
    let back: LumaReport = serde_json::from_str(&text).expect("valid JSON");
    assert_eq!(back, report);

    // A few fields by name, so renaming a field (which breaks scripts reading the JSON) shows up.
    let value: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(value["image"], "rock.png");
    assert_eq!(value["color_space"], "Srgb");
    assert!(value["stats"]["luminance"]["average"].is_number());
    assert_eq!(
        value["histograms"]["bins"].as_u64(),
        Some(DEFAULT_BINS as u64)
    );
}

#[test]
fn write_json_replaces_an_existing_file() {
    let dir = temp_dir("overwrite");
    let image = dir.join("rock.png");
    std::fs::write(json_path(&image), "old contents").unwrap();

    write_json(&image, &some_report(&image)).expect("write");

    let text = std::fs::read_to_string(json_path(&image)).unwrap();
    assert!(serde_json::from_str::<LumaReport>(&text).is_ok());
}

#[test]
fn write_json_leaves_no_tmp_file() {
    let dir = temp_dir("no_tmp");
    let image = dir.join("rock.png");
    write_json(&image, &some_report(&image)).expect("write");

    let names: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(names, ["rock.png.json"]);
}

#[test]
fn write_json_fails_when_folder_is_missing() {
    let dir = temp_dir("missing").join("not_there");
    let image = dir.join("rock.png");

    assert!(write_json(&image, &some_report(&image)).is_err());
    assert!(!dir.exists(), "write_json doesn't create folders");
}
