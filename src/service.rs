use crate::alerting::{AlertEventV1, Alerting};
use crate::cron::CronManager;
use crate::dispatch_settings::{self, WorkerKey, WorkerSettings, WorkerSettingsChange};
use crate::error::AppError;
use crate::history::{self, workflow_output_key, History};
use crate::history::{
    get_blob_raw, payload_to_blob_ref, run_output_blob_key, ActivityHistory, ActivityRun,
    Status as HistoryStatus, WorkflowHistory,
};
use crate::history_metadata::{ActivityHistoryMetadata, WorkerOwner, WorkflowHistoryMetadata};
use crate::metrics::IdentifiableMetrics;
use crate::timeline::{WorkflowTimelineEntryV1, WorkflowTimelineEventV1};
use crate::{
    ActivityProperties, CallProperties, KillState, Notification, RegisteredWorker,
    RunningProperties,
};
use bb8_redis::{bb8, RedisConnectionManager};
use chrono::{DateTime, Duration, TimeDelta, Utc};
use immortal::immortal_worker_action_v1::Action as WorkerAction;
use immortal_lib::common::{Payload, Payloads};
use immortal_lib::failure;
use immortal_lib::immortal::RequestStartActivityOptionsV1;
use immortal_lib::immortal::{
    self, call_result_v1, call_result_version, call_version, client_start_workflow_options_version,
    immortal_worker_action_version, ActivityResultV1, CallResultV1, CallResultVersion, CallVersion,
    ClientStartWorkflowOptionsV1, ClientStartWorkflowOptionsVersion, ImmortalWorkerActionV1,
    ImmortalWorkerActionVersion, StartWorkflowOptionsV1,
};
use immortal_lib::immortal::{workflow_result_v1, WorkflowResultV1};
use rand::Rng;
use serde::Serialize;
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;
use tokio::sync::{broadcast, mpsc, watch, Mutex, Notify, RwLock};
use tonic::Status;
use tracing::{error, info};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct CallOptions {
    pub call_type: String,
    pub input: Option<Payload>,
    pub task_queue: String,
}

#[derive(Debug, Clone)]
pub struct ImmortalService {
    pub alerting: Alerting,
    pub redis_pool: bb8::Pool<RedisConnectionManager>,
    pub cron_manager: Arc<Mutex<CronManager>>,
    pub metrics_stream: broadcast::Sender<IdentifiableMetrics>,
    pub workers: Arc<RwLock<HashMap<Uuid, RegisteredWorker>>>,
    // log_streams: (
    //     broadcast::Sender<LogStreamUpdate>,
    //     Arc<Mutex<HashMap<String, LogStream>>>,
    // ),
    pub history: History,

    pub notification_tx: Arc<tokio::sync::broadcast::Sender<Notification>>,
    pub notification_rx: Arc<tokio::sync::broadcast::Receiver<Notification>>,

    pub call_notify: Arc<Notify>,
    pub running_calls: Arc<
        RwLock<
            HashMap<
                String,
                Box<(
                    Option<tokio::sync::mpsc::Sender<CallResultV1>>,
                    RunningProperties<CallProperties>,
                )>,
            >,
        >,
    >,
    // THIS SHOULD BE CHANGED. FOR NOW I AM JUST GOING TO CALL THEM ORPHANED AND ORPHANED2
    // ORPHANED2 IS PROBABLY THE TRUE DEFINITION OF AN ORPHANED WORKFLOW/ACTIVITY
    // THE ORIGINAL ORPHANED WAS JUST A WAY TO DEAL WITH WORKFLOWS AND ACTIVITIES THAT WERE STILL
    // RUNNING WHEN THE SERVER DISCONNECTED.
    // THIS WILL BE FIXED BY
    // 1) HAVING WORKERS STATE ON CONNECT WHAT WORKERS AND ACTIVITIES ARE RUNNING
    // 2) MOVING A LOT OF THIS TO REDIS SO THAT SERVERS CAN DISCONNECT WITHOUT AFFECTHING THE REST
    //    OF THE APPLICATION
    // WE STILL NEED TO FIGURE OUT WHAT TO DO WHEN A SERVER DISCONNECTS FOR LONG ENOUGH AND THE
    // WORKER BUILDS UP A QUEUE OF COMPLETED WORKFLOWS AND ACTIVITIES
    pub orphaned_activities: Arc<RwLock<HashMap<String, tokio::sync::oneshot::Sender<bool>>>>,
    pub orphaned_workflows: Arc<RwLock<HashMap<String, tokio::sync::oneshot::Sender<bool>>>>,
    pub activity_notify: Arc<Notify>,
    pub running_activities: Arc<
        RwLock<
            HashMap<
                String,
                Box<(
                    // worker instance id
                    Uuid,
                    Vec<tokio::sync::oneshot::Sender<ActivityResultV1>>,
                    RunningProperties<ActivityProperties>,
                )>,
            >,
        >,
    >,
    pub running_workflows: Arc<
        RwLock<
            HashMap<
                String,
                Box<(
                    // worker instance id
                    Uuid,
                    RunningProperties<ClientStartWorkflowOptionsV1>,
                )>,
            >,
        >,
    >,
    pub call_queue: Arc<
        Mutex<
            HashMap<
                String,
                VecDeque<
                    Box<(
                        String,
                        CallOptions,
                        Option<tokio::sync::mpsc::Sender<CallResultV1>>,
                        // when it was enqueued; the dispatcher reaps entries older than
                        // CALL_QUEUE_TIMEOUT so a caller cannot block on a call that no worker
                        // will ever pick up
                        DateTime<Utc>,
                    )>,
                >,
            >,
        >,
    >,
    pub workflow_notify: Arc<Notify>,
    /// Task queues whose pending work the dispatchers must leave alone.
    /// Pausing only stops *dispatch*: enqueueing still works and already-running
    /// workflows and activities run to completion.
    pub paused_task_queues: Arc<RwLock<HashSet<String>>>,
    /// What operators set per worker. Held for the whole of any change to it or to
    /// `paused_task_queues`, so Redis and memory change in the same order.
    /// Lock order: this, then `workers`.
    pub worker_settings: Arc<Mutex<HashMap<WorkerKey, WorkerSettings>>>,
    pub workflow_queue: Arc<
        Mutex<
            HashMap<
                String,
                VecDeque<
                    Box<(
                        String,
                        ClientStartWorkflowOptionsV1,
                        Option<watch::Sender<i32>>,
                    )>,
                >,
            >,
        >,
    >,
    pub activity_queue: Arc<
        Mutex<
            HashMap<
                String,
                VecDeque<
                    Box<(
                        RequestStartActivityOptionsV1,
                        // THIS WILL ALMOST ALWAYS BE 1
                        Vec<tokio::sync::oneshot::Sender<ActivityResultV1>>,
                        DateTime<Utc>,
                        // activity position index within workflow
                        usize,
                        // activity_id
                        Option<String>,
                    )>,
                >,
            >,
        >,
    >,
}

enum AdjustCapacity {
    Workflow,
    Activity,
}

// --- Activity retry policy (tweak as needed) ---
const ACTIVITY_MAX_ATTEMPTS: usize = 3;
const ACTIVITY_BACKOFF_BASE_MS: u64 = 1_000; // 1s
const ACTIVITY_BACKOFF_FACTOR: u64 = 2;
const ACTIVITY_BACKOFF_JITTER_MS: u64 = 250;

// Build RequestStartActivityOptionsV1 from history for a retry.
// We infer task_queue from the workflow (common case). If your activities
// use a different queue, swap this to your preferred source.
async fn build_retry_activity_options(
    history: &History,
    workflow_id: &str,
    // activity_id: &str,
    activity: &ActivityHistoryMetadata,
) -> anyhow::Result<immortal::RequestStartActivityOptionsV1> {
    let mut con = history.get_con().await?;
    // use immortal_lib::common::Payload;
    if let Some(_workflow_metadata) = WorkflowHistoryMetadata::get_opt(&mut con, &workflow_id, true)
        .await
        .map_err(|e| {
            println!("Failed to get workflow history: {:?}", e);
            Status::internal("Failed to get workflow history")
        })?
    {
        let mut activity_input = None;
        if let Some(blob_ref) = &activity.input {
            // The blob carries its own TTL and is not refreshed when the metadata around it is,
            // so it can be gone while `activity.input` still points at it. This runs inside the
            // watchdog via `completed_activity_inner`, where a panic would end activity timeouts,
            // call timeouts and orphan recovery for the rest of the process.
            let data = get_blob_raw::<Vec<u8>>(&mut con, &blob_ref.path)
                .await?
                .ok_or_else(|| {
                    anyhow::anyhow!("activity input blob missing at {}", blob_ref.path)
                })?;
            activity_input = Some(Payload {
                data,
                metadata: blob_ref.metadata.clone().unwrap_or_default(),
            });
        }
        Ok(RequestStartActivityOptionsV1 {
            workflow_id: workflow_id.to_string(),
            // activity_id: activity_id.clone(),
            activity_type: activity.activity_type.clone(),
            activity_input,
            task_queue: activity.task_queue.clone().unwrap_or("".to_string()),
            // Reasonable defaults; override if you persist these in history
            heartbeat_timeout: activity.heartbeat_timeout.map(|f| f.into()),
            schedule_to_start_timeout: activity.schedule_to_start_timeout.map(|f| f.into()),
            schedule_to_close_timeout: activity.schedule_to_close_timeout.map(|f| f.into()),
            start_to_close_timeout: activity.start_to_close_timeout.map(|f| f.into()),
            ..Default::default()
        })
    } else {
        Err(anyhow::anyhow!("Workflow not found"))
    }
    // Grab the workflow to infer its task_queue

    // let wf_metadata = history.get

    // WHY THE FUCK WAS I DOING THIS???????
    // Serialize the activity input (it’s stored as OwnedValue in history)
    // let activity_input = if let Some(v) = &activity.input {
    //     let mut tmp = simd_json::to_vec(v)?;
    //     Some(Payload {
    //         data: std::mem::take(&mut tmp),
    //         ..Default::default()
    //     })
    // } else {
    //     None
    // };
}

// Schedule a retry with exponential backoff (+ jitter)
impl ImmortalService {
    /// Build a service over a Redis pool and a cron manager.
    ///
    /// Spawns none of the background threads — `main` starts those explicitly after
    /// construction, which is what lets a test build the same service without them.
    /// Extracted from `main` so `tests/` can construct one; see
    /// `docs/http-port-prerequisites.md` item 2.1.
    pub fn new(
        pool: bb8::Pool<RedisConnectionManager>,
        cron_manager: Arc<Mutex<CronManager>>,
    ) -> Self {
        let (metrics_stream, _) = broadcast::channel::<IdentifiableMetrics>(1024);
        let (notification_tx, notification_rx) = broadcast::channel(100);
        Self {
            alerting: crate::alerting::Alerting::start(pool.clone()),
            cron_manager,
            metrics_stream,
            notification_tx: Arc::new(notification_tx),
            notification_rx: Arc::new(notification_rx),
            orphaned_activities: Arc::new(RwLock::new(HashMap::new())),
            orphaned_workflows: Arc::new(RwLock::new(HashMap::new())),
            workflow_queue: Arc::new(Mutex::new(HashMap::new())),
            workflow_notify: Arc::new(Notify::new()),
            paused_task_queues: Arc::new(RwLock::new(HashSet::new())),
            worker_settings: Arc::new(Mutex::new(HashMap::new())),
            activity_notify: Arc::new(Notify::new()),
            call_notify: Arc::new(Notify::new()),
            activity_queue: Arc::new(Mutex::new(HashMap::new())),
            call_queue: Arc::new(Mutex::new(HashMap::new())),
            history: History::new(&pool),
            redis_pool: pool,
            workers: Arc::new(RwLock::new(HashMap::new())),
            running_activities: Arc::new(RwLock::new(HashMap::new())),
            running_workflows: Arc::new(RwLock::new(HashMap::new())),
            running_calls: Arc::new(RwLock::new(HashMap::new())),
        }
    }


