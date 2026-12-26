use flate2::read::GzDecoder;
use redis::{
    aio::MultiplexedConnection,
    streams::{StreamId, StreamRangeReply},
    AsyncCommands,
};
use bb8_redis::{bb8, RedisConnectionManager};
use s3::{creds::Credentials, Bucket, Region};
use simd_json::OwnedValue;
use std::collections::HashSet;
use std::io::Read;
use std::sync::OnceLock;
use std::time::Duration;

use crate::loki::{LogPosition, LokiClient};
use crate::ws::{FetchLogs, FetchWorkflowLogs};
use simd_json::prelude::{ValueAsMutObject, ValueAsScalar, ValueObjectAccess};

/// About how many of a workflow's newest lines Redis keeps. A trimmed stream is never shorter.
pub const HOT_LOG_LINES: usize = 1_000;

static ARCHIVE_BUCKET: OnceLock<Result<Box<Bucket>, String>> = OnceLock::new();

fn archive_bucket() -> anyhow::Result<Option<&'static Bucket>> {
    let Ok(bucket_name) = std::env::var("IMMORTAL_LOG_S3_BUCKET") else {
        return Ok(None);
    };
    let bucket = ARCHIVE_BUCKET.get_or_init(|| {
        let region: Region = std::env::var("IMMORTAL_LOG_S3_REGION")
            .unwrap_or_else(|_| "us-east-1".into())
            .parse()
            .map_err(|error| format!("invalid S3 region: {error}"))?;
        let credentials = Credentials::default().map_err(|error| error.to_string())?;
        Bucket::new(&bucket_name, region, credentials).map_err(|error| error.to_string())
    });
    match bucket {
        Ok(bucket) => Ok(Some(bucket.as_ref())),
        Err(error) => anyhow::bail!("unable to initialize S3 archive client: {error}"),
    }
}

pub async fn fetch_log_history_from_redis(
    fetch_logs: &FetchLogs,
    con: &mut MultiplexedConnection,
    // immortal_service: &Arc<ImmortalService>,
    limit: &Option<i32>,
    cursor: &Option<String>,
) -> anyhow::Result<Vec<simd_json::value::OwnedValue>> {
    let mut logs = vec![];
    match fetch_logs {
        FetchLogs::Workflow(ref workflow) => {
            let limit = limit.unwrap_or(100).max(0) as usize;
            // The limit counts matching lines. Applied before the filter, it would hide an
            // activity whose lines are older than the newest `limit` of the whole workflow.
            let filtered = workflow.activity_id.is_some() || workflow.run_id.is_some();
            let count = if filtered { HOT_LOG_LINES * 10 } else { limit };
            let srr: StreamRangeReply = con
                .xrevrange_count(
                    format!("immortal:logs:{}", workflow.workflow_id),
                    cursor.clone().unwrap_or("+".to_string()),
                    "-",
                    count,
                )
                .await?;
            // for StreamKey { key: _, ids } in srr.ids {
            for StreamId { id, map } in srr.ids {
                if logs.len() >= limit {
                    break;
                }
                let mut parsed_map = simd_json::json!({
                    "id": id.clone()
                });

                if let Some(activity_id) = &workflow.activity_id {
                    if let Some(log_activity_id) = map.get("activity_id") {
                        if let redis::Value::BulkString(bytes) = log_activity_id.clone() {
                            let log_activity_id: String = String::from_utf8(bytes).unwrap();
                            if *activity_id != log_activity_id {
                                continue;
                            }
                        }
                    } else {
                        continue;
                    }
                }
                if let Some(activity_run_id) = &workflow.run_id {
                    if let Some(log_activity_id) = map.get("activity_run_id") {
                        if let redis::Value::BulkString(bytes) = log_activity_id.clone() {
                            let log_activity_id: String = String::from_utf8(bytes).unwrap();
                            if *activity_run_id != log_activity_id {
                                continue;
                            }
                        }
                    } else {
                        continue;
                    }
                }
                for (n, s) in map.clone() {
                    if let redis::Value::BulkString(mut bytes) = s {
                        if n == "metadata" {
                            parsed_map
                                .as_object_mut() // Get a mutable reference to the underlying Map
                                .unwrap() // Panics if not an object, which we've initialized it to be
                                .insert(
                                    n.to_owned(), // Convert String n to OwnedValue::String for the key, or use n.as_str()
                                    simd_json::from_slice(&mut bytes)
                                        .unwrap_or(OwnedValue::default()),
                                );
                        } else {
                            parsed_map.as_object_mut().unwrap().insert(
                                n.to_owned(), // Convert String n to OwnedValue::String for the key
                                OwnedValue::String(String::from_utf8(bytes)?),
                            );
                        }
                    }
                }
                logs.push(parsed_map);
            }
            // }
        }
        FetchLogs::Worker(ref _worker_ids) => {
            // let workflows = immortal_service
            //     .history
            //     .get_workflows(Some(1000), Some(0), None, Some(worker_ids.to_vec()))
            //     .await
            //     .unwrap();
            // let workflow_ids = workflows
            //     .iter()
            //     .map(|f| match f {
            //         WorkflowHistoryVersion::V1(v1) => v1.workflow_id.clone(),
            //     })
            //     .collect::<Vec<_>>();
            // merge_last_ids(last_ids, &workflow_ids);
            // let srr: StreamReadReply = con
            //     .xread_options(
            //         &workflow_ids
            //             .iter()
            //             .map(|f| format!("immortal:logs:{}", f))
            //             .collect::<Vec<_>>(),
            //         &sort_last_ids(&last_ids, &workflow_ids),
            //         &opts,
            //     )
            //     .await
            //     .expect("read");
            // for StreamKey { key, ids } in srr.keys {
            //     for StreamId { id, map } in ids {
            //         let key_id = key.split("immortal:logs:").collect::<Vec<_>>();
            //         let key_id = key_id.get(1).unwrap();
            //         if let Some(last_id) = last_ids.get_mut(&key_id.to_string()) {
            //             *last_id = id.clone();
            //         }
            //         // last_ids.get_mut("key") = id.clone();
            //         let mut parsed_map = simd_json::json!({
            //             "id": id.clone()
            //         });
            //         // read_and_send_log(&room_name, &mut parsed_map, &map, &io)
            //         //     .await
            //         //     .unwrap();
            //     }
            // }
        }
    }
    Ok(logs)
}

