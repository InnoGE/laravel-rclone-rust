use std::{fmt, ops::Deref};

use laravel::{
    config::{Config, filesystems::DiskConfig},
    process::{Output, Process, ProcessResult},
};

use crate::{Error, Rclone, Remote, Stats};

/// Start a transfer from `path` on a disk or remote. Pass `""` for its root.
///
/// ```no_run
/// # async fn example() -> laravel::Result<()> {
/// let result = innoge_rclone::source("s3", "documents")
///     .target("backup", "archive")
///     .sync()
///     .await?;
/// # Ok(())
/// # }
/// ```
pub fn source(disk: impl Into<String>, path: &str) -> Transfer {
    Transfer {
        source: Endpoint::new(disk, path),
        target: Endpoint::new("", ""),
        transfers: None,
        checkers: None,
        retries: None,
        stat_interval: None,
        progress: None,
        options: Vec::new(),
        on_output: None,
    }
}

type OnOutput = Box<dyn FnMut(&Output) + Send>;

#[derive(Debug)]
struct Endpoint {
    disk: String,
    path: String,
}

impl Endpoint {
    fn new(disk: impl Into<String>, path: &str) -> Self {
        Self {
            disk: disk.into(),
            path: path.trim_matches('/').to_owned(),
        }
    }
}

/// A transfer between two disks or remotes, created by [`source`].
///
/// Tuning options that you don't set come from the [`Rclone`] config section.
#[must_use = "a transfer does nothing until you call `sync`, `copy` or `move_files`"]
pub struct Transfer {
    source: Endpoint,
    target: Endpoint,
    transfers: Option<u32>,
    checkers: Option<u32>,
    retries: Option<u32>,
    stat_interval: Option<u32>,
    progress: Option<bool>,
    options: Vec<String>,
    on_output: Option<OnOutput>,
}

impl Transfer {
    /// Transfer to `path` on a disk or remote. Pass `""` for its root.
    pub fn target(mut self, disk: impl Into<String>, path: &str) -> Self {
        self.target = Endpoint::new(disk, path);
        self
    }

    /// Print live progress (`--progress`), or not.
    pub const fn with_progress(mut self, progress: bool) -> Self {
        self.progress = Some(progress);
        self
    }

    /// The number of parallel file transfers, from 1 to 100.
    pub const fn transfers(mut self, transfers: u32) -> Self {
        self.transfers = Some(transfers);
        self
    }

    /// The number of parallel checkers, from 1 to 100.
    pub const fn checkers(mut self, checkers: u32) -> Self {
        self.checkers = Some(checkers);
        self
    }

    /// How often a failed transfer is retried, from 0 to 10.
    pub const fn retries(mut self, retries: u32) -> Self {
        self.retries = Some(retries);
        self
    }

    /// The seconds between two stats lines, from 1 to 3600.
    pub const fn stat_interval(mut self, seconds: u32) -> Self {
        self.stat_interval = Some(seconds);
        self
    }

    /// Add any other rclone option as `--name=value`, such as `option("bwlimit", "10M")`.
    /// Options that rclone accepts more than once, such as `exclude`, may be added repeatedly.
    pub fn option(mut self, name: &str, value: impl fmt::Display) -> Self {
        self.options.push(format!("--{name}={value}"));
        self
    }

    /// Add an rclone flag without a value as `--name`, such as `flag("dry-run")`.
    pub fn flag(mut self, name: &str) -> Self {
        self.options.push(format!("--{name}"));
        self
    }

    /// Call a function with each chunk of rclone's output as soon as it's read.
    pub fn on_output(mut self, callback: impl FnMut(&Output) + Send + 'static) -> Self {
        self.on_output = Some(Box::new(callback));
        self
    }

    /// Make the target identical to the source, deleting files that the source doesn't have.
    ///
    /// # Errors
    ///
    /// Returns an [`Error`](crate::Error) for a missing disk or an invalid setting, and the
    /// framework's process errors when rclone can't start or times out. A failed transfer is a
    /// [`TransferResult`] whose `failed()` is true, not an error.
    pub async fn sync(self) -> laravel::Result<TransferResult> {
        self.run("sync").await
    }

    /// Copy the source to the target without deleting anything.
    ///
    /// # Errors
    ///
    /// The same as [`sync`](Self::sync).
    pub async fn copy(self) -> laravel::Result<TransferResult> {
        self.run("copy").await
    }

    /// Move the source to the target, deleting the files from the source afterwards.
    ///
    /// # Errors
    ///
    /// The same as [`sync`](Self::sync).
    pub async fn move_files(self) -> laravel::Result<TransferResult> {
        self.run("move").await
    }

