# Sploot: Texture Analyzer

**Fast command-line checks for game textures: luminance, color, mips and BC compression, without opening Photoshop.**

_Low to the ground, close to the pixels._ 🐕

A small command-line tool, written in Rust, for inspecting textures the way a technical artist actually needs to: comparing mip levels, previewing what compression does to an image, and pulling out numbers like average luminance.

> **Status:** early development. `sploot luma` works on single files (luminance, color, histograms and alpha coverage); everything else is planned. The roadmap below is the source of truth for what works today.

---

## Why "Sploot"?

I'm crazy about corgis, so I wanted a name with a corgi in it. `Corgi` was already taken, so I went with **sploot**: the flat, belly-down pose where a corgi stretches its back legs out behind it, and looks very cute doing it. It suits the tool, too: low to the ground, close to the pixels.

## Why I made it

I wanted to learn Rust, and I stick with a language when I have a real project to be invested in. Sploot is that project. I started with C++, but Rust felt friendlier coming from my Python background.

I also wanted something I would actually use: robust, multiplatform, and light enough to look closely at image details without a bulky tool or an expensive program. I'm a technical artist, and I'm driven by seeing the data behind an image, so this is a personal-interest project first.

I'm still very new to Rust, so please bear with me: updates will trickle in slowly. The roadmap below is the honest picture of what works today. I do hope others also find it useful as the tool becomes more expanded upon.

## What it's for

A lot of what I check on a texture is the same few numbers: average luminance, average color, alpha coverage, whether the mips are right. Getting them usually means starting Photoshop or Substance Designer, waiting for it to load, and clicking through panels. That's a heavy tool for a quick question.

`sploot` is the lightweight version: a single binary that starts instantly, prints the answer in the terminal, and (once batch mode lands) runs the same check over a whole folder.

It also treats a texture the way a real-time pipeline does. A texture isn't a single picture: it's a mip chain, it gets block-compressed, and it lives in either linear or sRGB space. So `sploot` answers questions like:

- What's the average luminance of this albedo or HDR, measured correctly (in linear space)?
- What's the average luminance of every albedo in this folder?
- Do these mips actually match what a clean downsample would produce?
- What does BC1 vs BC7 (or fast vs slow quality) do to this texture, and where does it break?

---

## Install

