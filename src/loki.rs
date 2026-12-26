//! Grafana Loki client: pushes archived worker logs and reads them back per workflow.
//!
//! When enabled, Loki is the log archive in place of S3. It is fed from its own Redis handoff
//! stream (see `crate::log_archiver`).
//!
//! The log line is the JSON `ArchiveLogEnvelope`, unchanged. Workflow and activity ids stay in
//! the line because Loki labels must be low-cardinality; `workflow_bucket` is a fixed hash bucket
//! that lets a per-workflow read skip most streams.

use anyhow::{bail, Context, Result};
use chrono::{DateTime, Utc};
use reqwest::StatusCode;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value as JsonValue};
use simd_json::OwnedValue;
use std::collections::{BTreeMap, HashSet};
use std::sync::OnceLock;
use std::time::Duration;

/// Part of the stored label scheme. Changing it hides previously shipped logs from reads, which
/// is why it is not tied to the operator-configurable archive shard count.
const WORKFLOW_BUCKETS: u32 = 32;
const JOB: &str = "immortal";
const READ_PAGE: usize = 1_000;
/// Loki's default `creation_grace_period`: entries further in the future are refused on push.
const FUTURE_GRACE_NS: i64 = 10 * 60 * 1_000_000_000;

/// Where a line stands in its workflow's log. `ingested_at` tells apart lines of one second,
/// because `emitted_at` has no finer precision.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct LogPosition {
    pub emitted_at: String,
    pub ingested_at: String,
    pub event_id: String,
}

static CLIENT: OnceLock<Result<Option<LokiClient>, String>> = OnceLock::new();

/// The process-wide client, or `None` when `IMMORTAL_LOG_LOKI_URL` is unset.
pub fn client() -> Result<Option<&'static LokiClient>> {
    match CLIENT.get_or_init(|| LokiClient::from_env().map_err(|error| format!("{error:#}"))) {
        Ok(client) => Ok(client.as_ref()),
        Err(error) => bail!("unable to initialize Loki client: {error}"),
    }
}

#[derive(Clone)]
enum Auth {
    None,
    Basic { username: String, password: String },
    Bearer(String),
}

#[derive(Clone)]
pub struct LokiClient {
    http: reqwest::Client,
    base_url: String,
    tenant: Option<String>,
    auth: Auth,
    namespace: String,
    lookback: chrono::Duration,
    max_query_entries: usize,
    request_timeout: Duration,
    delete_enabled: bool,
}

#[derive(Debug)]
pub enum PushError {
    /// Loki refused the content. Sending the same request again cannot succeed.
    Rejected(String),
    /// Outage, rate limit or bad credentials: keep the entries and try again.
    Retryable(anyhow::Error),
}

#[derive(Deserialize)]
struct QueryResponse {
    data: QueryData,
}

#[derive(Deserialize)]
struct QueryData {
    result: Vec<QueryStream>,
}

#[derive(Deserialize)]
struct QueryStream {
    // Each value is `[timestamp, line]`; newer Loki versions may append a metadata object.
    values: Vec<Vec<JsonValue>>,
}

fn non_empty_env(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|value| !value.is_empty())
}

fn workflow_bucket(workflow_id: &str) -> String {
    let hash = blake3::hash(workflow_id.as_bytes());
    let value = u32::from_be_bytes(hash.as_bytes()[..4].try_into().expect("four bytes"));
    format!("{:02}", value % WORKFLOW_BUCKETS)
}

fn quote(value: &str) -> String {
    serde_json::to_string(value).expect("strings serialize")
}

fn timestamp_ns(emitted_at: &str) -> Option<i64> {
    DateTime::parse_from_rfc3339(emitted_at)
        .ok()?
        .timestamp_nanos_opt()
}

/// Selects one workflow's lines. The filter includes the key that follows `workflow_id` in the
/// envelope so that worker-supplied metadata containing a `workflow_id` does not match. That
/// matters most for deletion, where there is no second check on our side.
fn workflow_query(namespace: &str, workflow_id: &str) -> String {
    let fragment = format!("\"workflow_id\":{},\"workflow_epoch\":", quote(workflow_id));
    format!(
        "{{job={}, namespace={}, workflow_bucket={}}} |= {}",
        quote(JOB),
        quote(namespace),
        quote(&workflow_bucket(workflow_id)),
        quote(&fragment),
    )
}