/// Marks the `id` of a line that came from Loki, so that it works as a cursor like a Redis id.
const ARCHIVED_ID: &str = "archive:";

#[derive(Debug, thiserror::Error)]
#[error("log archive read failed: {0:#}")]
pub struct ArchiveUnavailable(anyhow::Error);

/// A workflow's newest log lines, newest first: from Redis, then from Loki where Redis ends.
///
/// `cursor` is the `id` of a returned line, and the page starts with that line.
pub async fn fetch_latest_logs(
    workflow: &FetchWorkflowLogs,
    con: &mut MultiplexedConnection,
    loki: Option<&LokiClient>,
    limit: usize,
    cursor: Option<&str>,
) -> anyhow::Result<Vec<OwnedValue>> {
    let archived_cursor: Option<LogPosition> = cursor
        .and_then(|cursor| cursor.strip_prefix(ARCHIVED_ID))
        .map(serde_json::from_str)
        .transpose()?;
    let mut logs = vec![];
    if archived_cursor.is_none() {
        logs = fetch_log_history_from_redis(
            &FetchLogs::Workflow(workflow.clone()),
            con,
            &Some(i32::try_from(limit)?),
            &cursor.map(str::to_owned),
        )
        .await?;
    }
    let Some(loki) = loki else { return Ok(logs) };
    if logs.len() >= limit {
        return Ok(logs);
    }

    let hot: StreamRangeReply = con
        .xrange_all(format!("immortal:logs:{}", workflow.workflow_id))
        .await?;
    if archived_cursor.is_none() {
        // Redis has every line until it trims the stream or lets it expire. Knowing that keeps
        // a page that follows a running workflow from querying Loki each time.
        let complete = if hot.ids.is_empty() {
            started_within_ttl(&workflow.workflow_id, con).await?
        } else {
            hot.ids.len() < HOT_LOG_LINES
        };
        if complete {
            return Ok(logs);
        }
    }
    let oldest_hot = hot.ids.first().and_then(|line| line.get::<String>("when"));
    let mut seen: HashSet<String> = hot.ids.iter().filter_map(|line| line.get("event_id")).collect();
    seen.extend(
        logs.iter()
            .filter_map(|log| log.get("event_id")?.as_str().map(str::to_owned)),
    );
    let archived = loki
        .fetch_latest(
            workflow,
            limit - logs.len(),
            archived_cursor.as_ref(),
            oldest_hot.as_deref(),
            &seen,
        )
        .await;
    match archived {
        Ok(archived) => {
            for (position, mut log) in archived {
                if let Some(log) = log.as_object_mut() {
                    let id = format!("{ARCHIVED_ID}{}", serde_json::to_string(&position)?);
                    log.insert("id".into(), id.into());
                    log.insert("when".into(), position.emitted_at.into());
                }
                logs.push(log);
            }
            Ok(logs)
        }
        // The newest lines are still worth showing. Anything else must not look like the end.
        Err(error) if cursor.is_none() && !logs.is_empty() => {
            tracing::warn!("log archive read failed; returning only recent logs: {error:#}");
            Ok(logs)
        }
        Err(error) => Err(ArchiveUnavailable(error).into()),
    }
}