    pub async fn completed_workflow_inner(
        &self,
        workflow_result: WorkflowResultV1,
    ) -> Result<(), Status> {
        // A panic here reaches the worker as a reset stream, which its outbox reads as a
        // retryable transport error and resends forever, blocking every completion behind it.
        // Report Redis trouble as a status the worker can retry cleanly instead.
        let mut con = self.history.get_con().await.map_err(|e| {
            error!("Failed to fetch redis connection: {:?}", e);
            Status::internal("Failed to fetch redis connection")
        })?;

        let workflow_metadata =
            WorkflowHistoryMetadata::get_opt(&mut con, &workflow_result.workflow_id, true)
                .await
                .map_err(|e| {
                    println!("Failed to get workflow history: {:?}", e);
                    Status::internal("Failed to get workflow history")
                })?;

        // Fetch workflow history
        // let workflow_opt = self
        //     .history
        //     .get_workflow(&workflow_result.workflow_id)
        //     .await
        //     .map_err(|e| {
        //         println!("Failed to get workflow history: {:?}", e);
        //         Status::internal("Failed to get workflow history")
        //     })?;

        self.workflow_notify.notify_one();
        let mut workflow = match workflow_metadata {
            Some(wf) => wf,
            None => {
                error!(
                    "Workflow history not found: {}",
                    workflow_result.workflow_id
                );
                return Err(Status::not_found("Workflow history not found"));
            }
        };

        // Update end time
        workflow.end_time = Some(chrono::Utc::now());

        let _worker_id = workflow_result.worker_id.clone();
        let worker_instance_id = Uuid::parse_str(&workflow_result.worker_instance_id)
            .map_err(|_e| Status::invalid_argument("Worker Instance ID should be UUID v4."))?;
        let workflow_id = workflow_result.workflow_id.clone();

        let workflow_output;

        if workflow_result.epoch != workflow.epoch {
            println!("RETURNING EARLY BECAUSE OF MISMATCHED EPOCH");
            // THIS IS NO LONGER THE LATEST WF RUN. IGNORE IT
            return Ok(());
        }
        if let Some(owner) = &workflow.owner {
            if owner.instance_id.to_string() != workflow_result.worker_instance_id {
                return Ok(());
            }
        }

        self.running_workflows
            .write()
            .await
            .remove(&workflow_result.workflow_id);

        // Set status and send specific notification
        match workflow_result.status {
            Some(workflow_result_v1::Status::Sleep(_x)) => {
                workflow.status = HistoryStatus::Sleeping;
                workflow_output = None;
            }
            Some(workflow_result_v1::Status::Completed(x)) => {
                match x.result {
                    Some(result_data) => {
                        // let mut x = result_data.data.clone();
                        workflow.status = HistoryStatus::Completed;
                        workflow.output = Some(history::BlobRef {
                            path: workflow_output_key(&workflow_id),
                            size: result_data.data.len(),
                            present: true,
                            loaded: false,
                            data: None,
                            metadata: Some(result_data.metadata.clone()),
                        });
                        // workflow.output_metadata = Some(result_data.metadata.clone());
                        workflow_output = Some(result_data);
                        // match serde_json::from_slice(&result_data.data) {
                        //     Ok(deserialized) => {
                        //         workflow.status = HistoryStatus::Completed(deserialized);
                        //     }
                        //     Err(e) => {
                        //         println!("Failed to parse result: {:?}", e);
                        //         error!("Failed to deserialize workflow result: {:?}", e);
                        //         workflow.status =
                        //             HistoryStatus::Failed("Invalid result format".into());
                        //     }
                        // }
                    }
                    None => {
                        let error_message_json = simd_json::json!({
                            "message": "Missing result payload"
                        });
                        let data = simd_json::to_vec(&error_message_json).unwrap();
                        workflow.status = HistoryStatus::Failed;
                        workflow.output = Some(history::BlobRef {
                            path: workflow_output_key(&workflow_id),
                            size: data.len(),
                            present: true,
                            loaded: false,
                            data: None,
                            metadata: Some(HashMap::new()),
                        });
                        // workflow.output_metadata = Some(HashMap::new());
                        workflow_output = Some(Payload {
                            data,
                            ..Default::default()
                        });
                    }
                }

                if let Ok(uuid) = Uuid::parse_str(&workflow_result.workflow_id) {
                    if let Err(e) = self
                        .notification_tx
                        .send(Notification::WorkflowCompleted(uuid, workflow.clone()))
                    {
                        error!("Error sending WorkflowCompleted notification: {:?}", e);
                    }
                }
            }

            Some(workflow_result_v1::Status::Failed(x)) => {
                let data = simd_json::to_vec(&x).unwrap();
                workflow.status = HistoryStatus::Failed;
                workflow.output = Some(history::BlobRef {
                    path: workflow_output_key(&workflow_id),
                    size: data.len(),
                    present: true,
                    loaded: false,
                    data: None,
                    metadata: Some(HashMap::new()),
                });
                workflow_output = Some(Payload {
                    data: simd_json::to_vec(&x).unwrap(),
                    ..Default::default()
                });
                if let Ok(uuid) = Uuid::parse_str(&workflow_result.workflow_id) {
                    if let Err(e) = self
                        .notification_tx
                        .send(Notification::WorkflowFailed(uuid, workflow.clone()))
                    {
                        error!("Error sending WorkflowFailed notification: {:?}", e);
                    }
                }
            }

            Some(workflow_result_v1::Status::Cancelled(x)) => {
                let data = simd_json::to_vec(&x).unwrap();
                workflow.status = HistoryStatus::Failed;
                workflow.output = Some(history::BlobRef {
                    path: workflow_output_key(&workflow_id),
                    size: data.len(),
                    present: true,
                    loaded: false,
                    data: None,
                    metadata: Some(HashMap::new()),
                });
                workflow_output = Some(Payload {
                    data,
                    ..Default::default()
                });
            }

            None => {
                let error_message_json = simd_json::json!({
                    "message": "Missing status field"
                });
                let data = simd_json::to_vec(&error_message_json).unwrap();
                workflow.status = HistoryStatus::Failed;
                // workflow.output_metadata = Some(HashMap::new());
                workflow.output = Some(history::BlobRef {
                    path: workflow_output_key(&workflow_id),
                    size: data.len(),
                    present: true,
                    loaded: false,
                    data: None,
                    metadata: Some(HashMap::new()),
                });
                workflow_output = Some(Payload {
                    data,
                    ..Default::default()
                });
            }
        }

        // Increase worker capacity if found
        {
            let mut workers = self.workers.write().await;
            if let Some(worker) = workers.get_mut(&worker_instance_id) {
                if worker.workflow_capacity < worker.max_workflow_capacity {
                    worker.workflow_capacity += 1;
                }
            } else {
                error!(
                    "Worker {} not found when marking workflow complete",
                    workflow_result.worker_id
                );
            }
        }

        // `workflow_id` is client-supplied and only defaulted to a UUID when absent, so this must
        // not assume one. Panicking here failed the RPC, which the worker's outbox then retried
        // forever -- one workflow started with a non-UUID id wedged that worker's whole outbox.
        if let Ok(uuid) = Uuid::parse_str(&workflow_id) {
            let _ = self
                .notification_tx
                .send(Notification::WorkflowCompleted(uuid, workflow.clone()));
        }
        workflow.store(&mut con, false).await.map_err(|e| {
            println!("Failed to store workflow metadata history: {:?}", e);
            Status::internal("Failed to get workflow history")
        })?;
        if let Some(output) = workflow_output {
            self.history
                .store_workflow_output(&workflow_id, output)
                .await
                .map_err(|e| {
                    println!("Failed to get workflow history: {:?}", e);
                    Status::internal("Failed to get workflow history")
                })?;
        }
        // Save updated workflow
        // self.history
        //     .update_workflow(&workflow_id, workflow)
        //     .await
        //     .map_err(|e| {
        //         error!("Failed to update workflow history: {:?}", e);
        //         Status::internal("Failed to update workflow history")
        //     })?;

        // Notify workflow result
        match Uuid::parse_str(&workflow_result.workflow_id) {
            Ok(uuid) => {
                if let Err(e) = self
                    .notification_tx
                    .send(Notification::WorkflowResult(uuid, workflow))
                {
                    error!("Error sending WorkflowResult notification: {:?}", e);
                }
            }
            Err(e) => {
                error!(
                    "Invalid UUID in workflow_id (result notification): {} ({:?})",
                    workflow_result.workflow_id, e
                );
            }
        }

        self.workflow_notify.notify_one();

        Ok(())
    }
    pub async fn completed_activity_inner(
        &self,
        activity_result: ActivityResultV1,
    ) -> Result<(), Status> {
        // Try fast-path: remove from in-memory running activities.
        // If missing (server restarted / watchdog already finalized / late outbox flush),
        // we STILL accept and finalize via history.
        let entry_opt = self
            .running_activities
            .write()
            .await
            .remove(&activity_result.activity_id);

        let (worker_id_opt, mut txs) = match entry_opt {
            Some(entry) => {
                let (worker_id, txs, _props) = *entry;
                (Some(worker_id), txs)
            }
            None => (None, Vec::new()),
        };

        // If we had a running entry, bump capacity (best-effort)
        if let Some(worker_id) = worker_id_opt {
            let mut workers = self.workers.write().await;
            if let Some(worker) = workers.get_mut(&worker_id) {
                if worker.activity_capacity < worker.max_activity_capacity {
                    worker.activity_capacity += 1;
                }
            }
        }

        // Load history
        let mut con = self.history.get_con().await.map_err(|e| {
            error!("Error fetching redis connection: {:?}", e);
            Status::internal("Failed to fetch redis connection")
        })?;

        let activity_opt = ActivityHistoryMetadata::get_opt(
            &mut con,
            &activity_result.workflow_id,
            &activity_result.activity_id,
        )
        .await
        .map_err(|e| {
            error!("Error fetching activity: {:?}", e);
            Status::internal("Failed to fetch activity history")
        })?;

        let mut activity = match activity_opt {
            Some(a) => a,
            None => {
                // IMPORTANT: accept as idempotent success.
                // This can happen if the server lost the in-memory state and history was cleaned up,
                // or the result is extremely stale. Don’t poison the worker/outbox.
                error!(
                "Activity history not found for completed activity (idempotent OK): wf={} act={}",
                activity_result.workflow_id, activity_result.activity_id
            );
                return Ok(());
            }
        };

        // Find the run
        let Some(run) = activity
            .runs
            .iter_mut()
            .find(|f| f.run_id == activity_result.activity_run_id)
        else {
            // Also treat as idempotent OK (stale/duplicate completion, or run was superseded)
            error!(
                "Run ID {} not found in activity history (idempotent OK): wf={} act={}",
                activity_result.activity_run_id,
                activity_result.workflow_id,
                activity_result.activity_id
            );
            return Ok(());
        };

        // If already finalized, this is a duplicate/out-of-order completion => OK
        if matches!(run.status, HistoryStatus::Completed | HistoryStatus::Failed) {
            return Ok(());
        }

        // Finalize this run
        run.end_time = Some(chrono::Utc::now());

        let mut failed = false;
        let run_path = run_output_blob_key(
            &activity_result.workflow_id,
            &activity_result.activity_id,
            &run.run_id,
        );

        match &activity_result.status {
            Some(immortal::activity_result_v1::Status::Completed(x)) => match &x.result {
                Some(result_data) => {
                    run.status = HistoryStatus::Completed;
                    self.history
                        .store_activity_run_output(
                            &activity_result.workflow_id,
                            &activity_result.activity_id,
                            &run.run_id,
                            result_data.clone(),
                        )
                        .await
                        .map_err(|e| {
                            error!("Error storing activity run output: {:?}", e);
                            Status::internal("Error storing activity run output")
                        })?;
                    let _ = WorkflowTimelineEntryV1::new(
                        &activity_result.workflow_id,
                        activity_result.workflow_epoch,
                        WorkflowTimelineEventV1::ActivityRunFinished {
                            activity_id: activity_result.activity_id.clone(),
                            run_id: run.run_id.clone(),
                            status: HistoryStatus::Completed,
                        },
                    )
                    .append(&mut con)
                    .await;
                    run.output = Some(payload_to_blob_ref(run_path, &result_data));
                }
                None => {
                    failed = true;
                    let error_message_json = simd_json::json!({
                        "message": "Missing result payload"
                    });
                    let data = simd_json::to_vec(&error_message_json).unwrap();
                    run.status = HistoryStatus::Failed;
                    let payload = Payload {
                        data,
                        ..Default::default()
                    };
                    let _ = WorkflowTimelineEntryV1::new(
                        &activity_result.workflow_id,
                        activity_result.workflow_epoch,
                        WorkflowTimelineEventV1::ActivityRunFinished {
                            activity_id: activity_result.activity_id.clone(),
                            run_id: run.run_id.clone(),
                            status: HistoryStatus::Failed,
                        },
                    )
                    .append(&mut con)
                    .await;
                    run.output = Some(payload_to_blob_ref(run_path, &payload));
                    self.history
                        .store_activity_run_output(
                            &activity_result.workflow_id,
                            &activity_result.activity_id,
                            &run.run_id,
                            payload,
                        )
                        .await
                        .map_err(|e| {
                            error!("Error storing activity run output: {:?}", e);
                            Status::internal("Error storing activity run output")
                        })?;
                }
            },

            Some(immortal::activity_result_v1::Status::Failed(x))
            | Some(immortal::activity_result_v1::Status::Timeout(x)) => {
                failed = true;
                run.status = HistoryStatus::Failed;
                let payload = Payload::new(&x);
                run.output = Some(payload_to_blob_ref(run_path, &payload));
                let _ = WorkflowTimelineEntryV1::new(
                    &activity_result.workflow_id,
                    activity_result.workflow_epoch,
                    WorkflowTimelineEventV1::ActivityRunFinished {
                        activity_id: activity_result.activity_id.clone(),
                        run_id: run.run_id.clone(),
                        status: HistoryStatus::Failed,
                    },
                )
                .append(&mut con)
                .await;
                self.history
                    .store_activity_run_output(
                        &activity_result.workflow_id,
                        &activity_result.activity_id,
                        &run.run_id,
                        payload,
                    )
                    .await
                    .map_err(|e| {
                        error!("Error storing activity run output: {:?}", e);
                        Status::internal("Error storing activity run output")
                    })?;
            }

            Some(immortal::activity_result_v1::Status::Cancelled(x)) => {
                failed = false;
                run.status = HistoryStatus::Failed;
                let payload = Payload::new(&x);
                run.output = Some(payload_to_blob_ref(run_path, &payload));
                let _ = WorkflowTimelineEntryV1::new(
                    &activity_result.workflow_id,
                    activity_result.workflow_epoch,
                    WorkflowTimelineEventV1::ActivityRunFinished {
                        activity_id: activity_result.activity_id.clone(),
                        run_id: run.run_id.clone(),
                        status: HistoryStatus::Failed,
                    },
                )
                .append(&mut con)
                .await;
                self.history
                    .store_activity_run_output(
                        &activity_result.workflow_id,
                        &activity_result.activity_id,
                        &run.run_id,
                        payload,
                    )
                    .await
                    .map_err(|e| {
                        error!("Error storing activity run output: {:?}", e);
                        Status::internal("Error storing activity run output")
                    })?;
            }

            None => {
                failed = true;
                let error_message_json = simd_json::json!({
                    "message": "Missing status field"
                });
                let data = simd_json::to_vec(&error_message_json).unwrap();
                run.status = HistoryStatus::Failed;
                let payload = Payload {
                    data,
                    ..Default::default()
                };
                run.output = Some(payload_to_blob_ref(run_path, &payload));
                let _ = WorkflowTimelineEntryV1::new(
                    &activity_result.workflow_id,
                    activity_result.workflow_epoch,
                    WorkflowTimelineEventV1::ActivityRunFinished {
                        activity_id: activity_result.activity_id.clone(),
                        run_id: run.run_id.clone(),
                        status: HistoryStatus::Failed,
                    },
                )
                .append(&mut con)
                .await;
                self.history
                    .store_activity_run_output(
                        &activity_result.workflow_id,
                        &activity_result.activity_id,
                        &run.run_id,
                        payload,
                    )
                    .await
                    .map_err(|e| {
                        error!("Error storing activity run output: {:?}", e);
                        Status::internal("Error storing activity run output")
                    })?;
            }
        }

        // Persist run metadata
        run.store_run(
            &mut con,
            &activity_result.workflow_id,
            &activity_result.activity_id,
        )
        .await
        .map_err(|e| {
            error!("Error storing activity run metadata: {:?}", e);
            Status::internal("Error storing activity run metadata")
        })?;

        let attempts = activity.runs.len();

        // Notify (kept)
        if let Ok(id) = Uuid::parse_str(&activity_result.workflow_id) {
            if let Err(e) = self
                .notification_tx
                .send(Notification::ActivityRunCompleted(id, activity.clone()))
            {
                error!("Error sending ActivityRunCompleted notification: {:?}", e);
            }
        }

        // Decide retry ONLY if this completion is for the latest run still marked Running.
        // (Prevents scheduling retries for stale results after reschedules.)
        let is_latest_run = activity
            .runs
            .last()
            .map(|r| r.run_id == activity_result.activity_run_id)
            .unwrap_or(false);

        println!("{failed} {is_latest_run} {attempts} {ACTIVITY_MAX_ATTEMPTS}");
        if failed && is_latest_run && attempts < ACTIVITY_MAX_ATTEMPTS {
            println!("RETRYING");
            match build_retry_activity_options(
                &self.history,
                &activity_result.workflow_id,
                &activity,
            )
            .await
            {
                Ok(next_opts) => {
                    self.schedule_activity_retry(
                        next_opts,
                        attempts - 1,
                        txs, // carry waiters forward (if any)
                        activity.index,
                        activity_result.activity_id.clone(),
                    );
                }
                Err(err) => {
                    error!("Could not build retry options: {:?}", err);
                    // Fall through => final notify below
                    for tx in txs.drain(..) {
                        if !tx.is_closed() {
                            let _ = tx.send(activity_result.clone());
                        }
                    }
                }
            }
        } else {
            // Final notify any waiters we had (usually empty on restart/outbox flush)
            for tx in txs.drain(..) {
                if !tx.is_closed() {
                    let _ = tx.send(activity_result.clone());
                }
            }
        }

        self.activity_notify.notify_one();
        Ok(())
    }

