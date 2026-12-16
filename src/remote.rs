use std::fmt;

use laravel::config::filesystems::{LaravelCloudDisk, LocalDisk, S3Credentials, S3Disk};

use crate::Error;

/// A storage location that rclone can transfer from or to.
///
/// The package implements it for the framework's local, S3 and Laravel Cloud disks, and for
/// [`SftpRemote`] and [`FtpRemote`]. Implement it for your own type to support another
/// [rclone backend](https://rclone.org/overview/), and add it with
/// [`Rclone::add_remote`](crate::Rclone::add_remote).
pub trait Remote: fmt::Debug + Send + Sync {
    /// The rclone backend type, such as `s3` or `sftp`.
    fn backend(&self) -> &'static str;

    /// The backend's options, which become `RCLONE_CONFIG_<NAME>_<OPTION>` variables.
    ///
    /// # Errors
    ///
    /// Returns an error when a setting that the backend needs is missing.
    fn options(&self) -> Result<Options, Error>;

    /// The rclone path of `path` on the remote called `name`. `path` has no leading or trailing
    /// slash and may be empty.
    fn path(&self, name: &str, path: &str) -> String {
        format!("{name}:{path}")
    }
}

/// The options of a [`Remote`], named as in the rclone documentation.
#[derive(Default)]
#[must_use]
pub struct Options(pub(crate) Vec<(&'static str, String, bool)>);

impl Options {
    /// No options.
    pub fn new() -> Self {
        Self::default()
    }

    /// Set an option, such as `host`.
    pub fn set(mut self, option: &'static str, value: impl Into<String>) -> Self {
        self.0.push((option, value.into(), false));
        self
    }

    /// Set a password option, such as `pass`, which rclone expects obscured. The package
    /// obscures the value with `rclone obscure` before the transfer.
    pub fn obscured(mut self, option: &'static str, value: impl Into<String>) -> Self {
        self.0.push((option, value.into(), true));
        self
    }
}

impl fmt::Debug for Options {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list()
            .entries(self.0.iter().map(|(option, ..)| option))
            .finish()
    }
}

fn required(backend: &'static str, field: &'static str, value: &str) -> Result<String, Error> {
    if value.is_empty() {
        return Err(Error::MissingField { backend, field });
    }
    Ok(value.to_owned())
}

impl Remote for LocalDisk {
    fn backend(&self) -> &'static str {
        "local"
    }

    fn options(&self) -> Result<Options, Error> {
        Ok(Options::new())
    }

    /// A plain path below the disk's root. A relative root resolves against the application's
    /// base path, where rclone runs.
    fn path(&self, _name: &str, path: &str) -> String {
        let root = self.root.to_string_lossy();
        format!("{}/{path}", root.trim_end_matches(['/', '\\']))
    }
}

fn s3_options(
    bucket: &str,
    region: &str,
    endpoint: Option<&str>,
    path_style: bool,
    credentials: Option<&S3Credentials>,
) -> Result<Options, Error> {
    required("s3", "bucket", bucket)?;
    let mut options = Options::new()
        .set("provider", "Other")
        .set("region", region)
        .set("force_path_style", path_style.to_string());
    if let Some(endpoint) = endpoint {
        options = options.set("endpoint", endpoint);
    }
    Ok(match credentials {
        Some(credentials) => {
            options = options
                .set("access_key_id", &credentials.access_key)
                .set("secret_access_key", &credentials.secret_key);
            match &credentials.session_token {
                Some(token) => options.set("session_token", token),
                None => options,
            }
        }
        // Like the framework, fall back to the AWS credential chain.
        None => options.set("env_auth", "true"),
    })
}

fn bucket_path(name: &str, bucket: &str, path: &str) -> String {
    if path.is_empty() {
        format!("{name}:{bucket}")
    } else {
        format!("{name}:{bucket}/{path}")
    }
}

impl Remote for S3Disk {
    fn backend(&self) -> &'static str {
        "s3"
    }

    fn options(&self) -> Result<Options, Error> {
        s3_options(
            &self.bucket,
            &self.region,
            self.endpoint.as_deref(),
            self.path_style,
            self.credentials.as_ref(),
        )
    }

    fn path(&self, name: &str, path: &str) -> String {
        bucket_path(name, &self.bucket, path)
    }
}

