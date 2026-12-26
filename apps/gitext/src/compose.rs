//! Builds the kernel with the real platform pieces (ARCHITECTURE §9.1).

use std::path::PathBuf;
use std::sync::Arc;

use gx_contracts::Origin;
use gx_feature_catalog::{install_all, CatalogDeps, PlatformName, UpdateConfig};
use gx_feature_command_log::{LoggingGitRunner, SharedCommandLog};
use gx_feature_remote::credential_notifier;
use gx_feature_status::RepoWatchHost;
use gx_kernel::{CommandRequest, InboxHandle, Kernel, KernelConfig, Services};
#[cfg(any(feature = "e2e", target_os = "linux"))]
use gx_platform::LinuxOsIntegration;
#[cfg(any(feature = "e2e", target_os = "macos"))]
use gx_platform::MacOsIntegration;
// Shipped macOS, Windows and Linux builds have a real integration and need no stand-in.
#[cfg(any(
    feature = "e2e",
    not(any(target_os = "macos", target_os = "windows", target_os = "linux"))
))]
use gx_platform::UnsupportedPlatform;
use gx_platform::{
    discover_system_git, AskpassSetup, Clock, CredentialBroker, FileSystem, HttpClient, JsonFileStore,
    KeyValueStore, KeyringSecureStore, LateGitRunner, Launcher, MemorySecureStore, OsIntegration, Paths,
    SecureStore, StdFileSystem, StdGitRunner, StdLauncher, SystemClock, UreqHttpClient,
};

/// What can go wrong while composing.
#[derive(Debug)]
pub enum ComposeError {
    /// No config folder could be resolved.
    NoConfigDir,
    /// A feature failed to install (a programming error).
    Install(String),
}

/// Choices made by the process environment.
#[derive(Debug, Default, Clone)]
pub struct ComposeOptions {
    /// `GITEXT_CONFIG_DIR`: an isolated config folder (tests, E2E).
    pub config_dir: Option<PathBuf>,
    /// Keep passwords in memory only (`GITEXT_SECURE_STORE=memory`), for headless runs.
    pub memory_secure_store: bool,
    /// `GITEXT_INTERFACE_STYLE`: beats the setting.
    pub style_override: Option<gx_feature_appearance::InterfaceStyle>,
    /// `GITEXT_IDLE_RELEASE_MS`: how long the app sits idle before the current tab gives memory back; 0 turns it off.
    pub idle_release_ms: Option<i64>,
    /// Update feed.
    pub updates: Option<UpdateConfig>,
}

impl ComposeOptions {
    /// Reads the options from the process environment.
    /// Where the data folder is: under `config_dir` when set, else the system's; `None` when the system has none.
    pub fn paths(&self) -> Option<Paths> {
        match &self.config_dir {
            Some(dir) => Some(Paths::under(dir)),
            None => Paths::system(),
        }
    }

    pub fn from_env(env: &dyn Fn(&str) -> Option<String>) -> Self {
        Self {
            config_dir: env("GITEXT_CONFIG_DIR").map(PathBuf::from),
            memory_secure_store: env("GITEXT_SECURE_STORE").as_deref() == Some("memory"),
            style_override: gx_feature_appearance::parse_interface_style_override(
                env("GITEXT_INTERFACE_STYLE").as_deref(),
            ),
            // Empty or not a number means the default, as in the original.
            idle_release_ms: env("GITEXT_IDLE_RELEASE_MS").and_then(|v| v.trim().parse().ok()),
            updates: None,
        }
    }
}

/// The running pieces.
pub struct Composed {
    pub kernel: Kernel,
    /// The git of this machine, which may still be looked for.
    pub git: LateGitRunner,
    /// Every git call the app made, for the Command log window.
    pub command_log: SharedCommandLog,
    pub paths: Paths,
    pub inbox: InboxHandle,
    /// The numbers of `app.metrics`.
    #[cfg(feature = "e2e")]
    pub counters: crate::counters::Counters,
}

