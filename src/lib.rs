#![doc = include_str!("../README.md")]

mod config;
mod error;
mod remote;
mod stats;
mod transfer;

pub use config::{Rclone, RcloneServiceProvider, service_provider};
pub use error::Error;
pub use remote::{FtpRemote, Options, Remote, SftpRemote};
pub use stats::Stats;
pub use transfer::{Transfer, TransferResult, source};
