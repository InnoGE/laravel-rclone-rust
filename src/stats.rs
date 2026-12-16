use regex::{Captures, Regex};

/// The numbers rclone reports about a transfer, parsed from its output. A number that
/// rclone didn't print is zero.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct Stats {
    /// Files transferred so far.
    pub transferred_files: u64,
    /// Files rclone planned to transfer.
    pub total_files: u64,
    /// Bytes transferred so far.
    pub transferred_bytes: u64,
    /// The transfer rate in bytes per second.
    pub transfer_rate: u64,
    /// Errors rclone counted.
    pub errors: u64,
    /// Files rclone compared.
    pub checks: u64,
    /// Files deleted on the target.
    pub deletes: u64,
    /// Files renamed on the target.
    pub renames: u64,
    /// Seconds the transfer ran.
    pub elapsed_time: f64,
    /// Progress in percent.
    pub percentage: u64,
    /// Seconds rclone estimated until the end.
    pub eta: u64,
    /// The share of planned files without an error, in percent. `100.0` when nothing was planned.
    pub success_rate: f64,
    /// The average speed in megabits per second, from the bytes and the elapsed time.
    pub transfer_speed_mbps: f64,
}

impl Stats {
    /// Parse rclone's stats output. rclone repeats its stats while it runs, so the last
    /// occurrence of each number wins.
    #[must_use]
    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "stats are positive numbers far below the limits of f64 and u64"
    )]
    pub fn parse(output: &str) -> Self {
        let find = |pattern: &str| Regex::new(pattern).ok()?.captures_iter(output).last();
        let number = |captures: &Captures, group: usize| {
            captures
                .get(group)
                .and_then(|number| number.as_str().replace(',', "").parse::<f64>().ok())
                .unwrap_or(0.0)
        };
        let count = |pattern: &str| find(pattern).map_or(0, |captures| number(&captures, 1) as u64);
        let bytes = |pattern: &str| {
            find(pattern).map_or(0, |captures| {
                let exponent = match &captures[2] {
                    "K" => 1,
                    "M" => 2,
                    "G" => 3,
                    "T" => 4,
                    "P" => 5,
                    "E" => 6,
                    _ => 0,
                };
                (number(&captures, 1) * 1024f64.powi(exponent)) as u64
            })
        };
        let round = |value: f64| (value * 100.0).round() / 100.0;

        let files = find(r"Transferred:\s+(\d+)\s+/\s+(\d+)");
        let total_files = files.as_ref().map_or(0, |files| number(files, 2) as u64);
        let transferred_bytes = bytes(r"Transferred:\s+([\d,]+(?:\.\d+)?)\s*([KMGTPE]?)i?B");
        let errors = count(r"Errors:\s+(\d+)");
        // rclone prints durations such as `30.5s`, `5m30.2s` or `1h2m3s`.
        let elapsed_time = find(
            r"Elapsed time:\s+(?:(\d+)d)?(?:(\d+)h)?(?:(\d+)m)?(\d+(?:\.\d+)?)s",
        )
        .map_or(0.0, |time| {
            number(&time, 1) * 86400.0
                + number(&time, 2) * 3600.0
                + number(&time, 3) * 60.0
                + number(&time, 4)
        });

        Self {
            transferred_files: files.as_ref().map_or(0, |files| number(files, 1) as u64),
            total_files,
            transferred_bytes,
            transfer_rate: bytes(r"Transferred:\s+.*,\s*([\d.]+)\s*([KMGTPE]?)i?B/s"),
            errors,
            checks: count(r"Checks:\s+(\d+)"),
            deletes: count(r"Deleted:\s+(\d+)"),
            renames: count(r"Renamed:\s+(\d+)"),
            elapsed_time,
            percentage: count(r"(\d+)%"),
            eta: find(r"(?i)ETA\s+(\d+(?::\d+)*)").map_or(0, |eta| {
                eta[1].split(':').fold(0, |seconds, part| {
                    seconds * 60 + part.parse::<u64>().unwrap_or(0)
                })
            }),
            success_rate: if total_files == 0 {
                100.0
            } else {
                round((total_files as f64 - errors as f64) / total_files as f64 * 100.0)
            },
            transfer_speed_mbps: if elapsed_time > 0.0 {
                round(transferred_bytes as f64 / elapsed_time * 8.0 / 1024f64.powi(2))
            } else {
                0.0
            },
        }
    }
}
