use crate::history::{
    activity_base_key, activity_input_key, activity_runs_list_key, get_blob_ref, run_base_key,
    run_output_blob_key, workflow_activities_list_key, workflow_meta_key, workflow_output_key,
    ActivityHistory, ActivityRun, Status, WorkflowHistory,
};

use crate::history::{refresh_ttl, workflow_args_key, BlobRef};
use crate::immortal_ttl;
use anyhow::Result;
use chrono::{DateTime, Duration, Utc};
use const_format::formatcp;
use redis::aio::MultiplexedConnection;
use redis::AsyncCommands;
use redis::Script;
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, str::FromStr};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "version", content = "spec")]
pub enum WorkflowHistoryMetadataVersion {
    V1(WorkflowHistoryMetadata),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkerOwner {
    pub worker_id: String,
    pub instance_id: Uuid,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkflowHistoryMetadata {
    pub workflow_id: String,
    pub epoch: u64,
    pub owner: Option<WorkerOwner>,
    // pub args_metadata: Vec<HashMap<String, Vec<u8>>>,
    pub args: Vec<BlobRef>,
    // pub output_metadata: Option<HashMap<String, Vec<u8>>>,
    pub output: Option<BlobRef>,
    pub workflow_type: String,
    pub status: Status,
    pub activities: Vec<ActivityHistoryMetadata>,
    pub start_time: DateTime<Utc>,
    pub end_time: Option<DateTime<Utc>>,
    pub task_queue: String,
    pub worker_id: Option<String>,
}

const BASE_REDIS_KEY: &str = "immortal:history";
const WORKFLOW_BASE_REDIS_KEY: &str = formatcp!("{}:workflow", BASE_REDIS_KEY);

/// Whether a workflow listing is unscoped, or restricted to a set of task queues.
///
/// This exists because `Option<Vec<String>>` cannot express it. `get_all_workflow_ids` does
/// `task_queues.unwrap_or_default()` and passes the length to Lua, which gates its filter on
/// `num_task_queues > 0` (`src/lua/get_all_workflows.lua`). So `None`, `Some(vec![])` and "no
/// filter" are a single wire value — meaning a permitted set that happens to be empty would
/// return *every* workflow in the instance rather than none. A scope restricted to nothing has
/// to be representable, and has to short-circuit before Redis.
///
/// It is also a separate argument from the caller's own `task_queues` filter: merging a trusted
/// value with an untrusted one in one parameter is the defect that made the blob routes
/// unauthorizable. See `docs/http-port-prerequisites.md` item 2.5.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Scope {
    /// Every task queue.
    All,
    /// Only these task queues. An empty vector permits nothing.
    Queues(Vec<String>),
}

/// The task-queue filter to apply after narrowing a caller's filter by a [`Scope`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EffectiveQueues {
    /// Apply no task-queue filter.
    Unfiltered,
    /// Apply this filter. Always non-empty.
    Queues(Vec<String>),
    /// Nothing can match. Do not query Redis.
    Empty,
}

impl Scope {
    /// Intersect this scope with a caller-supplied task-queue filter.
    ///
    /// A caller filter can only ever narrow: a queue outside the scope cannot be reached by
    /// asking for it.
    pub fn narrow(&self, filter: Option<Vec<String>>) -> EffectiveQueues {
        match self {
            Scope::All => match filter {
                None => EffectiveQueues::Unfiltered,
                Some(f) if f.is_empty() => EffectiveQueues::Unfiltered,
                Some(f) => EffectiveQueues::Queues(f),
            },
            Scope::Queues(permitted) if permitted.is_empty() => EffectiveQueues::Empty,
            Scope::Queues(permitted) => match filter {
                None => EffectiveQueues::Queues(permitted.clone()),
                Some(f) if f.is_empty() => EffectiveQueues::Queues(permitted.clone()),
                Some(f) => {
                    let both: Vec<String> =
                        f.into_iter().filter(|q| permitted.contains(q)).collect();
                    if both.is_empty() {
                        EffectiveQueues::Empty
                    } else {
                        EffectiveQueues::Queues(both)
                    }
                }
            },
        }
    }
}

