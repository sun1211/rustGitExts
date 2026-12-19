//! Builds the kernel with the real platform pieces (ARCHITECTURE §9.1).

use std::path::PathBuf;
use std::sync::Arc;

use gx_feature_catalog::{install_all, CatalogDeps, PlatformName, UpdateConfig};
use gx_feature_command_log::{LoggingGitRunner, SharedCommandLog};
use gx_feature_remote::credential_notifier;
use gx_feature_status::RepoWatchHost;
use gx_kernel::{InboxHandle, Kernel, KernelConfig, Services};
use gx_platform::{
    discover_system_git, native_repo_watch_starter, AskpassSetup, Clock, CredentialBroker, FileSystem,
    HttpClient, JsonFileStore, KeyValueStore, KeyringSecureStore, Launcher, MemorySecureStore, OsIntegration,
    Paths, SecureStore, StdFileSystem, StdGitRunner, StdLauncher, SystemClock, UnsupportedPlatform,
    UreqHttpClient,
};

/// What can go wrong while composing.
#[derive(Debug)]
pub enum ComposeError {
    /// No git on this machine; the app cannot work without it.
    GitMissing,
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
    /// Update feed.
    pub updates: Option<UpdateConfig>,
}

impl ComposeOptions {
    /// Reads the options from the process environment.
    pub fn from_env(env: &dyn Fn(&str) -> Option<String>) -> Self {
        Self {
            config_dir: env("GITEXT_CONFIG_DIR").map(PathBuf::from),
            memory_secure_store: env("GITEXT_SECURE_STORE").as_deref() == Some("memory"),
            updates: None,
        }
    }
}

/// The running pieces.
pub struct Composed {
    pub kernel: Kernel,
    pub paths: Paths,
    pub inbox: InboxHandle,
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

/// Builds the kernel and installs every feature.
pub fn compose(options: &ComposeOptions) -> Result<Composed, ComposeError> {
    // 1. Where data lives.
    let paths = match &options.config_dir {
        Some(dir) => Paths::under(dir),
        None => Paths::system().ok_or(ComposeError::NoConfigDir)?,
    };
    // 2. Git: discovered once; every git call of the app goes through this runner (and the command log).
    let git = discover_system_git().ok_or(ComposeError::GitMissing)?;
    let clock: Arc<dyn Clock> = Arc::new(SystemClock);
    let log = SharedCommandLog::new(Arc::clone(&clock));
    let runner = LoggingGitRunner::new(
        Arc::new(StdGitRunner::new(
            git.path.clone(),
            git.version.clone(),
            git.path_prepend.clone(),
        )),
        log.clone(),
    );
    // 3. Services that features look up by type.
    let secure: Arc<dyn SecureStore> = if options.memory_secure_store {
        Arc::new(MemorySecureStore::default())
    } else {
        Arc::new(KeyringSecureStore::new("GitExt"))
    };
    let broker = Arc::new(CredentialBroker::new(secure));
    let executable = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("gitext"));
    let host = RepoWatchHost::new(native_repo_watch_starter());
    let mut services = Services::new();
    services.insert::<Arc<dyn FileSystem>>(Arc::new(StdFileSystem));
    services.insert::<Arc<dyn HttpClient>>(Arc::new(UreqHttpClient));
    services.insert::<Arc<dyn Launcher>>(Arc::new(StdLauncher));
    services.insert::<Arc<dyn OsIntegration>>(Arc::new(UnsupportedPlatform));
    services.insert(AskpassSetup {
        executable,
        broker: Arc::clone(&broker),
    });
    services.insert(host.clone());
    services.insert(log);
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
        style_override: None,
        updates: options.updates.clone(),
    };
    install_all(&mut kernel, &deps).map_err(|e| ComposeError::Install(format!("{e:?}")))?;
    // 5. Platform threads reach the dispatcher through the inbox.
    let inbox = kernel.inbox();
    host.bind(inbox.clone());
    broker.set_notifier(credential_notifier(inbox.clone()));
    Ok(Composed { kernel, paths, inbox })
}
