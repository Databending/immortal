use crate::error::AppError;
use crate::history::{get_blob_raw, Status as Status2};
use crate::history_metadata::{Scope, WorkflowHistoryMetadata, WorkflowHistoryMetadataVersion};
use crate::state::AppState;
use crate::utils::log::{
    delete_archived_workflow_logs, fetch_archived_workflow_logs, fetch_latest_logs,
    fetch_log_history_from_redis, ArchiveUnavailable, ARCHIVE_DELETE_PENDING_KEY,
};
use redis::AsyncCommands;
use crate::ws::FetchLogs;
use crate::{ActivitySchema, WfSchema};
use axum::extract::Path;
use axum::http::{header, StatusCode};
use axum::{
    extract::{Query, State},
    response::{IntoResponse, Response},
    Json,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
// use serde_json::Value;
use simd_json::prelude::{ValueAsScalar, ValueObjectAccess};
use simd_json::OwnedValue;
use std::collections::HashMap;
use uuid::Uuid;

#[derive(Deserialize, Debug)]
pub struct AlertListQuery {
    limit: Option<usize>,
}

pub async fn get_alerts(
    State(state): State<AppState>,
    Query(params): Query<AlertListQuery>,
) -> Result<Json<Vec<crate::alerting::AlertInstanceV1>>, AppError> {
    Ok(Json(
        crate::alerting::list_firing(&state.redis, params.limit).await?,
    ))
}

pub async fn get_alerting_metrics(
    State(state): State<AppState>,
) -> Json<crate::alerting::AlertingMetricsSnapshot> {
    Json(state.immortal_service.alerting.metrics())
}

#[derive(Debug, Clone, Default, Serialize)]
struct Worker {
    id: Uuid,
    worker_id: String,
    registered_on: DateTime<Utc>,
    task_queue: String,
    workflows: HashMap<String, WfSchema>,
    activities: HashMap<String, ActivitySchema>,
    activity_capacity: i32,
    workflow_capacity: i32,
    max_activity_capacity: i32,
    max_workflow_capacity: i32,
    /// What it registered with, in force unless someone set another limit.
    configured_activity_capacity: i32,
    configured_workflow_capacity: i32,
    /// False if its activity limit can only be lowered.
    accepts_activity_capacity: bool,
    paused: bool,
}

//struct StrippedActivityQueue(HashMap<String, Vec<(String, RequestStartActivityOptionsV1)>>);

#[derive(Deserialize, Debug)]
pub struct HistoryFilter {
    worker_ids: Option<String>,
    worker_instance_ids: Option<String>,
    task_queues: Option<String>,
    status: Option<Status2>,
    /// Rows per page. Defaults to 100 — the value this route used to hardcode, *not* the data
    /// layer's own default of 10, which would change every existing caller's page size.
    /// Clamped, because the Lua walks the index until it has `offset + limit` matches and then
    /// issues one `get_opt` per row against single-threaded Redis.
    limit: Option<usize>,
    offset: Option<usize>,
}

/// Rows per page when the caller does not ask, matching the previous hardcoded window.
const HISTORY_DEFAULT_LIMIT: usize = 100;
/// Ceiling on rows per page, matching the clamp `get_logs_v2` already applies.
const HISTORY_MAX_LIMIT: usize = 1_000;

/// Which blob of a workflow to read.
///
/// These are the only four key shapes that reach a client as a `BlobRef` in a history
/// response — built at `history_metadata.rs` lines 96, 112, 557 and 788. Note that
/// `activity_output_key` is deliberately absent: nothing ever writes it, so an arm for it would
/// be permanently null.
#[derive(Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum BlobField {
    WorkflowArg,
    WorkflowOutput,
    ActivityInput,
    ActivityRunOutput,
}

/// A server-resolved blob reference.
///
/// This replaces a `path: String` that was passed straight to `GET`. The caller named a Redis
/// key and the server read it, so the authorization check and the effect were the same untrusted
/// input and any blob in the instance was readable. The server now builds the key from a
/// workflow id it can decide about. See `docs/http-port-prerequisites.md` item 2.3.
#[derive(Deserialize, Debug)]
pub struct BlobTarget {
    workflow_id: Uuid,
    field: BlobField,
    /// Required for `workflow_arg`.
    index: Option<usize>,
    /// Required for `activity_input` and `activity_run_output`.
    activity_id: Option<String>,
    /// Required for `activity_run_output`.
    run_id: Option<String>,
    encode: Option<bool>,
}