impl WorkflowHistoryMetadata {
    pub async fn get_opt(
        con: &mut MultiplexedConnection,
        workflow_id: &str,
        full: bool,
    ) -> Result<Option<Self>> {
        let wf_meta = workflow_meta_key(workflow_id);
        let meta_val: redis::Value = redis::cmd("HGETALL")
            .arg(&wf_meta)
            .query_async(&mut *con)
            .await?;
        let meta: std::collections::HashMap<String, String> = redis::from_redis_value(&meta_val)?;

        let owner = meta.get("owner").map(|f| serde_json::from_str(f).unwrap());
        let workflow_type = meta.get("workflow_type").cloned().unwrap_or_default();
        let status = Status::from_str(
            &meta
                .get("status")
                .cloned()
                .unwrap_or_else(|| "Running".to_string()),
        )?;
        let start_time: DateTime<Utc> = meta
            .get("start_time")
            .and_then(|s| s.parse().ok())
            .unwrap_or_else(Utc::now);
        let epoch = meta.get("epoch").and_then(|f| f.parse().ok()).unwrap_or(0);
        let end_time: Option<DateTime<Utc>> =
            meta.get("end_time")
                .and_then(|s| if s.is_empty() { None } else { s.parse().ok() });
        let task_queue = meta
            .get("task_queue")
            .cloned()
            .unwrap_or("default".to_string());
        let worker_id = meta.get("worker_id").cloned();
        // let mut args_metadata = vec![];
        let mut args = vec![];

        if let Some(mut meta_args_metadata) = meta.get("args_metadata").cloned() {
            let args_metadata: Vec<HashMap<String, Vec<u8>>> =
                unsafe { simd_json::from_str(meta_args_metadata.as_mut_str())? };
            for (i, arg_metadata) in args_metadata.iter().enumerate() {
                args.push(
                    get_blob_ref(
                        con,
                        &workflow_args_key(workflow_id, i),
                        None,
                        Some(arg_metadata.clone()),
                    )
                    .await?,
                );
            }
        }

        let mut output = None;
        if let Some(mut meta_output_metadata) = meta.get("output_metadata").cloned() {
            let output_metadata =
                unsafe { simd_json::from_str(meta_output_metadata.as_mut_str())? };
            output = Some(
                get_blob_ref(
                    con,
                    &workflow_output_key(workflow_id),
                    None,
                    Some(output_metadata),
                )
                .await?,
            );
        }
        // activities
        let act_ids: Vec<String> = con
            .lrange(workflow_activities_list_key(workflow_id), 0, -1)
            .await?;
        let mut activities;
        if full {
            activities = Vec::with_capacity(act_ids.len());

            for (idx, act_id) in act_ids.into_iter().enumerate() {
                if let Some(mut act) =
                    ActivityHistoryMetadata::get_opt(con, workflow_id, &act_id).await?
                {
                    act.index = idx;
                    activities.push(act);
                }
            }
        } else {
            activities = vec![];
        }

        Ok(Some(Self {
            owner,
            args,
            output,
            epoch,
            workflow_id: workflow_id.to_string(),
            workflow_type,
            status,
            activities,
            start_time,
            // args_metadata,
            // output_metadata,
            end_time,
            task_queue,
            worker_id,
        }))
    }