fn push_body(envelopes: &[&str]) -> Result<JsonValue, PushError> {
    let mut streams: BTreeMap<(String, String), Vec<(i64, &str)>> = BTreeMap::new();
    for envelope in envelopes {
        let parsed: JsonValue = serde_json::from_str(envelope)
            .map_err(|error| PushError::Rejected(format!("invalid envelope: {error}")))?;
        let field = |name: &str| parsed.get(name).and_then(JsonValue::as_str);
        let (Some(workflow_id), Some(timestamp)) = (
            field("workflow_id"),
            field("emitted_at").and_then(timestamp_ns),
        ) else {
            return Err(PushError::Rejected(
                "envelope lacks workflow_id or a valid emitted_at".into(),
            ));
        };
        streams
            .entry((
                field("namespace").unwrap_or("default").to_owned(),
                workflow_bucket(workflow_id),
            ))
            .or_default()
            .push((timestamp, *envelope));
    }
    let streams: Vec<_> = streams
        .into_iter()
        .map(|((namespace, bucket), mut values)| {
            // Stable, so entries sharing a second keep their arrival order.
            values.sort_by_key(|(timestamp, _)| *timestamp);
            json!({
                "stream": {"job": JOB, "namespace": namespace, "workflow_bucket": bucket},
                "values": values
                    .into_iter()
                    .map(|(timestamp, line)| json!([timestamp.to_string(), line]))
                    .collect::<Vec<_>>(),
            })
        })
        .collect();
    Ok(json!({ "streams": streams }))
}

impl LokiClient {
    fn from_env() -> Result<Option<Self>> {
        use crate::logging_state::{env_bool, required_limit};
        let positive = |name: &str, default: usize| {
            required_limit(name, default).map_err(anyhow::Error::msg)
        };
        let Some(base_url) = non_empty_env("IMMORTAL_LOG_LOKI_URL") else {
            return Ok(None);
        };
        reqwest::Url::parse(&base_url).context("IMMORTAL_LOG_LOKI_URL is invalid")?;
        let username = non_empty_env("IMMORTAL_LOG_LOKI_USERNAME");
        let password = non_empty_env("IMMORTAL_LOG_LOKI_PASSWORD");
        let token = non_empty_env("IMMORTAL_LOG_LOKI_BEARER_TOKEN");
        let auth = match (username, password, token) {
            (None, None, None) => Auth::None,
            (None, None, Some(token)) => Auth::Bearer(token),
            (Some(username), Some(password), None) => Auth::Basic { username, password },
            _ => bail!(
                "set either both IMMORTAL_LOG_LOKI_USERNAME and IMMORTAL_LOG_LOKI_PASSWORD, or only IMMORTAL_LOG_LOKI_BEARER_TOKEN"
            ),
        };
        let lookback_hours = positive("IMMORTAL_LOG_LOKI_LOOKBACK_HOURS", 720)?;
        Ok(Some(Self {
            http: reqwest::Client::new(),
            base_url: base_url.trim_end_matches('/').to_owned(),
            tenant: non_empty_env("IMMORTAL_LOG_LOKI_TENANT"),
            auth,
            namespace: std::env::var("IMMORTAL_NAMESPACE").unwrap_or_else(|_| "default".into()),
            lookback: i64::try_from(lookback_hours)
                .ok()
                .and_then(chrono::Duration::try_hours)
                .filter(|lookback| *lookback <= chrono::Duration::days(3_650))
                .context("IMMORTAL_LOG_LOKI_LOOKBACK_HOURS is too large")?,
            max_query_entries: positive("IMMORTAL_LOG_LOKI_MAX_QUERY_ENTRIES", 5_000)?,
            request_timeout: Duration::from_millis(positive(
                "IMMORTAL_LOG_LOKI_REQUEST_TIMEOUT_MS",
                30_000,
            )? as u64),
            delete_enabled: env_bool("IMMORTAL_LOG_LOKI_DELETE_ENABLED", true)
                .map_err(anyhow::Error::msg)?,
        }))
    }