impl BlobTarget {
    /// Build the Redis key from the key builders, or reject the request.
    ///
    /// Every arm is total over the parameters it needs: a missing companion is a `400` rather
    /// than a key with an empty segment in it.
    fn redis_key(&self) -> Result<String, AppError> {
        let workflow_id = self.workflow_id.to_string();
        let missing = |what: &str| {
            AppError::BadRequest(format!("field={:?} requires {what}", self.field))
        };
        Ok(match self.field {
            BlobField::WorkflowArg => {
                crate::history::workflow_args_key(&workflow_id, self.index.ok_or_else(|| missing("index"))?)
            }
            BlobField::WorkflowOutput => crate::history::workflow_output_key(&workflow_id),
            BlobField::ActivityInput => crate::history::activity_input_key(
                &workflow_id,
                self.activity_id.as_deref().ok_or_else(|| missing("activity_id"))?,
            ),
            BlobField::ActivityRunOutput => crate::history::run_output_blob_key(
                &workflow_id,
                self.activity_id.as_deref().ok_or_else(|| missing("activity_id"))?,
                self.run_id.as_deref().ok_or_else(|| missing("run_id"))?,
            ),
        })
    }
}

pub async fn delete_history(
    State(state): State<AppState>,
    Path(workflow_id): Path<Uuid>,
) -> Result<Json<()>, AppError> {
    if let Ok(mut connection) = state.redis.get().await {
        if let Err(error) = connection
            .hset::<_, _, _, ()>(
                ARCHIVE_DELETE_PENDING_KEY,
                workflow_id.to_string(),
                Utc::now().to_rfc3339(),
            )
            .await
        {
            tracing::error!("unable to record durable archive deletion request: {error}");
        }
    }
    match state
        .immortal_service
        .history
        .delete_history(&workflow_id)
        .await
    {
        Ok(_history) => {
            if let Err(e) = delete_archived_workflow_logs(&workflow_id.to_string()).await {
                tracing::error!(
                    "workflow history was deleted from Redis but archive deletion failed: {e:#}"
                );
            } else if let Ok(mut connection) = state.redis.get().await {
                let _ = connection
                    .hdel::<_, _, ()>(ARCHIVE_DELETE_PENDING_KEY, workflow_id.to_string())
                    .await;
            }
            Ok(Json(()))
        }
        Err(e) => {
            tracing::error!("deleting workflow history for {workflow_id} failed: {e:#}");
            Err(AppError::Error(e))
        }
    }
}

/// `DELETE /workflow/kill/{id}`.
///
/// Both arms used to return `200 Json(())`, so a failure reported success and an
/// authorization denial raised inside the handler would have told the caller the workflow was
/// killed. `auth-plan.md` §9.1 requires this route to load metadata before it can decide, so the
/// denial has to come from here rather than from a layer in front.
/// See `docs/http-port-prerequisites.md` item 2.2.
pub async fn kill_workflow(
    State(state): State<AppState>,
    Path(workflow_id): Path<Uuid>,
) -> Result<Json<()>, AppError> {
    match state
        .immortal_service
        .kill_workflow(&workflow_id.to_string())
        .await
    {
        Ok(_history) => Ok(Json(())),
        Err(e) => {
            tracing::error!("killing workflow {workflow_id} failed: {e:#}");
            Err(AppError::Error(e))
        }
    }
}

#[derive(Serialize)]
#[serde(untagged)]
pub enum BlobEncoding {
    Raw(Option<Vec<u8>>),
    String(Option<String>),
}