    pub async fn store(&self, con: &mut MultiplexedConnection, store_children: bool) -> Result<()> {
        let wf_id = self.workflow_id.clone();
        let wf_meta = workflow_meta_key(&wf_id);
        //
        // if !con.exists(&wf_meta).await? {
        //     let _: () = con
        //         .lpush(format!("{WORKFLOW_BASE_REDIS_KEY}:workflow_index"), &wf_id)
        //         .await?;
        // }

        // Add to workflow index (for pagination)

        // Store workflow metadata hash (including status tag)
        // let args_metadata = self
        //     .args
        //     .iter()
        //     .map(|f| f.metadata.clone())
        //     .collect::<Vec<_>>();

        let mut query = bb8_redis::redis::pipe();
        query
            .cmd("HSET")
            .arg(&wf_meta)
            .arg("version")
            .arg("V1")
            .arg("workflow_type")
            .arg(&self.workflow_type)
            .arg("status")
            .arg(self.status.as_ref())
            .arg("start_time")
            .arg(self.start_time.to_rfc3339())
            .arg("end_time")
            .arg(
                self.end_time
                    .map(|t| t.to_rfc3339())
                    .unwrap_or_else(String::new),
            )
            .arg("task_queue")
            .arg(self.task_queue.clone())
            .arg("epoch")
            .arg(self.epoch)
            .arg("worker_id")
            .arg(self.worker_id.clone().unwrap_or_default())
            .arg("args_metadata")
            .arg(simd_json::to_string(
                &self
                    .args
                    .iter()
                    .map(|f| f.metadata.clone().unwrap())
                    .collect::<Vec<_>>(),
            )?);

        if let Some(output) = &self.output {
            query
                .arg("output_metadata")
                .arg(simd_json::to_string(&output.metadata)?);
        }
        if let Some(owner) = &self.owner {
            query
                .arg("worker_instance_id")
                .arg(owner.instance_id.to_string());
            query.arg("owner").arg(simd_json::to_string(&owner)?);
        }

        let _: () = query.ignore().query_async(&mut *con).await?;

        if store_children {
            // Store activities (IDs list + each activity)
            let act_list_key = workflow_activities_list_key(&wf_id);

            for activity in &self.activities {
                let act_id = &activity.activity_id;

                // Append activity_id to ordered list
                let _: () = con.rpush(&act_list_key, act_id).await?;

                // Store activity itself
                activity.store(con, &wf_id, store_children).await?;
            }
        }

        // Optional TTL on top-level workflow metadata key, plus the blobs it points at -- see
        // `refresh_ttl`. Args and output carry their own key in `BlobRef::path`.
        refresh_ttl(
            con,
            std::iter::once(wf_meta.clone())
                .chain(std::iter::once(workflow_activities_list_key(&wf_id)))
                .chain(self.args.iter().map(|a| a.path.clone()))
                .chain(self.output.iter().map(|o| o.path.clone())),
        )
        .await?;

        // println!("WRITING TO REDIS (store workflow metadata)");
        Ok(())
    }

    async fn get_all_workflow_ids(
        con: &mut redis::aio::MultiplexedConnection,
        limit: Option<usize>,
        offset: Option<usize>,
        task_queues: Option<Vec<String>>,
        worker_ids: Option<Vec<String>>,
        worker_instance_ids: Option<Vec<String>>,
        status: Option<Status>,
    ) -> redis::RedisResult<Vec<String>> {
        let limit = limit.unwrap_or(10) as isize;
        let offset = offset.unwrap_or(0) as isize;

        let index_key = format!("{WORKFLOW_BASE_REDIS_KEY}:workflow_index");
        let prefix = format!("{WORKFLOW_BASE_REDIS_KEY}:");

        let status_str = match status {
            Some(Status::Failed) => "Failed",
            Some(Status::Running) => "Running",
            Some(Status::Completed) => "Completed",
            Some(Status::Orphaned) => "Orphaned",
            Some(Status::Sleeping) => "Sleeping",
            None => "",
        };

        let task_queues = task_queues.unwrap_or_default();
        let worker_ids = worker_ids.unwrap_or_default();
        let worker_instance_ids = worker_instance_ids.unwrap_or_default();

        let lua = Script::new(include_str!("lua/get_all_workflows.lua"));
        let mut lua_key = lua.key(index_key);

        let mut script = lua_key
            .key(prefix)
            .arg(offset)
            .arg(limit)
            .arg(status_str)
            .arg(task_queues.len() as i64);

        for tq in &task_queues {
            script = script.arg(tq);
        }

        script = script.arg(worker_ids.len() as i64);
        for wid in &worker_ids {
            script = script.arg(wid);
        }

        script = script.arg(worker_instance_ids.len() as i64);
        for wid in &worker_instance_ids {
            script = script.arg(wid);
        }

        script.invoke_async(con).await
    }

