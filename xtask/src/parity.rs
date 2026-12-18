//! `cargo xtask parity`: compares every Rust screen the capture suite photographed with its Electron reference picture.
//!
//! ```text
//! cargo xtask parity                       measure every captured state, write target/parity/report.json + evidence/
//! cargo xtask parity --ids 003-a,005-b     only these states
//! cargo xtask parity --reference DIR       read the Electron pictures from DIR (default: the native-layout set)
//! cargo xtask parity --tol N               boundary tolerance in logical pixels
//! ```
//!
//! Method: ported from the ShareX Rust parity tool (`docs/plan/v6/ui-parity/` there). The Electron pictures are the
//! source of truth (`docs/plan/05-rust-migration/parity/electron-native/`, light theme only); the Rust pictures are what
//! `apps/gitext/tests/e2e_parity.rs` wrote to `target/parity/rust/`, each with the display scale the app reported.
//! The comparison itself (boundaries and content rows) is in `parity_image.rs`.

use crate::parity_image::{bands, measure, overlay, regions, Params, Pic, Verdict};
use image::{Rgba, RgbaImage};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

/// The state list: one row per Electron reference picture.
pub const STATES: &str = "docs/plan/05-rust-migration/parity/states.json";
/// The folder of the Electron pictures when `--reference` is not given.
pub const REFERENCE: &str = "docs/plan/05-rust-migration/parity/electron-native";
/// Output folder.
pub const OUT: &str = "target/parity";

/// One row of the state list.
#[derive(Clone, Debug)]
pub struct State {
    /// The reference picture's file stem, `003-browse-commit-selected`.
    pub id: String,
    /// The capture suite has an opener for it.
    pub capture: bool,
}

/// Reads the state list.
pub fn read_states(root: &Path) -> Result<Vec<State>, String> {
    let text = std::fs::read_to_string(root.join(STATES)).map_err(|e| format!("{STATES}: {e}"))?;
    let doc: Value = serde_json::from_str(&text).map_err(|e| format!("{STATES}: {e}"))?;
    // Each row becomes a state; a row without an id is a mistake in the file
    doc.as_array()
        .ok_or_else(|| format!("{STATES} is not an array"))?
        .iter()
        .map(|row| {
            Ok(State {
                id: row["id"].as_str().ok_or("a state has no id")?.to_owned(),
                capture: row["capture"].as_bool().unwrap_or(false),
            })
        })
        .collect()
}

/// What the method says about one state.
pub struct Entry {
    /// The state id.
    pub id: String,
    /// The Electron picture size.
    pub electron: (u32, u32),
    /// The capture suite has an opener for the state (a missing picture then means the screen cannot reach it yet).
    pub has_opener: bool,
    /// The Rust picture's sidecar and the verdict; `None` when the state was not captured.
    pub rust: Option<(Value, Verdict)>,
}

/// Measures one state against the reference folder.
fn measure_one(root: &Path, reference: &Path, state: &State, p: &Params) -> Result<Entry, String> {
    let electron_path = root.join(reference).join(format!("{}.png", state.id));
    let electron_img = image::open(&electron_path)
        .map_err(|e| format!("no Electron picture {}: {e}", electron_path.display()))?
        .to_rgba8();
    let electron = (electron_img.width(), electron_img.height());
    let rust_dir = root.join(OUT).join("rust");
    let rust_path = rust_dir.join(format!("{}.png", state.id));
    let sidecar_path = rust_dir.join(format!("{}.json", state.id));
    // No Rust picture or no sidecar: the state was not captured
    let (Ok(rust_img), Some(sidecar)) = (
        image::open(&rust_path),
        std::fs::read_to_string(&sidecar_path)
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok()),
    ) else {
        return Ok(Entry {
            id: state.id.clone(),
            electron,
            has_opener: state.capture,
            rust: None,
        });
    };
    // The scale is what the app reported, never guessed from the picture size
    let scale = sidecar["scale"].as_f64().unwrap_or(1.0).round().max(1.0) as usize;
    let rust_img = rust_img.to_rgba8();
    let (e_pic, r_pic) = (Pic::from_rgba(&electron_img, 1), Pic::from_rgba(&rust_img, scale));
    let (verdict, eb, rb) = measure(&e_pic, &r_pic, p);
    // Side by side: Electron left, Rust right, both at logical size
    write_evidence(root, &state.id, &electron_img, &rust_img, scale)?;
    // The method's reading of both pictures (boundaries and content rows), to look at when a verdict surprises
    let overlay_dir = root.join(OUT).join("overlay");
    std::fs::create_dir_all(&overlay_dir).map_err(|e| e.to_string())?;
    for (who, pic, b) in [("electron", &e_pic, &eb), ("rust", &r_pic, &rb)] {
        // Every band of every column region, drawn as a tick at the left edge
        let rows: Vec<_> = regions(b, pic.w, pic.h, p)
            .iter()
            .flat_map(|r| bands(pic, b, *r, p))
            .collect();
        overlay(pic, b, &rows)?
            .save(overlay_dir.join(format!("{}.{who}.png", state.id)))
            .map_err(|e| e.to_string())?;
    }
    Ok(Entry {
        id: state.id.clone(),
        electron,
        has_opener: state.capture,
        rust: Some((sidecar, verdict)),
    })
}

