# Laravel Rclone for Laravel Rust

[![CI](https://github.com/InnoGE/laravel-rclone-rust/actions/workflows/ci.yml/badge.svg)](https://github.com/InnoGE/laravel-rclone-rust/actions/workflows/ci.yml)

- [Introduction](#introduction)
- [Installation](#installation)
    - [Framework Versions](#framework-versions)
- [Transferring Files](#transferring-files)
    - [Sync, Copy and Move](#sync-copy-and-move)
    - [Tuning a Transfer](#tuning-a-transfer)
    - [Progress and Results](#progress-and-results)
- [Disks and Remotes](#disks-and-remotes)
    - [SFTP and FTP](#sftp-and-ftp)
    - [Other rclone Backends](#other-rclone-backends)
- [Configuration](#configuration)
- [Testing](#testing)

<a name="introduction"></a>
## Introduction

[rclone](https://rclone.org) is the Swiss Army knife of cloud storage. This package gives
[Laravel Rust](https://laravel.com/rust) a fluent API around it, so you can sync, copy and move whole directories
between the disks your application already has:

```rust,no_run
# async fn example() -> laravel::Result<()> {
innoge_rclone::source("s3", "documents")
    .target("backup", "archive")
    .sync()
    .await?;
# Ok(())
# }
```

It is the Rust port of [innoge/laravel-rclone](https://github.com/InnoGE/laravel-rclone). The package reads your
filesystem disks and hands them to rclone through environment variables, so there is no rclone config file to write
and no credential on a command line.

<a name="installation"></a>
## Installation

The package requires Rust 1.99+, Laravel Rust 0.3 and the [rclone binary](https://rclone.org/install/):

```shell
cargo add innoge-laravel-rclone
```

Then register the service provider in your application's `src/app.rs`:

```rust
use innoge_rclone::service_provider;
use laravel::Application;

let app = Application::configure()
    .with_providers(|providers| {
        providers.add(service_provider());
    })
    .create();
```

<a name="framework-versions"></a>
### Framework Versions

This is the Laravel Rust package. For Laravel on PHP, use [innoge/laravel-rclone](https://github.com/InnoGE/laravel-rclone):

| Framework | Package | Version |
|---|---|---|
| Laravel 10 to 13 (PHP 8.2+) | [`innoge/laravel-rclone`](https://github.com/InnoGE/laravel-rclone) | 1.x |
| [Laravel Rust](https://laravel.com/rust) 0.3 (Rust 1.99+) | [`innoge-laravel-rclone`](https://github.com/InnoGE/laravel-rclone-rust) | 0.1.x |

<a name="transferring-files"></a>
## Transferring Files

<a name="sync-copy-and-move"></a>
### Sync, Copy and Move

A transfer starts with `source`, names a `target` and ends with the operation. Each side is the name of a disk and a
path on it; pass `""` for the root of the disk:

```rust,no_run
use innoge_rclone::source;

# async fn example() -> laravel::Result<()> {
// Make the target identical to the source, deleting what the source doesn't have.
source("s3", "data").target("backup", "").sync().await?;

// Copy without deleting anything on the target.
source("s3", "data").target("backup", "").copy().await?;

// Move: delete the files from the source after the transfer.
source("s3", "data").target("backup", "").move_files().await?;
# Ok(())
# }
```

<a name="tuning-a-transfer"></a>
### Tuning a Transfer

```rust,no_run
# async fn example() -> laravel::Result<()> {
innoge_rclone::source("s3", "large-dataset")
    .target("backup", "archive")
    .transfers(32) // parallel transfers, 1 to 100
    .checkers(16) // parallel checkers, 1 to 100
    .retries(5) // 0 to 10
    .stat_interval(10) // seconds between stats lines, 1 to 3600
    .option("bwlimit", "50M") // any other rclone option
    .option("exclude", "*.tmp")
    .flag("ignore-existing") // an option without a value
    .sync()
    .await?;
# Ok(())
# }
```

What you don't set comes from the [configuration](#configuration). A value outside its range makes the operation
return an error before rclone runs.

<a name="progress-and-results"></a>
### Progress and Results

`on_output` receives rclone's output while the transfer runs. The result dereferences to the framework's
`ProcessResult` and adds the stats that rclone printed:

```rust,no_run
use laravel::process::OutputKind;

# async fn example() -> laravel::Result<()> {
let result = innoge_rclone::source("s3", "files")
    .target("local", "backup")
    .with_progress(true)
    .on_output(|output| match output.kind() {
        OutputKind::Stdout => print!("{}", output.text()),
        OutputKind::Stderr => eprint!("{}", output.text()),
    })
    .sync()
    .await?;

if result.successful() {
    let stats = result.stats();
    println!("Transferred {} files, {} bytes", stats.transferred_files, stats.transferred_bytes);
} else {
    println!("Failed: {}", result.error_output());
}
# Ok(())
# }
```

rclone prints stats with `--progress`, which is on by default, or with `flag("verbose")`; without either, every
stat is zero.

A transfer that rclone reports as failed is a result whose `failed()` is true. An error is returned when the transfer
can't start: a missing disk, an invalid setting, a missing rclone binary or a timeout.

<a name="disks-and-remotes"></a>
## Disks and Remotes

A name is looked up in the package's remotes first, then in your filesystem disks:

| Storage | Configured as | rclone backend |
|---|---|---|
| Local directory | `LocalDisk` filesystem disk | `local` |
| Amazon S3 and compatible services | `S3Disk` filesystem disk | `s3` |
| Laravel Cloud Object Storage | `LaravelCloudDisk` filesystem disk | `s3` |
| SFTP | `SftpRemote` | `sftp` |
| FTP | `FtpRemote` | `ftp` |

An S3 disk without credentials uses the AWS credential chain, as it does in the framework. A read-through disk can't
be transferred; name its primary or its fallback disk. A name that is neither a remote nor a disk is passed to rclone
as it is, for a remote that rclone knows from its own environment.

<a name="sftp-and-ftp"></a>
### SFTP and FTP

Laravel Rust has no SFTP or FTP disks, so the package brings its own remotes. Add them to the `Rclone` config section:

```rust
use innoge_rclone::{FtpRemote, Rclone, SftpRemote, service_provider};
use laravel::Application;

Application::configure()
    .with_providers(|providers| {
        providers.add(service_provider());
    })
    .with_config(|config, env| {
        let password = env.get::<String>("SFTP_PASSWORD").unwrap_or_default();
        let rclone = config.section_mut::<Rclone>();

        rclone.add_remote("backup", SftpRemote::new("backup.example.com", "deploy").password(password));
        rclone.add_remote(
            "archive",
            SftpRemote::new("archive.example.com", "deploy").port(2222).key_file("/home/deploy/.ssh/id_ed25519"),
        );
        rclone.add_remote("legacy", FtpRemote::new("ftp.example.com", "reports").password("secret"));
    });
```

An SFTP remote needs a `password`, a `key_file` or an inline `private_key`. Passwords are obscured with
`rclone obscure` through standard input, so they never show up in the process list.

<a name="other-rclone-backends"></a>
### Other rclone Backends

Implement `Remote` for your own type to use any other [rclone backend](https://rclone.org/overview/). Options are
named as in the rclone documentation:

```rust
use innoge_rclone::{Error, Options, Remote};

#[derive(Debug)]
struct Dropbox {
    token: String,
}

impl Remote for Dropbox {
    fn backend(&self) -> &'static str {
        "dropbox"
    }

    fn options(&self) -> Result<Options, Error> {
        Ok(Options::new().set("token", &self.token))
    }
}
```

Then add it like an SFTP remote: `rclone.add_remote("dropbox", Dropbox { token })`.

<a name="configuration"></a>
## Configuration

The service provider reads two environment variables:

```ini
RCLONE_BINARY_PATH=/usr/local/bin/rclone
RCLONE_TIMEOUT=7200
```

`RCLONE_BINARY_PATH` defaults to `rclone` on the `PATH`, and `RCLONE_TIMEOUT` to 3600 seconds; `0` removes the
timeout. Everything else is a field of the `Rclone` config section, shown here with its default:

```rust
use innoge_rclone::Rclone;
use laravel::Application;

Application::configure().with_config(|config, _env| {
    let rclone = config.section_mut::<Rclone>();

    rclone.base_options = vec![
        "--config=".into(), // never read or write an rclone config file
        "--delete-after".into(),
        "--fast-list".into(),
        "--checksum".into(),
    ];
    rclone.transfers = 16;
    rclone.checkers = 8;
    rclone.retries = 3;
    rclone.stat_interval = 1;
    rclone.progress = true;
});
```

<a name="testing"></a>
## Testing

Fake the framework's processes; no rclone binary is needed:

```rust,ignore
let processes = laravel::process::fake().with("rclone sync *", "");

innoge_rclone::source("s3", "data").target("backup", "").sync().await?;

processes.assert_ran_where(|process| process.command().ends_with("s3:my-bucket/data backup:"));
```

To run this package's own checks:

```shell
cargo fmt --all -- --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

## Changelog

Please see the [CHANGELOG](CHANGELOG.md) for what has changed recently.

## Contributing

Please see [CONTRIBUTING](CONTRIBUTING.md) for details.

## Security Vulnerabilities

Please review [our security policy](SECURITY.md) on how to report security vulnerabilities.

## Credits

- [Daniel Seuffer](https://github.com/authanram)
- [Tim Geisendoerfer](https://github.com/geisi)
- [All Contributors](https://github.com/InnoGE/laravel-rclone-rust/graphs/contributors)

## License

The MIT License (MIT). Please see the [License File](LICENSE.md) for more information.
