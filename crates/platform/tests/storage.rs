//! P2-08 behaviour tests: key-value store (3 tests ported from `$SRC` node-key-value-store.test.ts + v1.2 contracts),
//! atomic file writes, the file system adapter, paths and the log sink.
//!
//! The `fixtures/data/v1.2/` files of P0-04 do not exist yet (P0-04 is BLOCKED), so the v1.2 files below are written
//! inline in the exact shape `JSON.stringify(data, undefined, 2)` produced for them in the Electron app.
// Why: integration tests may unwrap; a failure should abort the test with the error shown.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::io;
use std::path::Path;

use gx_platform::{
    write_atomic, write_atomic_with, Clock, FileLogSink, FileSystem, JsonFileStore, KeyValueStore, LogEntry,
    LogLevel, LogSink, Paths, StdFileSystem, SystemClock,
};
use tempfile::tempdir;

// ---- KeyValueStore: the three `$SRC` tests ----

#[test]
fn kv_persists_values_across_instances() {
    let dir = tempdir().unwrap();
    let file = dir.path().join("settings.json");
    let first = JsonFileStore::open(&file);
    first.set("theme", "dark").unwrap();
    // A second instance over the same file sees the value.
    let second = JsonFileStore::open(&file);
    assert_eq!(second.get("theme").as_deref(), Some("dark"));
}

#[test]
fn kv_delete_removes_the_key() {
    let dir = tempdir().unwrap();
    let file = dir.path().join("settings.json");
    let store = JsonFileStore::open(&file);
    store.set("a", "1").unwrap();
    store.delete("a").unwrap();
    assert_eq!(store.get("a"), None);
    // ...and the removal is on disk.
    assert_eq!(JsonFileStore::open(&file).get("a"), None);
}

#[test]
fn kv_starts_empty_when_the_file_is_missing() {
    let dir = tempdir().unwrap();
    let store = JsonFileStore::open(dir.path().join("nope").join("settings.json"));
    assert_eq!(store.get("anything"), None);
}

// ---- KeyValueStore: edge cases from the `$SRC` loader ----

#[test]
fn kv_corrupt_or_non_object_files_start_empty() {
    let dir = tempdir().unwrap();
    for (i, body) in ["{not json", "[1,2]", "\"text\"", "42", "null", ""]
        .iter()
        .enumerate()
    {
        let file = dir.path().join(format!("s{i}.json"));
        fs::write(&file, body).unwrap();
        assert_eq!(JsonFileStore::open(&file).get("x"), None, "body {body:?}");
    }
}

#[test]
fn kv_creates_missing_folders_on_first_write() {
    let dir = tempdir().unwrap();
    let file = dir.path().join("a").join("b").join("settings.json");
    JsonFileStore::open(&file).set("k", "v").unwrap();
    assert_eq!(fs::read_to_string(&file).unwrap(), "{\n  \"k\": \"v\"\n}");
}

#[test]
fn kv_empty_store_after_last_delete_is_an_empty_object() {
    let dir = tempdir().unwrap();
    let file = dir.path().join("s.json");
    let store = JsonFileStore::open(&file);
    store.set("k", "v").unwrap();
    store.delete("k").unwrap();
    assert_eq!(fs::read_to_string(&file).unwrap(), "{}");
}

#[test]
fn kv_deleting_an_absent_key_does_not_create_the_file() {
    let dir = tempdir().unwrap();
    let file = dir.path().join("s.json");
    JsonFileStore::open(&file).delete("ghost").unwrap();
    assert!(!file.exists());
}

#[test]
fn kv_overwrite_keeps_the_key_position_and_new_keys_append() {
    let dir = tempdir().unwrap();
    let file = dir.path().join("s.json");
    let store = JsonFileStore::open(&file);
    store.set("zeta", "1").unwrap();
    store.set("alpha", "2").unwrap();
    store.set("zeta", "3").unwrap();
    // Insertion order, not alphabetical (a sorted map would put alpha first).
    assert_eq!(
        fs::read_to_string(&file).unwrap(),
        "{\n  \"zeta\": \"3\",\n  \"alpha\": \"2\"\n}"
    );
}