/// Writes `target/parity/evidence/<id>.png`: the Electron picture left, the Rust picture (scaled to logical size) right.
fn write_evidence(
    root: &Path,
    id: &str,
    electron: &RgbaImage,
    rust: &RgbaImage,
    scale: usize,
) -> Result<(), String> {
    let dir = root.join(OUT).join("evidence");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    // The Rust picture shrunk to logical pixels so both halves are the same scale
    let logical = image::imageops::resize(
        rust,
        (rust.width() as usize / scale.max(1)) as u32,
        (rust.height() as usize / scale.max(1)) as u32,
        image::imageops::FilterType::Triangle,
    );
    let gap = 8u32;
    let height = electron.height().max(logical.height());
    let mut sheet = RgbaImage::from_pixel(
        electron.width() + gap + logical.width(),
        height,
        Rgba([255, 0, 200, 255]),
    );
    image::imageops::replace(&mut sheet, electron, 0, 0);
    image::imageops::replace(&mut sheet, &logical, i64::from(electron.width() + gap), 0);
    sheet
        .save(dir.join(format!("{id}.png")))
        .map_err(|e| e.to_string())
}

/// A JSON view of a verdict for the report.
pub fn verdict_json(v: &Verdict) -> Value {
    json!({
        "electron_size": [v.sizes.0.0, v.sizes.0.1],
        "rust_size": [v.sizes.1.0, v.sizes.1.1],
        "size_ok": v.size_ok,
        "layout_ok": v.layout_ok,
        "boundary_recall": (v.boundaries.recall * 1000.0).round() / 1000.0,
        "boundary_precision": (v.boundaries.precision * 1000.0).round() / 1000.0,
        "boundaries": [v.boundaries.counts.0, v.boundaries.counts.1],
        "rows": [v.bands.counts.0, v.bands.counts.1],
        "rows_matched": v.bands.matched,
        "rows_worst_offset": v.bands.worst_offset,
        "rows_mean_offset": (v.bands.mean_offset * 10.0).round() / 10.0,
        "differences": v.differences,
    })
}

/// One word for a verdict, as the summary prints it.
pub fn verdict_word(v: &Verdict) -> &'static str {
    match (v.size_ok, v.layout_ok) {
        (true, true) => "size ok, layout ok",
        (true, false) => "size ok, layout differs",
        (false, true) => "size differs, layout ok",
        (false, false) => "size and layout differ",
    }
}

/// What the command line asked for.
struct Args {
    ids: Option<Vec<String>>,
    params: Params,
    reference: PathBuf,
}