    fn request(&self, method: reqwest::Method, path: &str) -> reqwest::RequestBuilder {
        let mut request = self
            .http
            .request(method, format!("{}{path}", self.base_url))
            .timeout(self.request_timeout);
        if let Some(tenant) = &self.tenant {
            request = request.header("X-Scope-OrgID", tenant);
        }
        match &self.auth {
            Auth::None => request,
            Auth::Basic { username, password } => request.basic_auth(username, Some(password)),
            Auth::Bearer(token) => request.bearer_auth(token),
        }
    }

    pub async fn push(&self, envelopes: &[&str]) -> Result<(), PushError> {
        let response = self
            .request(reqwest::Method::POST, "/loki/api/v1/push")
            .json(&push_body(envelopes)?)
            .send()
            .await
            .map_err(|error| PushError::Retryable(error.into()))?;
        let status = response.status();
        if status.is_success() {
            return Ok(());
        }
        let message = format!(
            "Loki push returned {status}: {}",
            response.text().await.unwrap_or_default().trim()
        );
        Err(match status {
            StatusCode::BAD_REQUEST
            | StatusCode::PAYLOAD_TOO_LARGE
            | StatusCode::UNPROCESSABLE_ENTITY => PushError::Rejected(message),
            _ => PushError::Retryable(anyhow::anyhow!(message)),
        })
    }

    async fn query_page(
        &self,
        query: &str,
        start: i64,
        end: i64,
        limit: usize,
        direction: &str,
    ) -> Result<Vec<(i64, String)>> {
        let response = self
            .request(reqwest::Method::GET, "/loki/api/v1/query_range")
            .query(&[
                ("query", query),
                ("start", &start.to_string()),
                ("end", &end.to_string()),
                ("limit", &limit.to_string()),
                ("direction", direction),
            ])
            .send()
            .await?;
        let status = response.status();
        if !status.is_success() {
            bail!(
                "Loki query returned {status}: {}",
                response.text().await.unwrap_or_default().trim()
            );
        }
        let response: QueryResponse = response.json().await.context("invalid Loki response")?;
        response
            .data
            .result
            .into_iter()
            .flat_map(|stream| stream.values)
            .map(|value| {
                let text = |index: usize| value.get(index).and_then(JsonValue::as_str);
                let timestamp = text(0).and_then(|value| value.parse().ok());
                timestamp
                    .zip(text(1).map(str::to_owned))
                    .context("invalid Loki entry")
            })
            .collect()
    }

    fn filtered_query(
        &self,
        workflow_id: &str,
        activity_id: Option<&str>,
        activity_run_id: Option<&str>,
    ) -> String {
        let mut query = workflow_query(&self.namespace, workflow_id);
        for (key, id) in [("activity_id", activity_id), ("activity_run_id", activity_run_id)] {
            if let Some(id) = id {
                query.push_str(&format!(" |= {}", quote(&format!("\"{key}\":{}", quote(id)))));
            }
        }
        query
    }

    /// The newest `limit` logs, newest first: from the `from` line on, none emitted after
    /// `not_after`, and without the events in `seen`.
    pub async fn fetch_latest(
        &self,
        workflow: &crate::ws::FetchWorkflowLogs,
        limit: usize,
        from: Option<&LogPosition>,
        not_after: Option<&str>,
        seen: &HashSet<String>,
    ) -> Result<Vec<(LogPosition, OwnedValue)>> {
        tokio::time::timeout(
            self.request_timeout,
            self.fetch_latest_pages(workflow, limit, from, not_after, seen),
        )
        .await
        .context("Loki read timed out")?
    }

