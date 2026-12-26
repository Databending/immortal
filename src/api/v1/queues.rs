//! Task-queue inspection and management.
//!
//! Everything here acts on work that is still *waiting*: the dispatchers have not
//! handed it to a worker yet. Work already running is reached through
//! `/workflow/kill/{id}` instead, which is why cancelling a queued workflow is a
//! separate route from killing a running one.
//!
//! `/task-queues` stays as it was — a bare list of names, which the cron form reads.
//! These routes are the richer view the queue dashboard needs.

use std::collections::{HashMap, HashSet};

use axum::{
    extract::{Path, State},
    Json,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::error::AppError;
use crate::state::AppState;

/// Counts for one task queue. `workers` is how many are registered on it, so a queue
/// with pending work and no workers reads as a queue nothing can drain.
#[derive(Debug, Clone, Default, Serialize)]
pub struct TaskQueueSummary {
    pub name: String,
    pub paused: bool,
    pub workers: usize,
    pub pending_workflows: usize,
    pub pending_activities: usize,
    pub running_workflows: usize,
    pub running_activities: usize,
    pub workflow_capacity: i32,
    pub max_workflow_capacity: i32,
    pub activity_capacity: i32,
    pub max_activity_capacity: i32,
    /// When the longest-waiting pending activity was scheduled. Pending workflows carry
    /// no enqueue time on the queue, so there is no equivalent for them.
    pub oldest_pending_activity: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct QueuedWorkflow {
    /// 0-based position in the queue; 0 is dispatched next.
    pub position: usize,
    pub workflow_id: String,
    pub workflow_type: String,
    pub workflow_version: String,
    pub task_queue: String,
    /// True when a caller is blocked waiting on this run to start.
    pub has_waiter: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct QueuedActivity {
    pub position: usize,
    /// The id the dispatcher will use, which is what cancelling addresses.
    pub activity_id: String,
    pub activity_type: String,
    pub workflow_id: String,
    pub task_queue: String,
    pub scheduled: DateTime<Utc>,
    /// Position of the activity within its workflow.
    pub index: usize,
    /// True when this entry is a re-attempt rather than a first run.
    pub is_retry: bool,
    pub waiters: usize,
    pub workflow_epoch: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct TaskQueueDetail {
    #[serde(flatten)]
    pub summary: TaskQueueSummary,
    pub workflows: Vec<QueuedWorkflow>,
    pub activities: Vec<QueuedActivity>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PauseResponse {
    pub name: String,
    pub paused: bool,
    /// False when the queue was already in the requested state.
    pub changed: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct PurgeResponse {
    pub name: String,
    pub workflows_removed: usize,
    pub activities_removed: usize,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ReorderRequest {
    /// Workflow ids in the order they should be dispatched. Ids left out keep their
    /// relative order behind the ones listed.
    pub ordered_ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ReorderResponse {
    pub name: String,
    pub workflows: Vec<QueuedWorkflow>,
    /// Ids that were asked for but are no longer queued — the caller was looking at a
    /// stale order, and the rest of it was still applied.
    pub unknown_ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CancelResponse {
    pub name: String,
    pub cancelled: String,
}

/// Per-queue totals gathered from the worker registry.
#[derive(Default)]
struct WorkerTotals {
    workers: usize,
    workflow_capacity: i32,
    max_workflow_capacity: i32,
    activity_capacity: i32,
    max_activity_capacity: i32,
}

/// Everything the summaries are built from.
///
/// Each lock is taken, copied out and released on its own rather than held together:
/// the counts are a snapshot either way, and nothing here can then sit in the middle
/// of the dispatchers' lock order.
struct QueueSnapshot {
    paused: HashSet<String>,
    worker_totals: HashMap<String, WorkerTotals>,
    pending_workflows: HashMap<String, usize>,
    pending_activities: HashMap<String, usize>,
    oldest_pending_activity: HashMap<String, DateTime<Utc>>,
    running_workflows: HashMap<String, usize>,
    running_activities: HashMap<String, usize>,
}

impl QueueSnapshot {
    async fn gather(state: &AppState) -> Self {
        let service = &state.immortal_service;

        let paused = service.paused_task_queue_names().await;

        let mut worker_totals: HashMap<String, WorkerTotals> = HashMap::new();
        // Running activities record the worker that holds them, not a task queue, so
        // they are attributed through the worker registry.
        let mut queue_by_worker_instance: HashMap<Uuid, String> = HashMap::new();
        {
            let workers = service.workers.read().await;
            for worker in workers.values() {
                let totals = worker_totals.entry(worker.task_queue.clone()).or_default();
                totals.workers += 1;
                totals.workflow_capacity += worker.workflow_capacity;
                totals.max_workflow_capacity += worker.max_workflow_capacity;
                totals.activity_capacity += worker.activity_capacity;
                totals.max_activity_capacity += worker.max_activity_capacity;
                queue_by_worker_instance.insert(worker.instance_id, worker.task_queue.clone());
            }
        }

        let mut pending_workflows = HashMap::new();
        {
            let queues = service.workflow_queue.lock().await;
            for (name, queue) in queues.iter() {
                pending_workflows.insert(name.clone(), queue.len());
            }
        }

        let mut pending_activities = HashMap::new();
        let mut oldest_pending_activity = HashMap::new();
        {
            let queues = service.activity_queue.lock().await;
            for (name, queue) in queues.iter() {
                pending_activities.insert(name.clone(), queue.len());
                if let Some(oldest) = queue.iter().map(|item| item.2).min() {
                    oldest_pending_activity.insert(name.clone(), oldest);
                }
            }
        }

        let mut running_workflows: HashMap<String, usize> = HashMap::new();
        {
            let running = service.running_workflows.read().await;
            for item in running.values() {
                *running_workflows
                    .entry(item.1.additional_properties.task_queue.clone())
                    .or_default() += 1;
            }
        }

        let mut running_activities: HashMap<String, usize> = HashMap::new();
        {
            let running = service.running_activities.read().await;
            for item in running.values() {
                if let Some(name) = queue_by_worker_instance.get(&item.2.worker_instance_id) {
                    *running_activities.entry(name.clone()).or_default() += 1;
                }
            }
        }

        Self {
            paused,
            worker_totals,
            pending_workflows,
            pending_activities,
            oldest_pending_activity,
            running_workflows,
            running_activities,
        }
    }

    /// Every queue worth showing: one with workers, one with work waiting or running,
    /// and one that is only paused — a paused queue still has to be listed, or there
    /// would be no way to find it again and resume it.
    fn names(&self) -> Vec<String> {
        let mut names: HashSet<&String> = HashSet::new();
        names.extend(self.worker_totals.keys());
        names.extend(self.pending_workflows.keys());
        names.extend(self.pending_activities.keys());
        names.extend(self.running_workflows.keys());
        names.extend(self.running_activities.keys());
        names.extend(self.paused.iter());

        let mut names: Vec<String> = names.into_iter().cloned().collect();
        names.sort();
        names
    }

    fn summary(&self, name: &str) -> TaskQueueSummary {
        let totals = self.worker_totals.get(name);
        TaskQueueSummary {
            name: name.to_string(),
            paused: self.paused.contains(name),
            workers: totals.map(|t| t.workers).unwrap_or(0),
            pending_workflows: self.pending_workflows.get(name).copied().unwrap_or(0),
            pending_activities: self.pending_activities.get(name).copied().unwrap_or(0),
            running_workflows: self.running_workflows.get(name).copied().unwrap_or(0),
            running_activities: self.running_activities.get(name).copied().unwrap_or(0),
            workflow_capacity: totals.map(|t| t.workflow_capacity).unwrap_or(0),
            max_workflow_capacity: totals.map(|t| t.max_workflow_capacity).unwrap_or(0),
            activity_capacity: totals.map(|t| t.activity_capacity).unwrap_or(0),
            max_activity_capacity: totals.map(|t| t.max_activity_capacity).unwrap_or(0),
            oldest_pending_activity: self.oldest_pending_activity.get(name).copied(),
        }
    }
}

/// The pending workflows of one queue, in dispatch order.
async fn queued_workflows(state: &AppState, task_queue: &str) -> Vec<QueuedWorkflow> {
    let queues = state.immortal_service.workflow_queue.lock().await;
    queues
        .get(task_queue)
        .map(|queue| {
            queue
                .iter()
                .enumerate()
                .map(|(position, item)| QueuedWorkflow {
                    position,
                    workflow_id: item.0.clone(),
                    workflow_type: item.1.workflow_type.clone(),
                    workflow_version: item.1.workflow_version.clone(),
                    task_queue: item.1.task_queue.clone(),
                    has_waiter: item.2.as_ref().is_some_and(|tx| tx.receiver_count() > 0),
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The pending activities of one queue, in dispatch order.
async fn queued_activities(state: &AppState, task_queue: &str) -> Vec<QueuedActivity> {
    let queues = state.immortal_service.activity_queue.lock().await;
    queues
        .get(task_queue)
        .map(|queue| {
            queue
                .iter()
                .enumerate()
                .map(|(position, item)| {
                    let (options, txs, scheduled, index, activity_id) =
                        (&item.0, &item.1, item.2, item.3, &item.4);
                    QueuedActivity {
                        position,
                        // Same id the dispatcher resolves, so it addresses this entry.
                        activity_id: activity_id
                            .clone()
                            .unwrap_or_else(|| options.idempotency_key.clone()),
                        activity_type: options.activity_type.clone(),
                        workflow_id: options.workflow_id.clone(),
                        task_queue: options.task_queue.clone(),
                        scheduled,
                        index,
                        is_retry: activity_id.is_some(),
                        waiters: txs.iter().filter(|tx| !tx.is_closed()).count(),
                        workflow_epoch: options.workflow_epoch,
                    }
                })
                .collect()
        })
        .unwrap_or_default()
}

pub async fn get_queues(State(state): State<AppState>) -> Json<Vec<TaskQueueSummary>> {
    let snapshot = QueueSnapshot::gather(&state).await;
    Json(
        snapshot
            .names()
            .iter()
            .map(|name| snapshot.summary(name))
            .collect(),
    )
}

pub async fn get_queue(
    State(state): State<AppState>,
    Path(task_queue): Path<String>,
) -> Result<Json<TaskQueueDetail>, AppError> {
    let snapshot = QueueSnapshot::gather(&state).await;
    if !snapshot.names().contains(&task_queue) {
        return Err(AppError::NotFound(format!(
            "no task queue named {task_queue}"
        )));
    }

    Ok(Json(TaskQueueDetail {
        summary: snapshot.summary(&task_queue),
        workflows: queued_workflows(&state, &task_queue).await,
        activities: queued_activities(&state, &task_queue).await,
    }))
}

pub async fn pause_queue(
    State(state): State<AppState>,
    Path(task_queue): Path<String>,
) -> Result<Json<PauseResponse>, AppError> {
    let changed = state.immortal_service.pause_task_queue(&task_queue).await?;
    Ok(Json(PauseResponse {
        name: task_queue,
        paused: true,
        changed,
    }))
}

pub async fn resume_queue(
    State(state): State<AppState>,
    Path(task_queue): Path<String>,
) -> Result<Json<PauseResponse>, AppError> {
    let changed = state.immortal_service.resume_task_queue(&task_queue).await?;
    Ok(Json(PauseResponse {
        name: task_queue,
        paused: false,
        changed,
    }))
}

pub async fn purge_queue(
    State(state): State<AppState>,
    Path(task_queue): Path<String>,
) -> Json<PurgeResponse> {
    let (workflows_removed, activities_removed) =
        state.immortal_service.purge_task_queue(&task_queue).await;
    Json(PurgeResponse {
        name: task_queue,
        workflows_removed,
        activities_removed,
    })
}

pub async fn reorder_queue_workflows(
    State(state): State<AppState>,
    Path(task_queue): Path<String>,
    Json(payload): Json<ReorderRequest>,
) -> Result<Json<ReorderResponse>, AppError> {
    let unknown_ids = state
        .immortal_service
        .reorder_workflow_queue(&task_queue, &payload.ordered_ids)
        .await
        .ok_or_else(|| {
            AppError::NotFound(format!("no workflows are queued on {task_queue}"))
        })?;

    Ok(Json(ReorderResponse {
        name: task_queue.clone(),
        // The order that actually took effect, so a caller that sent a stale list can
        // reconcile without a second request.
        workflows: queued_workflows(&state, &task_queue).await,
        unknown_ids,
    }))
}

pub async fn cancel_queued_workflow(
    State(state): State<AppState>,
    Path(workflow_id): Path<String>,
) -> Result<Json<CancelResponse>, AppError> {
    let name = state
        .immortal_service
        .cancel_queued_workflow(&workflow_id)
        .await
        .ok_or_else(|| {
            AppError::NotFound(format!(
                "no queued workflow {workflow_id}; a run a worker already started has to be killed instead"
            ))
        })?;

    Ok(Json(CancelResponse {
        name,
        cancelled: workflow_id,
    }))
}

pub async fn cancel_queued_activity(
    State(state): State<AppState>,
    Path((workflow_id, activity_id)): Path<(String, String)>,
) -> Result<Json<CancelResponse>, AppError> {
    let name = state
        .immortal_service
        .cancel_queued_activity(&workflow_id, &activity_id)
        .await
        .ok_or_else(|| {
            AppError::NotFound(format!(
                "no queued activity {activity_id} for workflow {workflow_id}"
            ))
        })?;

    Ok(Json(CancelResponse {
        name,
        cancelled: activity_id,
    }))
}