impl Remote for LaravelCloudDisk {
    fn backend(&self) -> &'static str {
        "s3"
    }

    fn options(&self) -> Result<Options, Error> {
        s3_options(
            &self.bucket,
            &self.region,
            Some(&self.endpoint),
            true,
            Some(&self.credentials),
        )
    }

    fn path(&self, name: &str, path: &str) -> String {
        bucket_path(name, &self.bucket, path)
    }
}

/// A credential that `Debug` output never shows.
#[derive(Clone)]
struct Secret(String);

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[redacted]")
    }
}

/// An SFTP server, authenticated with a password, a key file or an inline private key.
///
/// ```
/// use innoge_rclone::SftpRemote;
///
/// let backups = SftpRemote::new("backup.example.com", "deploy").key_file("/home/deploy/.ssh/id_ed25519");
/// ```
#[derive(Debug, Clone)]
#[must_use]
pub struct SftpRemote {
    host: String,
    username: String,
    port: u16,
    password: Option<Secret>,
    key_file: Option<String>,
    private_key: Option<Secret>,
}

impl SftpRemote {
    /// A server on port 22. Add a [`password`](Self::password), a [`key_file`](Self::key_file)
    /// or a [`private_key`](Self::private_key) before using it.
    pub fn new(host: impl Into<String>, username: impl Into<String>) -> Self {
        Self {
            host: host.into(),
            username: username.into(),
            port: 22,
            password: None,
            key_file: None,
            private_key: None,
        }
    }

    /// Connect to another port.
    pub const fn port(mut self, port: u16) -> Self {
        self.port = port;
        self
    }

    /// Authenticate with a password.
    pub fn password(mut self, password: impl Into<String>) -> Self {
        self.password = Some(Secret(password.into()));
        self
    }

    /// Authenticate with the private key in a file.
    pub fn key_file(mut self, path: impl Into<String>) -> Self {
        self.key_file = Some(path.into());
        self
    }

    /// Authenticate with a PEM-encoded private key.
    pub fn private_key(mut self, pem: impl Into<String>) -> Self {
        self.private_key = Some(Secret(pem.into()));
        self
    }
}

impl Remote for SftpRemote {
    fn backend(&self) -> &'static str {
        "sftp"
    }

    fn options(&self) -> Result<Options, Error> {
        if self.password.is_none() && self.key_file.is_none() && self.private_key.is_none() {
            return Err(Error::MissingField {
                backend: "sftp",
                field: "password, key_file or private_key",
            });
        }
        let mut options = Options::new()
            .set("host", required("sftp", "host", &self.host)?)
            .set("user", &self.username)
            .set("port", self.port.to_string());
        if let Some(Secret(password)) = &self.password {
            options = options.obscured("pass", password);
        }
        if let Some(key_file) = &self.key_file {
            options = options.set("key_file", key_file);
        }
        if let Some(Secret(private_key)) = &self.private_key {
            options = options.set("key_pem", private_key);
        }
        Ok(options)
    }
}

/// An FTP server.
///
/// ```
/// use innoge_rclone::FtpRemote;
///
/// let legacy = FtpRemote::new("ftp.example.com", "reports").password("secret");
/// ```
#[derive(Debug, Clone)]
#[must_use]
pub struct FtpRemote {
    host: String,
    username: String,
    port: u16,
    password: Option<Secret>,
}

impl FtpRemote {
    /// A server on port 21.
    pub fn new(host: impl Into<String>, username: impl Into<String>) -> Self {
        Self {
            host: host.into(),
            username: username.into(),
            port: 21,
            password: None,
        }
    }

    /// Connect to another port.
    pub const fn port(mut self, port: u16) -> Self {
        self.port = port;
        self
    }

    /// Authenticate with a password.
    pub fn password(mut self, password: impl Into<String>) -> Self {
        self.password = Some(Secret(password.into()));
        self
    }
}

impl Remote for FtpRemote {
    fn backend(&self) -> &'static str {
        "ftp"
    }

    fn options(&self) -> Result<Options, Error> {
        let options = Options::new()
            .set("host", required("ftp", "host", &self.host)?)
            .set("user", &self.username)
            .set("port", self.port.to_string());
        Ok(match &self.password {
            Some(Secret(password)) => options.obscured("pass", password),
            None => options,
        })
    }
}