    fn schedule_activity_retry(
        &self,
        options: immortal::RequestStartActivityOptionsV1,
        // next_run_id: String,
        attempt_index: usize, // 0-based (0 => first retry)
        tx: Vec<tokio::sync::oneshot::Sender<ActivityResultV1>>,
        activity_index: usize,
        activity_id: String,
    ) {
        let backoff_ms = ACTIVITY_BACKOFF_BASE_MS
            .saturating_mul(ACTIVITY_BACKOFF_FACTOR.saturating_pow(attempt_index as u32));
        let jitter = rand::rng().random_range(0..=ACTIVITY_BACKOFF_JITTER_MS);
        let delay = std::time::Duration::from_millis(backoff_ms + jitter);

        let activity_queue = Arc::clone(&self.activity_queue);
        let activity_notify = Arc::clone(&self.activity_notify);

        tokio::spawn(async move {
            tokio::time::sleep(delay).await;

            // Enqueue back onto the activity queue
            let now = chrono::Utc::now();
            {
                let mut queues = activity_queue.lock().await;
                match queues.get_mut(&options.task_queue) {
                    Some(q) => q.push_back(Box::new((
                        options.clone(),
                        tx,
                        now,
                        activity_index,
                        Some(activity_id),
                    ))),
                    None => {
                        let mut q = std::collections::VecDeque::new();
                        q.push_back(Box::new((
                            options.clone(),
                            tx,
                            now,
                            activity_index,
                            Some(activity_id),
                        )));
                        queues.insert(options.task_queue.clone(), q);
                    }
                }
            }
            activity_notify.notify_one();
        });
    }

    async fn adjust_capacity(
        workers: Arc<RwLock<HashMap<Uuid, RegisteredWorker>>>,
        worker_instance_id: &Uuid,
        amount: i32,
        capacity: AdjustCapacity,
    ) {
        let mut workers = workers.write().await;
        if let Some(worker) = workers
            .iter_mut()
            .find(|f| f.1.instance_id == *worker_instance_id)
        {
            match capacity {
                AdjustCapacity::Workflow => worker.1.workflow_capacity += amount,
                AdjustCapacity::Activity => worker.1.activity_capacity += amount,
            }
        }
    }

    // We need to first check
    // 1) Is the workflow still running on the workers
    // 1.1) If it is, we simply add it back to the running queue
    // 1.2) If it is not, we fail the entire workflow and all activities
    // 2) Once we have determined that the workflow is still running. We need to now check with
    //    activity it is stuck on. We can do an activity check as well.
    // 2.1) If the activity is running, we add it back to the queue
    // 2.2) If the activity is no longer running, depending on the retry policy, we either rerun it
    //   or fail everything

    pub async fn kill_workflow(&self, workflow_id: &str) -> anyhow::Result<()> {
        let mut con = self.history.get_con().await?;
        if let Some(workflow) =
            WorkflowHistoryMetadata::get_opt(&mut con, workflow_id, true).await?
        {
            if let Some(owner) = workflow.owner {
                {
                    let running_activities_stripped: Vec<_>;
                    {
                        let running_activities = self.running_activities.read().await;

                        running_activities_stripped = running_activities
                            .iter()
                            .map(|f| {
                                (
                                    f.0.clone(),
                                    f.1 .2.additional_properties.workflow_id.clone(),
                                )
                            })
                            .collect();
                    }
                    for (activity_id, w_id) in running_activities_stripped {
                        if w_id == workflow_id {
                            println!("killing activity");
                            self.kill_activity(&activity_id).await?;
                        }
                    }
                }
                {
                    let workers = self.workers.read().await;
                    if let Some(worker) = workers.get(&owner.instance_id) {
                        println!("killing workflow");
                        worker
                            .tx
                            .send(Ok(ImmortalWorkerActionVersion {
                                version: Some(immortal_worker_action_version::Version::V1(
                                    ImmortalWorkerActionV1 {
                                        action: Some(WorkerAction::KillWorkflow(
                                            workflow_id.to_string(),
                                        )),
                                    },
                                )),
                            }))
                            .await?;
                    }
                }
            }
            // let running_workflows = self.execute_workflow
        }
        Ok(())
    }
    async fn kill_activity(&self, activity_id: &str) -> anyhow::Result<()> {
        {
            let running_activities = self.running_activities.read().await;

            if let Some(running_activity) = running_activities.get(activity_id) {
                let workers = self.workers.read().await;
                if let Some(worker) = workers.get(&running_activity.2.worker_instance_id) {
                    worker
                        .tx
                        .send(Ok(ImmortalWorkerActionVersion {
                            version: Some(immortal_worker_action_version::Version::V1(
                                ImmortalWorkerActionV1 {
                                    action: Some(WorkerAction::KillActivity(
                                        activity_id.to_string(),
                                    )),
                                },
                            )),
                        }))
                        .await?;
                }
            }
        }
        Ok(())
    }

