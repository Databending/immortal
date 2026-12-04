//! Worker-registry and in-flight activity/call state.
//!
//! In the library rather than the `server` binary because `service` imports all of it
//! (`src/service.rs:12`). See `docs/http-port-prerequisites.md` item 2.1.

use chrono::{DateTime, Duration, Utc};
use immortal_lib::immortal::ImmortalWorkerActionVersion;
use immortal_worker_lib::models::{ActivitySchema, CallSchema, WfSchema};
use serde::Serialize;
use std::collections::HashMap;
use tokio::sync::mpsc::Sender;
use tokio::task::JoinHandle;
use tonic::Status;
use uuid::Uuid;

#[derive(Debug)]
pub struct RegisteredWorker {
    pub worker_id: String,
    pub registered_on: DateTime<Utc>,
    pub task_queue: String,
    // metrics_stream: broadcast::Sender<Metrics>,
    pub _incoming: JoinHandle<()>,
    pub tx: Sender<Result<ImmortalWorkerActionVersion, Status>>,
    pub registered_workflows: HashMap<String, WfSchema>,
    pub registered_activities: HashMap<String, ActivitySchema>,
    pub _registered_calls: HashMap<String, CallSchema>,
    pub activity_capacity: i32,
    pub max_activity_capacity: i32,
    pub workflow_capacity: i32,
    pub max_workflow_capacity: i32,
    pub instance_id: Uuid,
}

pub enum WorkflowStatus {
    Running,
    Completed,
    Failed,
}

#[derive(Debug, Clone, Serialize)]
pub enum KillState {
    Healthy,
    Suspected {
        first_seen: DateTime<Utc>,
        attempts: u32,
    },
    Orphaned {
        first_seen: DateTime<Utc>,
    }, // Finalized,
}

#[derive(Debug, Clone, Serialize)]
pub struct RunningProperties<T> {
    pub start: DateTime<Utc>,
    pub timeout: DateTime<Utc>,
    pub kill_state: KillState,
    pub heartbeat_timeout: Duration,
    // in seconds
    pub max_duration: Duration,
    pub worker_id: String,
    pub worker_instance_id: Uuid,
    pub additional_properties: T,
}

#[derive(Debug, Clone, Serialize)]
pub struct CallProperties {
    pub last_heartbeat: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ActivityProperties {
    pub workflow_id: String,
    pub latest_run_id: String,
    pub index: usize,
    pub last_heartbeat: DateTime<Utc>,
    pub scheduled: DateTime<Utc>,
    pub latest_run_start: Option<DateTime<Utc>>,
    pub workflow_epoch: u64,
}