pub async fn get_blob_ref(
    State(state): State<AppState>,
    Query(params): Query<BlobTarget>,
) -> Result<Json<BlobEncoding>, AppError> {
    let key = params.redis_key()?;
    let mut con = state.redis.get().await?;

    if params.encode.unwrap_or(false) {
        // A blob holding non-UTF-8 payload bytes cannot be returned as a string. This used to
        // be `.unwrap()`ed, so `encode=true` against any binary payload panicked the request.
        let decoded = get_blob_raw::<String>(&mut con, &key).await.map_err(|_| {
            AppError::BadRequest(
                "this blob is not valid UTF-8; request it without encode=true".to_string(),
            )
        })?;
        Ok(Json(BlobEncoding::String(Some(blob_or_404(decoded)?))))
    } else {
        let raw = get_blob_raw::<Vec<u8>>(&mut con, &key).await?;
        Ok(Json(BlobEncoding::Raw(Some(blob_or_404(raw)?))))
    }
}

/// A blob can expire out from under live metadata — `history.rs` documents exactly that — so an
/// absent blob is an ordinary outcome and gets a `404` rather than the panic it used to cause.
fn blob_or_404<T>(blob: Option<T>) -> Result<T, AppError> {
    blob.ok_or_else(|| AppError::NotFound("no blob at that reference".to_string()))
}

pub async fn download_blob_ref(
    State(state): State<AppState>,
    Query(params): Query<BlobTarget>,
) -> Result<Response, AppError> {
    let key = params.redis_key()?;
    let mut con = state.redis.get().await?;

    if params.encode.unwrap_or(false) {
        let data = get_blob_raw::<String>(&mut con, &key).await.map_err(|_| {
            AppError::BadRequest(
                "this blob is not valid UTF-8; request it without encode=true".to_string(),
            )
        })?;
        let headers = [
            (header::CONTENT_TYPE, "text/plain; charset=utf-8"),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=\"blob_ref.txt\"",
            ),
        ];
        Ok((headers, blob_or_404(data)?).into_response())
    } else {
        let data = get_blob_raw::<Vec<u8>>(&mut con, &key).await?;
        let headers = [
            (
                header::CONTENT_TYPE,
                "application/octet-stream; charset=utf-8",
            ),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=\"blob_ref\"",
            ),
        ];
        Ok((headers, blob_or_404(data)?).into_response())
    }
}

/// `GET /history/{id}`.
///
/// The error arm used to `println!` and return `Json(None)` with a `200`, which a caller could
/// not tell from "this workflow does not exist". `auth-plan.md` §9.1 makes this a
/// fetch-then-authorize route, so a denial has to be expressible here.
/// An absent workflow still answers `200` with a null body — that is unchanged.
pub async fn get_wf_history(
    State(state): State<AppState>,
    Path(workflow_id): Path<Uuid>,
) -> Result<Json<Option<WorkflowHistoryMetadataVersion>>, AppError> {
    let mut con = state.immortal_service.history.get_con().await?;
    match WorkflowHistoryMetadata::get_opt(&mut con, &workflow_id.to_string(), true).await {
        Ok(history) => Ok(Json(history.map(WorkflowHistoryMetadataVersion::V1))),
        Err(e) => {
            tracing::error!("reading history for workflow {workflow_id} failed: {e:#}");
            Err(AppError::Error(e))
        }
    }
}

pub async fn get_history(
    State(state): State<AppState>,

    Query(params): Query<HistoryFilter>, // this argument tells axum to parse the request body
                                         // as JSON into a `CreateUser` type
) -> Result<Json<Vec<WorkflowHistoryMetadataVersion>>, AppError> {
    let mut con = state.immortal_service.history.get_con().await?;
    let limit = params
        .limit
        .unwrap_or(HISTORY_DEFAULT_LIMIT)
        .clamp(1, HISTORY_MAX_LIMIT);
    match WorkflowHistoryMetadata::get_all(
        &mut con,
        Some(limit),
        params.offset,
        // No principal exists yet, so every caller is unscoped. When one does, this is the
        // argument it narrows — and `Scope::Queues(vec![])` denies rather than permitting all.
        &Scope::All,
        params
            .task_queues
            .map(|f| f.split(",").map(|f| f.to_string()).collect()),
        params
            .worker_ids
            .map(|f| f.split(",").map(|f| f.to_string()).collect()),
        params
            .worker_instance_ids
            .map(|f| f.split(",").map(|f| f.to_string()).collect()),
        params.status,
        false,
    )
    .await
    {
        Ok(history) => Ok(Json(
            history
                .into_iter()
                .map(WorkflowHistoryMetadataVersion::V1)
                .collect::<Vec<_>>(),
        )),
        Err(e) => {
            // Previously `Json(vec![])` with a `200`, which is indistinguishable from an empty
            // history — and, once a policy narrows this route, from a denial as well.
            tracing::error!("listing workflow history failed: {e:#}");
            Err(AppError::Error(e))
        }
    }
}