    pub fn watchdog(self: Arc<Self>) {
        // Tune these as you like
        const TICK_MS: u64 = 100;
        const MAX_KILL_ATTEMPTS: i32 = 3;
        // const WORKER_RPC_TIMEOUT_SECS: u64 = 2; // if you add ack later

        #[derive(Clone, Debug)]
        struct TimedOutActivity {
            activity_id: String,
            workflow_id: String,
            run_id: String,
            kill_state: KillState,
            // worker_id: String,
            worker_instance_id: Uuid,
            workflow_epoch: u64,
        }

        #[derive(Clone, Debug)]
        struct TimedOutCall {
            call_id: String,
            // worker_id: String,
            worker_instance_id: Uuid,
        }

        #[derive(Clone, Debug)]
        struct OrphanedWorkflow {
            workflow_id: String,
            queue_name: String,
            opts: ClientStartWorkflowOptionsV1,
        }

        let workflow_notify = self.workflow_notify.clone();
        tokio::spawn(async move {
            use chrono::Utc;
            use tokio::time::{sleep, Duration as TokioDuration};

            // Track how many times we’ve asked a worker to timeout/kill this activity
            // let mut activity_kill_attempts: HashMap<String, i32> = HashMap::new();

            loop {
                let orphaned_workflows: Vec<OrphanedWorkflow> = {
                    let guard = self.running_workflows.read().await;
                    let now = Utc::now();

                    guard
                        .iter()
                        .filter_map(|(workflow_id, boxed)| match boxed.1.kill_state {
                            KillState::Orphaned { first_seen } => {
                                let max_time = first_seen + TimeDelta::seconds(10);
                                if now > max_time {
                                    Some(OrphanedWorkflow {
                                        queue_name: boxed
                                            .1
                                            .additional_properties
                                            .task_queue
                                            .clone(),
                                        workflow_id: workflow_id.to_string(),
                                        opts: boxed.1.additional_properties.clone(),
                                    })
                                } else {
                                    None
                                }
                            }
                            _ => None,
                        })
                        .collect()
                };

                // -------------------------
                // 1) Snapshot timed-out activities (no await inside loop holding locks)
                // -------------------------
                let timed_out_activities: Vec<TimedOutActivity> = {
                    let guard = self.running_activities.read().await;
                    let now = Utc::now();

                    guard
                        .iter()
                        .filter_map(|(activity_id, boxed)| {
                            let props = &boxed.2.additional_properties;
                            let max_time = props.last_heartbeat + boxed.2.heartbeat_timeout;

                            if now > max_time {
                                Some(TimedOutActivity {
                                    kill_state: boxed.2.kill_state.clone(),
                                    activity_id: activity_id.clone(),
                                    workflow_id: props.workflow_id.clone(),
                                    run_id: props.latest_run_id.clone(),
                                    // worker_id: boxed.2.worker_id.clone(),
                                    worker_instance_id: boxed.2.worker_instance_id.clone(),
                                    workflow_epoch: props.workflow_epoch,
                                })
                            } else {
                                None
                            }
                        })
                        .collect()
                };

                // -------------------------
                // 2) Snapshot timed-out calls
                // -------------------------
                let timed_out_calls: Vec<TimedOutCall> = {
                    let guard = self.running_calls.read().await;
                    let now = Utc::now();

                    guard
                        .iter()
                        .filter_map(|(call_id, boxed)| {
                            let props = &boxed.1;
                            if now > props.timeout {
                                Some(TimedOutCall {
                                    call_id: call_id.clone(),
                                    // worker_id: props.worker_id.clone(),
                                    worker_instance_id: props.worker_instance_id.clone(),
                                })
                            } else {
                                None
                            }
                        })
                        .collect()
                };

                // -------------------------
                // 3) Handle timed-out activities
                // -------------------------
                for t in timed_out_activities {
                    let kill_state = t.kill_state.clone();
                    println!("{:?}", kill_state);
                    let attempts = match kill_state {
                        KillState::Healthy => {
                            let mut guard = self.running_activities.write().await;
                            if let Some(activity) = guard.iter_mut().find(|f| *f.0 == t.activity_id)
                            {
                                activity.1 .2.kill_state = KillState::Suspected {
                                    first_seen: Utc::now(),
                                    attempts: 1,
                                };
                            };
                            1
                        }
                        // ORPHANS SHOULD NOT BE TIMED OUT AS WE WANT TO DO THE PROPER RESUBMISSION
                        // FLOW
                        KillState::Orphaned { .. } => 0,
                        KillState::Suspected {
                            first_seen,
                            attempts,
                        } => {
                            let mut guard = self.running_activities.write().await;
                            if let Some(activity) = guard.iter_mut().find(|f| *f.0 == t.activity_id)
                            {
                                activity.1 .2.kill_state = KillState::Suspected {
                                    first_seen: first_seen.clone(),
                                    attempts: attempts + 1,
                                };
                            };
                            attempts + 1
                        }
                    };
                    // increment attempts
                    // let attempts = activity_kill_attempts
                    //     .entry(t.activity_id.clone())
                    //     .and_modify(|v| *v += 1)
                    //     .or_insert(1);

                    let force = attempts as i32 >= MAX_KILL_ATTEMPTS;

                    // Best-effort: ask worker to timeout the activity
                    let worker_tx = {
                        let workers = self.workers.read().await;
                        workers.get(&t.worker_instance_id).map(|w| w.tx.clone())
                    };

                    let mut sent_to_worker = false;
                    if let Some(tx) = worker_tx {
                        let msg = ImmortalWorkerActionVersion {
                            version: Some(immortal_worker_action_version::Version::V1(
                                ImmortalWorkerActionV1 {
                                    action: Some(WorkerAction::TimeoutActivity(
                                        t.activity_id.clone(),
                                    )),
                                },
                            )),
                        };

                        if tx.send(Ok(msg)).await.is_ok() {
                            sent_to_worker = true;
                        }
                    }

                    // If we *couldn’t* message the worker, or we hit the force threshold,
                    // finalize it server-side through the same completion path.
                    if !sent_to_worker || force {
                        let timeout_reason = if force {
                            "timeout (forced by watchdog)"
                        } else {
                            "timeout (worker unreachable; watchdog)"
                        };
                        // Build a forced timeout ActivityResultV1
                        let forced = ActivityResultV1 {
                            activity_id: t.activity_id.clone(),
                            workflow_id: t.workflow_id.clone(),
                            activity_run_id: t.run_id.clone(),
                            status: Some(immortal::activity_result_v1::Status::Timeout(
                                immortal::Failure {
                                    failure: Some(failure::Failure {
                                        message: timeout_reason.to_string(),
                                        ..Default::default()
                                    }),
                                },
                            )),
                            workflow_epoch: t.workflow_epoch.clone(),
                        };

                        // IMPORTANT:
                        match self.completed_activity_inner(forced).await {
                            Ok(()) => self.alerting.emit(AlertEventV1::activity_timed_out(
                                t.workflow_id,
                                t.activity_id,
                                t.run_id,
                                t.worker_instance_id,
                                timeout_reason,
                            )),
                            Err(error) => error!(
                                workflow_id = t.workflow_id,
                                activity_id = t.activity_id,
                                "watchdog timeout finalization failed; alert event not emitted: {error}"
                            ),
                        }

                        // Cleanup attempt tracking once it's finalized (best-effort)
                        // activity_kill_attempts.remove(&t.activity_id);
                    }
                }

                for wf in orphaned_workflows {
                    let mut wf_queue = self.workflow_queue.lock().await;
                    if let Some(queue) = wf_queue.get(&wf.queue_name) {
                        if !queue
                            .iter()
                            .map(|f| f.0.clone())
                            .collect::<Vec<_>>()
                            .contains(&wf.workflow_id)
                        {
                            if let Some(queue) = wf_queue.get_mut(&wf.opts.task_queue) {
                                queue.push_back(Box::new((wf.workflow_id.clone(), wf.opts, None)));
                            }
                        }
                    } else {
                        let mut queue = VecDeque::new();

                        queue.push_back(Box::new((wf.workflow_id.clone(), wf.opts, None)));

                        wf_queue.insert(wf.queue_name.clone(), queue);
                    }

                    self.running_workflows
                        .write()
                        .await
                        .remove(&wf.workflow_id.clone());
                    workflow_notify.notify_one();
                }

                // -------------------------
                // 4) Handle timed-out calls
                // -------------------------
                for t in timed_out_calls {
                    // Best-effort: ask worker to kill call
                    let worker_tx = {
                        let workers = self.workers.read().await;
                        workers.get(&t.worker_instance_id).map(|w| w.tx.clone())
                    };

                    if let Some(tx) = worker_tx {
                        let msg = ImmortalWorkerActionVersion {
                            version: Some(immortal_worker_action_version::Version::V1(
                                ImmortalWorkerActionV1 {
                                    action: Some(WorkerAction::KillCall(t.call_id.clone())),
                                },
                            )),
                        };
                        let _ = tx.send(Ok(msg)).await;
                    }

                    // Always remove from running_calls so callers can proceed/fail appropriately.
                    // (If you want symmetric handling like activities, extract a `completed_call_inner` too.)
                    self.running_calls.write().await.remove(&t.call_id);
                }

                // Tick
                sleep(TokioDuration::from_millis(TICK_MS)).await;
            }
        });
    }
    pub fn call_queue_thread(&self) {
        let call_queue = Arc::clone(&self.call_queue);
        let running_calls = Arc::clone(&self.running_calls);
        let workers = Arc::clone(&self.workers);
        let notify = self.call_notify.clone();
        tokio::spawn(async move {
            // The watchdog only times out calls that already reached a worker, so without this a
            // call queued for a task queue with no eligible worker sits here forever and its
            // caller blocks on `rx.recv()` for just as long. Reaping needs its own tick: nothing
            // is obliged to notify once the queue has stopped moving.
            const REAP_TICK: std::time::Duration = std::time::Duration::from_secs(1);
            let mut pending = false;

            loop {
                if pending {
                    tokio::select! {
                        _ = notify.notified() => {}
                        _ = tokio::time::sleep(REAP_TICK) => {}
                    }
                } else {
                    notify.notified().await;
                }

                println!("running call queue");

                // ---- reap calls that have waited too long ----
                let expired = {
                    let call_queue_timeout = Duration::seconds(30);
                    let now = Utc::now();
                    let mut call_queues = call_queue.lock().await;
                    let mut expired = Vec::new();

                    for queue in call_queues.values_mut() {
                        let mut kept = VecDeque::with_capacity(queue.len());
                        while let Some(item) = queue.pop_front() {
                            if now - item.3 > call_queue_timeout {
                                expired.push(item);
                            } else {
                                kept.push_back(item);
                            }
                        }
                        *queue = kept;
                    }
                    call_queues.retain(|_, q| !q.is_empty());
                    expired
                };

                for item in expired {
                    let (call_id, call_options, sender, _) = *item;
                    error!(
                        "call {} ({}) timed out waiting for a worker on {}",
                        call_id, call_options.call_type, call_options.task_queue
                    );
                    if let Some(sender) = sender {
                        let _ = sender
                            .send(CallResultV1 {
                                call_id: call_id.clone(),
                                call_run_id: "0".to_string(),
                                status: Some(call_result_v1::Status::Failed(immortal::Failure {
                                    failure: Some(failure::Failure {
                                        message: format!(
                                            "no worker available on task queue {}",
                                            call_options.task_queue
                                        ),
                                        ..Default::default()
                                    }),
                                })),
                            })
                            .await;
                    }
                }

                // Lock once and take a snapshot of queues
                let queues_snapshot: HashMap<String, _> = {
                    let call_queues = call_queue.lock().await;
                    call_queues
                        .iter()
                        .map(|(k, v)| (k.clone(), v.clone()))
                        .collect()
                };

                // min: 1
                // max: 100
                // ratio: for every 10 tasks + 1 worker
                // interval: 10 mins
                println!("got snapshot");
                for (queue_name, queue) in queues_snapshot {
                    if queue.is_empty() {
                        println!("queue is empty so continuing");
                        continue;
                    }

                    // Try to assign one call from this queue
                    for (_index, queued_item) in queue.into_iter().enumerate() {
                        let (call_id, call_options, sender, _enqueued) = *queued_item;
                        //println!("executing {call_id}");
                        // Find eligible workers

                        if sender.as_ref().is_some_and(|s| s.is_closed()) {
                            // The caller is gone. Drop it here -- without the `continue` this
                            // fell through and dispatched the call anyway, then registered a
                            // running call whose result had nowhere to go.
                            let mut call_queues = call_queue.lock().await;
                            if let Some(queue_vec) = call_queues.get_mut(&queue_name) {
                                if let Some(pos) = queue_vec.iter().position(|x| (**x).0 == call_id)
                                {
                                    queue_vec.remove(pos);
                                }
                                if queue_vec.is_empty() {
                                    call_queues.remove(&queue_name);
                                }
                            }
                            continue;
                        }

                        let available_workers: Vec<_>;

                        {
                            let workers_guard = workers.read().await;

                            available_workers = workers_guard
                                .iter()
                                .filter(|(_, worker)| worker.task_queue == call_options.task_queue)
                                .map(|(_, worker)| {
                                    (
                                        worker.instance_id.clone(),
                                        worker.worker_id.clone(),
                                        worker.tx.clone(),
                                    )
                                })
                                .collect();
                        }

                        if available_workers.is_empty() {
                            break;
                        }

                        let chosen_worker_index =
                            rand::rng().random_range(0..available_workers.len());

                        if let Some(worker) = available_workers.get(chosen_worker_index) {
                            // Dispatch call to worker
                            if let Err(e) = worker
                                .2
                                .send(Ok(ImmortalWorkerActionVersion {
                                    version: Some(immortal_worker_action_version::Version::V1(
                                        ImmortalWorkerActionV1 {
                                            action: Some(WorkerAction::StartCall(
                                                immortal::StartCallOptionsV1 {
                                                    call_run_id: "0".to_string(),
                                                    call_id: call_id.clone(),
                                                    call_type: call_options.call_type.clone(),
                                                    call_input: call_options.input,
                                                },
                                            )),
                                        },
                                    )),
                                }))
                                .await
                            {
                                if available_workers.len() > 1 {
                                    notify.notify_one();
                                }
                                // match e.0 {
                                //    Ok(_) => {
                                //
                                //    },
                                //    Err(e) => match e {
                                //        Status
                                //
                                //    }
                                //
                                // }
                                error!("Failed to send call to worker {}: {:#?}", worker.0, e);
                                //TODO: need to go ahead, check the error, and then act accordingly
                                info!("{:#?}", available_workers);
                            } else {
                                // Remove the item from the actual call queue (not the snapshot)
                                {
                                    let mut call_queues = call_queue.lock().await;
                                    if let Some(queue_vec) = call_queues.get_mut(&queue_name) {
                                        if let Some(pos) =
                                            queue_vec.iter().position(|x| (**x).0 == call_id)
                                        {
                                            queue_vec.remove(pos);
                                        }
                                        if queue_vec.is_empty() {
                                            call_queues.remove(&queue_name);
                                        }
                                    }
                                }

                                // Register running call
                                {
                                    let mut running_calls = running_calls.write().await;
                                    let now = Utc::now();
                                    let timeout = now + Duration::seconds(30);
                                    running_calls.insert(
                                        call_id.clone(),
                                        Box::new((
                                            sender,
                                            RunningProperties {
                                                kill_state: KillState::Healthy,
                                                start: now.clone(),
                                                timeout,
                                                max_duration: Duration::seconds(30),
                                                worker_id: worker.1.clone(),
                                                worker_instance_id: worker.0.clone(),
                                                heartbeat_timeout: Duration::seconds(30),
                                                additional_properties: CallProperties {
                                                    last_heartbeat: now,
                                                },
                                            },
                                        )),
                                    );
                                }
                            }

                            //break; // Assign one call per loop per queue
                        } else {
                            println!("no available workers");
                        }
                    }
                }

                // Anything still queued needs the reap tick, otherwise it waits on a notify that
                // may never come.
                pending = call_queue.lock().await.values().any(|q| !q.is_empty());

                println!("finished running loop");
            }
        });
    }

