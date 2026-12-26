//! Immortal, as a library.
//!
//! The `server` and `worker` binaries are thin shells over this crate. Before this existed
//! `src/server.rs` was both the `server` binary and the module root, which meant nothing under
//! `tests/` could reach a handler, `AppState` or the router — a file in `tests/` compiles as its
//! own crate and can only `use` a library target. See `docs/http-port-prerequisites.md` item 2.1.
//!
//! Items defined here rather than in a module are the ones the binary's crate root used to
//! provide, which library modules reach as `crate::Name`. They live here so those paths keep
//! resolving.

pub mod alerting;
pub mod api;
pub mod auth;
pub mod cron;
pub mod dispatch_settings;
pub mod error;
pub mod grpc;
pub mod history;
pub mod history_metadata;
pub mod log_archiver;
pub mod log_ingest;
pub mod logging_state;
pub mod loki;
pub mod metrics;
pub mod models;
pub mod service;
pub mod state;
pub mod testing;
pub mod timeline;
pub mod timer;
pub mod tls;
pub mod utils;
pub mod worker_state;
pub mod ws;

use serde::Serialize;
use std::sync::OnceLock;
use uuid::Uuid;

use crate::history::{ActivityHistory, WorkflowHistory};
use crate::history_metadata::{ActivityHistoryMetadata, WorkflowHistoryMetadata};

// Re-exports for the crate-root paths library modules already use. `api::v1::mod` reaches
// `crate::AppState`, `ws` reaches `crate::{ImmortalService, Notification}`, and
// `api::v1::server` reaches `crate::{ActivitySchema, WfSchema}` and the logging snapshot.
pub use crate::logging_state::{logging_metrics_snapshot, LoggingMetricsSnapshot};
pub use crate::service::ImmortalService;
pub use crate::state::AppState;
pub use crate::worker_state::{
    ActivityProperties, CallProperties, KillState, RegisteredWorker, RunningProperties,
    WorkflowStatus,
};
pub use immortal_worker_lib::models::{ActivitySchema, CallSchema, WfSchema};

static IMMORTAL_TTL: OnceLock<i64> = OnceLock::new();

/// Seconds a history record and its blobs are kept.
///
/// Self-initializing from `IMMORTAL_TTL`, so moving it out of the binary introduced no
/// initialization ordering: the first caller sets it. Read by `history`, `history_metadata`
/// and `timeline`, which is why it cannot live in a binary.
pub fn immortal_ttl() -> i64 {
    *IMMORTAL_TTL.get_or_init(|| {
        std::env::var("IMMORTAL_TTL")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(259_200)
    })
}

/// Broadcast to Socket.IO subscribers when workflow or worker state changes.
///
/// Consumed by `cron`, `service` and `ws`, so it cannot live in the binary either.
#[derive(Clone, Debug, Serialize)]
#[serde(tag = "type", content = "spec")]
pub enum Notification {
    WorkflowStarted(Uuid, WorkflowHistory),
    WorkflowCompleted(Uuid, WorkflowHistoryMetadata),
    WorkflowResult(Uuid, WorkflowHistoryMetadata),
    WorkflowFailed(Uuid, WorkflowHistoryMetadata),
    ActivityRunStarted(Uuid, ActivityHistory),
    ActivityRunCompleted(Uuid, ActivityHistoryMetadata),
    ActivityRunFailed(Uuid, ActivityHistory),
    WorkerAdded(String),
    WorkerRemoved(Uuid),
}
