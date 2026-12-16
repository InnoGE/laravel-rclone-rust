//! The rclone command, its environment and its result for each kind of disk.

mod common;

use std::sync::{Arc, Mutex};

use common::fake;
use innoge_rclone::{Error, source};
use laravel::{
    Application,
    process::{self, Invocation},
};

const DEFAULTS: [&str; 6] = [
    "--dry-run",
    "--transfers=16",
    "--checkers=8",
    "--retries=3",
    "--stats=1s",
    "--progress",
];

fn env<'a>(process: &'a Invocation, name: &str) -> Option<&'a str> {
    process.env(name).and_then(|value| value.to_str())
}

/// The arguments after the binary. The fake's command line quotes them for a shell.
fn arguments(process: &Invocation) -> Vec<String> {
    process
        .arguments()
        .iter()
        .map(|argument| argument.to_string_lossy().into_owned())
        .collect()
}

fn with_defaults(operation: &str, paths: [&str; 2]) -> Vec<String> {
    [&[operation], &DEFAULTS[..], &paths[..]]
        .concat()
        .into_iter()
        .map(str::to_owned)
        .collect()
}

#[laravel::test(app = common::create)]
async fn sync_copy_and_move_run_the_matching_rclone_operation(_app: Application) {
    let processes = fake().with("rclone *", "");

    let transfer = || source("local_test", "/source/").target("s3_test", "/target");
    assert!(transfer().sync().await.unwrap().successful());
    assert!(transfer().copy().await.unwrap().successful());
    assert!(transfer().move_files().await.unwrap().successful());

    let ran: Vec<_> = processes.ran().iter().map(arguments).collect();
    assert_eq!(
        ran,
        ["sync", "copy", "move"].map(|operation| with_defaults(
            operation,
            ["/data/test/source", "s3_test:test-bucket/target"]
        ))
    );
}

#[laravel::test(app = common::create)]
async fn tuning_and_custom_options_replace_the_defaults(_app: Application) {
    let processes = fake().with("rclone *", "");

    source("local_test", "")
        .target("s3_test", "")
        .transfers(8)
        .checkers(4)
        .retries(0)
        .stat_interval(30)
        .with_progress(false)
        .option("bwlimit", "10M")
        .option("exclude", "*.tmp")
        .option("exclude", "*.log")
        .flag("ignore-existing")
        .sync()
        .await
        .unwrap();

    assert_eq!(
        arguments(&processes.ran()[0]),
        [
            "sync",
            "--dry-run",
            "--transfers=8",
            "--checkers=4",
            "--retries=0",
            "--stats=30s",
            "/data/test/",
            "s3_test:test-bucket",
            "--bwlimit=10M",
            "--exclude=*.tmp",
            "--exclude=*.log",
            "--ignore-existing",
        ]
    );
}

#[laravel::test(app = common::create)]
async fn the_binary_and_the_timeout_come_from_the_config_section(app: Application) {
    let processes = fake().with("rclone *", "");

    source("local_test", "a")
        .target("local_test", "b")
        .sync()
        .await
        .unwrap();

    processes.assert_ran_where(|process| {
        process.program() == "rclone"
            && process
                .timeout()
                .is_some_and(|timeout| timeout.as_secs() == 120)
    });
    assert_eq!(
        app.config().section::<innoge_rclone::Rclone>().transfers,
        16
    );
}

#[laravel::test(app = common::create)]
async fn an_s3_disk_becomes_an_rclone_remote_in_the_environment(_app: Application) {
    let processes = fake().with("rclone *", "");

    source("s3_test", "in")
        .target("s3_role", "out")
        .copy()
        .await
        .unwrap();

    processes.assert_ran_where(|process| {
        process.command().ends_with("s3_test:test-bucket/in s3_role:role-bucket/out")
            && env(process, "RCLONE_CONFIG_S3_TEST_TYPE") == Some("s3")
            && env(process, "RCLONE_CONFIG_S3_TEST_PROVIDER") == Some("Other")
            && env(process, "RCLONE_CONFIG_S3_TEST_ACCESS_KEY_ID") == Some("test-key")
            && env(process, "RCLONE_CONFIG_S3_TEST_SECRET_ACCESS_KEY") == Some("test-secret")
            && env(process, "RCLONE_CONFIG_S3_TEST_REGION") == Some("eu-west-1")
            && env(process, "RCLONE_CONFIG_S3_TEST_FORCE_PATH_STYLE") == Some("false")
            && env(process, "RCLONE_CONFIG_S3_TEST_ENDPOINT").is_none()
            && env(process, "RCLONE_CONFIG_S3_TEST_ENV_AUTH").is_none()
            // Without credentials rclone uses the AWS credential chain, like the framework.
            && env(process, "RCLONE_CONFIG_S3_ROLE_ENV_AUTH") == Some("true")
            && env(process, "RCLONE_CONFIG_S3_ROLE_ENDPOINT") == Some("https://minio.test")
            && env(process, "RCLONE_CONFIG_S3_ROLE_ACCESS_KEY_ID").is_none()
    });
}