    pub fn activity_queue_thread(&self) {
        let activity_queue = Arc::clone(&self.activity_queue);
        let paused_task_queues = Arc::clone(&self.paused_task_queues);
        let running_activities = Arc::clone(&self.running_activities);
        let notification_tx = Arc::clone(&self.notification_tx);
        let workers = Arc::clone(&self.workers);
        let history = self.history.clone();

        let notify = self.activity_notify.clone();

        tokio::spawn(async move {
            // Requeueing an item and going back around the drain loop just re-pops what was
            // pushed back, so an activity that cannot be placed spins the loop -- and every turn
            // takes a pool connection and hits Redis, which is enough to exhaust the pool and
            // stall the rest of the server. Stop draining instead, and retry on a tick as well as
            // on notify: nothing is obliged to notify afterwards, since the worker that would
            // free capacity may already be gone and a Redis error has no waker at all.
            const REQUEUE_RETRY: std::time::Duration = std::time::Duration::from_millis(250);
            let mut requeued = false;

            loop {
                if requeued {
                    tokio::select! {
                        _ = notify.notified() => {}
                        _ = tokio::time::sleep(REQUEUE_RETRY) => {}
                    }
                } else {
                    notify.notified().await;
                }
                requeued = false;

                // Queues whose next item no worker can take right now. Left alone for the rest of
                // this pass, so that one of them does not hold up every other queue.
                let mut no_worker: HashSet<String> = HashSet::new();

                // Drain until no more items (so one notify can process many)
                loop {
                    // ---- POP ONE ITEM (hold lock briefly) ----
                    let popped = {
                        // Taken before the queue lock, and only ever in that order, so a
                        // pause cannot deadlock against dispatch.
                        let paused = paused_task_queues.read().await;
                        let mut activity_queues = activity_queue.lock().await;

                        // Find a non-empty queue and pop one
                        let mut out: Option<(
                            String,
                            Box<(
                                RequestStartActivityOptionsV1,
                                Vec<tokio::sync::oneshot::Sender<ActivityResultV1>>,
                                DateTime<Utc>,
                                usize,
                                Option<String>,
                            )>,
                        )> = None;

                        // NOTE: this is "first non-empty". If you want fairness, add RR cursor later.
                        for (queue_name, q) in activity_queues.iter_mut() {
                            // A paused queue keeps its entries and is simply not drained.
                            if paused.contains(queue_name) || no_worker.contains(queue_name) {
                                continue;
                            }
                            if let Some(item) = q.pop_front() {
                                out = Some((queue_name.clone(), item));
                                break;
                            }
                        }

                        // Cleanup empties
                        activity_queues.retain(|_, q| !q.is_empty());

                        out
                    };

                    let Some((queue_name, queued_item)) = popped else {
                        break; // nothing left => go back to waiting
                    };

                    // ---- PROCESS ITEM (NO activity_queue lock held) ----
                    let (activity_options, mut txs, scheduled, index, activity_id_opt) =
                        *queued_item;
                    //
                    // let activity_idempotency_key = if activity_options.idempotency_key == "" {
                    //     ActivityHistory::hash(
                    //         &activity_options.activity_type,
                    //         &activity_options.activity_input,
                    //     )
                    // } else {
                    //     activity_options.idempotency_key.clone()
                    // };

                    // This task is spawned once and never restarted, so unwinding here would end
                    // all activity dispatch for the lifetime of the process while the server went
                    // on looking healthy. Redis being briefly unreachable has to requeue.
                    let mut con = match history.get_con().await {
                        Ok(con) => con,
                        Err(e) => {
                            error!("Failed to get redis connection for dispatch: {:?}", e);
                            let mut activity_queues = activity_queue.lock().await;
                            activity_queues
                                .entry(queue_name.clone())
                                .or_insert_with(VecDeque::new)
                                .push_front(Box::new((
                                    activity_options,
                                    txs,
                                    scheduled,
                                    index,
                                    activity_id_opt,
                                )));
                            requeued = true;
                            break;
                        }
                    };

                    // if activity_id is present that means it was scheduled for a retry
                    // let mut existing_by_hash = None;
                    let activity_id = if let Some(id) = &activity_id_opt {
                        id.clone() // retry path keeps same id
                    } else {
                        activity_options.idempotency_key.clone()
                    };
                    let existing = match ActivityHistoryMetadata::get_opt(
                        &mut con,
                        &activity_options.workflow_id,
                        &activity_id,
                    )
                    .await
                    {
                        Ok(existing) => existing,
                        Err(e) => {
                            error!("Failed to read activity history for {activity_id}: {:?}", e);
                            let mut activity_queues = activity_queue.lock().await;
                            activity_queues
                                .entry(queue_name.clone())
                                .or_insert_with(VecDeque::new)
                                .push_front(Box::new((
                                    activity_options,
                                    txs,
                                    scheduled,
                                    index,
                                    activity_id_opt,
                                )));
                            requeued = true;
                            break;
                        }
                    };

                    // ---------------------------
                    // 1) ATTACH / EARLY RETURN PATHS
                    // ---------------------------
                    if activity_id_opt.is_none() {
                        if let Some(activity) = &existing {
                            if let Some(latest_run) = activity.runs.last() {
                                match latest_run.status {
                                    HistoryStatus::Completed => {
                                        let payload = match &latest_run.output {
                                            Some(blob_ref) => {
                                                match blob_ref.to_payload(&mut con).await {
                                                    Ok(payload) => Some(payload),
                                                    Err(e) => {
                                                        error!(
                                                            "Failed to load cached output for {activity_id}: {:?}",
                                                            e
                                                        );
                                                        let mut activity_queues =
                                                            activity_queue.lock().await;
                                                        activity_queues
                                                            .entry(queue_name.clone())
                                                            .or_insert_with(VecDeque::new)
                                                            .push_front(Box::new((
                                                                activity_options,
                                                                txs,
                                                                scheduled,
                                                                index,
                                                                activity_id_opt,
                                                            )));
                                                        requeued = true;
                                                        break;
                                                    }
                                                }
                                            }
                                            None => None,
                                        };
                                        for tx in txs {
                                            if !tx.is_closed() {
                                                let _ = tx.send(ActivityResultV1 {
                                                activity_id: activity.activity_id.clone(),
                                                activity_run_id: latest_run.run_id.clone(),
                                                workflow_id: activity_options.workflow_id.clone(),
                                                status: Some(
                                                    immortal::activity_result_v1::Status::Completed(
                                                        immortal::Success { result: payload.clone() },
                                                    ),
                                                ),
                                                workflow_epoch: latest_run.workflow_epoch.clone()
                                            });
                                            }
                                        }
                                        continue;
                                    }
                                    HistoryStatus::Failed => {
                                        let payload = match &latest_run.output {
                                            Some(blob_ref) => {
                                                match blob_ref.to_payload(&mut con).await {
                                                    Ok(payload) => Some(payload),
                                                    Err(e) => {
                                                        error!(
                                                            "Failed to load cached failure for {activity_id}: {:?}",
                                                            e
                                                        );
                                                        let mut activity_queues =
                                                            activity_queue.lock().await;
                                                        activity_queues
                                                            .entry(queue_name.clone())
                                                            .or_insert_with(VecDeque::new)
                                                            .push_front(Box::new((
                                                                activity_options,
                                                                txs,
                                                                scheduled,
                                                                index,
                                                                activity_id_opt,
                                                            )));
                                                        requeued = true;
                                                        break;
                                                    }
                                                }
                                            }
                                            None => None,
                                        };

                                        let msg = payload
                                            .as_ref()
                                            .and_then(|p| String::from_utf8(p.data.clone()).ok())
                                            .unwrap_or_default();

                                        for tx in txs {
                                            if !tx.is_closed() {
                                                let _ = tx.send(ActivityResultV1 {
                                                activity_id: activity.activity_id.clone(),
                                                activity_run_id: latest_run.run_id.clone(),
                                                workflow_id: activity_options.workflow_id.clone(),
                                                workflow_epoch: latest_run.workflow_epoch.clone(),
                                                status: Some(
                                                    immortal::activity_result_v1::Status::Failed(
                                                        immortal::Failure {
                                                            failure: Some(failure::Failure {
                                                                message: msg.clone(),
                                                                ..Default::default()
                                                            }),
                                                        },
                                                    ),
                                                ),
                                            });
                                            }
                                        }
                                        continue;
                                    }
                                    HistoryStatus::Running => {
                                        let mut running = running_activities.write().await;
                                        if let Some(entry) = running.get_mut(&activity_id) {
                                            let mut old = std::mem::take(&mut entry.1);
                                            old.retain(|s| !s.is_closed());
                                            old.append(&mut txs);
                                            entry.1 = old;

                                            entry.2.additional_properties.latest_run_id =
                                                latest_run.run_id.clone();
                                            entry.2.additional_properties.scheduled = scheduled;
                                            entry.2.additional_properties.index = index;
                                            continue;
                                            // we should also check here on the latest run
                                            // heartbeat
                                        } else if let Some(owner) = &latest_run.owner {
                                            let now = Utc::now();
                                            let duration = Duration::seconds(30);
                                            let timeout = now + duration;
                                            running.insert(
                                                activity_id.clone(),
                                                Box::new((
                                                    owner.instance_id.clone(),
                                                    txs,
                                                    RunningProperties {
                                                        start: now,
                                                        timeout,
                                                        max_duration: duration,
                                                        worker_id: owner.worker_id.clone(),
                                                        worker_instance_id: owner
                                                            .instance_id
                                                            .clone(),
                                                        kill_state: KillState::Healthy,
                                                        heartbeat_timeout: activity_options
                                                            .heartbeat_timeout
                                                            .map(|f| f.into())
                                                            .unwrap_or(Duration::seconds(30)),
                                                        additional_properties: ActivityProperties {
                                                            latest_run_id: latest_run
                                                                .run_id
                                                                .clone(),
                                                            workflow_id: activity_options
                                                                .workflow_id
                                                                .clone(),
                                                            last_heartbeat: now,
                                                            scheduled,
                                                            latest_run_start: None,
                                                            index,
                                                            workflow_epoch: latest_run
                                                                .workflow_epoch
                                                                .clone(),
                                                        },
                                                    },
                                                )),
                                            );
                                            continue;
                                        }

                                        // Requeue to try later (history says running but not in memory)
                                        {
                                            let mut activity_queues = activity_queue.lock().await;
                                            activity_queues
                                                .entry(queue_name.clone())
                                                .or_insert_with(VecDeque::new)
                                                .push_front(Box::new((
                                                    activity_options,
                                                    txs,
                                                    scheduled,
                                                    index,
                                                    Some(activity_id),
                                                )));
                                        }

                                        // Don't spin; wait for watchdog/rehydration/worker
                                        requeued = true;
                                        break;
                                    }
                                    _ => {}
                                }
                            }
                        }
                    }

                    // ---------------------------
                    // 2) schedule_to_start timeout
                    // ---------------------------
                    if let Some(schedule_to_start_timeout) =
                        activity_options.schedule_to_start_timeout
                    {
                        let now = Utc::now();
                        let schedule_to_start_timeout: Duration = schedule_to_start_timeout.into();
                        let max_time = scheduled + schedule_to_start_timeout;

                        if now > max_time {
                            for tx in txs {
                                let _ = tx.send(ActivityResultV1 {
                                    activity_id: activity_id.clone(),
                                    workflow_id: activity_options.workflow_id.clone(),
                                    activity_run_id: Uuid::new_v4().to_string(),
                                    workflow_epoch: activity_options.workflow_epoch,
                                    status: Some(immortal::activity_result_v1::Status::Failed(
                                        immortal::Failure {
                                            failure: Some(failure::Failure {
                                                message: "timeout".to_string(),
                                                ..Default::default()
                                            }),
                                        },
                                    )),
                                });
                            }
                            continue;
                        }
                    }

                    // ---------------------------
                    // 3) pick worker + create run + dispatch
                    // ---------------------------
                    let available_workers: Vec<_> = {
                        let workers_guard = workers.read().await;

                        workers_guard
                            .iter()
                            .filter(|(_, worker)| {
                                worker.task_queue == queue_name
                                    && !worker.paused
                                    && worker
                                        .registered_activities
                                        .contains_key(&activity_options.activity_type)
                                    && worker.activity_capacity > 0
                            })
                            .map(|(_, worker)| {
                                (
                                    worker.instance_id.clone(),
                                    worker.worker_id.clone(),
                                    worker.tx.clone(),
                                )
                            })
                            .collect()
                    };

                    if available_workers.is_empty() {
                        println!("NO AVAILABLE WORKERS");
                        // Requeue (NO lock held across await)
                        {
                            let mut activity_queues = activity_queue.lock().await;
                            activity_queues
                                .entry(queue_name.clone())
                                .or_insert_with(VecDeque::new)
                                .push_front(Box::new((
                                    activity_options,
                                    txs,
                                    scheduled,
                                    index,
                                    activity_id_opt,
                                )));
                        }
                        // Don't hot loop; rely on worker registration / capacity frees to notify,
                        // and on the retry tick if neither ever comes.
                        requeued = true;
                        no_worker.insert(queue_name);
                        continue;
                    }

                    let random_index = rand::rng().random_range(0..available_workers.len());
                    let worker = &available_workers[random_index];

                    let now = Utc::now();
                    let duration = Duration::seconds(30);
                    let timeout = now + duration;

                    let mut activity_history = ActivityHistory::new(
                        activity_options.workflow_id.clone(),
                        activity_options.activity_type.clone(),
                        activity_id.clone(),
                        activity_options.task_queue.clone(),
                        activity_options.activity_input.clone(),
                        index,
                        activity_options.idempotency_key.clone(),
                        activity_options.schedule_to_start_timeout.map(|f| f.into()),
                        activity_options.schedule_to_close_timeout.map(|f| f.into()),
                        activity_options.start_to_close_timeout.map(|f| f.into()),
                        activity_options.heartbeat_timeout.map(|f| f.into()),
                    );

                    let run_id = Uuid::new_v4().to_string();

                    running_activities.write().await.insert(
                        activity_id.clone(),
                        Box::new((
                            worker.0.clone(),
                            txs,
                            RunningProperties {
                                start: now,
                                timeout,
                                max_duration: duration,
                                worker_id: worker.1.clone(),
                                worker_instance_id: worker.0.clone(),
                                kill_state: KillState::Healthy,
                                heartbeat_timeout: activity_options
                                    .heartbeat_timeout
                                    .map(|f| f.into())
                                    .unwrap_or(Duration::seconds(30)),
                                additional_properties: ActivityProperties {
                                    latest_run_id: run_id.clone(),
                                    workflow_id: activity_options.workflow_id.clone(),
                                    last_heartbeat: now,
                                    scheduled,
                                    latest_run_start: None,
                                    index,
                                    workflow_epoch: activity_options.workflow_epoch,
                                },
                            },
                        )),
                    );

                    let run = ActivityRun::new(
                        activity_options.workflow_id.clone(),
                        activity_id.clone(),
                        run_id.clone(),
                        Some(WorkerOwner {
                            worker_id: worker.1.clone(),
                            instance_id: worker.0.clone(),
                        }),
                        activity_options.workflow_epoch,
                    );

                    match history
                        .get_activity(&activity_options.workflow_id, &activity_id)
                        .await
                    {
                        Ok(Some(mut existing)) => {
                            existing.runs.push(run);
                            if let Err(e) = history
                                .update_activity(&activity_options.workflow_id, existing.clone())
                                .await
                            {
                                error!("Failed to append run to existing activity: {:?}", e);
                            }
                            activity_history = existing;
                        }
                        _ => {
                            activity_history.runs.push(run);
                            if let Err(e) = history
                                .add_activity(
                                    &activity_options.workflow_id,
                                    activity_history.clone(),
                                )
                                .await
                            {
                                error!("Failed to add activity to history: {:?}", e);
                            }
                        }
                    }

                    if let Err(e) = worker
                        .2
                        .send(Ok(ImmortalWorkerActionVersion {
                            version: Some(immortal_worker_action_version::Version::V1(
                                ImmortalWorkerActionV1 {
                                    action: Some(WorkerAction::StartActivity(
                                        immortal::StartActivityOptionsV1 {
                                            activity_id: activity_id.clone(),
                                            activity_type: activity_options.activity_type.clone(),
                                            activity_input: activity_options.activity_input.clone(),
                                            workflow_id: activity_options.workflow_id.clone(),
                                            activity_run_id: run_id.clone(),
                                            workflow_epoch: activity_options.workflow_epoch,
                                            // The worker paces its heartbeats off this; it must
                                            // match what we just wrote into RunningProperties.
                                            heartbeat_timeout: activity_options.heartbeat_timeout,
                                        },
                                    )),
                                },
                            )),
                        }))
                        .await
                    {
                        running_activities.write().await.remove(&activity_id);
                        error!("Failed to send StartActivity to worker: {:#?}", e);

                        // Requeue on send failure
                        {
                            let mut activity_queues = activity_queue.lock().await;
                            activity_queues
                                .entry(queue_name.clone())
                                .or_insert_with(VecDeque::new)
                                .push_front(Box::new((
                                    activity_options,
                                    vec![], // txs were moved into running_activities; on failure you probably want to reattach them
                                    now,
                                    index,
                                    Some(activity_id),
                                )));
                        }
                        // Notifying here would just re-pop this item and hit the same dead worker
                        // until its outbound task gets round to removing it from `workers`.
                        requeued = true;
                        break;
                    }

                    Self::adjust_capacity(
                        Arc::clone(&workers),
                        &worker.0,
                        -1,
                        AdjustCapacity::Activity,
                    )
                    .await;
                    let _ = WorkflowTimelineEntryV1::new(
                        &activity_options.workflow_id,
                        activity_options.workflow_epoch,
                        WorkflowTimelineEventV1::ActivityRunStarted {
                            activity_id: activity_options.idempotency_key.clone(),
                            run_id,
                            attempt: None,
                        },
                    )
                    .append(&mut con)
                    .await;
                    let _ = notification_tx.send(Notification::ActivityRunStarted(
                        Uuid::parse_str(&activity_options.workflow_id).unwrap_or_default(),
                        activity_history,
                    ));

                    // continue draining
                }
            }
        });
    }