/// Whether a workflow is running and too young for its log to have expired.
async fn started_within_ttl(
    workflow_id: &str,
    con: &mut MultiplexedConnection,
) -> anyhow::Result<bool> {
    let (status, start): (Option<String>, Option<String>) = redis::cmd("HMGET")
        .arg(crate::history::workflow_meta_key(workflow_id))
        .arg(&["status", "start_time"])
        .query_async(con)
        .await?;
    let start = start.and_then(|start| start.parse::<chrono::DateTime<chrono::Utc>>().ok());
    Ok(status.as_deref() == Some("Running")
        && start.is_some_and(|start| {
            (chrono::Utc::now() - start).num_seconds() < crate::immortal_ttl()
        }))
}

pub async fn fetch_workflow_logs_from_s3(
    workflow_id: &str,
    limit: usize,
    after: Option<(&str, &str)>,
    activity_id: Option<&str>,
    activity_run_id: Option<&str>,
) -> anyhow::Result<Vec<OwnedValue>> {
    let Some(bucket) = archive_bucket()? else {
        return Ok(vec![]);
    };
    let prefix = std::env::var("IMMORTAL_LOG_S3_PREFIX").unwrap_or_else(|_| "raw/v1".into());
    let workflow_hash = blake3::hash(workflow_id.as_bytes()).to_hex().to_string();
    let object_prefix = format!(
        "{}/tenant=default/workflow_bucket={}/workflow_hash={}/",
        prefix.trim_matches('/'),
        &workflow_hash[..2],
        workflow_hash
    );
    let request_timeout = Duration::from_millis(
        std::env::var("IMMORTAL_LOG_S3_REQUEST_TIMEOUT_MS")
            .ok()
            .and_then(|value| value.parse().ok())
            .unwrap_or(30_000),
    );
    let pages = tokio::time::timeout(request_timeout, bucket.list(object_prefix, None)).await??;
    // Keep only the next page in memory while scanning every immutable object. This makes the
    // `(emitted_at,event_id)` cursor complete without loading an entire workflow archive.
    let mut logs = Vec::with_capacity(limit.saturating_add(1));
    for page in pages {
        for object in page.contents {
            let response = tokio::time::timeout(request_timeout, bucket.get_object(&object.key))
                .await??;
            if !(200..300).contains(&response.status_code()) {
                continue;
            }
            let mut decoder = GzDecoder::new(response.bytes().as_ref());
            let mut jsonl = String::new();
            decoder.read_to_string(&mut jsonl)?;
            for line in jsonl.lines() {
                let mut line = line.as_bytes().to_vec();
                if let Ok(log) = simd_json::from_slice::<OwnedValue>(&mut line) {
                    let field = |name: &str| log.get(name).and_then(|value| value.as_str());
                    if activity_id.is_some_and(|id| field("activity_id") != Some(id))
                        || activity_run_id
                            .is_some_and(|id| field("activity_run_id") != Some(id))
                    {
                        continue;
                    }
                    let order = (
                        field("emitted_at").unwrap_or_default(),
                        field("event_id").unwrap_or_default(),
                    );
                    if after.is_some_and(|cursor| order <= cursor) {
                        continue;
                    }
                    logs.push(log);
                    logs.sort_by(|left, right| archive_log_order(left).cmp(&archive_log_order(right)));
                    if logs.len() > limit {
                        logs.pop();
                    }
                }
            }
        }
    }
    Ok(logs)
}