/// The OS service: the file manager, terminal and browser of the running OS. An e2e build never opens the real ones:
/// `GITEXT_E2E_REVEAL_LOG` records what the file manager is asked to show, `GITEXT_E2E_OPEN_PROGRAM` replaces the system's programs
/// with a test's own script, and with neither set everything is unsupported.
fn os_integration() -> Arc<dyn OsIntegration> {
    #[cfg(feature = "e2e")]
    {
        if let Some(log) = std::env::var_os("GITEXT_E2E_REVEAL_LOG") {
            return Arc::new(RevealRecorder {
                log: PathBuf::from(log),
            });
        }
        match std::env::var_os("GITEXT_E2E_OPEN_PROGRAM") {
            Some(program) if cfg!(target_os = "macos") => Arc::new(MacOsIntegration::with_opener(program)),
            Some(program) if cfg!(target_os = "linux") => {
                Arc::new(LinuxOsIntegration::with_programs(&program, &program, &program))
            }
            _ => Arc::new(UnsupportedPlatform),
        }
    }
    #[cfg(all(not(feature = "e2e"), target_os = "macos"))]
    return Arc::new(MacOsIntegration::default());
    #[cfg(all(not(feature = "e2e"), target_os = "windows"))]
    return Arc::new(gx_platform::WindowsOsIntegration);
    #[cfg(all(not(feature = "e2e"), target_os = "linux"))]
    return Arc::new(LinuxOsIntegration::default());
    #[cfg(all(
        not(feature = "e2e"),
        not(any(target_os = "macos", target_os = "windows", target_os = "linux"))
    ))]
    return Arc::new(UnsupportedPlatform);
}

/// E2E builds only: the OS service of [`os_integration`] that writes one line per reveal request into `log`; every other call is
/// unsupported, as in the shipped build.
#[cfg(feature = "e2e")]
struct RevealRecorder {
    log: PathBuf,
}

#[cfg(feature = "e2e")]
impl OsIntegration for RevealRecorder {
    fn add_recent_document(&self, path: &std::path::Path) -> Result<(), gx_platform::Unsupported> {
        UnsupportedPlatform.add_recent_document(path)
    }
    fn clear_recent_documents(&self) -> Result<(), gx_platform::Unsupported> {
        UnsupportedPlatform.clear_recent_documents()
    }
    fn set_dock_badge(&self, text: &str) -> Result<(), gx_platform::Unsupported> {
        UnsupportedPlatform.set_dock_badge(text)
    }
    fn bounce_dock(&self) -> Result<(), gx_platform::Unsupported> {
        UnsupportedPlatform.bounce_dock()
    }
    fn open_in_terminal(
        &self,
        app_name: &str,
        directory: &std::path::Path,
    ) -> Result<bool, gx_platform::Unsupported> {
        UnsupportedPlatform.open_in_terminal(app_name, directory)
    }
    fn reveal_in_file_manager(&self, path: &std::path::Path) -> Result<(), gx_platform::Unsupported> {
        use std::io::Write;
        // 1. The request is one line appended to the log; a log that cannot be written reports the call as unsupported.
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.log)
            .map_err(|_| gx_platform::Unsupported)?;
        writeln!(file, "{}", path.display()).map_err(|_| gx_platform::Unsupported)
    }
    fn open_external(&self, url: &str) -> Result<(), gx_platform::Unsupported> {
        UnsupportedPlatform.open_external(url)
    }
}

/// The OS this build runs on.
pub fn current_platform_name() -> PlatformName {
    if cfg!(target_os = "macos") {
        PlatformName::Mac
    } else if cfg!(target_os = "windows") {
        PlatformName::Windows
    } else {
        PlatformName::Linux
    }
}

/// The same OS in the git-model's vocabulary (the menu model uses it).
pub fn current_git_platform() -> gx_git_model::PlatformName {
    if cfg!(target_os = "macos") {
        gx_git_model::PlatformName::Mac
    } else if cfg!(target_os = "windows") {
        gx_git_model::PlatformName::Windows
    } else {
        gx_git_model::PlatformName::Linux
    }
}

/// What the original tells before it quits on a machine without git (`create-services.ts`).
pub const GIT_MISSING: &str =
    "git was not found on this system. Install git >= 2.43 (see docs/architect.md \u{a7}2.2) and restart GitExt.";

/// Looks for git. In e2e builds a test can make the search slow (`GITEXT_E2E_GIT_PROBE_MS`) or fruitless (`GITEXT_E2E_NO_GIT=1`).
fn find_git() -> Option<StdGitRunner> {
    #[cfg(feature = "e2e")]
    {
        let delay = std::env::var("GITEXT_E2E_GIT_PROBE_MS").ok();
        if let Some(ms) = delay.and_then(|ms| ms.parse().ok()) {
            std::thread::sleep(std::time::Duration::from_millis(ms));
        }
        if std::env::var("GITEXT_E2E_NO_GIT").as_deref() == Ok("1") {
            return None;
        }
    }
    let git = discover_system_git()?;
    crate::perf::mark("git_found");
    Some(StdGitRunner::new(git.path, git.version, git.path_prepend))
}

