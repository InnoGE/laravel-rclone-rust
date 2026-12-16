/// A transfer that is refused before rclone runs. Messages never contain a credential.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum Error {
    /// The `source` or `target` disk name is empty or was never set.
    #[error("the {0} disk is required")]
    MissingDisk(&'static str),
    /// A disk or remote lacks a setting that its rclone backend needs.
    #[error("missing required field `{field}` for the {backend} remote")]
    MissingField {
        /// The rclone backend, such as `sftp`.
        backend: &'static str,
        /// The missing setting.
        field: &'static str,
    },
    /// A tuning option is outside the range rclone is run with.
    #[error(
        "invalid value for `{option}`: got {value}, expected an integer between {min} and {max}"
    )]
    InvalidValue {
        /// The option, such as `transfers`.
        option: &'static str,
        /// The rejected value.
        value: u32,
        /// The smallest allowed value.
        min: u32,
        /// The largest allowed value.
        max: u32,
    },
    /// A read-through disk has no single location that rclone could transfer.
    #[error("disk `{0}` is a read-through disk; transfer its primary or its fallback disk instead")]
    UnsupportedDisk(String),
}
