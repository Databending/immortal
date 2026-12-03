use bb8_redis::{bb8, RedisConnectionManager};
use chrono::{DateTime, Utc};
use redis::streams::{StreamAutoClaimOptions, StreamAutoClaimReply, StreamId, StreamMaxlen};
use redis::{AsyncCommands, Script};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::mpsc;
use uuid::Uuid;

const EVENT_STREAM: &str = "immortal:alerts:events:v1";
const INVALID_EVENT_STREAM: &str = "immortal:alerts:events:invalid:v1";
const FIRING_INDEX: &str = "immortal:alerts:index:status:firing:v1";
const EVALUATOR_GROUP: &str = "immortal-alert-evaluators-v1";
const INSTANCE_PREFIX: &str = "immortal:alerts:instance:v1:";
const PROCESSED_PREFIX: &str = "immortal:alerts:processed:v1:";
const EVENT_STREAM_MAX_LEN: usize = 100_000;
const INVALID_STREAM_MAX_LEN: usize = 10_000;
const LOCAL_EVENT_CAPACITY: usize = 1_024;
const MAX_EVENT_BYTES: usize = 16 * 1024;
const PROCESSED_EVENT_TTL_SECONDS: usize = 7 * 24 * 60 * 60;
const CLAIM_IDLE_MS: usize = 60_000;
const READ_BATCH_SIZE: usize = 100;
const DEFAULT_LIST_LIMIT: usize = 100;
const MAX_LIST_LIMIT: usize = 500;