#[laravel::test(app = common::create)]
async fn a_laravel_cloud_disk_is_a_path_style_s3_remote(_app: Application) {
    let processes = fake().with("rclone *", "");

    source("cloud_test", "")
        .target("local_test", "")
        .copy()
        .await
        .unwrap();

    processes.assert_ran_where(|process| {
        process
            .command()
            .ends_with("cloud_test:cloud-bucket /data/test/")
            && env(process, "RCLONE_CONFIG_CLOUD_TEST_TYPE") == Some("s3")
            && env(process, "RCLONE_CONFIG_CLOUD_TEST_ENDPOINT") == Some("https://r2.test")
            && env(process, "RCLONE_CONFIG_CLOUD_TEST_REGION") == Some("auto")
            && env(process, "RCLONE_CONFIG_CLOUD_TEST_FORCE_PATH_STYLE") == Some("true")
            && env(process, "RCLONE_CONFIG_CLOUD_TEST_SECRET_ACCESS_KEY") == Some("cloud-secret")
            && env(process, "RCLONE_CONFIG_LOCAL_TEST_TYPE") == Some("local")
    });
}

#[laravel::test(app = common::create)]
async fn sftp_and_ftp_passwords_are_obscured_through_standard_input(_app: Application) {
    let processes = fake().with("rclone *", "");

    source("sftp_test", "/upload")
        .target("ftp_test", "mirror")
        .sync()
        .await
        .unwrap();

    let ran = processes.ran();
    let passwords: Vec<_> = ran
        .iter()
        .filter(|process| process.command() == "rclone obscure -")
        .map(|process| process.input().unwrap().to_vec())
        .collect();
    assert_eq!(passwords, [b"testpass".to_vec(), b"ftppass".to_vec()]);
    assert!(
        ran.iter()
            .all(|process| !process.command().contains("pass")),
        "no password is a process argument"
    );
    processes.assert_ran_where(|process| {
        process
            .command()
            .ends_with("sftp_test:upload ftp_test:mirror")
            && env(process, "RCLONE_CONFIG_SFTP_TEST_TYPE") == Some("sftp")
            && env(process, "RCLONE_CONFIG_SFTP_TEST_HOST") == Some("test.example.com")
            && env(process, "RCLONE_CONFIG_SFTP_TEST_USER") == Some("testuser")
            && env(process, "RCLONE_CONFIG_SFTP_TEST_PASS") == Some("obscured")
            && env(process, "RCLONE_CONFIG_SFTP_TEST_PORT") == Some("22")
            && env(process, "RCLONE_CONFIG_FTP_TEST_TYPE") == Some("ftp")
            && env(process, "RCLONE_CONFIG_FTP_TEST_HOST") == Some("ftp.example.com")
            && env(process, "RCLONE_CONFIG_FTP_TEST_PASS") == Some("obscured")
            && env(process, "RCLONE_CONFIG_FTP_TEST_PORT") == Some("21")
    });
}

#[laravel::test(app = common::create)]
async fn sftp_key_authentication_needs_no_password(_app: Application) {
    let processes = fake().with("rclone *", "");

    source("sftp_key", "")
        .target("local_test", "")
        .copy()
        .await
        .unwrap();

    processes.assert_not_ran("rclone obscure -");
    processes.assert_ran_where(|process| {
        env(process, "RCLONE_CONFIG_SFTP_KEY_KEY_FILE") == Some("/keys/id")
            && env(process, "RCLONE_CONFIG_SFTP_KEY_KEY_PEM") == Some("PEM")
            && env(process, "RCLONE_CONFIG_SFTP_KEY_PORT") == Some("2222")
            && env(process, "RCLONE_CONFIG_SFTP_KEY_PASS").is_none()
    });
}

