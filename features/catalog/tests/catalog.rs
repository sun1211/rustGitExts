//! The catalog installs every feature into one kernel without id clashes.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
// Why: tests assert by panicking.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use gx_feature_catalog::PlatformName;
use gx_feature_catalog::{install_all, CatalogDeps};
use gx_kernel::{Kernel, KernelConfig, Services};
use gx_platform::KeyValueStore;
use gx_test_support::FakeClock;

#[derive(Default)]
struct MemStore(Mutex<BTreeMap<String, String>>);
impl KeyValueStore for MemStore {
    fn get(&self, key: &str) -> Option<String> {
        self.0.lock().unwrap().get(key).cloned()
    }
    fn set(&self, key: &str, value: &str) -> std::io::Result<()> {
        self.0.lock().unwrap().insert(key.into(), value.into());
        Ok(())
    }
    fn delete(&self, key: &str) -> std::io::Result<()> {
        self.0.lock().unwrap().remove(key);
        Ok(())
    }
}

fn deps() -> CatalogDeps {
    let store = || -> Arc<dyn KeyValueStore> { Arc::new(MemStore::default()) };
    CatalogDeps {
        settings: store(),
        hotkeys: store(),
        recent: store(),
        scripts: store(),
        ui: store(),
        platform: PlatformName::Linux,
        is_wsl: false,
        style_override: None,
        updates: None,
    }
}

#[test]
fn every_feature_installs_and_the_core_commands_exist() {
    let git: Arc<dyn gx_contracts::GitRunner> = Arc::new(gx_test_support::ProcessGitRunner);
    let mut kernel = Kernel::new(KernelConfig {
        clock: Arc::new(FakeClock::new(0)),
        git,
        services: Services::new(),
        io_threads: 1,
        cpu_threads: 1,
    });
    install_all(&mut kernel, &deps()).unwrap();
    let ids: Vec<String> = kernel.commands().into_iter().map(|(id, _)| id).collect();
    for expected in [
        "workspace.open",
        "remote.fetch",
        "commit.create",
        "recent.recordOpened",
        "updates.check",
        "integration.cli",
        "settings.update",
        "uiPrefs.set",
    ] {
        assert!(
            ids.iter().any(|i| i == expected),
            "missing command {expected}; have {} commands",
            ids.len()
        );
    }
    assert!(ids.len() > 150, "only {} commands installed", ids.len());
}

#[test]
fn installing_twice_is_rejected() {
    let git: Arc<dyn gx_contracts::GitRunner> = Arc::new(gx_test_support::ProcessGitRunner);
    let mut kernel = Kernel::new(KernelConfig {
        clock: Arc::new(FakeClock::new(0)),
        git,
        services: Services::new(),
        io_threads: 1,
        cpu_threads: 1,
    });
    install_all(&mut kernel, &deps()).unwrap();
    assert!(install_all(&mut kernel, &deps()).is_err());
}