#[derive(Deserialize)]
pub struct LogFilter {
    fetch_type: FetchLogs,
    cursor: Option<String>,
    limit: Option<i32>,
    // task_queues: Option<String>,
}

#[derive(Serialize, Deserialize)]
struct LogCursor {
    emitted_at: String,
    event_id: String,
}

#[derive(Serialize)]
pub struct TieredLogPage {
    logs: Vec<OwnedValue>,
    next_cursor: Option<String>,
}

fn log_field(log: &OwnedValue, field: &str) -> Option<String> {
    log.get(field)
        .and_then(|value| value.as_str())
        .map(str::to_owned)
}

fn log_order(log: &OwnedValue) -> (String, String) {
    (
        log_field(log, "emitted_at")
            .or_else(|| log_field(log, "when"))
            .unwrap_or_default(),
        log_field(log, "event_id").unwrap_or_default(),
    )
}

fn matches_log_filter(log: &OwnedValue, workflow: &crate::ws::FetchWorkflowLogs) -> bool {
    workflow
        .activity_id
        .as_ref()
        .is_none_or(|id| log_field(log, "activity_id").as_deref() == Some(id))
        && workflow
            .run_id
            .as_ref()
            .is_none_or(|id| log_field(log, "activity_run_id").as_deref() == Some(id))
}

fn merge_tiered_page(
    mut logs: Vec<OwnedValue>,
    workflow: &crate::ws::FetchWorkflowLogs,
    cursor: Option<&LogCursor>,
    limit: usize,
) -> TieredLogPage {
    let mut seen = std::collections::HashSet::new();
    logs.retain(|log| {
        seen.insert(log_field(log, "event_id").unwrap_or_else(|| format!("legacy:{:?}", log)))
            && matches_log_filter(log, workflow)
    });
    logs.sort_by_key(log_order);
    let mut logs: Vec<_> = logs
        .into_iter()
        .filter(|log| {
            cursor.is_none_or(|cursor| {
                log_order(log) > (cursor.emitted_at.clone(), cursor.event_id.clone())
            })
        })
        .take(limit + 1)
        .collect();
    let has_more = logs.len() > limit;
    logs.truncate(limit);
    let next_cursor = has_more.then(|| logs.last()).flatten().map(|log| {
        let (emitted_at, event_id) = log_order(log);
        serde_json::to_string(&LogCursor {
            emitted_at,
            event_id,
        })
        .expect("cursor serializes")
    });
    TieredLogPage { logs, next_cursor }
}