    async fn fetch_latest_pages(
        &self,
        workflow: &crate::ws::FetchWorkflowLogs,
        limit: usize,
        from: Option<&LogPosition>,
        not_after: Option<&str>,
        seen: &HashSet<String>,
    ) -> Result<Vec<(LogPosition, OwnedValue)>> {
        let workflow_id = workflow.workflow_id.as_str();
        let (activity_id, run_id) = (workflow.activity_id.as_deref(), workflow.run_id.as_deref());
        let query = self.filtered_query(workflow_id, activity_id, run_id);
        let now = Utc::now();
        let start = (now - self.lookback)
            .timestamp_nanos_opt()
            .context("lookback out of range")?;
        // Loki leaves `end` itself out.
        let mut end = now.timestamp_nanos_opt().context("clock out of range")? + FUTURE_GRACE_NS;
        for bound in [from.map(|from| from.emitted_at.as_str()), not_after] {
            if let Some(bound) = bound.and_then(timestamp_ns) {
                end = end.min(bound + 1);
            }
        }
        let mut page_size = READ_PAGE.min(self.max_query_entries);
        let mut logs: Vec<(LogPosition, OwnedValue)> = Vec::new();

        while start < end {
            let page = self.query_page(&query, start, end, page_size, "backward").await?;
            // As in `fetch_pages`: a full page may have cut its last timestamp, here the oldest.
            let mut accept_after = i64::MIN;
            let full = page.len() >= page_size;
            if full {
                let oldest = page.iter().map(|(timestamp, _)| *timestamp).min().unwrap_or(start);
                let newest = page.iter().map(|(timestamp, _)| *timestamp).max().unwrap_or(start);
                if oldest < newest {
                    accept_after = oldest;
                    end = oldest + 1;
                } else if page_size < self.max_query_entries {
                    page_size = self.max_query_entries;
                    continue;
                } else {
                    tracing::warn!(
                        "workflow {workflow_id} has at least {page_size} Loki logs with one timestamp; some are omitted"
                    );
                    end = oldest;
                }
            }
            for (timestamp, line) in page {
                if timestamp <= accept_after {
                    continue;
                }
                let Ok(envelope) = serde_json::from_str::<JsonValue>(&line) else {
                    continue;
                };
                let field = |name: &str| envelope.get(name).and_then(JsonValue::as_str);
                let text = |name: &str| field(name).unwrap_or_default().to_owned();
                let position = LogPosition {
                    emitted_at: text("emitted_at"),
                    ingested_at: text("ingested_at"),
                    event_id: text("event_id"),
                };
                if field("workflow_id") != Some(workflow_id)
                    || activity_id.is_some_and(|id| field("activity_id") != Some(id))
                    || run_id.is_some_and(|id| field("activity_run_id") != Some(id))
                    || from.is_some_and(|from| position > *from)
                    || seen.contains(&position.event_id)
                {
                    continue;
                }
                logs.push((position, simd_json::from_slice(&mut line.into_bytes())?));
            }
            logs.sort_by(|left, right| right.0.cmp(&left.0));
            logs.dedup_by(|left, right| left.0 == right.0);
            if !full || logs.len() >= limit {
                break;
            }
        }
        logs.truncate(limit);
        Ok(logs)
    }

    /// The first `limit` logs after the cursor, ordered by `(emitted_at, event_id)`.
    pub async fn fetch_workflow_logs(
        &self,
        workflow_id: &str,
        limit: usize,
        after: Option<(&str, &str)>,
        activity_id: Option<&str>,
        activity_run_id: Option<&str>,
    ) -> Result<Vec<OwnedValue>> {
        tokio::time::timeout(
            self.request_timeout,
            self.fetch_pages(workflow_id, limit, after, activity_id, activity_run_id),
        )
        .await
        .context("Loki read timed out")?
    }