pub const ACTIVITY_TIMEOUT_RULE_KEY: &str = "builtin.activity_forced_timeout.v1";

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AlertEventKind {
    ActivityTimedOut,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AlertSource {
    Watchdog,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AlertResource {
    Activity {
        workflow_id: String,
        activity_id: String,
        run_id: String,
    },
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AlertSeverity {
    Critical,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AlertStatus {
    Firing,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct AlertEventV1 {
    pub event_id: Uuid,
    pub occurred_at: DateTime<Utc>,
    pub observed_at: DateTime<Utc>,
    pub source: AlertSource,
    pub kind: AlertEventKind,
    pub tenant: String,
    pub resource: AlertResource,
    pub summary: String,
    pub attributes: BTreeMap<String, String>,
}

impl AlertEventV1 {
    pub fn activity_timed_out(
        workflow_id: String,
        activity_id: String,
        run_id: String,
        worker_instance_id: Uuid,
        reason: &str,
    ) -> Self {
        let now = Utc::now();
        let summary = format!("Activity {activity_id} timed out in workflow {workflow_id}");
        Self {
            event_id: Uuid::new_v4(),
            occurred_at: now,
            observed_at: now,
            source: AlertSource::Watchdog,
            kind: AlertEventKind::ActivityTimedOut,
            tenant: "default".to_string(),
            resource: AlertResource::Activity {
                workflow_id,
                activity_id,
                run_id,
            },
            summary,
            attributes: BTreeMap::from([
                ("reason".to_string(), reason.to_string()),
                (
                    "worker_instance_id".to_string(),
                    worker_instance_id.to_string(),
                ),
            ]),
        }
    }

    fn fingerprint(&self) -> String {
        let identity = match &self.resource {
            AlertResource::Activity {
                workflow_id,
                activity_id,
                ..
            } => format!("{workflow_id}:{activity_id}"),
        };
        blake3::hash(format!("{ACTIVITY_TIMEOUT_RULE_KEY}:{}:{identity}", self.tenant).as_bytes())
            .to_hex()
            .to_string()
    }
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct AlertInstanceV1 {
    pub alert_id: String,
    pub fingerprint: String,
    pub rule_key: String,
    pub severity: AlertSeverity,
    pub status: AlertStatus,
    pub tenant: String,
    pub resource: AlertResource,
    pub summary: String,
    pub first_seen_at: DateTime<Utc>,
    pub last_seen_at: DateTime<Utc>,
    pub occurrence_count: u64,
    pub last_event_id: Uuid,
}

impl AlertInstanceV1 {
    fn from_redis(fields: HashMap<String, String>) -> anyhow::Result<Self> {
        Ok(Self {
            alert_id: required(&fields, "alert_id")?.to_string(),
            fingerprint: required(&fields, "fingerprint")?.to_string(),
            rule_key: required(&fields, "rule_key")?.to_string(),
            severity: serde_json::from_str(required(&fields, "severity")?)?,
            status: serde_json::from_str(required(&fields, "status")?)?,
            tenant: required(&fields, "tenant")?.to_string(),
            resource: serde_json::from_str(required(&fields, "resource")?)?,
            summary: required(&fields, "summary")?.to_string(),
            first_seen_at: required(&fields, "first_seen_at")?.parse()?,
            last_seen_at: required(&fields, "last_seen_at")?.parse()?,
            occurrence_count: required(&fields, "occurrence_count")?.parse()?,
            last_event_id: required(&fields, "last_event_id")?.parse()?,
        })
    }
}

fn required<'a>(fields: &'a HashMap<String, String>, name: &str) -> anyhow::Result<&'a str> {
    fields
        .get(name)
        .map(String::as_str)
        .ok_or_else(|| anyhow::anyhow!("alert instance is missing {name}"))
}

#[derive(Debug, Default)]
struct AlertingMetrics {
    accepted: AtomicU64,
    local_dropped: AtomicU64,
    persisted: AtomicU64,
    evaluated: AtomicU64,
    duplicate_events: AtomicU64,
    invalid_events: AtomicU64,
    writer_failures: AtomicU64,
    evaluator_failures: AtomicU64,
}

#[derive(Debug, Serialize)]
pub struct AlertingMetricsSnapshot {
    accepted: u64,
    local_dropped: u64,
    persisted: u64,
    evaluated: u64,
    duplicate_events: u64,
    invalid_events: u64,
    writer_failures: u64,
    evaluator_failures: u64,
}

impl AlertingMetrics {
    fn snapshot(&self) -> AlertingMetricsSnapshot {
        AlertingMetricsSnapshot {
            accepted: self.accepted.load(Ordering::Relaxed),
            local_dropped: self.local_dropped.load(Ordering::Relaxed),
            persisted: self.persisted.load(Ordering::Relaxed),
            evaluated: self.evaluated.load(Ordering::Relaxed),
            duplicate_events: self.duplicate_events.load(Ordering::Relaxed),
            invalid_events: self.invalid_events.load(Ordering::Relaxed),
            writer_failures: self.writer_failures.load(Ordering::Relaxed),
            evaluator_failures: self.evaluator_failures.load(Ordering::Relaxed),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Alerting {
    event_tx: mpsc::Sender<AlertEventV1>,
    metrics: Arc<AlertingMetrics>,
}

impl Alerting {
    pub fn start(pool: bb8::Pool<RedisConnectionManager>) -> Self {
        let (event_tx, event_rx) = mpsc::channel(LOCAL_EVENT_CAPACITY);
        let metrics = Arc::new(AlertingMetrics::default());
        tokio::spawn(event_writer(pool.clone(), event_rx, Arc::clone(&metrics)));
        tokio::spawn(evaluator_forever(pool, Arc::clone(&metrics)));
        Self { event_tx, metrics }
    }

    pub fn emit(&self, event: AlertEventV1) {
        match serde_json::to_vec(&event) {
            Ok(encoded) if encoded.len() <= MAX_EVENT_BYTES => {
                match self.event_tx.try_send(event) {
                    Ok(()) => {
                        self.metrics.accepted.fetch_add(1, Ordering::Relaxed);
                    }
                    Err(error) => {
                        self.metrics.local_dropped.fetch_add(1, Ordering::Relaxed);
                        tracing::error!("alert event local handoff is full or closed: {error}");
                    }
                }
            }
            Ok(encoded) => {
                self.metrics.local_dropped.fetch_add(1, Ordering::Relaxed);
                tracing::error!(
                    bytes = encoded.len(),
                    max_bytes = MAX_EVENT_BYTES,
                    "alert event exceeded maximum size"
                );
            }
            Err(error) => {
                self.metrics.local_dropped.fetch_add(1, Ordering::Relaxed);
                tracing::error!("unable to encode alert event: {error}");
            }
        }
    }

    pub fn metrics(&self) -> AlertingMetricsSnapshot {
        self.metrics.snapshot()
    }
}

async fn event_writer(
    pool: bb8::Pool<RedisConnectionManager>,
    mut event_rx: mpsc::Receiver<AlertEventV1>,
    metrics: Arc<AlertingMetrics>,
) {
    while let Some(event) = event_rx.recv().await {
        let payload = match serde_json::to_string(&event) {
            Ok(payload) => payload,
            Err(error) => {
                metrics.local_dropped.fetch_add(1, Ordering::Relaxed);
                tracing::error!("unable to encode accepted alert event: {error}");
                continue;
            }
        };
        let mut failures = 0u32;
        loop {
            let result = async {
                let mut connection = pool.get().await?;
                connection
                    .xadd_maxlen::<_, _, _, _, ()>(
                        EVENT_STREAM,
                        StreamMaxlen::Approx(EVENT_STREAM_MAX_LEN),
                        "*",
                        &[("payload", payload.as_str())],
                    )
                    .await?;
                Ok::<_, anyhow::Error>(())
            }
            .await;
            match result {
                Ok(()) => {
                    metrics.persisted.fetch_add(1, Ordering::Relaxed);
                    break;
                }
                Err(error) => {
                    failures = failures.saturating_add(1);
                    metrics.writer_failures.fetch_add(1, Ordering::Relaxed);
                    let delay = retry_delay(failures);
                    tracing::error!(
                        "alert event persistence failed: {error:#}; retrying in {delay:?}"
                    );
                    tokio::time::sleep(delay).await;
                }
            }
        }
    }
}

async fn evaluator_forever(pool: bb8::Pool<RedisConnectionManager>, metrics: Arc<AlertingMetrics>) {
    let consumer = format!("server-{}", Uuid::new_v4());
    let mut failures = 0u32;
    loop {
        let result = evaluator_session(&pool, &consumer, &metrics).await;
        failures = failures.saturating_add(1);
        metrics.evaluator_failures.fetch_add(1, Ordering::Relaxed);
        let delay = retry_delay(failures);
        tracing::error!("alert evaluator stopped: {result:#?}; restarting in {delay:?}");
        tokio::time::sleep(delay).await;
    }
}

async fn evaluator_session(
    pool: &bb8::Pool<RedisConnectionManager>,
    consumer: &str,
    metrics: &AlertingMetrics,
) -> anyhow::Result<()> {
    let mut connection = pool.get().await?;
    ensure_consumer_group(&mut connection).await?;
    loop {
        let reclaimed: StreamAutoClaimReply = connection
            .xautoclaim_options(
                EVENT_STREAM,
                EVALUATOR_GROUP,
                consumer,
                CLAIM_IDLE_MS,
                "0-0",
                StreamAutoClaimOptions::default().count(READ_BATCH_SIZE),
            )
            .await?;
        evaluate_entries(&mut connection, reclaimed.claimed, metrics).await?;

        let options = redis::streams::StreamReadOptions::default()
            .group(EVALUATOR_GROUP, consumer)
            .count(READ_BATCH_SIZE)
            .block(1_000);
        let reply: redis::streams::StreamReadReply = connection
            .xread_options(&[EVENT_STREAM], &[">"], &options)
            .await?;
        let entries = reply.keys.into_iter().flat_map(|key| key.ids).collect();
        evaluate_entries(&mut connection, entries, metrics).await?;
    }
}

async fn ensure_consumer_group(
    connection: &mut redis::aio::MultiplexedConnection,
) -> anyhow::Result<()> {
    let result: redis::RedisResult<()> = redis::cmd("XGROUP")
        .arg("CREATE")
        .arg(EVENT_STREAM)
        .arg(EVALUATOR_GROUP)
        .arg("0")
        .arg("MKSTREAM")
        .query_async(connection)
        .await;
    if let Err(error) = result {
        if !error.to_string().contains("BUSYGROUP") {
            return Err(error.into());
        }
    }
    Ok(())
}

async fn evaluate_entries(
    connection: &mut redis::aio::MultiplexedConnection,
    entries: Vec<StreamId>,
    metrics: &AlertingMetrics,
) -> anyhow::Result<()> {
    for entry in entries {
        let payload = entry
            .map
            .get("payload")
            .and_then(|value| redis::from_redis_value::<String>(value).ok());
        let Some(payload) = payload else {
            dead_letter(connection, &entry, "missing payload").await?;
            metrics.invalid_events.fetch_add(1, Ordering::Relaxed);
            continue;
        };
        let event = match serde_json::from_str::<AlertEventV1>(&payload) {
            Ok(event) => event,
            Err(error) => {
                dead_letter(connection, &entry, &format!("invalid payload: {error}")).await?;
                metrics.invalid_events.fetch_add(1, Ordering::Relaxed);
                continue;
            }
        };
        match apply_event(connection, &event).await? {
            ApplyResult::Applied => {
                metrics.evaluated.fetch_add(1, Ordering::Relaxed);
            }
            ApplyResult::Duplicate => {
                metrics.duplicate_events.fetch_add(1, Ordering::Relaxed);
            }
        }
        let _: usize = connection
            .xack(EVENT_STREAM, EVALUATOR_GROUP, &[entry.id.as_str()])
            .await?;
    }
    Ok(())
}

enum ApplyResult {
    Applied,
    Duplicate,
}

async fn apply_event(
    connection: &mut redis::aio::MultiplexedConnection,
    event: &AlertEventV1,
) -> anyhow::Result<ApplyResult> {
    let fingerprint = event.fingerprint();
    let alert_id = fingerprint.clone();
    let instance_key = format!("{INSTANCE_PREFIX}{alert_id}");
    let processed_key = format!("{PROCESSED_PREFIX}{}", event.event_id);
    let resource = serde_json::to_string(&event.resource)?;
    let severity = serde_json::to_string(&AlertSeverity::Critical)?;
    let status = serde_json::to_string(&AlertStatus::Firing)?;
    let observed_at = event.observed_at.to_rfc3339();
    let observed_at_ms = event.observed_at.timestamp_millis();

    let script = Script::new(
        r#"
        if redis.call('SET', KEYS[1], '1', 'NX', 'EX', ARGV[1]) == false then
            return 0
        end
        if redis.call('EXISTS', KEYS[2]) == 0 then
            redis.call('HSET', KEYS[2],
                'alert_id', ARGV[2],
                'fingerprint', ARGV[3],
                'rule_key', ARGV[4],
                'severity', ARGV[5],
                'status', ARGV[6],
                'tenant', ARGV[7],
                'resource', ARGV[8],
                'summary', ARGV[9],
                'first_seen_at', ARGV[10],
                'last_seen_at', ARGV[10],
                'occurrence_count', 1,
                'last_event_id', ARGV[11])
        else
            redis.call('HSET', KEYS[2],
                'last_seen_at', ARGV[10],
                'summary', ARGV[9],
                'last_event_id', ARGV[11])
            redis.call('HINCRBY', KEYS[2], 'occurrence_count', 1)
        end
        redis.call('ZADD', KEYS[3], ARGV[12], ARGV[2])
        return 1
        "#,
    );
    let result: i32 = script
        .key(processed_key)
        .key(instance_key)
        .key(FIRING_INDEX)
        .arg(PROCESSED_EVENT_TTL_SECONDS)
        .arg(&alert_id)
        .arg(&fingerprint)
        .arg(ACTIVITY_TIMEOUT_RULE_KEY)
        .arg(severity)
        .arg(status)
        .arg(&event.tenant)
        .arg(resource)
        .arg(&event.summary)
        .arg(observed_at)
        .arg(event.event_id.to_string())
        .arg(observed_at_ms)
        .invoke_async(connection)
        .await?;
    Ok(if result == 0 {
        ApplyResult::Duplicate
    } else {
        ApplyResult::Applied
    })
}

async fn dead_letter(
    connection: &mut redis::aio::MultiplexedConnection,
    entry: &StreamId,
    reason: &str,
) -> anyhow::Result<()> {
    connection
        .xadd_maxlen::<_, _, _, _, ()>(
            INVALID_EVENT_STREAM,
            StreamMaxlen::Approx(INVALID_STREAM_MAX_LEN),
            "*",
            &[
                ("source_id", entry.id.as_str()),
                ("reason", reason),
                ("entry", &format!("{:?}", entry.map)),
            ],
        )
        .await?;
    let _: usize = connection
        .xack(EVENT_STREAM, EVALUATOR_GROUP, &[entry.id.as_str()])
        .await?;
    Ok(())
}

fn retry_delay(failures: u32) -> Duration {
    let exponent = failures.saturating_sub(1).min(6);
    let base_ms = 250u64.saturating_mul(1u64 << exponent).min(30_000);
    Duration::from_millis(base_ms.saturating_add(rand::random_range(0..=250)))
}

pub async fn list_firing(
    pool: &bb8::Pool<RedisConnectionManager>,
    limit: Option<usize>,
) -> anyhow::Result<Vec<AlertInstanceV1>> {
    let limit = limit.unwrap_or(DEFAULT_LIST_LIMIT).clamp(1, MAX_LIST_LIMIT);
    let mut connection = pool.get().await?;
    let ids: Vec<String> = connection
        .zrevrange(FIRING_INDEX, 0, limit as isize - 1)
        .await?;
    let mut alerts = Vec::with_capacity(ids.len());
    for id in ids {
        let fields: HashMap<String, String> =
            connection.hgetall(format!("{INSTANCE_PREFIX}{id}")).await?;
        if fields.is_empty() {
            tracing::warn!(alert_id = id, "alert index points to a missing instance");
            continue;
        }
        alerts.push(AlertInstanceV1::from_redis(fields)?);
    }
    Ok(alerts)
}

#[cfg(test)]
mod test;