pub async fn get_logs_v2(
    State(state): State<AppState>,
    Json(payload): Json<LogFilter>,
) -> Result<Json<TieredLogPage>, AppError> {
    // Previously returned an empty page with a 200 for any non-Workflow variant, which a caller
    // could not tell from "this workflow has no logs" — and, once a policy guards this route,
    // could not tell from a denial either. The set-valued variants have no implementation on the
    // HTTP path at all (`utils::log::fetch_log_history_from_redis`), so the honest answer is a
    // refusal. See `docs/http-port-prerequisites.md` item 2.6.
    let FetchLogs::Workflow(workflow) = &payload.fetch_type else {
        return Err(AppError::BadRequest(
            "this route accepts only a Workflow log filter".to_string(),
        ));
    };
    let limit = payload.limit.unwrap_or(100).clamp(1, 1_000) as usize;
    let cursor = payload
        .cursor
        .as_deref()
        .and_then(|value| serde_json::from_str::<LogCursor>(value).ok());
    let mut connection = state.redis.get().await?;
    // Redis stream IDs are an implementation detail; fetch a bounded working range then apply
    // the permanent cross-tier ordering cursor below.
    let mut hot =
        fetch_log_history_from_redis(&payload.fetch_type, &mut connection, &Some(1_000), &None)
            .await?;
    let cursor_order = cursor
        .as_ref()
        .map(|cursor| (cursor.emitted_at.as_str(), cursor.event_id.as_str()));
    let cold = match fetch_archived_workflow_logs(
        &workflow.workflow_id,
        limit + 1,
        cursor_order,
        workflow.activity_id.as_deref(),
        workflow.run_id.as_deref(),
    )
    .await
    {
        Ok(logs) => logs,
        Err(error) => {
            tracing::warn!("log archive read failed; returning available hot logs: {error:#}");
            vec![]
        }
    };
    hot.extend(cold);
    Ok(Json(merge_tiered_page(
        hot,
        workflow,
        cursor.as_ref(),
        limit,
    )))
}
/// The newest lines first, from Redis and then, when Loki is the archive, from Loki.
pub async fn get_logs(
    State(state): State<AppState>,
    Json(payload): Json<LogFilter>, // this argument tells axum to parse the request body
) -> Result<Json<Vec<OwnedValue>>, AppError> {
    // Same refusal as `get_logs_v2`: the non-Workflow arms of
    // `fetch_log_history_from_redis` are a commented-out body and an empty match arm, so a
    // set-valued request here has always returned an empty list with a 200.
    let FetchLogs::Workflow(workflow) = &payload.fetch_type else {
        return Err(AppError::BadRequest(
            "this route accepts only a Workflow log filter".to_string(),
        ));
    };
    let loki = if crate::logging_state::loki_is_archive() {
        crate::loki::client()?
    } else {
        None
    };
    let mut con = state.redis.get().await?;
    let limit = payload.limit.unwrap_or(100).max(0) as usize;
    let logs = fetch_latest_logs(workflow, &mut con, loki, limit, payload.cursor.as_deref())
        .await
        .map_err(|error| {
            if error.is::<ArchiveUnavailable>() {
                tracing::error!("{error:#}");
                AppError::ServiceUnavailable("the log archive (Loki) can't be read")
            } else {
                error.into()
            }
        })?;
    Ok(Json(logs))
}

pub async fn get_workers(
    State(state): State<AppState>,
    // this argument tells axum to parse the request body
    // as JSON into a `CreateUser` type
) -> impl IntoResponse {
    // println!("waiting to read workers");
    let workers = state.immortal_service.workers.read().await;

    // println!("workers read");
    let mut registered_workers = Vec::new();
    for (instance_id, worker) in workers.iter() {
        registered_workers.push(Worker {
            registered_on: worker.registered_on,
            id: instance_id.clone(),
            worker_id: worker.worker_id.clone(),
            workflows: worker.registered_workflows.clone(),
            activities: worker.registered_activities.clone(),
            task_queue: worker.task_queue.clone(),
            activity_capacity: worker.activity_capacity,
            workflow_capacity: worker.workflow_capacity,
            max_activity_capacity: worker.max_activity_capacity,
            max_workflow_capacity: worker.max_workflow_capacity,
            configured_activity_capacity: worker.configured_activity_capacity,
            configured_workflow_capacity: worker.configured_workflow_capacity,
            accepts_activity_capacity: worker.accepts_activity_capacity,
            paused: worker.paused,
        });
    }

    // this will be converted into a JSON response
    // with a status code of `201 Created`
    Json(registered_workers)
}