fn archive_log_order(log: &OwnedValue) -> (String, String) {
    let field = |name: &str| {
        log.get(name)
            .and_then(|value| value.as_str())
            .unwrap_or_default()
            .to_owned()
    };
    (field("emitted_at"), field("event_id"))
}

pub async fn delete_workflow_logs_from_s3(workflow_id: &str) -> anyhow::Result<()> {
    let Some(bucket) = archive_bucket()? else {
        return Ok(());
    };
    let prefix = std::env::var("IMMORTAL_LOG_S3_PREFIX").unwrap_or_else(|_| "raw/v1".into());
    let hash = blake3::hash(workflow_id.as_bytes()).to_hex().to_string();
    let object_prefix = format!(
        "{}/tenant=default/workflow_bucket={}/workflow_hash={}/",
        prefix.trim_matches('/'),
        &hash[..2],
        hash
    );
    let timeout = Duration::from_millis(
        std::env::var("IMMORTAL_LOG_S3_REQUEST_TIMEOUT_MS")
            .ok()
            .and_then(|value| value.parse().ok())
            .unwrap_or(30_000),
    );
    let pages = tokio::time::timeout(timeout, bucket.list(object_prefix, None)).await??;
    for page in pages {
        for object in page.contents {
            tokio::time::timeout(timeout, bucket.delete_object(&object.key)).await??;
        }
    }
    Ok(())
}

/// Read one workflow's logs from the archive in use: Loki when it is enabled, otherwise S3.
pub async fn fetch_archived_workflow_logs(
    workflow_id: &str,
    limit: usize,
    after: Option<(&str, &str)>,
    activity_id: Option<&str>,
    activity_run_id: Option<&str>,
) -> anyhow::Result<Vec<OwnedValue>> {
    if !crate::logging_state::loki_is_archive() {
        return fetch_workflow_logs_from_s3(workflow_id, limit, after, activity_id, activity_run_id)
            .await;
    }
    let Some(loki) = crate::loki::client()? else {
        anyhow::bail!("IMMORTAL_LOG_LOKI_URL is not set");
    };
    loki.fetch_workflow_logs(workflow_id, limit, after, activity_id, activity_run_id)
        .await
}

/// Delete one workflow's logs from every configured archive, not only the one in use: after a
/// switch, the other still holds older logs.
///
/// Loki goes last: each call there queues a new compactor job, so an S3 failure that is being
/// retried must not add another one every time.
pub async fn delete_archived_workflow_logs(workflow_id: &str) -> anyhow::Result<()> {
    delete_workflow_logs_from_s3(workflow_id).await?;
    if let Some(loki) = crate::loki::client()? {
        loki.delete_workflow_logs(workflow_id).await?;
    }
    Ok(())
}

pub const ARCHIVE_DELETE_PENDING_KEY: &str = "immortal:logs:archive:delete-pending:v1";