    /// List workflows within `scope`, further narrowed by the caller's `task_queues` filter.
    ///
    /// `scope` is trusted and `task_queues` is not; see [`Scope`] for why they are separate
    /// arguments and why an empty scope must not reach Redis.
    pub async fn get_all(
        con: &mut MultiplexedConnection,
        limit: Option<usize>,
        offset: Option<usize>,
        scope: &Scope,
        task_queues: Option<Vec<String>>,
        worker_ids: Option<Vec<String>>,
        worker_instance_ids: Option<Vec<String>>,
        status: Option<Status>,
        full: bool,
    ) -> Result<Vec<Self>> {
        let queues = match scope.narrow(task_queues) {
            // Short-circuit: the Lua cannot express "filter to nothing", so this must not be
            // turned into a query.
            EffectiveQueues::Empty => return Ok(vec![]),
            EffectiveQueues::Unfiltered => None,
            EffectiveQueues::Queues(q) => Some(q),
        };
        let ids: Vec<String> = Self::get_all_workflow_ids(
            con,
            limit,
            offset,
            queues,
            worker_ids,
            worker_instance_ids,
            status,
        )
        .await?;
        //
        // ids.sort();
        // ids.dedup();

        if ids.is_empty() {
            return Ok(vec![]);
        }

        let mut workflows = vec![];
        for wf_id in ids {
            if let Some(wf) = Self::get_opt(con, &wf_id, full).await? {
                workflows.push(wf);
            }
        }

        Ok(workflows)
    }
}

impl From<&WorkflowHistory> for WorkflowHistoryMetadata {
    fn from(wf: &WorkflowHistory) -> Self {
        let mut args_metadata = vec![];
        let mut args = vec![];
        {
            let mut index = 0;
            for arg in &wf.args {
                args.push(BlobRef {
                    path: workflow_args_key(&wf.workflow_id, index),
                    size: arg.data.len(),
                    present: true,
                    loaded: false,
                    data: None,
                    metadata: Some(arg.metadata.clone()),
                });
                args_metadata.push(arg.metadata.clone());
                index += 1;
            }
        }
        let mut output = None;

        if let Some(wf_output) = &wf.output {
            output = Some(BlobRef {
                path: workflow_output_key(&wf.workflow_id),
                size: wf_output.data.len(),
                present: true,
                loaded: false,
                data: None,
                metadata: Some(wf_output.metadata.clone()),
            });
        }
        let owner = match &wf.worker_id {
            Some(worker_id) => match &wf.worker_instance_id {
                Some(instance_id) => Some(WorkerOwner {
                    worker_id: worker_id.clone(),
                    instance_id: instance_id.clone(),
                }),
                None => None,
            },
            None => None,
        };

        Self {
            args,
            output,
            epoch: wf.epoch,
            owner,
            worker_id: wf.worker_id.clone(),
            workflow_type: wf.workflow_type.clone(),
            // args_metadata,
            // output_metadata,
            status: wf.status.clone(),
            workflow_id: wf.workflow_id.clone(),
            start_time: wf.start_time,
            end_time: wf.end_time,
            task_queue: wf.task_queue.clone(),
            activities: wf.activities.iter().map(|f| f.into()).collect(),
        }
    }
}