/// Reads `--ids a,b`, `--tol n` and `--reference DIR`.
fn parse_args(args: &[String]) -> Result<Args, String> {
    let mut parsed = Args {
        ids: None,
        params: Params::default(),
        reference: PathBuf::from(REFERENCE),
    };
    let mut it = args.iter();
    // One argument at a time; a flag takes the next argument as its value
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--ids" => {
                let list = it.next().ok_or("--ids needs a list")?;
                parsed.ids = Some(list.split(',').map(str::to_owned).collect());
            }
            "--reference" => parsed.reference = PathBuf::from(it.next().ok_or("--reference needs a folder")?),
            "--tol" => {
                let n: usize = it
                    .next()
                    .ok_or("--tol needs a number")?
                    .parse()
                    .map_err(|_| "--tol is not a number")?;
                parsed.params.tol = n;
                parsed.params.band_tol = n.max(parsed.params.band_tol);
            }
            other => {
                return Err(format!(
                "unknown argument {other}\nusage: cargo xtask parity [--ids a,b] [--tol N] [--reference DIR]"
            ))
            }
        }
    }
    Ok(parsed)
}

/// `cargo xtask parity`.
pub fn run(args: &[String]) -> Result<(), String> {
    let root = PathBuf::from(".");
    let Args {
        ids,
        params,
        reference,
    } = parse_args(args)?;
    let states = read_states(&root)?;
    let selected: Vec<&State> = states
        .iter()
        .filter(|s| ids.as_ref().is_none_or(|l| l.contains(&s.id)))
        .collect();
    // The states the user asked for must exist
    if selected.is_empty() {
        return Err("no state matches --ids".to_owned());
    }
    let mut entries = Vec::new();
    for state in &selected {
        entries.push(measure_one(&root, &reference, state, &params)?);
    }
    // report.json: one object per state
    let rows: Vec<Value> = entries
        .iter()
        .map(|e| match &e.rust {
            Some((sidecar, v)) => json!({
                "id": e.id,
                "captured": true,
                "scale": sidecar["scale"],
                "verdict": verdict_word(v),
                "result": verdict_json(v),
            }),
            None => json!({ "id": e.id, "captured": false, "electron_size": [e.electron.0, e.electron.1] }),
        })
        .collect();
    let out = root.join(OUT);
    std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    std::fs::write(
        out.join("report.json"),
        serde_json::to_string_pretty(&json!({ "thresholds": format!("{params:?}"), "entries": rows }))
            .map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    print_summary(&entries);
    Ok(())
}

/// Prints one line per state and the totals; the first differences of each state follow its line.
fn print_summary(entries: &[Entry]) {
    let (mut ok, mut measured) = (0, 0);
    for e in entries {
        match &e.rust {
            None => println!(
                "{:<44} not captured ({})",
                e.id,
                if e.has_opener {
                    "the screen cannot reach this state yet"
                } else {
                    "no opener in the capture suite"
                }
            ),
            Some((_, v)) => {
                measured += 1;
                ok += usize::from(v.size_ok && v.layout_ok);
                println!(
                    "{:<44} {:<24} recall {:>3.0}%  precision {:>3.0}%  rows {}/{}",
                    e.id,
                    verdict_word(v),
                    v.boundaries.recall * 100.0,
                    v.boundaries.precision * 100.0,
                    v.bands.matched,
                    v.bands.counts.0
                );
                // The first three differences say what to fix first
                for d in v.differences.iter().take(3) {
                    println!("      - {d}");
                }
            }
        }
    }
    println!(
        "parity: {ok} of {measured} captured states are `size ok, layout ok` ({} states in the list)",
        entries.len()
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A picture of `w` x `h` with a panel colour left of `divider` and a page colour right of it: one full-height
    /// boundary at x = `divider`.
    fn divided_png(w: u32, h: u32, divider: u32) -> RgbaImage {
        RgbaImage::from_fn(w, h, |x, _| {
            if x < divider {
                Rgba([34, 38, 48, 255])
            } else {
                Rgba([20, 22, 28, 255])
            }
        })
    }

    /// A temp workspace with one reference picture and one Rust picture plus its sidecar.
    fn workspace(name: &str, electron: RgbaImage, rust: RgbaImage, scale: u32) -> (PathBuf, State) {
        let root = std::env::temp_dir().join(format!("gx-parity-{name}-{}", std::process::id()));
        let reference = root.join(REFERENCE);
        let rust_dir = root.join(OUT).join("rust");
        std::fs::create_dir_all(&reference).expect("a reference folder");
        std::fs::create_dir_all(&rust_dir).expect("a rust folder");
        electron
            .save(reference.join("s-test.png"))
            .expect("the reference picture");
        rust.save(rust_dir.join("s-test.png")).expect("the Rust picture");
        std::fs::write(rust_dir.join("s-test.json"), format!(r#"{{"scale": {scale}}}"#))
            .expect("the sidecar");
        (
            root,
            State {
                id: "s-test".to_owned(),
                capture: true,
            },
        )
    }

    /// The reference folder is read as it is: a 100x50 Electron picture is reported as 100x50.
    #[test]
    fn the_electron_picture_is_read_from_the_reference_folder() {
        let (root, state) = workspace("folder", divided_png(100, 50, 30), divided_png(100, 50, 30), 1);
        let entry = measure_one(&root, Path::new(REFERENCE), &state, &Params::default());
        std::fs::remove_dir_all(&root).ok();
        assert_eq!(entry.expect("the folder is read").electron, (100, 50));
    }

    /// The scale is the sidecar's: a Rust picture twice the size with `scale: 1` is a size mismatch, not halved by a guess.
    #[test]
    fn a_sidecar_scale_of_one_is_not_halved_by_a_guess() {
        let (root, state) = workspace("scale", divided_png(100, 50, 30), divided_png(200, 100, 30), 1);
        let entry = measure_one(&root, Path::new(REFERENCE), &state, &Params::default());
        std::fs::remove_dir_all(&root).ok();
        let (_, verdict) = entry.expect("measured").rust.expect("a Rust picture");
        assert_eq!(verdict.sizes, ((100, 50), (200, 100)));
        assert!(!verdict.size_ok);
    }

    /// A 2x screenshot with `scale: 2` is averaged to logical size and matches an identical 1x reference.
    #[test]
    fn a_retina_picture_with_its_scale_matches_the_same_layout() {
        let (root, state) = workspace("retina", divided_png(120, 80, 40), divided_png(240, 160, 80), 2);
        let entry = measure_one(&root, Path::new(REFERENCE), &state, &Params::default());
        std::fs::remove_dir_all(&root).ok();
        let (_, v) = entry.expect("measured").rust.expect("a Rust picture");
        assert!(v.size_ok && v.layout_ok, "{:?}", v.differences);
    }

    /// A state with no Rust picture is reported as not captured, not as a pass.
    #[test]
    fn a_state_without_a_rust_picture_is_not_captured() {
        let (root, mut state) = workspace("missing", divided_png(100, 50, 30), divided_png(100, 50, 30), 1);
        state.id = "s-other".to_owned();
        std::fs::copy(
            root.join(REFERENCE).join("s-test.png"),
            root.join(REFERENCE).join("s-other.png"),
        )
        .expect("a second reference picture");
        let entry = measure_one(&root, Path::new(REFERENCE), &state, &Params::default());
        std::fs::remove_dir_all(&root).ok();
        assert!(entry.expect("measured").rust.is_none());
    }

    /// Two pictures that differ show their differences, Electron first: a divider at x=236 against x=300.
    #[test]
    fn different_dividers_are_named_under_their_own_picture() {
        let (root, state) = workspace(
            "dividers",
            divided_png(900, 690, 236),
            divided_png(1000, 690, 300),
            1,
        );
        let entry = measure_one(&root, Path::new(REFERENCE), &state, &Params::default());
        std::fs::remove_dir_all(&root).ok();
        let (_, v) = entry.expect("measured").rust.expect("a Rust picture");
        assert_eq!(v.sizes, ((900, 690), (1000, 690)));
        assert!(!v.size_ok && !v.layout_ok);
        assert!(v
            .differences
            .iter()
            .any(|d| d == "size: Electron 900x690, Rust 1000x690"));
        assert!(v
            .differences
            .iter()
            .any(|d| d.starts_with("vertical boundary x=236 (y 0-690) in Electron")));
        assert!(v
            .differences
            .iter()
            .any(|d| d.starts_with("vertical boundary x=300 (y 0-690) in Rust")));
    }

    /// An unknown flag is an error that shows the usage.
    #[test]
    fn an_unknown_flag_is_rejected() {
        let err = parse_args(&["--nope".to_owned()]).err().expect("an error");
        assert!(err.contains("usage: cargo xtask parity"));
    }
}