/// Retry durable archive deletion requests. The tombstone is removed only after every currently
/// listed object has been deleted successfully; rerunning deletion is therefore idempotent.
pub async fn reconcile_archive_deletions(pool: bb8::Pool<RedisConnectionManager>) {
    loop {
        let workflow_ids = async {
            let mut connection = pool.get().await?;
            let ids: Vec<String> = connection.hkeys(ARCHIVE_DELETE_PENDING_KEY).await?;
            Ok::<_, anyhow::Error>(ids)
        }
        .await;
        match workflow_ids {
            Ok(ids) => {
                for workflow_id in ids {
                    match delete_archived_workflow_logs(&workflow_id).await {
                        Ok(()) => match pool.get().await {
                            Ok(mut connection) => {
                                if let Err(error) = connection
                                    .hdel::<_, _, ()>(ARCHIVE_DELETE_PENDING_KEY, &workflow_id)
                                    .await
                                {
                                    tracing::warn!("unable to clear archive deletion tombstone: {error}");
                                }
                            }
                            Err(error) => tracing::warn!("unable to clear archive deletion tombstone: {error}"),
                        },
                        Err(error) => tracing::warn!(
                            "archive deletion for workflow {workflow_id} will be retried: {error:#}"
                        ),
                    }
                }
            }
            Err(error) => tracing::warn!("unable to read archive deletion tombstones: {error:#}"),
        }
        tokio::time::sleep(Duration::from_secs(60)).await;
    }
}

#[cfg(test)]
mod latest_log_tests {
    use super::*;
    use crate::loki::tests::{envelope, FakeLoki};
    use axum::http::StatusCode;

    fn workflow(id: &str, activity_id: Option<&str>) -> FetchWorkflowLogs {
        FetchWorkflowLogs {
            workflow_id: id.into(),
            activity_id: activity_id.map(str::to_owned),
            run_id: None,
        }
    }

    fn texts(logs: &[OwnedValue], field: &str) -> Vec<String> {
        logs.iter()
            .map(|log| log.get(field).and_then(|value| value.as_str()).unwrap().to_owned())
            .collect()
    }

    /// `lines` are `(number, activity)`, oldest first; line n was emitted `1_000_000 - n / 4`
    /// seconds ago, so four share each second.
    async fn write(con: &mut MultiplexedConnection, id: &str, lines: &[(usize, &str)]) {
        for (n, activity) in lines {
            let _: String = con
                .xadd(
                    format!("immortal:logs:{id}"),
                    "*",
                    &[
                        ("event_id", format!("{n:05}")),
                        ("activity_id", activity.to_string()),
                        ("message", "hello".into()),
                        ("level", "info".into()),
                        ("when", emitted_at(*n)),
                    ],
                )
                .await
                .unwrap();
        }
    }

    fn base() -> i64 {
        static BASE: OnceLock<i64> = OnceLock::new();
        *BASE.get_or_init(|| chrono::Utc::now().timestamp() - 1_000_000)
    }

    fn emitted_at(n: usize) -> String {
        chrono::DateTime::from_timestamp(base() + n as i64 / 4, 0).unwrap().to_rfc3339()
    }

    fn archive(fake: &FakeLoki, id: &str, numbers: std::ops::Range<usize>) {
        let mut lines = fake.lines.lock().unwrap();
        for n in numbers {
            let mut line: serde_json::Value =
                serde_json::from_str(&envelope(id, &format!("{n:05}"), 0)).unwrap();
            line["emitted_at"] = emitted_at(n).into();
            line["ingested_at"] = chrono::DateTime::from_timestamp(base() + n as i64 / 4, n as u32)
                .unwrap()
                .to_rfc3339()
                .into();
            lines.push(((base() + n as i64 / 4) * 1_000_000_000, line.to_string()));
        }
    }

    /// Every page from the newest line back, the way the admin UI exports a log.
    async fn whole(
        con: &mut MultiplexedConnection,
        loki: &LokiClient,
        workflow: &FetchWorkflowLogs,
        page_size: usize,
    ) -> Vec<String> {
        let (mut events, mut cursor) = (vec![], None::<String>);
        loop {
            let page = fetch_latest_logs(workflow, con, Some(loki), page_size, cursor.as_deref())
                .await
                .unwrap();
            let skip = usize::from(cursor.is_some());
            if skip == 1 {
                assert_eq!(texts(&page, "event_id").first(), events.last());
            }
            events.extend(texts(&page, "event_id").into_iter().skip(skip));
            if page.len() < page_size {
                return events;
            }
            cursor = texts(&page, "id").pop();
        }
    }

    macro_rules! redis {
        () => {
            match crate::testing::redis_pool_from_env().await {
                Some(pool) => pool.get().await.unwrap().clone(),
                None => {
                    eprintln!("skipped: IMMORTAL_TEST_REDIS_URL is not set");
                    return;
                }
            }
        };
    }