    async fn run(self, operation: &str) -> laravel::Result<TransferResult> {
        let config = laravel::config();
        let rclone = config.section::<Rclone>();

        let mut command = vec![rclone.binary.clone(), operation.to_owned()];
        command.extend(rclone.base_options.iter().cloned());
        for (option, value, min, max, flag, unit) in [
            (
                "transfers",
                self.transfers.unwrap_or(rclone.transfers),
                1,
                100,
                "--transfers=",
                "",
            ),
            (
                "checkers",
                self.checkers.unwrap_or(rclone.checkers),
                1,
                100,
                "--checkers=",
                "",
            ),
            (
                "retries",
                self.retries.unwrap_or(rclone.retries),
                0,
                10,
                "--retries=",
                "",
            ),
            (
                "stat_interval",
                self.stat_interval.unwrap_or(rclone.stat_interval),
                1,
                3600,
                "--stats=",
                "s",
            ),
        ] {
            if !(min..=max).contains(&value) {
                return Err(Error::InvalidValue {
                    option,
                    value,
                    min,
                    max,
                }
                .into());
            }
            command.push(format!("{flag}{value}{unit}"));
        }
        if self.progress.unwrap_or(rclone.progress) {
            command.push("--progress".into());
        }

        let mut env = Vec::new();
        for (role, endpoint) in [("source", &self.source), ("target", &self.target)] {
            if endpoint.disk.is_empty() {
                return Err(Error::MissingDisk(role).into());
            }
            command.push(match remote(&config, rclone, &endpoint.disk)? {
                Some(remote) => {
                    let prefix = format!("RCLONE_CONFIG_{}_", endpoint.disk.to_uppercase());
                    env.push((format!("{prefix}TYPE"), remote.backend().to_owned()));
                    for (option, value, obscured) in remote.options()?.0 {
                        let value = if obscured {
                            obscure(&rclone.binary, value).await?
                        } else {
                            value
                        };
                        env.push((format!("{prefix}{}", option.to_uppercase()), value));
                    }
                    remote.path(&endpoint.disk, &endpoint.path)
                }
                // A name that is neither a remote nor a disk may be a remote rclone knows itself.
                None => format!("{}:{}", endpoint.disk, endpoint.path),
            });
        }
        command.extend(self.options);

        let mut process = Process::new(command).timeout(rclone.timeout).envs(env);
        if let Some(on_output) = self.on_output {
            process = process.on_output(on_output);
        }
        let process = process.run().await?;
        // rclone prints its stats to standard output with `--progress`, and to standard error
        // with `-v`.
        let stats = Stats::parse(&format!("{}\n{}", process.error_output(), process.output()));

        Ok(TransferResult { process, stats })
    }
}

impl fmt::Debug for Transfer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Transfer")
            .field("source", &self.source)
            .field("target", &self.target)
            .field("options", &self.options)
            .finish_non_exhaustive()
    }
}

fn remote<'a>(
    config: &'a Config,
    rclone: &'a Rclone,
    name: &str,
) -> Result<Option<&'a dyn Remote>, Error> {
    if let Some(remote) = rclone.remotes.get(name) {
        return Ok(Some(remote.as_ref()));
    }
    Ok(match config.filesystems.disks.get(name) {
        Some(DiskConfig::Local(disk)) => Some(disk),
        Some(DiskConfig::S3(disk)) => Some(disk),
        Some(DiskConfig::LaravelCloud(disk)) => Some(disk),
        Some(DiskConfig::ReadThrough(_)) => return Err(Error::UnsupportedDisk(name.to_owned())),
        None => None,
    })
}

/// Obscure a password as rclone expects it in its configuration. The password goes through
/// standard input, so it never shows up in the process list.
async fn obscure(binary: &str, password: String) -> laravel::Result<String> {
    let result = Process::new([binary, "obscure", "-"])
        .input(password)
        .run()
        .await?
        .ensure_successful()?;

    Ok(result.output().trim().to_owned())
}

/// The finished rclone process and its [`Stats`]. It dereferences to the framework's
/// [`ProcessResult`], so `successful()`, `failed()`, `exit_code()`, `output()` and
/// `error_output()` work on it.
#[derive(Debug)]
pub struct TransferResult {
    process: ProcessResult,
    stats: Stats,
}

impl TransferResult {
    /// The numbers rclone reported about the transfer.
    #[must_use]
    pub const fn stats(&self) -> &Stats {
        &self.stats
    }
}

impl Deref for TransferResult {
    type Target = ProcessResult;

    fn deref(&self) -> &ProcessResult {
        &self.process
    }
}