    async fn fetch_pages(
        &self,
        workflow_id: &str,
        limit: usize,
        after: Option<(&str, &str)>,
        activity_id: Option<&str>,
        activity_run_id: Option<&str>,
    ) -> Result<Vec<OwnedValue>> {
        let query = self.filtered_query(workflow_id, activity_id, activity_run_id);
        let now = Utc::now();
        let end = now.timestamp_nanos_opt().context("clock out of range")? + FUTURE_GRACE_NS;
        let oldest = (now - self.lookback)
            .timestamp_nanos_opt()
            .context("lookback out of range")?;
        // The cursor's own timestamp is queried again: other events can share it.
        let mut start = after
            .and_then(|(emitted_at, _)| timestamp_ns(emitted_at))
            .map_or(oldest, |cursor| cursor.max(oldest));
        let mut page_size = READ_PAGE.min(self.max_query_entries);
        let mut logs: Vec<((String, String), OwnedValue)> = Vec::new();

        while start < end {
            let page = self.query_page(&query, start, end, page_size, "forward").await?;
            // Loki orders by timestamp only, so a full page may have cut its last timestamp
            // short. Hold that timestamp back and read it again at the start of the next page.
            let mut accept_before = i64::MAX;
            let full = page.len() >= page_size;
            if full {
                let first = page.iter().map(|(timestamp, _)| *timestamp).min().unwrap_or(start);
                let last = page.iter().map(|(timestamp, _)| *timestamp).max().unwrap_or(start);
                if first < last {
                    accept_before = last;
                    start = last;
                } else if page_size < self.max_query_entries {
                    page_size = self.max_query_entries;
                    continue;
                } else {
                    tracing::warn!(
                        "workflow {workflow_id} has at least {page_size} Loki logs with one timestamp; some are omitted"
                    );
                    start = last + 1;
                }
            }
            for (timestamp, line) in page {
                if timestamp >= accept_before {
                    continue;
                }
                let Ok(envelope) = serde_json::from_str::<JsonValue>(&line) else {
                    continue;
                };
                let field = |name: &str| envelope.get(name).and_then(JsonValue::as_str);
                if field("workflow_id") != Some(workflow_id)
                    || activity_id.is_some_and(|id| field("activity_id") != Some(id))
                    || activity_run_id.is_some_and(|id| field("activity_run_id") != Some(id))
                {
                    continue;
                }
                let order = (
                    field("emitted_at").unwrap_or_default().to_owned(),
                    field("event_id").unwrap_or_default().to_owned(),
                );
                if after.is_some_and(|cursor| (order.0.as_str(), order.1.as_str()) <= cursor) {
                    continue;
                }
                logs.push((order, simd_json::from_slice(&mut line.into_bytes())?));
            }
            // At-least-once delivery can store an event twice; a duplicate must not use up a
            // place in the page.
            logs.sort_by(|left, right| left.0.cmp(&right.0));
            logs.dedup_by(|left, right| left.0 == right.0);
            if !full || logs.len() >= limit {
                break;
            }
        }
        logs.truncate(limit);
        Ok(logs.into_iter().map(|(_, log)| log).collect())
    }

    /// Ask Loki's compactor to delete one workflow's logs.
    pub async fn delete_workflow_logs(&self, workflow_id: &str) -> Result<()> {
        if !self.delete_enabled {
            return Ok(());
        }
        let now = Utc::now();
        // Bounded to what reads can reach: Loki splits a delete into one request per day.
        let response = self
            .request(reqwest::Method::POST, "/loki/api/v1/delete")
            .query(&[
                ("query", workflow_query(&self.namespace, workflow_id)),
                ("start", (now - self.lookback).timestamp().to_string()),
                ("end", now.timestamp().to_string()),
            ])
            .send()
            .await?;
        let status = response.status();
        if !status.is_success() {
            bail!(
                "Loki delete returned {status}: {}",
                response.text().await.unwrap_or_default().trim()
            );
        }
        Ok(())
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use axum::extract::{Query, State};
    use axum::http::HeaderMap;
    use axum::routing::{get, post};
    use axum::{Json, Router};
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex};

    /// Enough of Loki to exercise the client: stores pushes, serves forward range queries, and
    /// refuses any request holding a line that contains "poison".
    #[derive(Clone, Default)]
    pub(crate) struct FakeLoki {
        pub lines: Arc<Mutex<Vec<(i64, String)>>>,
        pub headers: Arc<Mutex<HeaderMap>>,
        pub queries: Arc<Mutex<Vec<HashMap<String, String>>>>,
        pub deletes: Arc<Mutex<Vec<HashMap<String, String>>>>,
        pub fail_with: Arc<Mutex<Option<StatusCode>>>,
    }

    impl FakeLoki {
        pub(crate) async fn start(&self) -> LokiClient {
            let app = Router::new()
                .route("/loki/api/v1/push", post(Self::push))
                .route("/loki/api/v1/query_range", get(Self::query))
                .route("/loki/api/v1/delete", post(Self::delete))
                .with_state(self.clone());
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let base_url = format!("http://{}", listener.local_addr().unwrap());
            tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
            LokiClient {
                http: reqwest::Client::builder().no_proxy().build().unwrap(),
                base_url,
                tenant: Some("team".into()),
                auth: Auth::Bearer("test".into()),
                namespace: "default".into(),
                lookback: chrono::Duration::hours(720),
                max_query_entries: 5_000,
                request_timeout: Duration::from_secs(10),
                delete_enabled: true,
            }
        }