    fn id() -> String {
        uuid::Uuid::new_v4().to_string()
    }

    #[tokio::test]
    async fn a_trimmed_log_continues_in_loki_without_gaps_or_repeats() {
        let mut con = redis!();
        let (fake, id) = (FakeLoki::default(), id());
        let loki = fake.start().await;
        archive(&fake, &id, 0..2_500);
        let hot: Vec<_> = (1_498..2_500).map(|n| (n, "activity")).collect();
        write(&mut con, &id, &hot).await;
        let expected: Vec<_> = (0..2_500).rev().map(|n| format!("{n:05}")).collect();
        for page_size in [400, 5_000] {
            assert_eq!(whole(&mut con, &loki, &workflow(&id, None), page_size).await, expected);
        }
        let page = fetch_latest_logs(&workflow(&id, None), &mut con, Some(&loki), 1_200, None)
            .await
            .unwrap();
        assert_eq!(texts(&page[1_199..], "when"), [emitted_at(1_300)]);
    }

    #[tokio::test]
    async fn an_expired_log_is_read_from_loki() {
        let mut con = redis!();
        let (fake, id) = (FakeLoki::default(), id());
        let loki = fake.start().await;
        archive(&fake, &id, 0..10);
        let logs = fetch_latest_logs(&workflow(&id, None), &mut con, Some(&loki), 3, None)
            .await
            .unwrap();
        assert_eq!(texts(&logs, "event_id"), ["00009", "00008", "00007"]);
        assert!(fetch_latest_logs(&workflow(&id, None), &mut con, None, 3, None)
            .await
            .unwrap()
            .is_empty());
    }

    #[tokio::test]
    async fn an_activity_is_found_behind_newer_lines_of_others() {
        let mut con = redis!();
        let id = id();
        write(&mut con, &id, &[(0, "first"), (1, "first")]).await;
        let rest: Vec<_> = (2..200).map(|n| (n, "second")).collect();
        write(&mut con, &id, &rest).await;
        let logs = fetch_latest_logs(&workflow(&id, Some("first")), &mut con, None, 100, None)
            .await
            .unwrap();
        assert_eq!(texts(&logs, "event_id"), ["00001", "00000"]);
    }

    #[tokio::test]
    async fn loki_is_left_alone_while_redis_has_everything() {
        let mut con = redis!();
        let (fake, id) = (FakeLoki::default(), id());
        let loki = fake.start().await;
        write(&mut con, &id, &[(0, "a"), (1, "a")]).await;
        fetch_latest_logs(&workflow(&id, None), &mut con, Some(&loki), 500, None).await.unwrap();
        let running = super::latest_log_tests::id();
        let _: () = con
            .hset_multiple(
                crate::history::workflow_meta_key(&running),
                &[("status", "Running".to_string()), ("start_time", chrono::Utc::now().to_string())],
            )
            .await
            .unwrap();
        fetch_latest_logs(&workflow(&running, None), &mut con, Some(&loki), 500, None).await.unwrap();
        assert!(fake.queries.lock().unwrap().is_empty());
    }

    #[tokio::test]
    async fn an_unreadable_archive_is_an_error_not_an_empty_log() {
        let mut con = redis!();
        let (fake, id) = (FakeLoki::default(), id());
        let loki = fake.start().await;
        *fake.fail_with.lock().unwrap() = Some(StatusCode::SERVICE_UNAVAILABLE);
        let error = fetch_latest_logs(&workflow(&id, None), &mut con, Some(&loki), 10, None)
            .await
            .unwrap_err();
        assert!(error.is::<ArchiveUnavailable>());
        // With recent lines in Redis, those are shown.
        let hot: Vec<_> = (0..HOT_LOG_LINES).map(|n| (n, "a")).collect();
        write(&mut con, &id, &hot).await;
        let logs = fetch_latest_logs(&workflow(&id, None), &mut con, Some(&loki), 2_000, None)
            .await
            .unwrap();
        assert_eq!(logs.len(), HOT_LOG_LINES);
    }
}
