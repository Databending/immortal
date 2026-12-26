//! Worker log ingestion: size accounting, budget enforcement, archive envelopes and the
//! Redis persist path.
//!
//! Called from `crate::grpc`, which is why it is here and not in the `server` binary.
//! See `docs/http-port-prerequisites.md` item 2.1.


use crate::log_archiver;
use crate::logging_state::*;
use regex::Regex;
use chrono::DateTime;
use chrono::Utc;
use redis::streams::StreamMaxlen;
use redis::AsyncCommands;
use bb8_redis::{bb8, RedisConnectionManager};
use immortal_lib::immortal::ActivityResultV1;
use simd_json::OwnedValue;
use std::collections::HashMap;
use std::sync::atomic::Ordering;
use tracing::error;
use uuid::Uuid;
use crate::worker_state::*;
use crate::immortal_ttl;
use crate::utils::log::HOT_LOG_LINES;
use serde::Serialize;

pub fn log_size(log: &immortal_lib::immortal::Log) -> usize {
    log.message.len()
        + log.workflow_id.len()
        + log.activity_id.as_ref().map_or(0, String::len)
        + log.activity_run_id.as_ref().map_or(0, String::len)
        + log.metadata.as_ref().map_or(0, Vec::len)
        + 128 // protobuf and queue bookkeeping allowance
}

pub fn archive_shard(workflow_id: &str) -> usize {
    let shards = LOG_ARCHIVE_CONFIG
        .get()
        .map_or(DEFAULT_LOG_ARCHIVE_SHARDS, |config| config.shards);
    // The shard count is an operator-managed archive version setting. Blake3 makes the mapping
    // stable across server processes (unlike a randomly-seeded map hasher).
    let hash = blake3::hash(workflow_id.as_bytes());
    u32::from_be_bytes(hash.as_bytes()[..4].try_into().expect("four bytes")) as usize % shards
}

#[derive(Serialize)]
pub struct ArchiveLogEnvelope {
    pub schema_version: u8,
    pub event_id: String,
    pub namespace: String,
    pub workflow_id: String,
    pub workflow_epoch: Option<u64>,
    pub activity_id: Option<String>,
    pub activity_run_id: Option<String>,
    pub task_queue: Option<String>,
    pub worker_id: Option<String>,
    pub worker_instance_id: String,
    pub source_server_id: String,
    pub level: String,
    pub message: String,
    pub metadata: Option<serde_json::Value>,
    pub emitted_at: String,
    pub ingested_at: String,
}

pub struct PendingLog {
    pub log: immortal_lib::immortal::Log,
    pub workflow_epoch: Option<u64>,
    pub worker_id: String,
    pub task_queue: String,
}

/// Update the activity clock only when the signal belongs to the current assignment and run.
/// This deliberately contains no persistence work: storage health is not activity liveness.
pub fn refresh_activity_heartbeat(
    activities: &mut HashMap<
        String,
        Box<(
            Uuid,
            Vec<tokio::sync::oneshot::Sender<ActivityResultV1>>,
            RunningProperties<ActivityProperties>,
        )>,
    >,
    source_worker: Uuid,
    activity_id: &str,
    workflow_id: &str,
    activity_run_id: &str,
    workflow_epoch: Option<u64>,
) -> Option<u64> {
    let Some(activity) = activities.get_mut(activity_id) else {
        return None;
    };
    let properties = &mut activity.2;
    let additional = &mut properties.additional_properties;
    if activity.0 != source_worker
        || additional.workflow_id != workflow_id
        || additional.latest_run_id != activity_run_id
        || workflow_epoch.is_some_and(|epoch| additional.workflow_epoch != epoch)
    {
        return None;
    }

    additional.last_heartbeat = Utc::now();
    LOGGING_METRICS
        .progress_accepted
        .fetch_add(1, Ordering::Relaxed);
    if matches!(properties.kill_state, KillState::Suspected { .. }) {
        properties.kill_state = KillState::Healthy;
    }
    Some(additional.workflow_epoch)
}

