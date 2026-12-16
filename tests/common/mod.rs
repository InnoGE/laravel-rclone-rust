//! The shared application for the integration tests. No test runs a real rclone.
#![allow(dead_code)]

use innoge_rclone::{FtpRemote, Rclone, SftpRemote, service_provider};
use laravel::{
    Application,
    config::filesystems::{LaravelCloudDisk, LocalDisk, ReadThroughDisk, S3Disk},
    process::{self, ProcessFake},
};

pub fn create() -> Application {
    Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([("RCLONE_TIMEOUT", "120")])
        .with_providers(|providers| {
            providers.add(service_provider());
        })
        .with_config(|config, _| {
            let disks = &mut config.filesystems;
            disks.add_disk("local_test", LocalDisk::new("/data/test/"));
            disks.add_disk(
                "s3_test",
                S3Disk::new("test-bucket", "eu-west-1").credentials("test-key", "test-secret"),
            );
            disks.add_disk(
                "s3_role",
                S3Disk::new("role-bucket", "us-east-1").endpoint("https://minio.test"),
            );
            disks.add_disk("s3_empty", S3Disk::new("", "us-east-1"));
            disks.add_disk(
                "cloud_test",
                LaravelCloudDisk::new(
                    "cloud-bucket",
                    "https://r2.test",
                    "cloud-key",
                    "cloud-secret",
                ),
            );
            disks.add_disk("mirror", ReadThroughDisk::new("s3_test", "local_test"));

            let rclone = config.section_mut::<Rclone>();
            rclone.base_options = vec!["--dry-run".into()];
            rclone.add_remote(
                "sftp_test",
                SftpRemote::new("test.example.com", "testuser").password("testpass"),
            );
            rclone.add_remote(
                "sftp_key",
                SftpRemote::new("test.example.com", "testuser")
                    .port(2222)
                    .key_file("/keys/id")
                    .private_key("PEM"),
            );
            rclone.add_remote(
                "sftp_anonymous",
                SftpRemote::new("test.example.com", "testuser"),
            );
            rclone.add_remote(
                "ftp_test",
                FtpRemote::new("ftp.example.com", "ftpuser").password("ftppass"),
            );
        })
        .create()
}

/// Forbid stray processes and answer `rclone obscure`. Register transfer results after it.
pub fn fake() -> ProcessFake {
    process::fake()
        .prevent_stray_processes()
        .with("rclone obscure -", "obscured\n")
}