Download the archive for your platform from [Releases](https://github.com/chocomuffins/Sploot/releases), unpack it, and put `sploot` (or `sploot.exe`) somewhere on your `PATH`.

| Platform             | Archive                           |
| -------------------- | --------------------------------- |
| macOS, Apple Silicon | `aarch64-apple-darwin.tar.gz`     |
| macOS, Intel         | `x86_64-apple-darwin.tar.gz`      |
| Windows              | `x86_64-pc-windows-msvc.zip`      |
| Linux                | `x86_64-unknown-linux-gnu.tar.gz` |

The binaries aren't signed. On macOS, clear the download quarantine once with `xattr -d com.apple.quarantine sploot`. On Windows, SmartScreen may ask you to confirm the first run.

---

## Usage today

```sh
cargo run -- luma path/to/albedo.png --srgb
```

or, with the binary on your path:

```sh
sploot luma <file> --srgb     # 8-bit albedo, UI, anything authored in sRGB
sploot luma <file> --linear   # data maps (normal, roughness, masks) and float sources
sploot luma <file> --srgb --alpha-cutoff 0.5   # leave out pixels with alpha <= 0.5
sploot luma <file> --srgb --json   # also save the results as <file>.json next to the image
```

One of `--srgb` / `--linear` is required: sploot (currently) does not guess the color space silently.

To check it works, try a test image from `samples/` with a known answer:
`sploot luma samples/sploot_checker.png --srgb` gives an average luminance of exactly 0.5.

![sploot luma output](assets/screenshots/luma-overview.png)

_Output of `sploot luma samples/TCom_Plant_PeaceLily01_512_albedo.png --srgb --alpha-cutoff 0.5`. Without the cutoff, the transparent background is counted too: the median and min drop to 0 and the histograms get a spike at 0._

The report shows:

- **Header:** size, storage format, how it was decoded, pixel count, and `cached` when the result came from the cache.
- **Luminance:** average, log-average, median, min, max and std dev, in linear and as the matching sRGB 8-bit value. NaN / infinite pixels are left out and counted in a `NaN / inf` row.
- **Average color:** linear RGB, sRGB 8-bit, a color swatch (when the terminal supports true color and `NO_COLOR` isn't set) and the HEX value.
- **Histogram:** luminance and R / G / B as bar graphs from 0 to 1 (sRGB-encoded with `--srgb`). Values outside 0–1 (HDR) aren't binned; their count is shown under the graph.
- **Alpha:** coverage and opaque / partial / transparent pixel counts (they add up to the total). Without `--alpha-cutoff` every pixel counts, so coverage is 100%.

### JSON output

`--json` prints the report as usual and also saves everything it measured to a JSON file next to the image, for scripts and spreadsheets:

- `textures/rock.png` gets `textures/rock.png.json`. The full file name is kept, so `rock.png` and `rock.tga` in the same folder each get their own file.
- The file holds the image name, size, format, color space, alpha cutoff, sploot version, all the stats and the full histograms (`DEFAULT_BINS` counts per channel).
- An existing `.json` is replaced, so running again refreshes it. It's written to a `.tmp` file first and then renamed, so an interrupted run never leaves half a file.
- If the folder can't be written to, sploot reports an error and exits with a non-zero code (the table is still printed first).
- Values that aren't finite numbers (NaN / infinity) are written as `null`, since JSON has no NaN.

### Cache

Results are cached, so running `sploot luma` again on an unchanged file skips decoding it.
An entry is reused only when the file (path, size, modified time) and the settings match; edit or re-save the file and it is measured again.

- Location: the OS cache folder, e.g. `~/Library/Caches/com.chocomuffins.Sploot/<version>/` on macOS.
- `--no-cache` measures again instead of using a cached result (the cache is still updated).
- Folders left by older sploot versions are removed automatically.
- An entry sploot can't read (for example one written before the cache format changed) is ignored, and the file is measured again.
- Safe to delete at any time.

---

## Roadmap

Legend: ✅ done · 🚧 in progress · ⬜ planned

### Core

| Status | Item                                                                                                    |
| ------ | ------------------------------------------------------------------------------------------------------- |
| ✅     | Load PNG / TGA / JPG / TIFF                                                                             |
| ⬜     | Load DDS (including existing mip chains)                                                                |
| 🚧     | Load EXR / HDR for float data (decoder enabled, not tested yet; half-float EXRs report as 32-bit float) |
| ⬜     | Images over 4K are measured at 4K for stats, to save memory (`--full-res` to skip)                      |
| ✅     | Explicit color space handling (`--srgb` / `--linear`), never guess silently                             |
| ⬜     | Detect color space from file metadata when no flag is given (explicit flag always wins)                 |
| ✅     | Plain-text report (tables)                                                                              |
| ✅     | JSON output (`--json`), saved next to the image as `<file>.json`                                        |
| ⬜     | Write diff / heatmap images to disk                                                                     |
| ✅     | Cache results in the OS cache folder (`sploot luma`), keyed by file fingerprint and settings            |
| 🚧     | Tests: cache, color, stats, luminance, load (PNG), report (JSON) done; DDS loading, metrics, mips later |

### 1. Mipmap comparison

| Status | Item                                                                                                           |
| ------ | -------------------------------------------------------------------------------------------------------------- |
| ⬜     | Extract every mip level from a DDS                                                                             |
| ⬜     | Generate a reference mip chain from mip 0 (box, triangle, Kaiser, Lanczos), wrapping edges for tiling textures |
| ⬜     | Compare stored mips against the reference, per level                                                           |
| ⬜     | Compare two textures' mip chains against each other                                                            |
| ⬜     | Metrics per mip: max abs error, mean error, RMSE, PSNR                                                         |
| ⬜     | Per-channel results (R, G, B, A separately)                                                                    |
| ⬜     | Diff heatmap output per mip                                                                                    |
| ⬜     | Downsample in linear space when the source is sRGB                                                             |
| ⬜     | Normal map mode (renormalize, report angular error in degrees)                                                 |
| ⬜     | Alpha coverage per mip at a given cutoff, compared to mip 0 (foliage / fences thinning out)                    |
| ⬜     | Coverage-preserving alpha mips (scale alpha per level to keep mip 0's coverage)                                |

### 2. Compression preview

| Status | Item                                                            |
| ------ | --------------------------------------------------------------- |
| ⬜     | Encode to BC1, BC3, BC4, BC5, BC7                               |
| ⬜     | Encode to BC6H for HDR sources                                  |
| ⬜     | Quality presets per format (fast / normal / slow)               |
| ⬜     | Decode back and compare against the source                      |
| ⬜     | Metrics: RMSE, PSNR, max error, plus file size / bits per pixel |
| ⬜     | Side-by-side or tiled output image of all chosen settings       |
| ⬜     | Error heatmap per setting                                       |
| ⬜     | Summary table ranking settings by quality vs size               |
| ⬜     | ASTC block sizes (later)                                        |

### 3. Luminance and color stats

| Status | Item                                                                                                                  |
| ------ | --------------------------------------------------------------------------------------------------------------------- |
| ✅     | Average luminance (Rec. 709 weights, computed in linear space)                                                        |
| ✅     | Log-average (geometric mean) luminance for HDR / exposure work                                                        |
| ✅     | Min / max / median luminance, std dev                                                                                 |
| ✅     | Per-channel average                                                                                                   |
| ✅     | Average color swatch in the terminal (true color; skipped when piped or `NO_COLOR` is set)                            |
| ✅     | HEX value of the average color, under the swatch                                                                      |
| ⬜     | White balance check (R / G and B / G of the average color)                                                            |
| ⬜     | Noise estimate (sigma from a high-pass residual)                                                                      |
| ✅     | Optional alpha mask: `--alpha-cutoff <0-1>` leaves out pixels at or below it (still to do: cutoff based on bit depth) |
| ✅     | Luminance and R / G / B histograms (sRGB-encoded for `--srgb`), shown as bar graphs                                   |
| ⬜     | Batch mode over a folder, CSV output                                                                                  |
| ⬜     | Compare stats side by side across images or mips (luminance, average color), with the difference to the first         |

### 4. Image previewer

The previewer will be built with [`egui`](https://github.com/emilk/egui) (through `eframe`). I picked it because it's stable, well documented and easy to learn, and it handles custom image textures and plots well, which is most of what the previewer needs. I also looked at GPUI, but it's less stable for now.

| Status | Item                                                                |
| ------ | ------------------------------------------------------------------- |
| ⬜     | Open a texture in a preview window (`sploot view`)                  |
| ⬜     | `sploot view` with no file opens an empty window waiting for a drop |
| ⬜     | Drag and drop a file onto the window to open it                     |
| ⬜     | Drop a second file to start an A/B compare against the first        |
| ⬜     | Drop a folder to browse its textures                                |
| ⬜     | Zoom and pan, with nearest-neighbor filtering when zoomed in        |
| ⬜     | Show individual channels: RGB, R, G, B, A, luminance                |
| ⬜     | Step through mip levels                                             |
| ⬜     | Exposure slider for HDR sources                                     |
| ⬜     | Pixel readout under the cursor (raw value + linear value)           |
| ⬜     | A/B compare: split slider or flip between two images                |
| ⬜     | View diff heatmaps and compression results from the other commands  |
| ⬜     | Quick in-terminal thumbnail when no window is wanted                |

### More to come

| Status | Item                                                                                                                                                                                          |
| ------ | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| ⬜     | Percentiles (1st / 99th) as a robust min / max for HDR                                                                                                                                        |
| ⬜     | Count infinities separately from NaNs (one `NaN / inf` count today)                                                                                                                           |
| ⬜     | Write-up: foliage and fence shimmer. Coverage-preserving mips, alpha sharpening with screen-space derivatives, alpha-to-coverage vs. hashed / dithered alpha, and how each interacts with TAA |
| ⬜     | _Add new ideas here_                                                                                                                                                                          |

### Known issues

Marked `TODO(bug)` in the code.

| Where                              | Issue                                                                                                                                 |
| ---------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------- |
| `sploot luma <folder>`             | The help says "file or folder", but a folder gives an error. Batch mode isn't built yet.                                            |
| `sploot luma --linear`             | The "sRGB 8-bit" column shows sRGB-encoded values: a roughness map storing 128 shows 188.                                            |
| `sploot` errors                    | Errors print in Rust's debug form (with quotes, or `IoError(Os { .. })` without the file path).                                       |
| Terminal colors                    | 24-bit color is assumed; terminals without it (older macOS Terminal.app) show wrong colors for the swatch and histogram.              |
| Large files (to check)             | Untested: an 8K 16-bit or float image may hit the image crate's default memory limit and fail to load.                                |

---

## Planned usage

Only `sploot luma <file> --srgb|--linear` works today (see [Usage today](#usage-today)). The rest is the target interface.

```sh
# Compare a texture's stored mips against a clean reference chain
sploot mips rock_albedo.dds --filter kaiser --heatmap out/

# Compare two versions of the same texture, mip by mip
sploot mips old.dds new.dds

# Preview several compression settings side by side
sploot compress rock_albedo.png --formats bc1,bc7 --quality fast,slow --out out/

# Average luminance of an albedo map (sRGB source)
sploot luma rock_albedo.png --srgb

# Luminance of an HDR (the report always includes the log-average)
sploot luma sky.exr --linear

# Compare stats of several textures side by side (difference to the first)
sploot luma rock_old.png rock_new.png rock_v3.png --srgb

# Machine-readable output
sploot luma textures/ --srgb --json

# Open the previewer, starting on mip 2, alpha channel
sploot view rock_albedo.dds --mip 2 --channel a

# A/B compare two textures with a split slider
sploot view old.dds new.dds

# Open an empty previewer and drag files onto it
sploot view
```

---

## Building

```sh
git clone https://github.com/chocomuffins/sploot.git
cd sploot
cargo build --release
```

The binary ends up in `target/release/sploot`. Building needs Rust 1.88 or newer.

`cargo build --release --no-default-features` gives a CLI-only build without the previewer crate.

```sh
cargo run -- luma <file> --srgb   # run the CLI (sploot-cli is the default member)
cargo test --workspace            # run all tests (plain `cargo test` only covers the CLI)
cargo fmt --all && cargo clippy --workspace --all-targets -- -D warnings
```

CI runs fmt, clippy and tests on macOS, Windows and Ubuntu.

### Tests

The tests are in `sploot-core`, in two places:

- **Integration tests** in `crates/sploot-core/tests/`, one file per module (`color.rs`, `stats.rs`, `load.rs`, ...). Each file is built as its own small program that uses sploot-core like the CLI does, through its public API only. Tests that need images load them from `samples/`.
- **Unit tests** inside the source file, in a `#[cfg(test)] mod tests` block at the bottom (see `src/cache.rs`). They can reach private functions, and are only compiled for `cargo test`.

```sh
cargo test --workspace                          # everything
cargo test -p sploot-core --test stats          # one test file (tests/stats.rs)
cargo test -p sploot-core histogram             # tests whose name contains "histogram"
cargo test -p sploot-core -- --nocapture        # show println! output
cargo test -p sploot-core -- --ignored          # only the known-bug tests (these fail for now)
```

Tests marked `#[ignore = "known ..."]` describe how the code should behave once a `TODO(bug)` is fixed. They're skipped in a normal run so CI stays green; when you fix the bug, remove the `#[ignore]` line and the test guards the fix from then on.

### Releasing

1. Bump `version` under `[workspace.package]` in the root `Cargo.toml`, then run `cargo build` so `Cargo.lock` updates.
2. Commit and push to `main`.
3. Tag and push the tag:

   ```sh
   git tag v0.1.0
   git push origin v0.1.0
   ```

The Release workflow checks that the tag matches the Cargo version, then runs the tests, builds for every platform, and publishes a GitHub Release with the archives, `SHA256SUMS.txt` and auto-generated notes.

### Layout

```
crates/
  sploot-core/   library: color (sRGB <-> linear, luminance), stats, load, metrics
                 + cache, report (--json files); mips, compress, heatmap: planned (TODOs only)
  sploot-cli/    the `sploot` binary
  sploot-gui/    previewer, built on eframe / egui (placeholder for now)
samples/         test textures and DDS files (see samples/README.md)
tools/           scripts that generate the test textures
assets/          icon, screenshots
```

---

## Crates

In use, added for upcoming work, and candidates (not commitments).

| Purpose                              | Crate                              | Status                       |
| ------------------------------------ | ---------------------------------- | ---------------------------- |
| CLI arguments                        | `clap`                             | in use (cli)                 |
| Common image formats, EXR / HDR      | `image`                            | in use (core: load)          |
| Parallelism                          | `rayon` (via `image`)              | in use                       |
| Cache file names (hash of the key)   | `blake3`                           | in use (core: cache)         |
| Cache files, `--json` output         | `serde`, `serde_json`              | in use (core: cache, report) |
| DDS reading + BC encoding / decoding | `image_dds`                        | added, not used yet          |
| OS cache folder                      | `directories`                      | in use (core: cache)         |
| Resampling filters                   | `fast_image_resize` or hand-rolled | candidate                    |
| Preview window                       | `eframe` / `egui`                  | chosen, not added            |
| In-terminal preview                  | `viuer`                            | candidate                    |

---

## Notes and conventions

- All math (filtering, luminance, error metrics) happens in **linear float**. sRGB sources are decoded first.
- Error metrics are reported on the same scale as the source (0–1 for LDR, raw values for HDR).
- Luminance uses Rec. 709 / sRGB primaries: `Y = 0.2126 R + 0.7152 G + 0.0722 B`.

---

## License

MIT. See [LICENSE](LICENSE).