        async fn push(
            State(state): State<Self>,
            headers: HeaderMap,
            Json(body): Json<JsonValue>,
        ) -> StatusCode {
            *state.headers.lock().unwrap() = headers;
            if let Some(status) = *state.fail_with.lock().unwrap() {
                return status;
            }
            let mut poisoned = false;
            for stream in body["streams"].as_array().unwrap() {
                for value in stream["values"].as_array().unwrap() {
                    let line = value[1].as_str().unwrap().to_owned();
                    if line.contains("poison") {
                        poisoned = true;
                    } else {
                        let entry = (value[0].as_str().unwrap().parse().unwrap(), line);
                        let mut lines = state.lines.lock().unwrap();
                        if !lines.contains(&entry) {
                            lines.push(entry);
                        }
                    }
                }
            }
            if poisoned {
                StatusCode::BAD_REQUEST
            } else {
                StatusCode::NO_CONTENT
            }
        }

        async fn query(
            State(state): State<Self>,
            Query(params): Query<HashMap<String, String>>,
        ) -> Result<Json<JsonValue>, StatusCode> {
            if let Some(status) = *state.fail_with.lock().unwrap() {
                return Err(status);
            }
            let number = |name: &str| params[name].parse::<i64>().unwrap();
            let mut lines: Vec<_> = state
                .lines
                .lock()
                .unwrap()
                .iter()
                .filter(|(timestamp, _)| (number("start")..number("end")).contains(timestamp))
                .cloned()
                .collect();
            lines.sort_by_key(|(timestamp, _)| *timestamp);
            if params["direction"] == "backward" {
                lines.reverse();
            }
            lines.truncate(number("limit") as usize);
            let values: Vec<_> = lines
                .into_iter()
                .map(|(timestamp, line)| json!([timestamp.to_string(), line]))
                .collect();
            state.queries.lock().unwrap().push(params);
            Ok(Json(json!({"status": "success", "data": {
                "resultType": "streams", "result": [{"stream": {}, "values": values}],
            }})))
        }

        async fn delete(
            State(state): State<Self>,
            Query(params): Query<HashMap<String, String>>,
        ) -> StatusCode {
            state.deletes.lock().unwrap().push(params);
            state
                .fail_with
                .lock()
                .unwrap()
                .unwrap_or(StatusCode::NO_CONTENT)
        }
    }

    /// Serialized through the real envelope: `workflow_query` depends on its key order.
    pub(crate) fn envelope(workflow_id: &str, event_id: &str, seconds_ago: i64) -> String {
        let emitted_at = DateTime::from_timestamp(Utc::now().timestamp() - seconds_ago, 0)
            .unwrap()
            .to_rfc3339();
        serde_json::to_string(&crate::log_ingest::ArchiveLogEnvelope {
            schema_version: 1,
            event_id: event_id.into(),
            namespace: "default".into(),
            workflow_id: workflow_id.into(),
            workflow_epoch: None,
            activity_id: Some("activity".into()),
            activity_run_id: None,
            task_queue: None,
            worker_id: None,
            worker_instance_id: "worker".into(),
            source_server_id: "server".into(),
            level: "info".into(),
            message: "hello".into(),
            metadata: None,
            ingested_at: emitted_at.clone(),
            emitted_at,
        })
        .unwrap()
    }

    fn ids(logs: &[OwnedValue]) -> Vec<String> {
        use simd_json::prelude::{ValueAsScalar, ValueObjectAccess};
        logs.iter()
            .map(|log| log.get("event_id").and_then(|id| id.as_str()).unwrap().to_owned())
            .collect()
    }