    pub fn workflow_queue_thread(&self) {
        let workflow_queue = Arc::clone(&self.workflow_queue);
        let paused_task_queues = Arc::clone(&self.paused_task_queues);
        let workers = Arc::clone(&self.workers);
        let notification_tx = Arc::clone(&self.notification_tx);
        let history = self.history.clone();

        let running_workflows = Arc::clone(&self.running_workflows);
        let pool = self.redis_pool.clone();
        let notify = self.workflow_notify.clone();

        tokio::spawn(async move {
            // Same retry tick as the activity dispatcher: this loop already stops draining when
            // it requeues, but nothing guarantees a notify follows, so a requeued workflow would
            // otherwise sit in the queue until unrelated traffic happened to wake the loop.
            const REQUEUE_RETRY: std::time::Duration = std::time::Duration::from_millis(250);
            let mut requeued = false;

            loop {
                if requeued {
                    tokio::select! {
                        _ = notify.notified() => {}
                        _ = tokio::time::sleep(REQUEUE_RETRY) => {}
                    }
                } else {
                    notify.notified().await;
                }
                requeued = false;

                // As for activities: these do not hold up the other queues.
                let mut no_worker: HashSet<String> = HashSet::new();

                loop {
                    // ---- pop one workflow item under lock ----
                    let popped: Option<(
                        String, // queue_name
                        String, // workflow_id
                        ClientStartWorkflowOptionsV1,
                        Option<watch::Sender<i32>>,
                    )> = {
                        // Taken before the queue lock, and only ever in that order, so a
                        // pause cannot deadlock against dispatch.
                        let paused = paused_task_queues.read().await;
                        let mut queues = workflow_queue.lock().await;

                        let mut out = None;

                        for (queue_name, q) in queues.iter_mut() {
                            // A paused queue keeps its entries and is simply not drained.
                            if paused.contains(queue_name) || no_worker.contains(queue_name) {
                                continue;
                            }
                            while let Some(item) = q.pop_front() {
                                let (workflow_id, client_opts, sender) = *item;

                                // if caller went away, drop it
                                if let Some(tx) = &sender {
                                    if tx.receiver_count() == 0 {
                                        continue;
                                    }
                                }

                                out = Some((queue_name.clone(), workflow_id, client_opts, sender));
                                break;
                            }
                            if out.is_some() {
                                break;
                            }
                        }

                        queues.retain(|_, q| !q.is_empty());

                        out
                    };

                    let Some((queue_name, workflow_id, client_opts, sender)) = popped else {
                        break;
                    };

                    // ---- compute epoch (no workflow_queue lock held) ----
                    // Spawned once and never restarted: unwinding here would end workflow
                    // dispatch for the rest of the process. A Redis error requeues instead.
                    let epoch = {
                        let lookup = async {
                            let mut con = history.get_con().await?;
                            WorkflowHistoryMetadata::get_opt(&mut con, &workflow_id, false).await
                        }
                        .await;

                        match lookup {
                            Ok(wf_history) => wf_history.map(|m| m.epoch + 1).unwrap_or(0),
                            Err(e) => {
                                error!(
                                    "Failed to read workflow history for {workflow_id}: {:?}",
                                    e
                                );
                                let mut queues = workflow_queue.lock().await;
                                queues
                                    .entry(queue_name.clone())
                                    .or_insert_with(VecDeque::new)
                                    .push_front(Box::new((workflow_id, client_opts, sender)));
                                requeued = true;
                                break;
                            }
                        }
                    };

                    let workflow_options = StartWorkflowOptionsV1 {
                        epoch,
                        workflow_id: workflow_id.clone(),
                        workflow_type: client_opts.workflow_type.clone(),
                        workflow_version: client_opts.workflow_version.clone(),
                        task_queue: client_opts.task_queue.clone(),
                        input: client_opts.input.clone(),
                    };

                    // ---- choose worker ----
                    let available_workers: Vec<_> = {
                        let workers_guard = workers.read().await;
                        workers_guard
                            .iter()
                            .filter(|(_, w)| {
                                w.task_queue == queue_name
                                    && !w.paused
                                    && w.registered_workflows
                                        .contains_key(&workflow_options.workflow_type)
                                    && w.workflow_capacity > 0
                            })
                            .map(|(_, w)| (w.instance_id, w.worker_id.clone(), w.tx.clone()))
                            .collect()
                    };

                    if available_workers.is_empty() {
                        // requeue and leave this queue alone for the rest of the pass
                        {
                            let mut queues = workflow_queue.lock().await;
                            queues
                                .entry(queue_name.clone())
                                .or_insert_with(VecDeque::new)
                                .push_front(Box::new((workflow_id, client_opts, sender)));
                        }
                        requeued = true;
                        no_worker.insert(queue_name);
                        continue;
                    }

                    let chosen = rand::rng().random_range(0..available_workers.len());
                    let worker = &available_workers[chosen];

                    // ---- register running BEFORE send (like you do), but be ready to undo on failure ----
                    {
                        let mut running = running_workflows.write().await;
                        let now = Utc::now();
                        let timeout = now + Duration::seconds(30);

                        // Best-effort: a timeline entry is not worth taking dispatch down for.
                        match pool.get().await {
                            Ok(mut con) => {
                                let _ = WorkflowTimelineEntryV1::new(
                                    &workflow_id,
                                    epoch,
                                    WorkflowTimelineEventV1::WorkflowStarted {
                                        workflow_type: client_opts.workflow_type.clone(),
                                        task_queue: client_opts.task_queue.clone(),
                                    },
                                )
                                .append(&mut con)
                                .await;
                            }
                            Err(e) => {
                                error!("Failed to append workflow timeline entry: {:?}", e)
                            }
                        }

                        running.insert(
                            workflow_id.clone(),
                            Box::new((
                                worker.0,
                                RunningProperties {
                                    start: now,
                                    timeout,
                                    max_duration: Duration::seconds(30),
                                    worker_id: worker.1.clone(),
                                    worker_instance_id: worker.0,
                                    kill_state: KillState::Healthy,
                                    heartbeat_timeout: Duration::seconds(0),
                                    additional_properties: ClientStartWorkflowOptionsV1 {
                                        workflow_type: client_opts.workflow_type.clone(),
                                        workflow_version: client_opts.workflow_version.clone(),
                                        input: client_opts.input.clone(),
                                        task_queue: client_opts.task_queue.clone(),
                                        workflow_id: Some(workflow_id.clone()),
                                    },
                                },
                            )),
                        );
                    }

                    // ---- store history (you can also do this after send; either is fine) ----
                    let workflow_history = WorkflowHistory::new(
                        workflow_options.workflow_type.clone(),
                        workflow_id.clone(),
                        workflow_options
                            .input
                            .clone()
                            .map(|i| i.payloads)
                            .unwrap_or_default(),
                        queue_name.clone(),
                        worker.1.clone(),
                        worker.0,
                        workflow_options.epoch,
                    );

                    if let Err(e) = history.add_workflow(workflow_history.clone()).await {
                        error!("Failed to add workflow to history: {:?}", e);
                    }

                    // ---- send to worker ----
                    let send_res = worker
                        .2
                        .send(Ok(ImmortalWorkerActionVersion {
                            version: Some(immortal_worker_action_version::Version::V1(
                                ImmortalWorkerActionV1 {
                                    action: Some(WorkerAction::StartWorkflow(
                                        workflow_options.clone(),
                                    )),
                                },
                            )),
                        }))
                        .await;

                    if let Err(e) = send_res {
                        running_workflows.write().await.remove(&workflow_id);
                        error!("Failed to send workflow to worker: {:#?}", e);

                        // requeue and stop draining
                        {
                            let mut queues = workflow_queue.lock().await;
                            queues
                                .entry(queue_name.clone())
                                .or_insert_with(VecDeque::new)
                                .push_front(Box::new((
                                    workflow_id.to_string(),
                                    client_opts,
                                    sender,
                                )));
                        }

                        // Notifying here would just re-pop this item and hit the same dead worker
                        // until its outbound task gets round to removing it from `workers`.
                        requeued = true;
                        break;
                    }

                    // capacity decrement (your helper)
                    Self::adjust_capacity(
                        Arc::clone(&workers),
                        &worker.0,
                        -1,
                        AdjustCapacity::Workflow,
                    )
                    .await;

                    let _ = notification_tx.send(Notification::WorkflowStarted(
                        Uuid::parse_str(&workflow_id).unwrap_or_default(),
                        workflow_history,
                    ));

                    // continue draining
                }
            }
        });
    }

