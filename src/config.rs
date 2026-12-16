use std::{collections::BTreeMap, sync::Arc, time::Duration};

use laravel::{
    config::{Config, Env},
    container::Registrar,
    foundation::ServiceProvider,
};

use crate::Remote;

/// How rclone runs: the binary, the timeout and the options every transfer starts from.
///
/// The service provider sets the section from the environment. Change it in `with_config`:
///
/// ```
/// use innoge_rclone::{Rclone, SftpRemote, service_provider};
/// use laravel::Application;
///
/// Application::configure()
///     .with_providers(|providers| {
///         providers.add(service_provider());
///     })
///     .with_config(|config, _env| {
///         let rclone = config.section_mut::<Rclone>();
///         rclone.transfers = 32;
///         rclone.add_remote("backup", SftpRemote::new("backup.example.com", "deploy").password("secret"));
///     });
/// ```
#[derive(Debug, Clone)]
pub struct Rclone {
    /// The rclone binary, read from `RCLONE_BINARY_PATH`. Defaults to `rclone` on the `PATH`.
    pub binary: String,
    /// How long a transfer may run, read from `RCLONE_TIMEOUT` in seconds. Defaults to one hour;
    /// zero removes the timeout.
    pub timeout: Duration,
    /// Options passed to every transfer, before the tuning options.
    pub base_options: Vec<String>,
    /// The number of parallel file transfers (`--transfers`), from 1 to 100.
    pub transfers: u32,
    /// The number of parallel checkers (`--checkers`), from 1 to 100.
    pub checkers: u32,
    /// How often a failed transfer is retried (`--retries`), from 0 to 10.
    pub retries: u32,
    /// The seconds between two stats lines (`--stats`), from 1 to 3600.
    pub stat_interval: u32,
    /// Whether rclone prints live progress (`--progress`).
    pub progress: bool,
    /// Remotes that aren't filesystem disks, by name. A remote wins over a disk of the same name.
    pub remotes: BTreeMap<String, Arc<dyn Remote>>,
}

impl Default for Rclone {
    fn default() -> Self {
        Self {
            binary: "rclone".into(),
            timeout: Duration::from_secs(3600),
            // An empty `--config` keeps rclone from reading or writing a config file.
            base_options: ["--config=", "--delete-after", "--fast-list", "--checksum"]
                .map(Into::into)
                .into(),
            transfers: 16,
            checkers: 8,
            retries: 3,
            stat_interval: 1,
            progress: true,
            remotes: BTreeMap::new(),
        }
    }
}

impl Rclone {
    /// Read `RCLONE_BINARY_PATH` and `RCLONE_TIMEOUT` through the framework environment.
    #[must_use]
    pub fn from_env(env: &Env) -> Self {
        let defaults = Self::default();
        Self {
            binary: env
                .get::<String>("RCLONE_BINARY_PATH")
                .filter(|binary| !binary.is_empty())
                .unwrap_or(defaults.binary),
            timeout: env
                .get("RCLONE_TIMEOUT")
                .map_or(defaults.timeout, Duration::from_secs),
            ..defaults
        }
    }

    /// Add a named remote, such as an [`SftpRemote`](crate::SftpRemote), replacing any remote
    /// with the same name.
    pub fn add_remote(
        &mut self,
        name: impl Into<String>,
        remote: impl Remote + 'static,
    ) -> &mut Self {
        self.remotes.insert(name.into(), Arc::new(remote));
        self
    }
}

/// Sets the [`Rclone`] config section from the environment.
#[derive(Debug, Clone, Copy, Default)]
pub struct RcloneServiceProvider;

/// The package's service provider, for `providers.add(...)` in `src/app.rs`.
#[must_use]
pub const fn service_provider() -> RcloneServiceProvider {
    RcloneServiceProvider
}

impl ServiceProvider for RcloneServiceProvider {
    /// Application config runs afterwards and can change the section.
    fn config(&self, config: &mut Config, env: &Env) {
        config.set(Rclone::from_env(env));
    }

    fn register(&self, _app: &mut Registrar) {}
}
