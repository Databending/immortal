//! Server log limits, archive configuration and logging counters.
//!
//! This lives in the library rather than the `server` binary because
//! `logging_metrics_snapshot()` is read by the `GET /logging/metrics` route in
//! `api::v1::server`, and a route handler cannot reach into a binary crate.
//! The binary writes these counters; see `use immortal::logging_state::*` there.

use crate::log_archiver;
use serde::Serialize;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;
use std::sync::OnceLock;

pub static SERVER_LOG_LIMITS: OnceLock<ServerLogLimits> = OnceLock::new();
pub static SERVER_LOG_QUEUED_BYTES: OnceLock<Arc<AtomicUsize>> = OnceLock::new();
pub static LOG_ARCHIVE_CONFIG: OnceLock<LogArchiveConfig> = OnceLock::new();

pub struct LoggingMetrics {
    pub progress_accepted: AtomicU64,
    pub oversized_dropped: AtomicU64,
    pub worker_budget_dropped: AtomicU64,
    pub global_budget_dropped: AtomicU64,
    pub queue_dropped: AtomicU64,
    pub persist_attempted: AtomicU64,
    pub persist_timed_out: AtomicU64,
    pub archive_appended: AtomicU64,
    pub queue_high_water_bytes: AtomicUsize,
}

pub static LOGGING_METRICS: LoggingMetrics = LoggingMetrics {
    progress_accepted: AtomicU64::new(0),
    oversized_dropped: AtomicU64::new(0),
    worker_budget_dropped: AtomicU64::new(0),
    global_budget_dropped: AtomicU64::new(0),
    queue_dropped: AtomicU64::new(0),
    persist_attempted: AtomicU64::new(0),
    persist_timed_out: AtomicU64::new(0),
    archive_appended: AtomicU64::new(0),
    queue_high_water_bytes: AtomicUsize::new(0),
};

#[derive(Serialize)]
pub struct LoggingMetricsSnapshot {
    archive_producer_enabled: bool,
    archiver_running: bool,
    loki_enabled: bool,
    loki_shipper_running: bool,
    progress_accepted: u64,
    oversized_dropped: u64,
    worker_budget_dropped: u64,
    global_budget_dropped: u64,
    queue_dropped: u64,
    persist_attempted: u64,
    persist_timed_out: u64,
    archive_appended: u64,
    queued_bytes: usize,
    queue_high_water_bytes: usize,
}

pub fn logging_metrics_snapshot() -> LoggingMetricsSnapshot {
    LoggingMetricsSnapshot {
        archive_producer_enabled: LOG_ARCHIVE_CONFIG
            .get()
            .is_some_and(|config| config.stream().is_some()),
        archiver_running: log_archiver::is_running(),
        loki_enabled: loki_is_archive(),
        loki_shipper_running: log_archiver::is_loki_running(),
        progress_accepted: LOGGING_METRICS.progress_accepted.load(Ordering::Relaxed),
        oversized_dropped: LOGGING_METRICS.oversized_dropped.load(Ordering::Relaxed),
        worker_budget_dropped: LOGGING_METRICS.worker_budget_dropped.load(Ordering::Relaxed),
        global_budget_dropped: LOGGING_METRICS.global_budget_dropped.load(Ordering::Relaxed),
        queue_dropped: LOGGING_METRICS.queue_dropped.load(Ordering::Relaxed),
        persist_attempted: LOGGING_METRICS.persist_attempted.load(Ordering::Relaxed),
        persist_timed_out: LOGGING_METRICS.persist_timed_out.load(Ordering::Relaxed),
        archive_appended: LOGGING_METRICS.archive_appended.load(Ordering::Relaxed),
        queued_bytes: SERVER_LOG_QUEUED_BYTES
            .get()
            .map_or(0, |value| value.load(Ordering::Relaxed)),
        queue_high_water_bytes: LOGGING_METRICS.queue_high_water_bytes.load(Ordering::Relaxed),
    }
}


pub const DEFAULT_SERVER_LOG_MAX_RECORDS: usize = 4_096;
pub const DEFAULT_SERVER_LOG_MAX_BYTES: usize = 64 * 1024 * 1024;
pub const DEFAULT_SERVER_LOG_MAX_RECORD_BYTES: usize = 256 * 1024;
pub const DEFAULT_LOG_ARCHIVE_SHARDS: usize = 32;
pub const DEFAULT_LOG_ARCHIVE_MAX_RECORDS_PER_SHARD: usize = 100_000;
pub const LOG_PERSIST_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);

