//! P3-02 appearance tests. `$SRC` has no unit file for these rules (they sit inside `main/index.ts` and
//! `domain/platform.ts`), so every case is written from the spec: the environment override wins over the setting, the
//! skin is native only on macOS with the native style, the theme follows `Settings.Saved`.
// Why: integration tests may unwrap; a failure should abort the test with the error shown.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::Arc;

use gx_feature_appearance::{
    parse_interface_style_override, AppearanceFeature, AppearanceState, PlatformName, Skin,
};
use gx_kernel::{Command, CommandError, CommandMeta, Ctx, Feature, FeatureKind, InstallError, Installer};
use gx_platform::{JsonFileStore, KeyValueStore};
use gx_settings_model::{
    default_app_settings, encode_app_settings, InterfaceStyle, ThemeAppearance, ThemeName,
};
use gx_test_support::TestKernel;
use serde_json::{json, Value};

/// Stands in for the settings feature: emits `Settings.Saved` with the given settings JSON.
struct Emit;
impl Command for Emit {
    const ID: &'static str = "test.emitSaved";
    type Params = Value;
    type Output = ();
    fn metadata() -> CommandMeta {
        CommandMeta::basic("test.emitSaved")
    }
    fn run(ctx: &mut Ctx<'_>, payload: Value) -> Result<(), CommandError> {
        ctx.emit("Settings.Saved", None, payload);
        Ok(())
    }
}
struct Emitter;
impl Feature for Emitter {
    fn id(&self) -> &'static str {
        "emitter"
    }
    fn kind(&self) -> FeatureKind {
        FeatureKind::Core
    }
    fn install(&self, ins: &mut Installer<'_>) -> Result<(), InstallError> {
        ins.command::<Emit>()
    }
}

fn store_with(settings: &Value) -> (tempfile::TempDir, Arc<JsonFileStore>) {
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(JsonFileStore::open(dir.path().join("settings.json")));
    store.set("gitext.settings", &settings.to_string()).unwrap();
    (dir, store)
}

fn defaults_json() -> Value {
    serde_json::from_str(&encode_app_settings(&default_app_settings())).unwrap()
}

fn with_style(style: &str) -> Value {
    let mut blob = defaults_json();
    blob["values"] = json!({ "appearance.interfaceStyle": style });
    blob
}

fn kernel(
    store: Arc<dyn KeyValueStore>,
    platform: PlatformName,
    forced: Option<InterfaceStyle>,
) -> TestKernel {
    TestKernel::builder()
        .feature(AppearanceFeature::new(store, platform, forced))
        .feature(Emitter)
        .build()
        .unwrap()
}

fn state(k: &TestKernel) -> AppearanceState {
    k.kernel.view().slice::<AppearanceState>().unwrap().clone()
}

#[test]
fn defaults_when_nothing_is_stored_native_style_and_the_system_theme() {
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(JsonFileStore::open(dir.path().join("settings.json")));
    let k = kernel(store, PlatformName::Mac, None);
    assert_eq!(state(&k).theme(), ThemeName::System);
    assert_eq!(state(&k).interface_style(), InterfaceStyle::Native);
    assert_eq!(state(&k).skin(), Skin::Mac);
}

#[test]
fn the_skin_is_native_only_on_macos_with_the_native_style() {
    let (_d, native) = store_with(&with_style("native"));
    let (_d2, classic) = store_with(&with_style("classic"));
    for (platform, store, expected) in [
        (PlatformName::Mac, native.clone(), Skin::Mac),
        (PlatformName::Mac, classic.clone(), Skin::Classic),
        (PlatformName::Windows, native.clone(), Skin::Classic),
        (PlatformName::Linux, native.clone(), Skin::Classic),
        (PlatformName::Linux, classic, Skin::Classic),
    ] {
        let k = kernel(store, platform, None);
        assert_eq!(state(&k).skin(), expected, "{platform:?}");
    }
}