/// Builds the kernel and installs every feature.
pub fn compose(options: &ComposeOptions) -> Result<Composed, ComposeError> {
    // 1. Where data lives.
    let paths = options.paths().ok_or(ComposeError::NoConfigDir)?;
    // 2. Git: discovered once, while the start goes on; every git call of the app goes through this runner (and the command log) and
    //    waits for it. Whoever shows the window tells the person when there is none.
    let git = LateGitRunner::start(find_git);
    let clock: Arc<dyn Clock> = Arc::new(SystemClock);
    let log = SharedCommandLog::new(Arc::clone(&clock));
    let real = git.clone();
    // E2E builds count the processes and the watches; the shipped build has neither the counters nor the way to read them.
    #[cfg(feature = "e2e")]
    let mut counters = crate::counters::Counters::default();
    #[cfg(feature = "e2e")]
    let real = crate::counters::CountingGitRunner {
        inner: real,
        counters: counters.clone(),
    };
    let runner = LoggingGitRunner::new(Arc::new(real), log.clone());
    // 3. Services that features look up by type.
    let secure: Arc<dyn SecureStore> = if options.memory_secure_store {
        Arc::new(MemorySecureStore::default())
    } else {
        Arc::new(KeyringSecureStore::new("GitExt"))
    };
    let broker = Arc::new(CredentialBroker::new(secure));
    let executable = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("gitext"));
    #[cfg(not(feature = "e2e"))]
    let host = RepoWatchHost::new(gx_platform::native_repo_watch_starter());
    #[cfg(feature = "e2e")]
    let host = {
        let on_fallback = counters.on_fallback();
        RepoWatchHost::new(Arc::new(move |dir, load, on_change| {
            gx_platform::RepoWatch::start_reporting(dir, load, on_change, Some(Arc::clone(&on_fallback)))
        }))
    };
    #[cfg(feature = "e2e")]
    {
        counters.watches = Some(host.clone());
    }
    let mut services = Services::new();
    services.insert::<Arc<dyn FileSystem>>(Arc::new(StdFileSystem));
    services.insert::<Arc<dyn HttpClient>>(Arc::new(UreqHttpClient));
    services.insert::<Arc<dyn Launcher>>(Arc::new(StdLauncher));
    services.insert::<Arc<dyn OsIntegration>>(os_integration());
    services.insert(AskpassSetup {
        executable,
        broker: Arc::clone(&broker),
    });
    services.insert(host.clone());
    services.insert(log.clone());
    // 4. The kernel and the features.
    let mut kernel = Kernel::new(KernelConfig {
        clock,
        git: Arc::new(runner),
        services,
        io_threads: 4,
        cpu_threads: 2,
    });
    let store = |path: PathBuf| -> Arc<dyn KeyValueStore> { Arc::new(JsonFileStore::open(path)) };
    let deps = CatalogDeps {
        settings: store(paths.settings_file()),
        hotkeys: store(paths.hotkeys_file()),
        recent: store(paths.repositories_file()),
        scripts: store(paths.scripts_file()),
        ui: store(paths.ui_file()),
        platform: current_platform_name(),
        is_wsl: gx_platform::is_wsl(),
        style_override: options.style_override,
        updates: options.updates.clone(),
    };
    install_all(&mut kernel, &deps).map_err(|e| ComposeError::Install(format!("{e:?}")))?;
    if let Some(ms) = options.idle_release_ms {
        // The command exists and takes any number; a refusal would only mean the default stays.
        let _ = kernel.dispatch(
            CommandRequest::new("workspace.idleDelay", Origin::Launch)
                .with_params(serde_json::json!({ "ms": ms })),
        );
    }
    // 5. Platform threads reach the dispatcher through the inbox.
    let inbox = kernel.inbox();
    host.bind(inbox.clone());
    broker.set_notifier(credential_notifier(inbox.clone()));
    Ok(Composed {
        kernel,
        git,
        command_log: log,
        paths,
        inbox,
        #[cfg(feature = "e2e")]
        counters,
    })
}
