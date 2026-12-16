# Changelog

All notable changes to `innoge-laravel-rclone` will be documented in this file.

## 0.1.0 - 2026-12-16

- Port of `innoge/laravel-rclone` 1.x to Laravel Rust.
- Fluent `source(...).target(...)` transfers with `sync`, `copy` and `move_files`.
- Local, S3 and Laravel Cloud filesystem disks, plus `SftpRemote`, `FtpRemote` and the `Remote` trait for other rclone backends.
- Transfer stats parsed from rclone's output.