#[derive(Clone, Copy)]
pub struct ServerLogLimits {
    pub records: usize,
    pub bytes: usize,
    pub record_bytes: usize,
    pub per_worker_bytes: usize,
}

#[derive(Clone, Copy)]
pub struct LogArchiveConfig {
    /// Archive to S3. Ignored when `loki_enabled` is set.
    pub enabled: bool,
    /// Archive to Loki instead of S3, for both writes and reads.
    pub loki_enabled: bool,
    pub shards: usize,
    pub max_records_per_shard: usize,
}

impl LogArchiveConfig {
    /// The one handoff stream family new logs go to, or `None` when archival is off.
    pub fn stream(&self) -> Option<&'static str> {
        if self.loki_enabled {
            Some(log_archiver::LOKI_STREAM)
        } else {
            self.enabled.then_some(log_archiver::S3_STREAM)
        }
    }
}

/// Whether Loki, rather than S3, is the archive that `/logs/v2` reads.
pub fn loki_is_archive() -> bool {
    LOG_ARCHIVE_CONFIG
        .get()
        .is_some_and(|config| config.loki_enabled)
}

pub fn env_bool(name: &str, default: bool) -> Result<bool, String> {
    match std::env::var(name) {
        Ok(value) => match value.trim().to_ascii_lowercase().as_str() {
            "true" | "1" | "yes" | "on" => Ok(true),
            "false" | "0" | "no" | "off" => Ok(false),
            _ => Err(format!("{name} must be true or false")),
        },
        Err(_) => Ok(default),
    }
}

pub fn log_archive_config() -> Result<LogArchiveConfig, String> {
    Ok(LogArchiveConfig {
        // Archival is opt-in. Enabling a producer without deploying the consumer used to create
        // an unbounded Redis stream, so rollout must be an explicit operational decision.
        enabled: env_bool("IMMORTAL_LOG_ARCHIVE_ENABLED", false)?,
        loki_enabled: env_bool("IMMORTAL_LOG_LOKI_ENABLED", false)?,
        shards: required_limit("IMMORTAL_LOG_ARCHIVE_SHARDS", DEFAULT_LOG_ARCHIVE_SHARDS)?,
        max_records_per_shard: required_limit(
            "IMMORTAL_LOG_ARCHIVE_MAX_RECORDS_PER_SHARD",
            DEFAULT_LOG_ARCHIVE_MAX_RECORDS_PER_SHARD,
        )?,
    })
}

pub fn required_limit(name: &str, default: usize) -> Result<usize, String> {
    let value = std::env::var(name).ok().map_or(Ok(default), |value| {
        value
            .parse::<usize>()
            .map_err(|_| format!("{name} must be a positive integer"))
    })?;
    if value == 0 {
        return Err(format!("{name} must be greater than zero"));
    }
    Ok(value)
}

pub fn server_log_limits() -> Result<ServerLogLimits, String> {
    let limits = ServerLogLimits {
        records: required_limit(
            "IMMORTAL_SERVER_LOG_MAX_RECORDS",
            DEFAULT_SERVER_LOG_MAX_RECORDS,
        )?,
        bytes: required_limit(
            "IMMORTAL_SERVER_LOG_MAX_BYTES",
            DEFAULT_SERVER_LOG_MAX_BYTES,
        )?,
        record_bytes: required_limit(
            "IMMORTAL_SERVER_LOG_MAX_RECORD_BYTES",
            DEFAULT_SERVER_LOG_MAX_RECORD_BYTES,
        )?,
        per_worker_bytes: required_limit(
            "IMMORTAL_SERVER_LOG_MAX_BYTES_PER_WORKER",
            8 * 1024 * 1024,
        )?,
    };
    if limits.record_bytes > limits.bytes || limits.per_worker_bytes > limits.bytes {
        return Err("server log byte limits must not exceed IMMORTAL_SERVER_LOG_MAX_BYTES".into());
    }
    Ok(limits)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loki_replaces_s3_as_the_archive_destination() {
        let stream = |enabled, loki_enabled| {
            LogArchiveConfig {
                enabled,
                loki_enabled,
                shards: 32,
                max_records_per_shard: 1,
            }
            .stream()
        };
        assert_eq!(stream(false, false), None);
        assert_eq!(stream(true, false), Some(log_archiver::S3_STREAM));
        assert_eq!(stream(false, true), Some(log_archiver::LOKI_STREAM));
        assert_eq!(stream(true, true), Some(log_archiver::LOKI_STREAM));
    }
}
