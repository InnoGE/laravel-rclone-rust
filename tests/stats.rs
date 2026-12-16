//! Parsing rclone's stats output.

use innoge_rclone::Stats;

fn close(left: f64, right: f64) -> bool {
    (left - right).abs() < 1e-9
}

#[test]
fn parses_counts_bytes_and_elapsed_seconds() {
    let stats = Stats::parse(
        "Transferred: 150 / 200, 75%\nTransferred: 1048576 Bytes, 1 MiB/s, ETA -\nErrors: 2\nChecks: 45 in 30s\nElapsed time: 30.5s",
    );

    assert_eq!(stats.transferred_files, 150);
    assert_eq!(stats.total_files, 200);
    assert_eq!(stats.transferred_bytes, 1_048_576);
    assert_eq!(stats.transfer_rate, 1_048_576);
    assert_eq!(stats.errors, 2);
    assert_eq!(stats.checks, 45);
    assert_eq!(stats.percentage, 75);
    assert_eq!(stats.eta, 0);
    assert!(close(stats.elapsed_time, 30.5));
    assert!(close(stats.success_rate, 99.0));
    assert!(close(stats.transfer_speed_mbps, 0.26));
}

#[test]
fn parses_binary_units_deletes_renames_and_long_durations() {
    let stats = Stats::parse(
        "Transferred:   	   10.5 GiB / 12.3 GiB, 85%, 150 MiB/s, ETA 12s\nTransferred:          850 / 1000, 85%\nErrors:                 5\nChecks:               142 / 142, 100%\nDeleted:               12 (files), 0 (dirs)\nRenamed:                3\nElapsed time:      1h5m30.2s",
    );

    assert_eq!(stats.transferred_bytes, 11_274_289_152);
    assert_eq!(stats.transfer_rate, 150 * 1024 * 1024);
    assert_eq!(stats.transferred_files, 850);
    assert_eq!(stats.total_files, 1000);
    assert_eq!(stats.deletes, 12);
    assert_eq!(stats.renames, 3);
    assert_eq!(stats.eta, 12);
    assert!(close(stats.elapsed_time, 3930.2));
    assert!(close(stats.success_rate, 99.5));
    assert!(stats.transfer_speed_mbps > 0.0);
}

#[test]
fn parses_an_eta_with_minutes_and_thousands_separators() {
    let stats = Stats::parse(
        "Transferred: 1,024 KiB\nTransferred: 300 / 500, 60%\nETA 2:30\nElapsed time: 45.0s",
    );

    assert_eq!(stats.transferred_bytes, 1024 * 1024);
    assert_eq!(stats.percentage, 60);
    assert_eq!(stats.eta, 150);
}

#[test]
fn output_without_stats_is_all_zero_and_fully_successful() {
    let stats = Stats::parse("No detailed stats available");

    assert_eq!(stats.transferred_files, 0);
    assert_eq!(stats.transferred_bytes, 0);
    assert_eq!(stats.errors, 0);
    assert!(close(stats.success_rate, 100.0));
    assert!(close(stats.transfer_speed_mbps, 0.0));
}

#[test]
fn a_zero_elapsed_time_gives_no_speed() {
    let stats =
        Stats::parse("Transferred: 1 / 1, 100%\nTransferred: 1024 Bytes\nElapsed time: 0.0s");

    assert_eq!(stats.transferred_bytes, 1024);
    assert!(close(stats.transfer_speed_mbps, 0.0));
}

#[test]
fn the_last_stats_block_wins() {
    let stats = Stats::parse(
        "Transferred: 1 / 4, 25%\nElapsed time: 1.0s\nTransferred: 4 / 4, 100%\nElapsed time: 2.0s",
    );

    assert_eq!(stats.transferred_files, 4);
    assert_eq!(stats.percentage, 100);
    assert!(close(stats.elapsed_time, 2.0));
}
