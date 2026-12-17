//! P2-10 secure store: one contract suite, run against the in-memory fake AND the real OS credential store (under a test
//! service name, so real entries are never touched). When the OS store is not available here (a headless container
//! without a kernel keyring) the real-store run says so and is skipped: that is "not verified", not "passed".
// Why: integration tests may unwrap; a failure should abort the test with the error shown.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use gx_platform::{KeyringSecureStore, MemorySecureStore, SecureStore};

/// The behaviour every `SecureStore` must have. `tag` keeps keys of parallel runs apart.
fn contract(store: &dyn SecureStore, tag: &str) {
    let key = format!("Username for 'https://example.com': {tag}");
    // Nothing saved yet.
    assert_eq!(store.get(&key), None);
    // Round trip, including text that is not ASCII.
    store.set(&key, "p@ss wörd 日本 😀").unwrap();
    assert_eq!(store.get(&key).as_deref(), Some("p@ss wörd 日本 😀"));
    // Replace.
    store.set(&key, "second").unwrap();
    assert_eq!(store.get(&key).as_deref(), Some("second"));
    // Keys are independent.
    let other = format!("{key}/other");
    assert_eq!(store.get(&other), None);
    store.set(&other, "x").unwrap();
    assert_eq!(store.get(&key).as_deref(), Some("second"));
    // Delete, and deleting again is fine.
    store.delete(&key).unwrap();
    assert_eq!(store.get(&key), None);
    store.delete(&key).unwrap();
    // The other key survived.
    assert_eq!(store.get(&other).as_deref(), Some("x"));
    store.delete(&other).unwrap();
}

#[test]
fn secure_memory_store_follows_the_contract() {
    contract(&MemorySecureStore::default(), "memory");
}

#[test]
fn secure_memory_store_is_shared_between_threads() {
    let store = std::sync::Arc::new(MemorySecureStore::default());
    let handles: Vec<_> = (0..8)
        .map(|n| {
            let store = std::sync::Arc::clone(&store);
            std::thread::spawn(move || store.set(&format!("k{n}"), &format!("v{n}")).unwrap())
        })
        .collect();
    for handle in handles {
        handle.join().unwrap();
    }
    for n in 0..8 {
        assert_eq!(store.get(&format!("k{n}")), Some(format!("v{n}")));
    }
}

#[test]
fn secure_os_store_follows_the_contract_when_it_is_available() {
    let service = format!("dev.gitext.desktop.test-{}", std::process::id());
    let store = KeyringSecureStore::new(service);
    // Probe: can this machine store anything at all?
    if store.set("probe", "1").is_err() {
        eprintln!("NOT VERIFIED: no OS credential store in this environment; contract not run against it");
        return;
    }
    store.delete("probe").unwrap();
    contract(&store, "os");
}

#[test]
fn secure_os_store_failures_read_as_nothing_saved() {
    // A service/key the store never saw: `get` is `None`, never an error or a panic.
    let store = KeyringSecureStore::new(format!("dev.gitext.desktop.test-missing-{}", std::process::id()));
    assert_eq!(store.get("never-saved"), None);
    // Deleting what is not there is fine.
    assert!(store.delete("never-saved").is_ok() || store.set("probe", "1").is_err());
}