pub async fn update_worker(
    State(state): State<AppState>,
    Path(id): Path<Uuid>,
    Json(change): Json<crate::dispatch_settings::WorkerSettingsChange>,
) -> Result<StatusCode, AppError> {
    state.immortal_service.update_worker(&id, &change).await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn get_logging_metrics() -> Json<crate::LoggingMetricsSnapshot> {
    Json(crate::logging_metrics_snapshot())
}

pub async fn get_task_queues(
    State(state): State<AppState>,
    // this argument tells axum to parse the request body
    // as JSON into a `CreateUser` type
) -> impl IntoResponse {
    // println!("waiting to read workers");
    let mut task_queues = vec![];
    let workers = state.immortal_service.workers.read().await;

    // println!("workers read");
    for (_worker_id, worker) in workers.iter() {
        if !task_queues.contains(&worker.task_queue) {
            task_queues.push(worker.task_queue.clone());
        }
    }

    // this will be converted into a JSON response
    // with a status code of `201 Created`
    Json(task_queues)
}

pub async fn get_registered_workflows(
    State(state): State<AppState>,
    Path(task_queue): Path<String>,
    // this argument tells axum to parse the request body
    // as JSON into a `CreateUser` type
) -> impl IntoResponse {
    // println!("waiting to read workers");
    let mut workflow_types = HashMap::new();
    let workers = state.immortal_service.workers.read().await;

    // println!("workers read");
    for (_worker_id, worker) in workers.iter() {
        if worker.task_queue == task_queue {
            let registered_workflows: Vec<_> = worker.registered_workflows.iter().collect();
            for (key, registered_workflow) in registered_workflows {
                if !workflow_types.contains_key(key) {
                    workflow_types.insert(key.clone(), registered_workflow.clone());
                }
            }
        }
    }

    // this will be converted into a JSON response
    // with a status code of `201 Created`
    Json(workflow_types)
}

pub async fn get_registered_activities(
    State(state): State<AppState>,
    Path(task_queue): Path<String>,
    // this argument tells axum to parse the request body
    // as JSON into a `CreateUser` type
) -> impl IntoResponse {
    // println!("waiting to read workers");
    let mut activity_types = HashMap::new();
    let workers = state.immortal_service.workers.read().await;

    // println!("workers read");
    for (_worker_id, worker) in workers.iter() {
        if worker.task_queue == task_queue {
            let registered_activities: Vec<_> = worker.registered_activities.iter().collect();
            for (key, registered_activity) in registered_activities {
                if !activity_types.contains_key(key) {
                    activity_types.insert(key.clone(), registered_activity.clone());
                }
            }
        }
    }

    // this will be converted into a JSON response
    // with a status code of `201 Created`
    Json(activity_types)
}

//
// pub async fn get_registered_notifications(
//     State(state): State<AppState>,
//     // this argument tells axum to parse the request body
//     // as JSON into a `CreateUser` type
// ) -> impl IntoResponse {
//     println!("waiting to read workers");
//     let mut activity_types = HashMap::new();
//     let workers = state.immortal_service.workers.read().await;
//
//     println!("workers read");
//     for (_worker_id, worker) in workers.iter() {
//         // if worker.task_queue == task_queue {
//             let registered_activities: Vec<_> = worker.registered_activities.iter().collect();
//             for (key, registered_activity) in registered_activities {
//                 if !activity_types.contains_key(key) {
//                     activity_types.insert(key.clone(), registered_activity.clone());
//                 }
//             }
//         // }
//     }
//
//     // this will be converted into a JSON response
//     // with a status code of `201 Created`
//     Json(activity_types)
// }

#[cfg(test)]
mod tiered_log_tests {
    use super::*;

    fn log(event_id: &str, emitted_at: &str, activity_id: &str) -> OwnedValue {
        simd_json::json!({
            "event_id": event_id,
            "emitted_at": emitted_at,
            "activity_id": activity_id,
            "activity_run_id": "run-1",
        })
    }

    #[test]
    fn tiered_page_deduplicates_filters_orders_and_advances_cursor() {
        let workflow = crate::ws::FetchWorkflowLogs {
            workflow_id: "workflow".into(),
            activity_id: Some("activity".into()),
            run_id: Some("run-1".into()),
        };
        let input = vec![
            log("event-3", "2025-01-01T00:00:03Z", "activity"),
            log("event-1", "2025-01-01T00:00:01Z", "activity"),
            log("event-1", "2025-01-01T00:00:01Z", "activity"),
            log("event-2", "2025-01-01T00:00:02Z", "other"),
        ];
        let first = merge_tiered_page(input.clone(), &workflow, None, 1);
        assert_eq!(log_field(&first.logs[0], "event_id").as_deref(), Some("event-1"));
        let cursor: LogCursor = serde_json::from_str(first.next_cursor.as_deref().unwrap()).unwrap();

        let second = merge_tiered_page(input, &workflow, Some(&cursor), 2);
        assert_eq!(second.logs.len(), 1);
        assert_eq!(log_field(&second.logs[0], "event_id").as_deref(), Some("event-3"));
        assert!(second.next_cursor.is_none());
    }
}

//pub async fn get_workflow_queue(
//    State(state): State<ImmortalService>,
//    // this argument tells axum to parse the request body
//    // as JSON into a `CreateUser` type
//) -> impl IntoResponse {
//    Json(state.workflow_queue.lock().await.clone())
//}
//
// pub async fn get_workflow_queue(
//     State(state): State<ImmortalService>,
//     // this argument tells axum to parse the request body
//     // as JSON into a `CreateUser` type
// ) -> impl IntoResponse {
//     Json(
//         state
//             .workflow_queue
//             .lock()
//             .await
//             .iter()
//             .map(|f| {
//                 (
//                     f.0.clone(),
//                     f.1.iter()
//                         .map(|f| (f.0.clone(), f.1.clone()))
//                         .collect::<Vec<_>>(),
//                 )
//             })
//             .collect::<HashMap<_, _>>(),
//     )
// }
//

pub async fn get_workflow_queue(
    State(state): State<AppState>,
    // this argument tells axum to parse the request body
    // as JSON into a `CreateUser` type
) -> impl IntoResponse {
    Json(
        state
            .immortal_service
            .workflow_queue
            .lock()
            .await
            .iter()
            .map(|f| {
                (
                    f.0.clone(),
                    f.1.iter()
                        .map(|f| (f.0.clone(), f.1.clone()))
                        .collect::<Vec<_>>(),
                )
            })
            .collect::<HashMap<_, _>>(),
    )
}

pub async fn get_activity_queue(
    State(state): State<AppState>,
    // this argument tells axum to parse the request body
    // as JSON into a `CreateUser` type
) -> impl IntoResponse {
    Json(
        state
            .immortal_service
            .activity_queue
            .lock()
            .await
            .iter()
            .map(|f| {
                (
                    f.0.clone(),
                    f.1.iter().map(|f| f.0.clone()).collect::<Vec<_>>(),
                )
            })
            .collect::<HashMap<_, _>>(),
    )
}

pub async fn get_call_queue(
    State(state): State<AppState>,
    // this argument tells axum to parse the request body
    // as JSON into a `CreateUser` type
) -> impl IntoResponse {
    Json(
        state
            .immortal_service
            .call_queue
            .lock()
            .await
            .iter()
            .map(|f| {
                (
                    f.0.clone(),
                    f.1.iter()
                        .map(|f| (f.0.clone(), f.1.clone()))
                        .collect::<Vec<_>>(),
                )
            })
            .collect::<HashMap<_, _>>(),
    )
}

pub async fn running_calls(
    State(state): State<AppState>,
    // this argument tells axum to parse the request body
    // as JSON into a `CreateUser` type
) -> impl IntoResponse {
    Json(
        state
            .immortal_service
            .running_calls
            .read()
            .await
            .iter()
            .map(|f| (f.0.clone(), f.1 .1.clone()))
            .collect::<HashMap<_, _>>(),
    )
}

pub async fn running_activities(
    State(state): State<AppState>,
    // this argument tells axum to parse the request body
    // as JSON into a `CreateUser` type
) -> impl IntoResponse {
    Json(
        state
            .immortal_service
            .running_activities
            .read()
            .await
            .iter()
            .map(|f| (f.0.clone(), f.1 .2.clone()))
            .collect::<HashMap<_, _>>(),
    )
}
//
// pub async fn running_workflows(
//     State(state): State<ImmortalService>,
//     // this argument tells axum to parse the request body
//     // as JSON into a `CreateUser` type
// ) -> impl IntoResponse {
//     Json(
//         state
//             .running_calls
//             .read()
//             .await
//             .iter()
//             .map(|f| (f.0.clone(), f.1.2.clone()))
//             .collect::<HashMap<_, _>>(),
//     )
// }