impl Into<WorkflowHistoryMetadata> for WorkflowHistory {
    fn into(self) -> WorkflowHistoryMetadata {
        let mut args = vec![];
        {
            let mut index = 0;
            for arg in &self.args {
                args.push(BlobRef {
                    path: workflow_args_key(&self.workflow_id, index),
                    size: arg.data.len(),
                    present: false,
                    loaded: false,
                    data: None,
                    metadata: Some(arg.metadata.clone()),
                });
                index += 1;
            }
        }
        let mut output = None;
        let owner = match &self.worker_id {
            Some(worker_id) => match &self.worker_instance_id {
                Some(instance_id) => Some(WorkerOwner {
                    worker_id: worker_id.clone(),
                    instance_id: instance_id.clone(),
                }),
                None => None,
            },
            None => None,
        };
        if let Some(wf_output) = &self.output {
            output = Some(BlobRef {
                path: workflow_output_key(&self.workflow_id),
                size: wf_output.data.len(),
                present: true,
                loaded: false,
                data: None,
                metadata: Some(wf_output.metadata.clone()),
            });
        }
        WorkflowHistoryMetadata {
            args,
            owner,
            epoch: self.epoch,
            output,
            worker_id: self.worker_id,
            workflow_type: self.workflow_type,
            // args_metadata: self.args.into_iter().map(|f| f.metadata).collect(),
            // output_metadata: self.output.map(|f| f.metadata),
            status: self.status,
            workflow_id: self.workflow_id,
            start_time: self.start_time,
            end_time: self.end_time,
            task_queue: self.task_queue,
            activities: self.activities.into_iter().map(|f| f.into()).collect(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActivityHistoryMetadata {
    pub activity_id: String,
    pub activity_type: String,
    pub task_queue: Option<String>,
    pub input: Option<BlobRef>,
    pub runs: Vec<ActivityRunHistoryMetadata>,
    pub index: usize,
    pub hash: String,

    // NEED THIS FOR INTO
    pub workflow_id: String,
    pub start_time: DateTime<Utc>,
    pub schedule_to_start_timeout: Option<Duration>,
    pub start_to_close_timeout: Option<Duration>,
    pub schedule_to_close_timeout: Option<Duration>,
    pub heartbeat_timeout: Option<Duration>,
}

impl ActivityHistoryMetadata {
    pub async fn get_by_hash_opt(
        con: &mut MultiplexedConnection,
        workflow_id: &str,
        hash: &str,
    ) -> Result<Option<Self>> {
        let act_ids: Vec<String> = con
            .lrange(workflow_activities_list_key(workflow_id), 0, -1)
            .await?;

        for activity_id in &act_ids {
            if let Some(activity) = Self::get_opt(con, workflow_id, activity_id).await? {
                if activity.hash == hash {
                    return Ok(Some(activity));
                }
            }
        }

        Ok(None)
    }
    pub async fn get_opt(
        con: &mut MultiplexedConnection,
        workflow_id: &str,
        activity_id: &str,
    ) -> Result<Option<Self>> {
        let base = activity_base_key(workflow_id, activity_id);

        if !con.exists(&base).await? {
            return Ok(None);
        }

        let meta_val: redis::Value = redis::cmd("HGETALL").arg(&base).query_async(con).await?;
        let meta: std::collections::HashMap<String, String> = redis::from_redis_value(&meta_val)?;

        let activity_type = meta.get("activity_type").cloned().unwrap_or_default();
        let task_queue = meta.get("task_queue").cloned();
        let heartbeat_timeout = meta
            .get("heartbeat_timeout")
            .map(|f| serde_json::from_str(f).unwrap());
        let schedule_to_close_timeout = meta
            .get("schedule_to_close_timeout")
            .map(|f| serde_json::from_str(f).unwrap());
        let schedule_to_start_timeout = meta
            .get("schedule_to_start_timeout")
            .map(|f| serde_json::from_str(f).unwrap());
        let start_to_close_timeout = meta
            .get("start_to_close_timeout")
            .map(|f| serde_json::from_str(f).unwrap());
        let hash = meta.get("hash").cloned().unwrap_or_default();
        let start_time: DateTime<Utc> = meta
            .get("start_time")
            .and_then(|s| s.parse().ok())
            .unwrap_or_else(Utc::now);

        // load runs list
        let run_ids: Vec<String> = con
            .lrange(activity_runs_list_key(workflow_id, activity_id), 0, -1)
            .await?;
        let mut runs = Vec::with_capacity(run_ids.len());
        for run_id in run_ids {
            if let Some(run) =
                ActivityRunHistoryMetadata::get_opt(con, workflow_id, activity_id, &run_id).await?
            {
                runs.push(run);
            }
        }

        let mut input = None;
        if let Some(mut meta_output_metadata) = meta.get("input_metadata").cloned() {
            let input_metadata = unsafe { simd_json::from_str(meta_output_metadata.as_mut_str())? };
            input = Some(
                get_blob_ref(
                    con,
                    &activity_input_key(workflow_id, activity_id),
                    None,
                    Some(input_metadata),
                )
                .await?,
            );
        }

        Ok(Some(Self {
            workflow_id: workflow_id.to_string(),
            activity_id: activity_id.to_string(),
            activity_type,
            task_queue,
            hash,
            runs,
            start_time,
            schedule_to_start_timeout,
            schedule_to_close_timeout,
            start_to_close_timeout,
            heartbeat_timeout,
            input,
            index: 0, // caller fills actual index based on activities list
        }))
    }
    pub async fn store(
        &self,
        con: &mut MultiplexedConnection,
        workflow_id: &str,
        store_children: bool,
    ) -> Result<()> {
        let base = activity_base_key(workflow_id, &self.activity_id);

        let mut query = bb8_redis::redis::pipe();
        // activity metadata
        query
            .cmd("HSET")
            .arg(&base)
            .arg("activity_id")
            .arg(&self.activity_id)
            .arg("activity_type")
            .arg(&self.activity_type)
            .arg("hash")
            .arg(&self.hash)
            .arg("task_queue")
            .arg(self.task_queue.clone().unwrap_or_default())
            .arg("start_time")
            .arg(self.start_time.to_rfc3339());
        if let Some(input) = &self.input {
            query
                .arg("input_metadata")
                .arg(simd_json::to_string(&input.metadata)?);
        }

        if let Some(input) = &self.heartbeat_timeout {
            query
                .arg("heartbeat_timeout")
                .arg(serde_json::to_string(input)?);
        }

        if let Some(input) = &self.schedule_to_close_timeout {
            query
                .arg("schedule_to_close_timeout")
                .arg(serde_json::to_string(input)?);
        }

        if let Some(input) = &self.schedule_to_start_timeout {
            query
                .arg("schedule_to_start_timeout")
                .arg(serde_json::to_string(input)?);
        }

        if let Some(input) = &self.start_to_close_timeout {
            query
                .arg("start_to_close_timeout")
                .arg(serde_json::to_string(input)?);
        }
        let _: () = query.ignore().query_async(&mut *con).await?;

        if store_children {
            // runs: store list of run_ids + each run separately
            let runs_list_key = activity_runs_list_key(workflow_id, &self.activity_id);

            // overwrite runs list completely for simplicity: delete + rebuild
            let _: () = con.del(&runs_list_key).await?;

            for run in &self.runs {
                // append id to list
                let _: () = con.rpush(&runs_list_key, &run.run_id).await?;
                let _: () = con.expire(&runs_list_key, immortal_ttl()).await?;
                // store run separately
                run.store_run(con, workflow_id, &self.activity_id).await?;
            }
        }

        // The runs list is refreshed above only when children are stored, so refresh it here too:
        // an activity whose metadata outlives its runs list reads back with no runs at all, which
        // is what the re-attach path in `register_worker` indexes into.
        refresh_ttl(
            con,
            std::iter::once(base.clone())
                .chain(std::iter::once(activity_runs_list_key(
                    workflow_id,
                    &self.activity_id,
                )))
                .chain(self.input.iter().map(|i| i.path.clone())),
        )
        .await?;

        Ok(())
    }
}

impl Into<ActivityHistoryMetadata> for ActivityHistory {
    fn into(self) -> ActivityHistoryMetadata {
        ActivityHistoryMetadata {
            input: self.input.map(|f| BlobRef {
                path: activity_input_key(&self.workflow_id, &self.activity_id),
                size: f.data.len(),
                present: true,
                loaded: false,
                data: None,
                metadata: Some(f.metadata.clone()),
            }),
            start_time: self.start_time,
            activity_id: self.activity_id,
            workflow_id: self.workflow_id,
            hash: self.hash,
            activity_type: self.activity_type,
            task_queue: self.task_queue,
            index: self.index,
            runs: self.runs.into_iter().map(|f| f.into()).collect(),
            schedule_to_close_timeout: self.schedule_to_close_timeout,
            schedule_to_start_timeout: self.schedule_to_start_timeout,
            start_to_close_timeout: self.start_to_close_timeout,
            heartbeat_timeout: self.heartbeat_timeout,
        }
    }
}

impl From<&ActivityHistory> for ActivityHistoryMetadata {
    fn from(activity_history: &ActivityHistory) -> Self {
        let runs = activity_history.runs.iter().map(|f| f.into()).collect();

        let mut input = None;

        if let Some(f) = &activity_history.input {
            input = Some(BlobRef {
                path: activity_input_key(
                    &activity_history.workflow_id,
                    &activity_history.activity_id,
                ),
                size: f.data.len(),
                present: true,
                loaded: false,
                data: None,
                metadata: Some(f.metadata.clone()),
            })
        }

        Self {
            input,
            start_time: activity_history.start_time.clone(),
            hash: activity_history.hash.clone(),
            activity_type: activity_history.activity_type.clone(),
            activity_id: activity_history.activity_id.clone(),
            workflow_id: activity_history.workflow_id.clone(),
            task_queue: activity_history.task_queue.clone(),
            index: activity_history.index,
            schedule_to_start_timeout: activity_history.schedule_to_start_timeout,
            schedule_to_close_timeout: activity_history.schedule_to_close_timeout,
            start_to_close_timeout: activity_history.start_to_close_timeout,
            heartbeat_timeout: activity_history.heartbeat_timeout,
            runs,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActivityRunHistoryMetadata {
    pub run_id: String,
    pub status: Status,
    pub start_time: DateTime<Utc>,
    pub end_time: Option<DateTime<Utc>>,
    pub output: Option<BlobRef>,
    pub owner: Option<WorkerOwner>,
    pub workflow_epoch: u64,
}

impl ActivityRunHistoryMetadata {
    pub async fn get_opt(
        con: &mut MultiplexedConnection,
        workflow_id: &str,
        activity_id: &str,
        run_id: &str,
    ) -> Result<Option<Self>> {
        let base = run_base_key(workflow_id, activity_id, run_id);

        if !con.exists(&base).await? {
            return Ok(None);
        }

        let meta_val: redis::Value = redis::cmd("HGETALL").arg(&base).query_async(con).await?;
        let meta: std::collections::HashMap<String, String> = redis::from_redis_value(&meta_val)?;

        let owner = meta.get("owner").map(|f| serde_json::from_str(f).unwrap());
        let status = Status::from_str(
            &meta
                .get("status")
                .cloned()
                .unwrap_or_else(|| "Running".to_string()),
        )?;

        let start_time: DateTime<Utc> = meta
            .get("start_time")
            .and_then(|s| s.parse().ok())
            .unwrap_or_else(Utc::now);
        let workflow_epoch: u64 = meta
            .get("workflow_epoch")
            .and_then(|s| s.parse().ok())
            .unwrap_or(0);
        let end_time: Option<DateTime<Utc>> =
            meta.get("end_time")
                .and_then(|s| if s.is_empty() { None } else { s.parse().ok() });

        let mut output = None;
        if let Some(mut meta_output_metadata) = meta.get("output_metadata").cloned() {
            let output_metadata =
                unsafe { simd_json::from_str(meta_output_metadata.as_mut_str())? };
            output = Some(
                get_blob_ref(
                    con,
                    &run_output_blob_key(workflow_id, activity_id, run_id),
                    None,
                    Some(output_metadata),
                )
                .await?,
            );
        }
        Ok(Some(Self {
            run_id: run_id.to_string(),
            status,
            start_time,
            end_time,
            output,
            owner,
            workflow_epoch,
        }))
    }
    pub async fn store_run(
        &self,
        con: &mut MultiplexedConnection,
        workflow_id: &str,
        activity_id: &str,
    ) -> Result<()> {
        let base = run_base_key(workflow_id, activity_id, &self.run_id);

        let mut query = bb8_redis::redis::pipe();
        // activity metadata
        query
            .cmd("HSET")
            .arg(&base)
            .arg("run_id")
            .arg(&self.run_id)
            .arg("status")
            .arg(self.status.as_ref())
            .arg("start_time")
            .arg(self.start_time.to_rfc3339())
            .arg("end_time")
            .arg(
                self.end_time
                    .map(|t| t.to_rfc3339())
                    .unwrap_or_else(String::new),
            );
        if let Some(owner) = &self.owner {
            query.arg("owner").arg(simd_json::to_string(&owner)?);
        }
        if let Some(output) = &self.output {
            query
                .arg("output_metadata")
                .arg(simd_json::to_string(&output.metadata)?);
        }

        let _: () = query.ignore().query_async(&mut *con).await?;

        // A run's output blob is the cached activity result: if it expires first, the run still
        // reads back `Completed` and the workflow gets an empty payload for it.
        refresh_ttl(
            con,
            std::iter::once(base.clone()).chain(self.output.iter().map(|o| o.path.clone())),
        )
        .await?;
        Ok(())
    }
}

impl Into<ActivityRunHistoryMetadata> for ActivityRun {
    fn into(self) -> ActivityRunHistoryMetadata {
        let mut output = None;

        if let Some(wf_output) = &self.output {
            output = Some(BlobRef {
                path: run_output_blob_key(&self.workflow_id, &self.activity_id, &self.run_id),
                size: wf_output.data.len(),
                present: true,
                loaded: false,
                data: None,
                metadata: Some(wf_output.metadata.clone()),
            });
        }
        ActivityRunHistoryMetadata {
            run_id: self.run_id.clone(),
            status: self.status.clone(),
            start_time: self.start_time,
            end_time: self.end_time,
            output,
            owner: self.owner.clone(),
            workflow_epoch: self.workflow_epoch,
        }
    }
}

impl From<&ActivityRun> for ActivityRunHistoryMetadata {
    fn from(activity_run: &ActivityRun) -> Self {
        let mut output = None;

        if let Some(f) = &activity_run.output {
            output = Some(BlobRef {
                path: activity_input_key(&activity_run.workflow_id, &activity_run.activity_id),
                size: f.data.len(),
                present: true,
                loaded: false,
                data: None,
                metadata: Some(f.metadata.clone()),
            })
        }
        Self {
            run_id: activity_run.run_id.clone(),
            status: activity_run.status.clone(),
            start_time: activity_run.start_time,
            end_time: activity_run.end_time,
            owner: activity_run.owner.clone(),
            output,
            workflow_epoch: activity_run.workflow_epoch,
        }
    }
}

#[cfg(test)]
mod scope_tests {
    use super::{EffectiveQueues, Scope};

    fn v(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    /// The reason this type exists.
    ///
    /// A permitted set that is empty must deny everything. Passed through the old
    /// `Option<Vec<String>>` argument it became `num_task_queues == 0` in the Lua, which means
    /// "no filter" — so the single most security-relevant case returned every workflow in the
    /// instance.
    #[test]
    fn an_empty_scope_permits_nothing() {
        assert_eq!(Scope::Queues(vec![]).narrow(None), EffectiveQueues::Empty);
        assert_eq!(
            Scope::Queues(vec![]).narrow(Some(v(&["a"]))),
            EffectiveQueues::Empty,
            "a caller filter must not widen an empty scope"
        );
    }

    #[test]
    fn an_unscoped_listing_applies_only_the_callers_filter() {
        assert_eq!(Scope::All.narrow(None), EffectiveQueues::Unfiltered);
        assert_eq!(
            Scope::All.narrow(Some(v(&["a", "b"]))),
            EffectiveQueues::Queues(v(&["a", "b"]))
        );
    }

    #[test]
    fn a_scope_applies_when_the_caller_asks_for_nothing_specific() {
        assert_eq!(
            Scope::Queues(v(&["a"])).narrow(None),
            EffectiveQueues::Queues(v(&["a"]))
        );
    }

    /// A caller filter can only narrow. Asking for a queue outside the scope cannot reach it.
    #[test]
    fn a_caller_filter_intersects_rather_than_replacing_or_appending() {
        assert_eq!(
            Scope::Queues(v(&["a", "b"])).narrow(Some(v(&["b", "c"]))),
            EffectiveQueues::Queues(v(&["b"])),
            "union would hand the caller queue c, which is outside their scope"
        );
    }

    #[test]
    fn a_disjoint_caller_filter_yields_nothing_rather_than_everything() {
        assert_eq!(
            Scope::Queues(v(&["a"])).narrow(Some(v(&["z"]))),
            EffectiveQueues::Empty
        );
    }

    /// An empty filter is the caller declining to filter, not asking for nothing.
    #[test]
    fn an_empty_caller_filter_is_not_a_request_for_nothing() {
        assert_eq!(Scope::All.narrow(Some(vec![])), EffectiveQueues::Unfiltered);
        assert_eq!(
            Scope::Queues(v(&["a"])).narrow(Some(vec![])),
            EffectiveQueues::Queues(v(&["a"]))
        );
    }
}
