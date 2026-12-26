//! Worker-registry and in-flight activity/call state.
//!
//! In the library rather than the `server` binary because `service` imports all of it
//! (`src/service.rs:12`). See `docs/http-port-prerequisites.md` item 2.1.

use chrono::{DateTime, Duration, Utc};
use immortal_lib::immortal::{
    immortal_worker_action_v1::Action, immortal_worker_action_version::Version,
    ImmortalWorkerActionV1, ImmortalWorkerActionVersion,
};
use immortal_worker_lib::models::{ActivitySchema, CallSchema, WfSchema};
use serde::Serialize;
use std::collections::HashMap;
use tokio::sync::mpsc::Sender;
use tokio::task::JoinHandle;
use tonic::Status;
use uuid::Uuid;

use crate::dispatch_settings::{WorkerKey, WorkerSettings};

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
    /// The limits the worker registered with, in force unless an operator set others.
    pub configured_activity_capacity: i32,
    pub configured_workflow_capacity: i32,
    /// Whether the worker can be told to run more activities than it registered for.
    pub accepts_activity_capacity: bool,
    /// Nothing new is dispatched to a paused worker.
    pub paused: bool,
    pub instance_id: Uuid,
}

impl RegisteredWorker {
    pub fn key(&self) -> WorkerKey {
        (self.task_queue.clone(), self.worker_id.clone())
    }

    /// Put an operator's settings in force.
    ///
    /// The free slots move by as much as the limit does, so work in progress stays counted.
    /// Lowering a limit below what is running leaves them negative until enough of it finishes.
    pub fn apply(&mut self, settings: &WorkerSettings) {
        let workflows = settings
            .max_workflow_capacity
            .unwrap_or(self.configured_workflow_capacity);
        self.workflow_capacity += workflows - self.max_workflow_capacity;
        self.max_workflow_capacity = workflows;

        let mut activities = settings
            .max_activity_capacity
            .unwrap_or(self.configured_activity_capacity);
        if !self.accepts_activity_capacity {
            activities = activities.min(self.configured_activity_capacity);
        }
        self.activity_capacity += activities - self.max_activity_capacity;
        self.max_activity_capacity = activities;

        self.paused = settings.paused;
    }

    /// Tell the worker to accept this many activities. Never fewer than it registered for: the
    /// server is what holds a lowered limit, and what is already running must keep its place.
    pub fn send_activity_capacity(&self, settings: &WorkerSettings) -> Result<(), &'static str> {
        let Some(capacity) = settings.max_activity_capacity else {
            return Ok(());
        };
        if !self.accepts_activity_capacity || capacity <= self.configured_activity_capacity {
            return Ok(());
        }
        self.tx
            .try_send(Ok(ImmortalWorkerActionVersion {
                version: Some(Version::V1(ImmortalWorkerActionV1 {
                    action: Some(Action::SetActivityCapacity(capacity)),
                })),
            }))
            .map_err(|_| "the worker is not responding")
    }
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