pub async fn persist_log(
    redis_pool: bb8::Pool<RedisConnectionManager>,
    mut pending: PendingLog,
    source_worker_id: Uuid,
) {
    LOGGING_METRICS
        .persist_attempted
        .fetch_add(1, Ordering::Relaxed);
    let log = &mut pending.log;
    let Some(when_dt) = DateTime::from_timestamp(log.when, 0) else {
        return;
    };
    // RFC3339 is lexicographically sortable, which lets the tiered reader use the same
    // `(emitted_at, event_id)` ordering tuple for Redis and S3 records.
    let when = when_dt.to_rfc3339();
    let level = match log.level() {
        immortal_lib::immortal::Level::Info => "info",
        immortal_lib::immortal::Level::Warn => "warn",
        immortal_lib::immortal::Level::Error => "error",
        immortal_lib::immortal::Level::Debug => "debug",
        immortal_lib::immortal::Level::Trace => "trace",
    }
    .to_string();
    let mut items = vec![
        ("message", log.message.as_str()),
        ("when", &when),
        ("level", &level),
    ];
    let metadata = log.metadata.as_mut().and_then(|bytes| {
        simd_json::from_slice::<OwnedValue>(bytes)
            .ok()
            .and_then(|json| simd_json::to_string(&json).ok())
    });
    if let Some(metadata) = metadata.as_ref() {
        items.push(("metadata", metadata));
    }
    if let Some(activity_id) = log.activity_id.as_deref() {
        items.push(("activity_id", activity_id));
    }
    if let Some(activity_run_id) = log.activity_run_id.as_deref() {
        items.push(("activity_run_id", activity_run_id));
    }

    let event_id = log
        .event_id
        .clone()
        .unwrap_or_else(|| Uuid::new_v4().to_string());
    items.push(("event_id", &event_id));
    let archive_config = *LOG_ARCHIVE_CONFIG
        .get()
        .expect("log archive configuration initialized at startup");
    let archive_stream = archive_config.stream();
    let archive_payload = archive_stream.map(|_| serde_json::to_string(&ArchiveLogEnvelope {
        schema_version: 1,
        event_id: event_id.clone(),
        namespace: std::env::var("IMMORTAL_NAMESPACE").unwrap_or_else(|_| "default".into()),
        workflow_id: log.workflow_id.clone(),
        workflow_epoch: pending.workflow_epoch,
        activity_id: log.activity_id.clone(),
        activity_run_id: log.activity_run_id.clone(),
        task_queue: (!pending.task_queue.is_empty()).then_some(pending.task_queue),
        worker_id: (!pending.worker_id.is_empty()).then_some(pending.worker_id),
        worker_instance_id: source_worker_id.to_string(),
        source_server_id: std::env::var("IMMORTAL_SERVER_ID").unwrap_or_else(|_| "unknown".into()),
        level: level.clone(),
        message: log.message.clone(),
        metadata: metadata
            .as_deref()
            .and_then(|value| serde_json::from_str(value).ok()),
        emitted_at: when.clone(),
        ingested_at: Utc::now().to_rfc3339(),
    }));
    let archive_payload = match archive_payload.transpose() {
        Ok(payload) => payload,
        Err(error) => {
            error!("Unable to encode archive log envelope: {error}");
            return;
        }
    };

    let result = tokio::time::timeout(LOG_PERSIST_TIMEOUT, async {
        match redis_pool.get().await {
            Ok(mut connection) => {
                let key = format!("immortal:logs:{}", log.workflow_id);
                if let Some((archive_stream, archive_payload)) =
                    archive_stream.zip(archive_payload.as_ref())
                {
                    let archive_key = log_archiver::archive_key(
                        archive_stream,
                        archive_config.shards,
                        archive_shard(&log.workflow_id),
                    );
                    // The hard MAXLEN is a safety ceiling, not normal retention. Operators must
                    // alert well before it is reached because trimming an unarchived entry loses
                    // that archive copy. It nevertheless prevents Redis memory from exploding.
                    if let Err(error) = connection
                        .xadd_maxlen::<_, &str, &str, _, ()>(
                            &archive_key,
                            StreamMaxlen::Approx(archive_config.max_records_per_shard),
                            "*",
                            &[("event_id", &event_id), ("payload", archive_payload)],
                        )
                        .await
                    {
                        error!("Error appending worker log to archive stream: {error}");
                        return;
                    }
                    LOGGING_METRICS
                        .archive_appended
                        .fetch_add(1, Ordering::Relaxed);
                }
                if let Err(error) = connection
                    .xadd_maxlen::<_, &str, &str, _, ()>(
                        &key,
                        StreamMaxlen::Approx(HOT_LOG_LINES),
                        "*",
                        &items,
                    )
                    .await
                {
                    error!("Error appending worker log: {error}");
                    return;
                }
                if let Err(error) = connection.expire::<&str, ()>(&key, immortal_ttl()).await {
                    error!("Error setting worker log expiry: {error}");
                }
            }
            Err(error) => error!("Error getting Redis connection for worker log: {error}"),
        }
    })
    .await;
    if result.is_err() {
        error!(
            "Timed out persisting worker log after {:?}",
            LOG_PERSIST_TIMEOUT
        );
        LOGGING_METRICS.persist_timed_out.fetch_add(1, Ordering::Relaxed);
    }
}