    pub async fn start_activity_internal(
        &self,
        call_options: CallVersion,
    ) -> anyhow::Result<CallResultVersion> {
        match call_options.version {
            Some(call_version::Version::V1(call)) => {
                let (tx, mut rx) = mpsc::channel::<CallResultV1>(100);

                {
                    let mut queue = self.call_queue.lock().await;
                    match queue.get_mut(&call.call_type) {
                        Some(queue) => {
                            queue.push_back(Box::new((
                                Uuid::new_v4().to_string(),
                                CallOptions {
                                    call_type: call.call_type.clone(),
                                    input: call.input,
                                    task_queue: call.task_queue.clone(),
                                },
                                Some(tx),
                                Utc::now(),
                            )));
                        }
                        None => {
                            let mut queue2 = VecDeque::new();
                            queue2.push_back(Box::new((
                                Uuid::new_v4().to_string(),
                                CallOptions {
                                    call_type: call.call_type.clone(),
                                    input: call.input,
                                    task_queue: call.task_queue.clone(),
                                },
                                Some(tx),
                                Utc::now(),
                            )));
                            queue.insert(call.call_type.clone(), queue2);
                        }
                    }
                }

                self.call_notify.notify_one();
                match rx.recv().await {
                    Some(payload) => Ok(CallResultVersion {
                        version: Some(call_result_version::Version::V1(payload)),
                    }),
                    None => Err(anyhow::anyhow!("Call failed")),
                }
            }
            _ => Err(anyhow::anyhow!("unsupported version")),
        }
    }