#[laravel::test(app = common::create)]
async fn an_unknown_name_is_passed_to_rclone_as_a_remote(_app: Application) {
    let processes = fake().with("rclone *", "");

    source("gdrive", "/docs/")
        .target("local_test", "docs")
        .copy()
        .await
        .unwrap();

    assert_eq!(
        arguments(&processes.ran()[0]),
        with_defaults("copy", ["gdrive:docs", "/data/test/docs"])
    );
    processes.assert_ran_where(|process| env(process, "RCLONE_CONFIG_GDRIVE_TYPE").is_none());
}

#[laravel::test(app = common::create)]
async fn invalid_transfers_are_refused_before_rclone_runs(_app: Application) {
    let processes = fake();
    let transfer = || source("local_test", "").target("s3_test", "");
    let invalid = |option, value, min, max| Error::InvalidValue {
        option,
        value,
        min,
        max,
    };

    for (result, expected) in [
        (
            source("", "").target("s3_test", "").sync().await,
            Error::MissingDisk("source"),
        ),
        (
            source("local_test", "").sync().await,
            Error::MissingDisk("target"),
        ),
        (
            transfer().transfers(0).sync().await,
            invalid("transfers", 0, 1, 100),
        ),
        (
            transfer().transfers(101).sync().await,
            invalid("transfers", 101, 1, 100),
        ),
        (
            transfer().checkers(0).sync().await,
            invalid("checkers", 0, 1, 100),
        ),
        (
            transfer().checkers(101).sync().await,
            invalid("checkers", 101, 1, 100),
        ),
        (
            transfer().retries(11).sync().await,
            invalid("retries", 11, 0, 10),
        ),
        (
            transfer().stat_interval(0).sync().await,
            invalid("stat_interval", 0, 1, 3600),
        ),
        (
            transfer().stat_interval(3601).sync().await,
            invalid("stat_interval", 3601, 1, 3600),
        ),
        (
            source("local_test", "").target("s3_empty", "").sync().await,
            Error::MissingField {
                backend: "s3",
                field: "bucket",
            },
        ),
        (
            source("sftp_anonymous", "")
                .target("local_test", "")
                .sync()
                .await,
            Error::MissingField {
                backend: "sftp",
                field: "password, key_file or private_key",
            },
        ),
        (
            source("mirror", "").target("local_test", "").sync().await,
            Error::UnsupportedDisk("mirror".into()),
        ),
    ] {
        assert_eq!(result.unwrap_err().downcast_ref::<Error>(), Some(&expected));
    }

    processes.assert_nothing_ran();
}

#[laravel::test(app = common::create)]
async fn a_failed_transfer_is_a_result_with_its_exit_code_and_output(_app: Application) {
    let _processes = fake().with(
        "rclone *",
        process::result()
            .error_output("rclone: error: file not found")
            .exit_code(1),
    );

    let result = source("local_test", "")
        .target("s3_test", "")
        .sync()
        .await
        .unwrap();

    assert!(result.failed());
    assert_eq!(result.exit_code(), Some(1));
    assert!(result.see_in_error_output("file not found"));
    assert_eq!(result.stats().transferred_files, 0);
}

#[laravel::test(app = common::create)]
async fn the_result_carries_stats_from_both_streams_and_every_output_chunk(_app: Application) {
    let _processes = fake().with(
        "rclone *",
        process::result()
            .output("Transferred: 850 / 1000, 85%\n")
            .error_output("Errors: 5\n"),
    );
    let chunks = Arc::new(Mutex::new(Vec::new()));
    let seen = Arc::clone(&chunks);

    let result = source("local_test", "")
        .target("s3_test", "")
        .on_output(move |output| seen.lock().unwrap().push(output.text().into_owned()))
        .sync()
        .await
        .unwrap();

    assert_eq!(result.output(), "Transferred: 850 / 1000, 85%\n");
    assert_eq!(result.stats().transferred_files, 850);
    assert_eq!(result.stats().total_files, 1000);
    assert!((result.stats().success_rate - 99.5).abs() < f64::EPSILON);
    assert_eq!(
        *chunks.lock().unwrap(),
        ["Transferred: 850 / 1000, 85%\n", "Errors: 5\n"]
    );
}