pub fn matches_any(patterns: &[String], input: &str) -> bool {
    for pattern in patterns {
        let re = Regex::new(pattern).expect("Invalid regex pattern");
        if re.is_match(input) {
            return true;
        }
    }
    false
}

// These tests moved here with `refresh_activity_heartbeat`: they exercise it, and it is no
// longer in the `server` binary.
#[cfg(test)]
mod logging_liveness_tests {
    use super::*;
    use chrono::Duration;

    fn activity_map(
        worker: Uuid,
        kill_state: KillState,
    ) -> HashMap<
        String,
        Box<(
            Uuid,
            Vec<tokio::sync::oneshot::Sender<ActivityResultV1>>,
            RunningProperties<ActivityProperties>,
        )>,
    > {
        let old = Utc::now() - Duration::minutes(5);
        HashMap::from([(
            "activity".to_string(),
            Box::new((
                worker,
                vec![],
                RunningProperties {
                    start: old,
                    timeout: Utc::now() + Duration::minutes(5),
                    kill_state,
                    heartbeat_timeout: Duration::seconds(30),
                    max_duration: Duration::minutes(10),
                    worker_id: "worker".into(),
                    worker_instance_id: worker,
                    additional_properties: ActivityProperties {
                        workflow_id: "workflow".into(),
                        latest_run_id: "run".into(),
                        index: 0,
                        last_heartbeat: old,
                        scheduled: old,
                        latest_run_start: Some(old),
                        workflow_epoch: 7,
                    },
                },
            )),
        )])
    }

    #[test]
    fn current_progress_uses_server_time_and_clears_suspected() {
        let worker = Uuid::new_v4();
        let first_seen = Utc::now() - Duration::seconds(5);
        let mut activities = activity_map(
            worker,
            KillState::Suspected {
                first_seen,
                attempts: 2,
            },
        );
        let before = Utc::now();
        assert_eq!(
            refresh_activity_heartbeat(
                &mut activities,
                worker,
                "activity",
                "workflow",
                "run",
                Some(7),
            ),
            Some(7)
        );
        let activity = activities.get("activity").unwrap();
        assert!(activity.2.additional_properties.last_heartbeat >= before);
        assert!(matches!(activity.2.kill_state, KillState::Healthy));
    }

    #[test]
    fn stale_or_misattributed_progress_never_refreshes_liveness() {
        let worker = Uuid::new_v4();
        for (source, activity_id, workflow_id, run_id, epoch) in [
            (Uuid::new_v4(), "activity", "workflow", "run", Some(7)),
            (worker, "missing", "workflow", "run", Some(7)),
            (worker, "activity", "other", "run", Some(7)),
            (worker, "activity", "workflow", "stale", Some(7)),
            (worker, "activity", "workflow", "run", Some(8)),
        ] {
            let mut activities = activity_map(worker, KillState::Healthy);
            let old = activities["activity"].2.additional_properties.last_heartbeat;
            assert_eq!(
                refresh_activity_heartbeat(
                    &mut activities,
                    source,
                    activity_id,
                    workflow_id,
                    run_id,
                    epoch,
                ),
                None
            );
            assert_eq!(
                activities["activity"].2.additional_properties.last_heartbeat,
                old
            );
        }
    }

    #[test]
    fn log_progress_may_omit_epoch_but_still_requires_current_run() {
        let worker = Uuid::new_v4();
        let mut activities = activity_map(worker, KillState::Healthy);
        assert_eq!(
            refresh_activity_heartbeat(
                &mut activities,
                worker,
                "activity",
                "workflow",
                "run",
                None,
            ),
            Some(7)
        );
        activities.remove("activity");
        assert_eq!(
            refresh_activity_heartbeat(
                &mut activities,
                worker,
                "activity",
                "workflow",
                "run",
                None,
            ),
            None
        );
    }
}