    pub fn resurrect(self: Arc<Self>) {
        tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_secs(60)).await;
            // Resurrection runs once. Unwinding here loses it silently for the whole process,
            // so every step reports and gives up rather than panicking.
            let mut con = match self.redis_pool.get().await {
                Ok(con) => con,
                Err(e) => {
                    error!("resurrect: failed to get redis connection: {:?}", e);
                    return;
                }
            };
            let history_running_workflows = match WorkflowHistoryMetadata::get_all(
                &mut con,
                None,
                None,
                // An internal sweep, not a request: it covers every queue by construction.
                &crate::history_metadata::Scope::All,
                None,
                None,
                None,
                Some(HistoryStatus::Running),
                false,
            )
            .await
            {
                Ok(workflows) => workflows,
                Err(e) => {
                    error!("resurrect: failed to list running workflows: {:?}", e);
                    return;
                }
            };
            let running_workflows = self.running_workflows.read().await;
            for history_running_workflow in history_running_workflows {
                if running_workflows
                    .get(&history_running_workflow.workflow_id)
                    .is_none()
                {
                    // need to ask worker if it's up and running

                    let mut payloads = vec![];
                    let mut args_ok = true;
                    for blob_ref in history_running_workflow.args {
                        match blob_ref.to_payload(&mut con).await {
                            Ok(payload) => payloads.push(payload),
                            Err(e) => {
                                error!(
                                    "resurrect: failed to load args for {}: {:?}",
                                    history_running_workflow.workflow_id, e
                                );
                                args_ok = false;
                                break;
                            }
                        }
                    }
                    if !args_ok {
                        continue;
                    }

                    if let Err(e) = self
                        .start_workflow_internal(
                            ClientStartWorkflowOptionsVersion {
                                version: Some(client_start_workflow_options_version::Version::V1(
                                    ClientStartWorkflowOptionsV1 {
                                        workflow_type: history_running_workflow
                                            .workflow_type
                                            .clone(),
                                        workflow_id: Some(
                                            history_running_workflow.workflow_id.clone(),
                                        ),
                                        workflow_version: "V1".to_string(),
                                        task_queue: history_running_workflow.task_queue.clone(),
                                        input: if payloads.len() == 0 {
                                            None
                                        } else {
                                            Some(Payloads { payloads })
                                        },
                                    },
                                )),
                            },
                            None,
                        )
                        .await
                    {
                        error!(
                            "resurrect: failed to requeue {}: {:?}",
                            history_running_workflow.workflow_id, e
                        );
                    }
                }
            }
        });
    }

    pub async fn start_workflow_internal(
        &self,
        workflow_options: ClientStartWorkflowOptionsVersion,
        sender: Option<watch::Sender<i32>>,
    ) -> Result<String, Status> {
        Ok(match workflow_options.version {
            Some(client_start_workflow_options_version::Version::V1(workflow_options)) => {
                let workflow_id = workflow_options
                    .workflow_id
                    .clone()
                    .unwrap_or(Uuid::new_v4().to_string());
                let mut wq = self.workflow_queue.lock().await;

                match wq.get_mut(&workflow_options.task_queue) {
                    Some(queue) => {
                        queue.push_back(Box::new((
                            workflow_id.clone(),
                            workflow_options.clone(),
                            sender,
                        )));
                    }
                    None => {
                        let mut queue = VecDeque::new();
                        queue.push_back(Box::new((
                            workflow_id.clone(),
                            workflow_options.clone(),
                            sender,
                        )));
                        wq.insert(workflow_options.task_queue.clone(), queue);
                    }
                }
                self.workflow_notify.notify_one();
                workflow_id
            }
            _ => {
                return Err(Status::internal("unsupported version"));
            }
        })
    }

    // -----------------------------------------------------------------
    // Queue management
    //
    // These act on work that is still *waiting* in a queue. Work a worker has
    // already picked up is no longer queued and has to go through
    // `kill_workflow` / `kill_activity` instead.
    // -----------------------------------------------------------------

    /// Read back what operators had set. Has to run before anything is dispatched or registered,
    /// or a queue that was paused would start again.
    pub async fn load_dispatch_settings(&self) -> anyhow::Result<()> {
        let mut settings = self.worker_settings.lock().await;
        let mut con = self.redis_pool.get().await?;
        let (paused, workers) = dispatch_settings::load(&mut *con).await?;
        *self.paused_task_queues.write().await = paused;
        *settings = workers;
        Ok(())
    }

    /// Stop dispatching `task_queue`. Returns false when it was already paused.
    ///
    /// Pausing only holds back dispatch: callers can still enqueue onto the queue,
    /// and workflows and activities already running continue to completion.
    pub async fn pause_task_queue(&self, task_queue: &str) -> anyhow::Result<bool> {
        let _changing = self.worker_settings.lock().await;
        let mut con = self.redis_pool.get().await?;
        dispatch_settings::save_queue_paused(&mut *con, task_queue, true).await?;
        Ok(self
            .paused_task_queues
            .write()
            .await
            .insert(task_queue.to_string()))
    }

    /// Resume dispatching `task_queue`. Returns false when it was not paused.
    ///
    /// Both dispatchers are woken: they skipped this queue for as long as it was
    /// paused, and nothing else is obliged to notify them once it is eligible again.
    pub async fn resume_task_queue(&self, task_queue: &str) -> anyhow::Result<bool> {
        let _changing = self.worker_settings.lock().await;
        let mut con = self.redis_pool.get().await?;
        dispatch_settings::save_queue_paused(&mut *con, task_queue, false).await?;
        let resumed = self.paused_task_queues.write().await.remove(task_queue);
        if resumed {
            self.workflow_notify.notify_one();
            self.activity_notify.notify_one();
        }
        Ok(resumed)
    }

    /// Pause a connected worker, resume it, or change its limits. In force at once, and again
    /// whenever a worker with the same task queue and `worker_id` connects.
    pub async fn update_worker(
        &self,
        instance_id: &Uuid,
        change: &WorkerSettingsChange,
    ) -> Result<(), AppError> {
        let mut all = self.worker_settings.lock().await;
        let (key, next) = {
            let workers = self.workers.read().await;
            let key = workers
                .get(instance_id)
                .ok_or_else(|| AppError::NotFound(format!("no worker {instance_id} is connected")))?
                .key();
            let next = all
                .get(&key)
                .cloned()
                .unwrap_or_default()
                .with(change)
                .map_err(AppError::BadRequest)?;

            let same = || workers.values().filter(|worker| worker.key() == key);
            if let Some(Some(limit)) = change.max_activity_capacity {
                if let Some(worker) = same().find(|worker| {
                    !worker.accepts_activity_capacity && limit > worker.configured_activity_capacity
                }) {
                    return Err(AppError::BadRequest(format!(
                        "{} was built with an older worker library, which can't go above the {} \
                         activities it started with",
                        worker.worker_id, worker.configured_activity_capacity
                    )));
                }
            }
            // Before the limit is raised here, so the worker has room for what follows. If saving
            // then fails, it only has room it is never asked to use.
            for worker in same() {
                worker
                    .send_activity_capacity(&next)
                    .map_err(AppError::ServiceUnavailable)?;
            }
            (key, next)
        };

        let mut con = self.redis_pool.get().await?;
        dispatch_settings::save_worker(&mut *con, &key, &next).await?;

        for worker in self.workers.write().await.values_mut() {
            if worker.key() == key {
                worker.apply(&next);
            }
        }
        if next == WorkerSettings::default() {
            all.remove(&key);
        } else {
            all.insert(key, next);
        }
        self.workflow_notify.notify_one();
        self.activity_notify.notify_one();
        Ok(())
    }

    pub async fn is_task_queue_paused(&self, task_queue: &str) -> bool {
        self.paused_task_queues.read().await.contains(task_queue)
    }

    pub async fn paused_task_queue_names(&self) -> HashSet<String> {
        self.paused_task_queues.read().await.clone()
    }

    /// The id a queued activity will be dispatched under: a retry carries the original
    /// id, a first attempt is keyed by its idempotency key. Mirrors the choice
    /// `activity_queue_thread` makes, so an id read off the queue addresses the same
    /// entry the dispatcher would pick up.
    fn queued_activity_id(
        options: &RequestStartActivityOptionsV1,
        activity_id: &Option<String>,
    ) -> String {
        activity_id
            .clone()
            .unwrap_or_else(|| options.idempotency_key.clone())
    }

    /// Hand a removed queued activity's waiters a cancellation.
    ///
    /// A queued activity has no run yet, so there is nothing for
    /// `completed_activity_inner` to finalize; this mirrors what the dispatcher does
    /// on a schedule-to-start timeout. Without it the workflow awaiting the activity
    /// would block for the rest of its run.
    fn fail_queued_activity_waiters(
        options: &RequestStartActivityOptionsV1,
        activity_id: &Option<String>,
        txs: Vec<tokio::sync::oneshot::Sender<ActivityResultV1>>,
        reason: &str,
    ) {
        let activity_id = Self::queued_activity_id(options, activity_id);
        for tx in txs {
            let _ = tx.send(ActivityResultV1 {
                activity_id: activity_id.clone(),
                workflow_id: options.workflow_id.clone(),
                activity_run_id: Uuid::new_v4().to_string(),
                workflow_epoch: options.workflow_epoch,
                status: Some(immortal::activity_result_v1::Status::Cancelled(
                    immortal::Cancellation {
                        failure: Some(failure::Failure {
                            message: reason.to_string(),
                            ..Default::default()
                        }),
                    },
                )),
            });
        }
    }

    /// Remove a workflow that is still waiting in a queue, returning the task queue it
    /// came off. `None` means no queued workflow has that id.
    ///
    /// Dropping the entry drops its `watch::Sender`, so a caller blocked on a
    /// synchronous start sees the channel close rather than a result.
    pub async fn cancel_queued_workflow(&self, workflow_id: &str) -> Option<String> {
        let mut queues = self.workflow_queue.lock().await;

        let (queue_name, index) = queues.iter().find_map(|(queue_name, queue)| {
            queue
                .iter()
                .position(|item| item.0 == workflow_id)
                .map(|index| (queue_name.clone(), index))
        })?;

        if let Some(queue) = queues.get_mut(&queue_name) {
            queue.remove(index);
        }
        queues.retain(|_, q| !q.is_empty());

        Some(queue_name)
    }

    /// Remove a queued activity of `workflow_id`, returning the task queue it came off.
    pub async fn cancel_queued_activity(
        &self,
        workflow_id: &str,
        activity_id: &str,
    ) -> Option<String> {
        let removed = {
            let mut queues = self.activity_queue.lock().await;

            let (queue_name, index) = queues.iter().find_map(|(queue_name, queue)| {
                queue
                    .iter()
                    .position(|item| {
                        item.0.workflow_id == workflow_id
                            && Self::queued_activity_id(&item.0, &item.4) == activity_id
                    })
                    .map(|index| (queue_name.clone(), index))
            })?;

            let item = queues.get_mut(&queue_name).and_then(|q| q.remove(index));
            queues.retain(|_, q| !q.is_empty());

            item.map(|item| (queue_name, item))
        };

        let (queue_name, item) = removed?;
        let (options, txs, _scheduled, _index, activity_id) = *item;
        Self::fail_queued_activity_waiters(&options, &activity_id, txs, "cancelled");

        Some(queue_name)
    }

    /// Drop every pending workflow and activity of `task_queue`, returning how many of
    /// each went. Running work is untouched.
    pub async fn purge_task_queue(&self, task_queue: &str) -> (usize, usize) {
        let workflows_removed = {
            let mut queues = self.workflow_queue.lock().await;
            queues.remove(task_queue).map(|q| q.len()).unwrap_or(0)
        };

        let drained = {
            let mut queues = self.activity_queue.lock().await;
            queues.remove(task_queue).unwrap_or_default()
        };

        let activities_removed = drained.len();
        for item in drained {
            let (options, txs, _scheduled, _index, activity_id) = *item;
            Self::fail_queued_activity_waiters(&options, &activity_id, txs, "queue purged");
        }

        (workflows_removed, activities_removed)
    }

    /// Reorder the pending workflows of one task queue.
    ///
    /// `ordered_ids` need not name every entry: those named move to the front in the
    /// order given, and anything unnamed keeps its relative order behind them. Ids that
    /// are not in the queue are returned so the caller can report a stale order rather
    /// than silently applying half of it. `None` means the queue has no pending
    /// workflows at all.
    pub async fn reorder_workflow_queue(
        &self,
        task_queue: &str,
        ordered_ids: &[String],
    ) -> Option<Vec<String>> {
        {
            let mut queues = self.workflow_queue.lock().await;
            let queue = queues.get_mut(task_queue)?;

            let mut remaining = std::mem::take(queue);
            let mut unknown = Vec::new();

            for id in ordered_ids {
                match remaining.iter().position(|item| &item.0 == id) {
                    Some(index) => {
                        if let Some(item) = remaining.remove(index) {
                            queue.push_back(item);
                        }
                    }
                    None => unknown.push(id.clone()),
                }
            }
            queue.extend(remaining);

            drop(queues);
            self.workflow_notify.notify_one();
            Some(unknown)
        }
    }
}