    #[test]
    fn query_is_quoted_and_its_filter_matches_the_real_envelope() {
        let id = r#"a"} |= "b\"#;
        let query = workflow_query("default", id);
        let (selector, filter) = query.split_once(" |= ").unwrap();
        assert!(selector.starts_with(r#"{job="immortal", namespace="default", workflow_bucket=""#));
        let filter: String = serde_json::from_str(filter).expect("one quoted string");
        assert!(envelope(id, "event", 0).contains(&filter));
        assert!(!envelope("other", "event", 0).contains(&filter));
    }

    #[test]
    fn push_groups_streams_and_sorts_by_time() {
        let (new, old) = (envelope("wf", "new", 1), envelope("wf", "old", 9));
        let body = push_body(&[&new, &old]).unwrap();
        assert_eq!(body["streams"].as_array().unwrap().len(), 1);
        assert_eq!(body["streams"][0]["values"][0][1], old);
        assert_eq!(body["streams"][0]["values"][1][1], new);
        assert!(matches!(push_body(&["{}"]), Err(PushError::Rejected(_))));
    }

    #[tokio::test]
    async fn round_trip_filters_orders_and_sends_credentials() {
        let fake = FakeLoki::default();
        let client = fake.start().await;
        let lines = [
            envelope("wf", "b", 5),
            envelope("wf", "a", 5),
            envelope("wf", "z", 9),
            envelope("other", "x", 5),
        ];
        let lines: Vec<_> = lines.iter().map(String::as_str).collect();
        client.push(&lines).await.unwrap();
        assert_eq!(fake.headers.lock().unwrap()["x-scope-orgid"], "team");
        assert_eq!(fake.headers.lock().unwrap()["authorization"], "Bearer test");

        let logs = client.fetch_workflow_logs("wf", 10, None, None, None).await.unwrap();
        assert_eq!(ids(&logs), ["z", "a", "b"]);
        let logs = client
            .fetch_workflow_logs("wf", 10, None, Some("missing"), None)
            .await
            .unwrap();
        assert!(logs.is_empty());
    }

    #[tokio::test]
    async fn paging_is_complete_when_events_share_timestamps() {
        let fake = FakeLoki::default();
        let mut client = fake.start().await;
        client.max_query_entries = 7;
        // Four events a second, stored in the opposite order to their event ids.
        let expected: Vec<String> = (0..40).map(|index| format!("{index:03}")).collect();
        for (index, id) in expected.iter().enumerate().rev() {
            client.push(&[&envelope("wf", id, 100 - index as i64 / 4)]).await.unwrap();
        }
        let (mut seen, mut cursor) = (Vec::new(), None::<(String, String)>);
        loop {
            use simd_json::prelude::{ValueAsScalar, ValueObjectAccess};
            let after = cursor.as_ref().map(|(at, id)| (at.as_str(), id.as_str()));
            let logs = client.fetch_workflow_logs("wf", 3, after, None, None).await.unwrap();
            let Some(last) = logs.last() else { break };
            let field = |name: &str| last.get(name).and_then(|v| v.as_str()).unwrap().to_owned();
            cursor = Some((field("emitted_at"), field("event_id")));
            seen.extend(ids(&logs));
        }
        assert_eq!(seen, expected);
    }

    #[tokio::test]
    async fn a_burst_in_one_second_larger_than_a_page_is_read_in_full() {
        let fake = FakeLoki::default();
        let client = fake.start().await;
        let lines: Vec<_> = (0..READ_PAGE + 200)
            .map(|index| envelope("wf", &format!("{index:05}"), 50))
            .collect();
        // One timestamp for all, whatever second the clock was on while they were built.
        let at = timestamp_ns(&Utc::now().to_rfc3339()).unwrap() - 1_000_000_000;
        fake.lines.lock().unwrap().extend(lines.into_iter().map(|line| (at, line)));
        let logs = client.fetch_workflow_logs("wf", 5_000, None, None, None).await.unwrap();
        assert_eq!(logs.len(), READ_PAGE + 200);
    }

    #[tokio::test]
    async fn push_errors_separate_bad_content_from_outages() {
        let fake = FakeLoki::default();
        let client = fake.start().await;
        let line = envelope("wf", "a", 1);
        for (status, rejected) in [
            (StatusCode::BAD_REQUEST, true),
            (StatusCode::TOO_MANY_REQUESTS, false),
            (StatusCode::UNAUTHORIZED, false),
            (StatusCode::SERVICE_UNAVAILABLE, false),
        ] {
            *fake.fail_with.lock().unwrap() = Some(status);
            let error = client.push(&[&line]).await.unwrap_err();
            assert_eq!(matches!(error, PushError::Rejected(_)), rejected, "{status}");
        }
    }

    #[tokio::test]
    async fn delete_targets_one_workflow_and_reports_failure() {
        let fake = FakeLoki::default();
        let mut client = fake.start().await;
        client.delete_workflow_logs("wf").await.unwrap();
        assert_eq!(fake.deletes.lock().unwrap()[0]["query"], workflow_query("default", "wf"));
        *fake.fail_with.lock().unwrap() = Some(StatusCode::FORBIDDEN);
        assert!(client.delete_workflow_logs("wf").await.is_err());
        client.delete_enabled = false;
        client.delete_workflow_logs("wf").await.unwrap();
    }
}
