//! `KeyValueStore` backed by one JSON file (`settings.json`, `repositories.json`, `scripts.json`, `hotkeys.json`).
//!
//! Ported: `$SRC` `packages/node/src/node-key-value-store.ts`. The file is loaded once, every `set`/`delete` rewrites it
//! (2-space JSON, like `JSON.stringify(data, undefined, 2)`). Differences: the write is atomic (temp + rename), keys keep
//! the order they have in the file, and entries whose value is not a string are kept verbatim (so a file written by a
//! newer version round-trips) but `get` reports them as absent, as a string-typed store must.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::de::{MapAccess, Visitor};
use serde::ser::SerializeMap;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;

use crate::file_system::write_atomic;

/// Synchronous string-to-string settings storage (`$SRC` `KeyValueStore`).
pub trait KeyValueStore: Send + Sync {
    /// The value, or `None` when the key is not stored (or holds a non-string).
    fn get(&self, key: &str) -> Option<String>;
    /// Stores the value and persists.
    fn set(&self, key: &str, value: &str) -> io::Result<()>;
    /// Removes the key (no error when absent) and persists.
    fn delete(&self, key: &str) -> io::Result<()>;
}

/// An ordered JSON object: serde_json's `Map` sorts keys unless a workspace-wide feature is turned on, and the
/// on-disk key order must survive a read-write cycle.
#[derive(Debug, Default, Clone, PartialEq)]
struct Entries(Vec<(String, Value)>);

impl Entries {
    fn position(&self, key: &str) -> Option<usize> {
        self.0.iter().position(|(k, _)| k == key)
    }
}

impl<'de> Deserialize<'de> for Entries {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct EntriesVisitor;
        impl<'de> Visitor<'de> for EntriesVisitor {
            type Value = Entries;
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("a JSON object")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Entries, A::Error> {
                let mut entries = Entries::default();
                while let Some((key, value)) = map.next_entry::<String, Value>()? {
                    // 1. A repeated key: the last value wins but keeps the first position (what a JS object does).
                    match entries.position(&key) {
                        Some(index) => entries.0[index].1 = value,
                        None => entries.0.push((key, value)),
                    }
                }
                Ok(entries)
            }
        }
        deserializer.deserialize_map(EntriesVisitor)
    }
}

impl Serialize for Entries {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(Some(self.0.len()))?;
        for (key, value) in &self.0 {
            map.serialize_entry(key, value)?;
        }
        map.end()
    }
}

/// Reads the store file; anything unusable (missing, unreadable, not JSON, not an object) is an empty store, because a
/// damaged settings file must never stop the app from starting.
fn load(path: &Path) -> Entries {
    // 1. Missing or unreadable file: empty.
    let Ok(bytes) = fs::read(path) else {
        return Entries::default();
    };
    // 2. A UTF-8 BOM is tolerated (Notepad adds one); Node's `JSON.parse` would reject it, which is the stricter
    //    behaviour, but a hand-edited file should still load.
    let body = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF][..]).unwrap_or(&bytes);
    // 3. Not an object (array, string, number, null) or invalid JSON: empty.
    serde_json::from_slice::<Entries>(body).unwrap_or_default()
}

/// The JSON-file store.
#[derive(Debug)]
pub struct JsonFileStore {
    path: PathBuf,
    data: Mutex<Entries>,
}

impl JsonFileStore {
    /// Opens the store, loading the file once.
    pub fn open(path: impl Into<PathBuf>) -> Self {
        let path = path.into();
        let data = Mutex::new(load(&path));
        Self { path, data }
    }

    /// Rewrites the file from `entries`.
    fn persist(&self, entries: &Entries) -> io::Result<()> {
        // 1. The folder may not exist on first run.
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)?;
        }
        // 2. 2-space indentation, like the Electron app, so the file diffs cleanly between versions.
        let text = serde_json::to_string_pretty(entries).map_err(io::Error::other)?;
        write_atomic(&self.path, text.as_bytes())
    }

    /// Locks the data; a poisoned lock only means another thread panicked mid-update, the data itself is still valid.
    fn lock(&self) -> std::sync::MutexGuard<'_, Entries> {
        self.data
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

impl KeyValueStore for JsonFileStore {
    fn get(&self, key: &str) -> Option<String> {
        let data = self.lock();
        let index = data.position(key)?;
        data.0[index].1.as_str().map(str::to_owned)
    }

    fn set(&self, key: &str, value: &str) -> io::Result<()> {
        let mut data = self.lock();
        // 1. Build the next state first; memory changes only when the write succeeded, so a failed write does not
        //    leave `get` answering with a value that is not on disk.
        let mut next = data.clone();
        match next.position(key) {
            Some(index) => next.0[index].1 = Value::String(value.to_owned()),
            None => next.0.push((key.to_owned(), Value::String(value.to_owned()))),
        }
        self.persist(&next)?;
        *data = next;
        Ok(())
    }

    fn delete(&self, key: &str) -> io::Result<()> {
        let mut data = self.lock();
        // 1. Deleting an absent key is a no-op and does not touch the file.
        let Some(index) = data.position(key) else {
            return Ok(());
        };
        let mut next = data.clone();
        next.0.remove(index);
        self.persist(&next)?;
        *data = next;
        Ok(())
    }
}
