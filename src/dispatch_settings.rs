//! What an operator has set about dispatch: paused task queues, and per-worker pauses and limits.
//!
//! Kept in Redis so that neither a server restart nor a worker reconnect undoes it. A worker is
//! known by its task queue and `worker_id`, not its instance id, which is new on every start.
//! Workers that share both share their settings.

use std::collections::{HashMap, HashSet};

use redis::AsyncCommands;
use serde::{Deserialize, Deserializer, Serialize};
use tracing::error;

const PAUSED_QUEUES_KEY: &str = "immortal:dispatch:paused-queues";
const WORKERS_KEY: &str = "immortal:dispatch:workers";

/// Highest limit that can be set. Only there to catch a typo.
pub const MAX_CAPACITY: i32 = 1_000;

/// `(task_queue, worker_id)`
pub type WorkerKey = (String, String);

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkerSettings {
    /// Holds back new workflows and activities; running ones finish.
    #[serde(default)]
    pub paused: bool,
    /// `None` leaves the limit the worker registered with.
    #[serde(default)]
    pub max_workflow_capacity: Option<i32>,
    #[serde(default)]
    pub max_activity_capacity: Option<i32>,
}

/// A partial update. A field left out is unchanged; a `null` limit goes back to the worker's own.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkerSettingsChange {
    pub paused: Option<bool>,
    #[serde(default, deserialize_with = "present")]
    pub max_workflow_capacity: Option<Option<i32>>,
    #[serde(default, deserialize_with = "present")]
    pub max_activity_capacity: Option<Option<i32>>,
}

/// Tells `null` (`Some(None)`) from a field that is not there (`None`).
fn present<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<Option<i32>>, D::Error> {
    Option::deserialize(deserializer).map(Some)
}

impl WorkerSettings {
    pub fn with(&self, change: &WorkerSettingsChange) -> Result<Self, String> {
        for limit in [change.max_workflow_capacity, change.max_activity_capacity] {
            if let Some(Some(limit)) = limit {
                if !(0..=MAX_CAPACITY).contains(&limit) {
                    return Err(format!("a limit has to be from 0 to {MAX_CAPACITY}"));
                }
            }
        }
        Ok(Self {
            paused: change.paused.unwrap_or(self.paused),
            max_workflow_capacity: change
                .max_workflow_capacity
                .unwrap_or(self.max_workflow_capacity),
            max_activity_capacity: change
                .max_activity_capacity
                .unwrap_or(self.max_activity_capacity),
        })
    }
}

pub async fn load<C: AsyncCommands>(
    con: &mut C,
) -> anyhow::Result<(HashSet<String>, HashMap<WorkerKey, WorkerSettings>)> {
    let paused = con.smembers(PAUSED_QUEUES_KEY).await?;
    let stored: HashMap<String, String> = con.hgetall(WORKERS_KEY).await?;
    let mut workers = HashMap::new();
    for (key, settings) in stored {
        match (serde_json::from_str(&key), serde_json::from_str(&settings)) {
            (Ok(key), Ok(settings)) => {
                workers.insert(key, settings);
            }
            _ => error!("ignoring unreadable worker settings for {key}: {settings}"),
        }
    }
    Ok((paused, workers))
}

pub async fn save_queue_paused<C: AsyncCommands>(
    con: &mut C,
    task_queue: &str,
    paused: bool,
) -> anyhow::Result<()> {
    let _: () = if paused {
        con.sadd(PAUSED_QUEUES_KEY, task_queue).await?
    } else {
        con.srem(PAUSED_QUEUES_KEY, task_queue).await?
    };
    Ok(())
}

pub async fn save_worker<C: AsyncCommands>(
    con: &mut C,
    key: &WorkerKey,
    settings: &WorkerSettings,
) -> anyhow::Result<()> {
    let field = serde_json::to_string(key)?;
    let _: () = if *settings == WorkerSettings::default() {
        con.hdel(WORKERS_KEY, field).await?
    } else {
        con.hset(WORKERS_KEY, field, serde_json::to_string(settings)?)
            .await?
    };
    Ok(())
}