#[test]
fn the_environment_override_wins_over_the_setting_either_way() {
    let (_d, native) = store_with(&with_style("native"));
    let (_d2, classic) = store_with(&with_style("classic"));
    let k = kernel(native, PlatformName::Mac, Some(InterfaceStyle::Classic));
    assert_eq!(
        (state(&k).interface_style(), state(&k).skin()),
        (InterfaceStyle::Classic, Skin::Classic)
    );
    let k = kernel(classic, PlatformName::Mac, Some(InterfaceStyle::Native));
    assert_eq!(
        (state(&k).interface_style(), state(&k).skin()),
        (InterfaceStyle::Native, Skin::Mac)
    );
}

#[test]
fn the_override_text_is_exactly_native_or_classic() {
    assert_eq!(
        parse_interface_style_override(Some("native")),
        Some(InterfaceStyle::Native)
    );
    assert_eq!(
        parse_interface_style_override(Some("classic")),
        Some(InterfaceStyle::Classic)
    );
    for other in [Some("Classic"), Some(" classic"), Some(""), Some("mac"), None] {
        assert_eq!(parse_interface_style_override(other), None, "{other:?}");
    }
}

#[test]
fn a_saved_settings_event_changes_theme_and_style_and_keeps_the_override_and_the_os_mode() {
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(JsonFileStore::open(dir.path().join("settings.json")));
    let mut k = kernel(store, PlatformName::Mac, None);
    k.run("appearance.setSystemDark", json!(true)).unwrap();
    let mut blob = with_style("classic");
    blob["appearance"]["theme"] = json!("light+");
    k.run("test.emitSaved", blob).unwrap();
    assert_eq!(state(&k).theme(), ThemeName::LightPlus);
    assert_eq!(state(&k).theme_appearance(), ThemeAppearance::Light);
    assert_eq!(state(&k).skin(), Skin::Classic);
    assert!(!state(&k).is_dark(), "a light theme ignores the OS mode");

    // With an override in force, a settings change does not lift it.
    let dir2 = tempfile::tempdir().unwrap();
    let store2 = Arc::new(JsonFileStore::open(dir2.path().join("settings.json")));
    let mut forced = kernel(store2, PlatformName::Mac, Some(InterfaceStyle::Native));
    forced.run("test.emitSaved", with_style("classic")).unwrap();
    assert_eq!(state(&forced).skin(), Skin::Mac);
}

#[test]
fn dark_follows_the_theme_and_for_system_the_os() {
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(JsonFileStore::open(dir.path().join("settings.json")));
    let mut k = kernel(store, PlatformName::Linux, None);
    assert!(!state(&k).is_dark());
    k.run("appearance.setSystemDark", json!(true)).unwrap();
    assert!(state(&k).is_dark(), "system theme follows the OS");
    for (theme, dark) in [
        ("dark", true),
        ("dark+", true),
        ("light", false),
        ("light+", false),
    ] {
        let mut blob = defaults_json();
        blob["appearance"]["theme"] = json!(theme);
        k.run("test.emitSaved", blob).unwrap();
        assert_eq!(state(&k).is_dark(), dark, "{theme}");
    }
}

#[test]
fn a_stored_dark_theme_is_read_at_start() {
    let mut blob = defaults_json();
    blob["appearance"]["theme"] = json!("dark+");
    let (_d, store) = store_with(&blob);
    let k = kernel(store, PlatformName::Windows, None);
    assert_eq!(state(&k).theme(), ThemeName::DarkPlus);
    assert!(state(&k).is_dark());
}

#[test]
fn an_unreadable_settings_blob_gives_defaults() {
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(JsonFileStore::open(dir.path().join("settings.json")));
    store.set("gitext.settings", "{ not json").unwrap();
    let k = kernel(store, PlatformName::Mac, None);
    assert_eq!(state(&k).theme(), ThemeName::System);
}

#[test]
fn only_the_event_handler_may_send_settings_changed() {
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(JsonFileStore::open(dir.path().join("settings.json")));
    let mut k = kernel(store, PlatformName::Mac, None);
    assert_eq!(
        k.run("appearance.settingsChanged", defaults_json()),
        Err(CommandError::Forbidden)
    );
}