#[test]
fn kv_duplicate_keys_in_the_file_last_value_wins_at_first_position() {
    let dir = tempdir().unwrap();
    let file = dir.path().join("s.json");
    fs::write(&file, r#"{"a":"1","b":"2","a":"3"}"#).unwrap();
    let store = JsonFileStore::open(&file);
    assert_eq!(store.get("a").as_deref(), Some("3"));
    store.set("c", "4").unwrap();
    assert_eq!(
        fs::read_to_string(&file).unwrap(),
        "{\n  \"a\": \"3\",\n  \"b\": \"2\",\n  \"c\": \"4\"\n}"
    );
}

#[test]
fn kv_non_string_values_are_absent_to_get_but_survive_a_write() {
    let dir = tempdir().unwrap();
    let file = dir.path().join("s.json");
    // A newer version stored a number and a nested object; this version must not lose them.
    fs::write(
        &file,
        "{\n  \"n\": 5,\n  \"o\": {\n    \"x\": [\n      1\n    ]\n  }\n}",
    )
    .unwrap();
    let store = JsonFileStore::open(&file);
    assert_eq!(store.get("n"), None);
    store.set("k", "v").unwrap();
    assert_eq!(
        fs::read_to_string(&file).unwrap(),
        "{\n  \"n\": 5,\n  \"o\": {\n    \"x\": [\n      1\n    ]\n  },\n  \"k\": \"v\"\n}"
    );
}

#[test]
fn kv_unicode_and_escapes_round_trip() {
    let dir = tempdir().unwrap();
    let file = dir.path().join("s.json");
    let value = "tab\t quote\" back\\ nl\n é 日本 😀 \u{1}";
    JsonFileStore::open(&file).set("k", value).unwrap();
    assert_eq!(JsonFileStore::open(&file).get("k").as_deref(), Some(value));
    // Same escapes JSON.stringify writes (control char as lower-case \u0001, non-ASCII left as is).
    let text = fs::read_to_string(&file).unwrap();
    assert!(text.contains("\\u0001") && text.contains("é 日本 😀"), "{text}");
}

#[test]
fn kv_a_utf8_bom_is_tolerated() {
    let dir = tempdir().unwrap();
    let file = dir.path().join("s.json");
    let mut bytes = vec![0xEF, 0xBB, 0xBF];
    bytes.extend_from_slice(br#"{"a":"1"}"#);
    fs::write(&file, bytes).unwrap();
    assert_eq!(JsonFileStore::open(&file).get("a").as_deref(), Some("1"));
}

#[test]
fn kv_failed_write_leaves_memory_and_disk_unchanged() {
    let dir = tempdir().unwrap();
    // The target path is a directory, so the rename fails.
    let target = dir.path().join("s.json");
    fs::create_dir_all(target.join("inner")).unwrap();
    let store = JsonFileStore::open(&target);
    assert!(store.set("k", "v").is_err());
    // Memory must not claim a value that is not stored.
    assert_eq!(store.get("k"), None);
}

#[test]
fn kv_concurrent_writers_never_corrupt_the_file() {
    let dir = tempdir().unwrap();
    let file = dir.path().join("s.json");
    let store = std::sync::Arc::new(JsonFileStore::open(&file));
    let mut handles = Vec::new();
    for t in 0..8 {
        let store = std::sync::Arc::clone(&store);
        handles.push(std::thread::spawn(move || {
            for i in 0..25 {
                store.set(&format!("k{t}-{i}"), "v").unwrap();
            }
        }));
    }
    for handle in handles {
        handle.join().unwrap();
    }
    // All 200 keys are on disk and the file parses.
    let reloaded = JsonFileStore::open(&file);
    for t in 0..8 {
        for i in 0..25 {
            assert_eq!(reloaded.get(&format!("k{t}-{i}")).as_deref(), Some("v"));
        }
    }
}

// ---- v1.2 files: read, change nothing, write back byte-equal ----

/// Shapes of the four v1.2 stores as the Electron app writes them (each value is itself a JSON text, as the services
/// store `JSON.stringify(model)` strings), plus a key from "a newer version" that must survive.
fn v1_2_files() -> Vec<(&'static str, String)> {
    vec![
        (
            "settings.json",
            "{\n  \"settings.v1\": \"{\\\"theme\\\":\\\"dark\\\",\\\"fontSize\\\":13}\",\n  \"future.key\": \"kept\"\n}".to_owned(),
        ),
        (
            "repositories.json",
            "{\n  \"recent\": \"[{\\\"path\\\":\\\"/home/u/proj\\\",\\\"lastOpened\\\":1700000000000}]\",\n  \"categories\": \"[]\"\n}"
                .to_owned(),
        ),
        ("scripts.json", "{\n  \"scripts\": \"[]\"\n}".to_owned()),
        ("hotkeys.json", "{\n  \"hotkeys.overrides\": \"{\\\"app.open\\\":\\\"Ctrl+O\\\"}\"\n}".to_owned()),
    ]
}

#[test]
fn v1_2_files_round_trip_byte_equal_after_a_no_change_rewrite() {
    let dir = tempdir().unwrap();
    for (name, text) in v1_2_files() {
        let file = dir.path().join(name);
        fs::write(&file, &text).unwrap();
        // Read, then rewrite through a set that stores the value already there (a no-change write).
        let store = JsonFileStore::open(&file);
        let first_key = text.split('"').nth(1).unwrap().to_owned();
        let current = store.get(&first_key).unwrap();
        store.set(&first_key, &current).unwrap();
        assert_eq!(
            fs::read_to_string(&file).unwrap(),
            text,
            "{name} changed on a no-op rewrite"
        );
    }
}

#[test]
fn v1_2_unknown_keys_survive_a_change_to_another_key() {
    let dir = tempdir().unwrap();
    let file = dir.path().join("settings.json");
    fs::write(&file, &v1_2_files()[0].1).unwrap();
    let store = JsonFileStore::open(&file);
    store.set("settings.v1", "{}").unwrap();
    assert_eq!(
        JsonFileStore::open(&file).get("future.key").as_deref(),
        Some("kept")
    );
}

// ---- Crash during write ----

#[test]
fn crash_before_the_rename_leaves_the_old_file_and_no_temp() {
    let dir = tempdir().unwrap();
    let file = dir.path().join("s.json");
    fs::write(&file, "OLD").unwrap();
    // The seam fails after the temp file is complete: the worst moment.
    let result = write_atomic_with(&file, b"NEW", &|| Err(io::Error::other("power cut")));
    assert!(result.is_err());
    assert_eq!(fs::read_to_string(&file).unwrap(), "OLD");
    let names = StdFileSystem.read_dir(dir.path()).unwrap();
    assert_eq!(names, vec!["s.json".to_owned()], "temp file left behind");
}

#[test]
fn a_stale_temp_from_a_real_crash_does_not_disturb_load_or_the_next_write() {
    let dir = tempdir().unwrap();
    let file = dir.path().join("s.json");
    fs::write(&file, "{\n  \"a\": \"1\"\n}").unwrap();
    // A process that died after creating its temp leaves a half-written file with this name.
    let stale = dir.path().join(format!(".s.json.{}.tmp", std::process::id()));
    fs::write(&stale, "{\"a\": \"HALF").unwrap();
    let store = JsonFileStore::open(&file);
    assert_eq!(store.get("a").as_deref(), Some("1"));
    store.set("b", "2").unwrap();
    assert_eq!(JsonFileStore::open(&file).get("b").as_deref(), Some("2"));
    assert!(!stale.exists(), "next write reuses and consumes the temp name");
}

#[test]
fn atomic_write_replaces_content_completely() {
    let dir = tempdir().unwrap();
    let file = dir.path().join("f.bin");
    write_atomic(&file, &vec![7u8; 100_000]).unwrap();
    write_atomic(&file, b"short").unwrap();
    assert_eq!(fs::read(&file).unwrap(), b"short");
}

// ---- FileSystem ----

#[test]
fn fs_write_then_read_round_trips_bytes() {
    let dir = tempdir().unwrap();
    let file = dir.path().join("f");
    let bytes: Vec<u8> = (0..=255).collect();
    StdFileSystem.write_file(&file, &bytes).unwrap();
    assert_eq!(StdFileSystem.read_file(&file).unwrap(), bytes);
}

#[test]
fn fs_write_does_not_create_missing_parent_folders() {
    let dir = tempdir().unwrap();
    assert!(StdFileSystem
        .write_file(&dir.path().join("no").join("f"), b"x")
        .is_err());
}

#[test]
fn fs_read_of_a_missing_file_is_not_found() {
    let dir = tempdir().unwrap();
    let error = StdFileSystem.read_file(&dir.path().join("none")).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::NotFound);
}

#[test]
fn fs_stat_reports_kind_size_and_a_recent_mtime() {
    let dir = tempdir().unwrap();
    let file = dir.path().join("f");
    fs::write(&file, b"12345").unwrap();
    let stat = StdFileSystem.stat(&file).unwrap();
    assert!(stat.is_file && !stat.is_directory);
    assert_eq!(stat.size, 5);
    let now = SystemClock.now_ms() as f64;
    assert!(
        (now - stat.mtime_ms).abs() < 60_000.0,
        "mtime {} vs now {now}",
        stat.mtime_ms
    );
    let folder = StdFileSystem.stat(dir.path()).unwrap();
    assert!(folder.is_directory && !folder.is_file);
    assert_eq!(StdFileSystem.stat(&dir.path().join("missing")), None);
}

#[test]
fn fs_read_dir_lists_names_sorted() {
    let dir = tempdir().unwrap();
    for name in ["b", "a", "C"] {
        fs::write(dir.path().join(name), "").unwrap();
    }
    fs::create_dir(dir.path().join("sub")).unwrap();
    assert_eq!(
        StdFileSystem.read_dir(dir.path()).unwrap(),
        ["C", "a", "b", "sub"]
    );
    assert!(StdFileSystem.read_dir(&dir.path().join("none")).is_err());
}

#[test]
fn fs_create_dir_all_is_idempotent_and_recursive() {
    let dir = tempdir().unwrap();
    let deep = dir.path().join("a").join("b").join("c");
    StdFileSystem.create_dir_all(&deep).unwrap();
    StdFileSystem.create_dir_all(&deep).unwrap();
    assert!(deep.is_dir());
}

#[test]
fn fs_remove_semantics_match_node_rm_with_force() {
    let dir = tempdir().unwrap();
    // Missing path: fine.
    StdFileSystem.remove(&dir.path().join("ghost"), false).unwrap();
    // File: removed.
    let file = dir.path().join("f");
    fs::write(&file, "x").unwrap();
    StdFileSystem.remove(&file, false).unwrap();
    assert!(!file.exists());
    // Folder without recursive: refused and untouched.
    let folder = dir.path().join("d");
    fs::create_dir_all(folder.join("in")).unwrap();
    assert!(StdFileSystem.remove(&folder, false).is_err());
    assert!(folder.exists());
    // Folder with recursive: gone.
    StdFileSystem.remove(&folder, true).unwrap();
    assert!(!folder.exists());
}

#[cfg(unix)]
#[test]
fn fs_remove_of_a_symlink_never_touches_the_target() {
    let dir = tempdir().unwrap();
    let target = dir.path().join("target");
    fs::create_dir(&target).unwrap();
    fs::write(target.join("keep"), "x").unwrap();
    let link = dir.path().join("link");
    std::os::unix::fs::symlink(&target, &link).unwrap();
    StdFileSystem.remove(&link, true).unwrap();
    assert!(
        !link.exists() && target.join("keep").exists(),
        "link removal must not follow the link"
    );
    // A link to a folder is removed without `recursive` too (it is a link, not a folder).
    std::os::unix::fs::symlink(&target, &link).unwrap();
    StdFileSystem.remove(&link, false).unwrap();
    assert!(!link.exists() && target.join("keep").exists());
}

// ---- Paths ----

#[test]
fn paths_use_the_app_folder_and_the_v1_2_file_names() {
    let paths = Paths::under(Path::new("/cfg"));
    assert_eq!(paths.data_dir(), Path::new("/cfg/GitExt"));
    assert_eq!(paths.settings_file(), Path::new("/cfg/GitExt/settings.json"));
    assert_eq!(
        paths.repositories_file(),
        Path::new("/cfg/GitExt/repositories.json")
    );
    assert_eq!(paths.scripts_file(), Path::new("/cfg/GitExt/scripts.json"));
    assert_eq!(paths.ui_file(), Path::new("/cfg/GitExt/ui.json"));
    assert_eq!(paths.hotkeys_file(), Path::new("/cfg/GitExt/hotkeys.json"));
    assert_eq!(
        paths.window_state_file(),
        Path::new("/cfg/GitExt/window-state.json")
    );
}

#[cfg(target_os = "linux")]
#[test]
fn paths_system_is_dot_config_gitext_on_linux() {
    // `dirs` honours XDG_CONFIG_HOME, otherwise `$HOME/.config`; the result always ends in `GitExt`.
    let paths = Paths::system().unwrap();
    assert!(paths.data_dir().ends_with("GitExt"));
    assert!(
        paths.data_dir().parent().unwrap().ends_with(".config")
            || std::env::var_os("XDG_CONFIG_HOME").is_some()
    );
}

// ---- Clock and log ----

#[test]
fn system_clock_is_after_2024_and_does_not_go_backwards() {
    let a = SystemClock.now_ms();
    let b = SystemClock.now_ms();
    assert!(a > 1_704_067_200_000, "clock {a}");
    assert!(b >= a - 1);
}

#[test]
fn log_sink_appends_one_json_line_per_entry_and_omits_absent_context() {
    let dir = tempdir().unwrap();
    let file = dir.path().join("logs").join("gitext.log");
    let sink = FileLogSink::new(&file).unwrap();
    sink.write(&LogEntry {
        level: LogLevel::Info,
        message: "hello".into(),
        context: None,
        timestamp: 5,
    });
    sink.write(&LogEntry {
        level: LogLevel::Warn,
        message: "line\nbreak".into(),
        context: Some(serde_json::json!({"code": 3})),
        timestamp: 6,
    });
    let text = fs::read_to_string(&file).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 2, "newline inside a message must be escaped: {text}");
    assert_eq!(lines[0], r#"{"level":"info","message":"hello","timestamp":5}"#);
    assert_eq!(
        lines[1],
        r#"{"level":"warn","message":"line\nbreak","context":{"code":3},"timestamp":6}"#
    );
}

#[test]
fn log_sink_appends_across_instances_and_threads_without_mixing_lines() {
    let dir = tempdir().unwrap();
    let file = dir.path().join("l.log");
    let sink = std::sync::Arc::new(FileLogSink::new(&file).unwrap());
    let mut handles = Vec::new();
    for t in 0..4 {
        let sink = std::sync::Arc::clone(&sink);
        handles.push(std::thread::spawn(move || {
            for i in 0..50 {
                sink.write(&LogEntry {
                    level: LogLevel::Debug,
                    message: format!("t{t}-{i}"),
                    context: None,
                    timestamp: i,
                });
            }
        }));
    }
    for handle in handles {
        handle.join().unwrap();
    }
    // A second sink on the same file appends rather than truncating.
    FileLogSink::new(&file).unwrap().write(&LogEntry {
        level: LogLevel::Error,
        message: "last".into(),
        context: None,
        timestamp: 0,
    });
    let text = fs::read_to_string(&file).unwrap();
    assert_eq!(text.lines().count(), 201);
    for line in text.lines() {
        serde_json::from_str::<serde_json::Value>(line).unwrap();
    }
}
