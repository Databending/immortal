use anyhow::{anyhow, Error};
use async_stream::stream;
use prost::Message;
use schemars::schema_for;
use schemars::Schema;
use simd_json::{json, OwnedValue};
use std::collections::VecDeque;
use std::fmt::{Debug, Write};
use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc,
    },
    time::Duration,
};
use tokio::sync::Notify;
use tokio::sync::{
    broadcast,
    mpsc::{self, UnboundedReceiver, UnboundedSender},
    Mutex,
};
use tokio::sync::{watch, RwLock};
use tonic::transport::Channel;
use tracing::field::{Field, Visit};
use tracing::span::{Attributes, Id};
use tracing::{error, warn};
use tracing::{Event, Subscriber};
use tracing_subscriber::{layer::Context, layer::SubscriberExt, Layer};
use tracing_subscriber::{EnvFilter, Registry};
use uuid::Uuid;

use immortal_lib::common::{Payload, Payloads};
use immortal_lib::failure::failure::FailureInfo;
use immortal_lib::failure::Failure;
use immortal_lib::immortal::{
    self, call_result_version, workflow_result_v1, workflow_result_version, CallResultV1,
    CallResultVersion, Failure as ImmortalFailure, RegisteredActivity, RegisteredCall,
    RegisteredNotification, RegisteredWorkflow, RequestStartActivityOptionsV1,
    RequestStartActivityOptionsVersion, Success as ImmortalSuccess, WorkflowResultV1,
    WorkflowResultVersion,
};
use immortal_lib::immortal::{
    activity_result_v1, activity_result_version, immortal_client::ImmortalClient,
    immortal_server_action_v1, immortal_server_action_version, immortal_worker_action_v1::Action,
    immortal_worker_action_version, request_start_activity_options_version, ActivityHeartbeatV1,
    ActivityResultV1, ActivityResultVersion, ImmortalServerActionV1, ImmortalServerActionVersion,
    Log, RegisterImmortalWorkerV1, StartWorkflowOptionsV1,
};
use tokio::task::JoinHandle;

use crate::metrics::{sampler, Metrics};

use super::call::{CallError, CallExitValue, CallFunction, IntoCallFunc};
use super::notification::{IntoNotificationFunc, NotificationFunction};
use super::outbound::{
    outbound_channel, OutboundLimits, WorkerOutboundReceiver, WorkerOutboundSender,
};
// use super::serverless;
use super::{
    activity::{
        ActExitValue, ActivityError, ActivityFunction, ActivityHeartbeater, ActivityOptions,
        AppData, IntoActivityFunc,
    },
    workflow::{WfExitValue, WorkflowFunction},
};
use super::{ActivitySchema, CallSchema, NotificationSchema, WfSchema};

pub struct RunningWorkflow {
    pub workflow_id: String,
    pub epoch: u64,
    pub join_handle: JoinHandle<()>,
}

//
// pub struct PreviousWorkflow {
//     pub workflow_id: String,
//     pub run_id: String,
//     pub start: NaiveDateTime,
//     pub end: NaiveDateTime,
// }

pub struct RunningActivity {
    pub workflow_id: String,
    pub activity_id: String,
    pub run_id: String,
    pub join_handle: JoinHandle<()>,
    pub workflow_epoch: u64,
}

pub struct RunningCall {
    pub call_id: String,
    pub call_run_id: String,
    pub join_handle: JoinHandle<()>,
}

enum OutboxItem {
    Workflow(Arc<WorkflowResultV1>),
    Activity(Arc<ActivityResultV1>),
    Call(Arc<CallResultV1>),
}

impl OutboxItem {
    fn encoded_len(&self) -> usize {
        match self {
            Self::Workflow(value) => value.encoded_len(),
            Self::Activity(value) => value.encoded_len(),
            Self::Call(value) => value.encoded_len(),
        }
    }
}

#[derive(Default)]
struct CompletionOutbox {
    items: VecDeque<OutboxItem>,
    /// Capacity remains occupied while the head item is being sent. This prevents a failed RPC
    /// from requeueing on top of capacity that a producer claimed while the request was in flight.
    records: usize,
    bytes: usize,
}

async fn enqueue_completion(
    outbox: &Arc<Mutex<CompletionOutbox>>,
    item_notify: &Arc<Notify>,
    space_notify: &Arc<Notify>,
    item: OutboxItem,
    max_records: usize,
    max_bytes: usize,
) {
    let item_bytes = item.encoded_len();
    if item_bytes > max_bytes {
        error!(
            "dropping completion result of {item_bytes} bytes because it exceeds the configured \
             completion outbox byte limit of {max_bytes} bytes"
        );
        return;
    }
    let mut item = Some(item);
    loop {
        // Register before checking capacity so a pop between the check and await cannot strand us.
        let notified = space_notify.notified();
        {
            let mut queue = outbox.lock().await;
            if queue.has_capacity(item_bytes, max_records, max_bytes) {
                queue.push_back(item.take().expect("completion is enqueued once"));
                item_notify.notify_one();
                return;
            }
        }
        notified.await;
    }
}

impl CompletionOutbox {
    fn has_capacity(&self, item_bytes: usize, max_records: usize, max_bytes: usize) -> bool {
        self.records < max_records && self.bytes.saturating_add(item_bytes) <= max_bytes
    }

    fn push_back(&mut self, item: OutboxItem) {
        self.records = self.records.saturating_add(1);
        self.bytes = self.bytes.saturating_add(item.encoded_len());
        self.items.push_back(item);
    }

    /// Return a failed in-flight item without claiming its capacity a second time.
    fn requeue_front(&mut self, item: OutboxItem) {
        self.items.push_front(item);
    }

    /// Remove the next item for delivery while retaining its record and byte ownership.
    fn begin_send(&mut self) -> Option<OutboxItem> {
        self.items.pop_front()
    }

    /// Release capacity only after successful delivery or a terminal rejection.
    fn finish_send(&mut self, item_bytes: usize) {
        debug_assert!(self.records > 0, "finishing an unaccounted outbox item");
        debug_assert!(self.bytes >= item_bytes, "outbox byte accounting underflow");
        self.records = self.records.saturating_sub(1);
        self.bytes = self.bytes.saturating_sub(item_bytes);
    }
}

// #[derive(Debug)]
pub struct Worker {
    pub instance_id: Uuid,
    pub task_queue: String,
    pub client: ImmortalClient<Channel>,
    pub config: WorkerConfig,
    pub server_channel: WorkerOutboundSender,
    pub workflow_sender: UnboundedSender<(String, Result<WfExitValue<OwnedValue>, Error>, u64)>,
    pub activity_sender: UnboundedSender<(
        String,
        String,
        String,
        Result<ActExitValue<OwnedValue>, ActivityError>,
        u64,
    )>,

    outbox: Arc<Mutex<CompletionOutbox>>,
    outbox_notify: Arc<Notify>,
    outbox_space_notify: Arc<Notify>,
    connected_tx: tokio::sync::watch::Sender<bool>,
    connected_rx: tokio::sync::watch::Receiver<bool>,
    pub call_sender:
        UnboundedSender<(String, String, Result<CallExitValue<OwnedValue>, CallError>)>,
    // pub client: Arc<dyn WorkerClient>,
    pub workery_key: String,
    pub registered_workflows: Arc<Mutex<HashMap<String, (WorkflowFunction, WfSchema)>>>,
    pub running_workflows: Arc<Mutex<HashMap<String, RunningWorkflow>>>,
    pub running_activities: Arc<Mutex<HashMap<String, RunningActivity>>>,
    pub running_calls: Arc<Mutex<HashMap<String, RunningCall>>>,
    // active_workflows: WorkflowHalf,
    pub registered_activities: Arc<Mutex<HashMap<String, (ActivityFunction, ActivitySchema)>>>,
    pub registered_calls: Arc<Mutex<HashMap<String, (CallFunction, CallSchema)>>>,
    pub registered_notifications:
        Arc<Mutex<HashMap<String, (NotificationFunction, NotificationSchema)>>>,
    pub app_data: Arc<AppData>,
    pub workflow_capacity: i32,
    pub activity_capacity: i32,
}

struct ChannelLayer {
    sender: WorkerOutboundSender,
    worker_instance_id: Uuid,
    event_sequence: Arc<AtomicU64>,
}

// impl Into<immortal::Event> for Event<'_> {
//     fn into(self) -> immortal::Event {
//         let metadata = self.metadata().
//         immortal::Event {
//             metadata: Some(immortal::Metadata { name: self.metadata().name(), target: self.metadata().target(), level: self.metadata().level(), module_path: self.metadata().module_path(), location: self.metadata().line(), fields: self.metadata().fields(), callsite: self.metadata().callsite(), kind: self.metadata().  })
//             level: self.metadata.level.into(),
//             target: self.metadata.target.into(),
//             fields: self.fields.into_iter().map(|x| x.into()).collect(),
//         }
//     }
// }

// impl Into<prost_wkt_types::Duration> for Duration {
//     fn into(self) -> immortal::Duration {
//         immortal::Duration {
//             seconds: self.as_secs() as i64,
//             nanos: self.subsec_nanos() as i32,
//         }
//     }
// }
//
// impl From<immortal::Duration> for Duration {
//     fn from(d: immortal::Duration) -> Self {
//         Duration::new(d.seconds as u64, d.nanos as u32)
//     }
// }

#[derive(Debug)]
struct SpanData {
    workflow_id: String,
    activity_id: Option<String>,
    activity_run_id: Option<String>,
    // message: String,
}
#[derive(Default)]
struct StrVisitor {
    activity_id: Option<String>,
    activity_run_id: Option<String>,
    workflow_id: Option<String>,
    // message: Option<String>,
}

#[derive(Default, Debug)]
struct EventVisitor {
    message: Option<String>,
}

//struct MessageLog {}

impl Visit for StrVisitor {
    fn record_debug(&mut self, _field: &Field, _value: &dyn Debug) {}
    fn record_str(&mut self, field: &Field, value: &str) {
        if field.name() == "workflow_id" {
            self.workflow_id = Some(value.to_string());
        } else if field.name() == "activity_id" {
            self.activity_id = Some(value.to_string());
        } else if field.name() == "activity_run_id" {
            self.activity_run_id = Some(value.to_string());
        }
    }
}

impl Visit for EventVisitor {
    fn record_debug(&mut self, field: &Field, value: &dyn Debug) {
        if field.name() == "message" || field.name() == "summary" {
            self.message = Some(format!("{:?}", value));
        }
    }
    fn record_str(&mut self, field: &Field, value: &str) {
        if field.name() == "message" || field.name() == "summary" {
            self.message = Some(value.to_string());
        }
    }
}

impl<S> Layer<S> for ChannelLayer
where
    S: Subscriber + for<'a> tracing_subscriber::registry::LookupSpan<'a>,
{
    fn on_new_span(&self, attrs: &Attributes<'_>, id: &Id, ctx: Context<'_, S>) {
        let fields: Vec<_> = attrs.fields().iter().map(|f| f.name()).collect();
        if fields.contains(&"workflow_id") {
            let values = attrs.values();
            let mut visitor = StrVisitor::default();
            values.record(&mut visitor);
            ctx.span(id).unwrap().extensions_mut().insert(SpanData {
                workflow_id: visitor.workflow_id.unwrap(),
                activity_id: visitor.activity_id,
                activity_run_id: visitor.activity_run_id,
                // message: visitor.message.unwrap(),
            });
        }

        // match visitor.value {
        //     StrVisitorFound::Found(x) => {
        //         println!("Found: {:?}", x);
        //     }
        //     StrVisitorFound::NotFound => {
        //         println!("Not Found");
        //     }
        // }

        // let span = ctx.span(id).unwrap();
        // if value_in_valueset(attrs.values(), "myfield", "myvalue") {
        // ctx.span(id).unwrap().extensions_mut().insert(CustomLayerEnabled);
        // }
    }
    fn on_event(&self, event: &Event, ctx: Context<S>) {
        // event.
        // Format the event as a string
        let mut event_str = String::new();

        let _ = writeln!(&mut event_str, "{:?}", event);
        let mut visitor = EventVisitor::default();
        event.record(&mut visitor);
        if let Some(scope) = ctx.event_scope(&event) {
            for span in scope.from_root() {
                if let Some(data) = span.extensions().get::<SpanData>() {
                    let _ = self.sender.send(ImmortalServerActionV1 {
                        action: Some(immortal_server_action_v1::Action::LogEvent(Log {
                            event_id: Some(format!(
                                "{}:{}",
                                self.worker_instance_id,
                                self.event_sequence.fetch_add(1, Ordering::Relaxed),
                            )),
                            activity_run_id: data.activity_run_id.clone(),
                            message: visitor.message.unwrap_or("".to_string()),
                            metadata: Some(
                                simd_json::to_vec(&json!({
                                    "target": event.metadata().target().to_string(),
                                    "module_path": event.metadata().module_path().unwrap_or_default(),
                                    "line": event.metadata().line().unwrap_or_default(),
                                    "file": event.metadata().file().unwrap_or_default(),
                                })).unwrap_or_default(),
                            ),
                            level: match event.metadata().level() {
                                &tracing::Level::ERROR => immortal::Level::Error,
                                &tracing::Level::WARN => immortal::Level::Warn,
                                &tracing::Level::INFO => immortal::Level::Info,
                                &tracing::Level::DEBUG => immortal::Level::Debug,
                                &tracing::Level::TRACE => immortal::Level::Trace,
                            }.into(),
                            when: chrono::Utc::now().to_utc().timestamp(),
                            workflow_id: data.workflow_id.clone(),
                            activity_id: data.activity_id.clone(),
                        })),
                    });
                    return;
                }
            }
        }

        // Send the formatted event to the channel
    }
}

impl Worker {
    pub fn is_connected(&self) -> bool {
        *self.connected_rx.borrow()
    }

    pub async fn wait_until_connected(&mut self) {
        // Fast path
        if *self.connected_rx.borrow() {
            return;
        }

        // Wait for a change to true
        while self.connected_rx.changed().await.is_ok() {
            if *self.connected_rx.borrow() {
                return;
            }
        }
        // If sender is dropped, the worker is shutting down.
    }
    pub async fn new(config: WorkerConfig) -> anyhow::Result<(Self, WorkerOutboundReceiver)> {
        anyhow::ensure!(
            config.completion_outbox_max_records > 0,
            "worker completion outbox record limit must be greater than zero"
        );
        anyhow::ensure!(
            config.completion_outbox_max_bytes > 0,
            "worker completion outbox byte limit must be greater than zero"
        );
        let (tx, rx) = mpsc::unbounded_channel();
        let (atx, arx) = mpsc::unbounded_channel();
        let (ctx, crx) = mpsc::unbounded_channel();
        let (connected_tx, connected_rx) = tokio::sync::watch::channel(false);

        let lane_limits = OutboundLimits {
            log_records: config.log_queue_max_records,
            log_bytes: config.log_queue_max_bytes,
            max_record_bytes: config.log_max_record_bytes,
            activity_records: usize::try_from(config.activity_capacity.max(1)).unwrap_or(1),
            activity_fallback_bytes: config.activity_log_fallback_max_bytes,
            control_records: config.control_queue_max_records,
            log_batch_records: config.log_batch_max_records,
        }
        .validate()?;
        let (stx, srx) = outbound_channel(lane_limits);
        let instance_id = Uuid::new_v4();
        let stx2 = stx.clone();
        // let make_writer = move || ChannelWriter(stx2.clone())
        let channel_layer = ChannelLayer {
            sender: stx2.clone(),
            worker_instance_id: instance_id,
            event_sequence: Arc::new(AtomicU64::new(0)),
        };
        // The channel layer feeds the server's log stream and refreshes activity liveness, so it
        // gets its own filter rather than inheriting RUST_LOG: quieting console output should not
        // be able to silence what we ship to the server. IMMORTAL_LOG tunes it independently.
        //
        // Note this must stay at or below the level of the workflow/activity `info_span!`s, since
        // a span that never registers means events inside it carry no SpanData and are dropped.
        const DEFAULT_CHANNEL_FILTER: &str = "info";
        let channel_filter = match std::env::var("IMMORTAL_LOG") {
            Ok(directives) if !directives.trim().is_empty() => EnvFilter::new(directives),
            _ => EnvFilter::new(DEFAULT_CHANNEL_FILTER),
        };

        let subscriber = Registry::default()
            .with(channel_layer.with_filter(channel_filter))
            .with(
                tracing_subscriber::fmt::Layer::default()
                    .with_filter(EnvFilter::from_default_env()),
            )
            .with(
                sentry::integrations::tracing::layer().with_filter(EnvFilter::from_default_env()),
            );
        tracing::subscriber::set_global_default(subscriber)
            .expect("Failed to set global subscriber");
        // Keepalive matters more here than anywhere: this is one bidi stream held open for
        // days. Without it a half-open connection is indistinguishable from an idle one, so the
        // worker never learns the server is gone and never runs its reconnect loop.
        let mut endpoint = Channel::from_shared(config.url.clone())?
            .http2_keep_alive_interval(Duration::from_secs(20))
            .keep_alive_timeout(Duration::from_secs(10))
            .keep_alive_while_idle(true)
            .tcp_keepalive(Some(Duration::from_secs(20)));
        // mTLS, when configured, is attached to the endpoint rather than to the channel, so
        // the reconnect loop inherits it: tonic re-dials through this same endpoint, and a
        // reconnect that dropped the client certificate would be rejected by the server rather
        // than silently downgraded.
        crate::tls::check_url_scheme(&config.url)?;
        if let Some(tls) = crate::tls::client_tls_config()? {
            endpoint = endpoint.tls_config(tls)?;
        }
        let client = ImmortalClient::new(endpoint.connect().await?);
        let mut worker = Worker {
            outbox_notify: Arc::new(Notify::new()),
            outbox_space_notify: Arc::new(Notify::new()),
            outbox: Arc::new(Mutex::new(CompletionOutbox::default())),
            instance_id,
            server_channel: stx,
            client,
            config: config.clone(),
            connected_tx,
            connected_rx,
            workflow_sender: tx,
            activity_sender: atx,
            call_sender: ctx,
            task_queue: config.task_queue.clone(),
            workery_key: config.worker_build_id.clone(),
            running_workflows: Arc::new(Mutex::new(HashMap::new())),
            running_activities: Arc::new(Mutex::new(HashMap::new())),
            running_calls: Arc::new(Mutex::new(HashMap::new())),
            registered_workflows: Arc::new(Mutex::new(HashMap::new())),
            registered_activities: Arc::new(Mutex::new(HashMap::new())),
            registered_calls: Arc::new(Mutex::new(HashMap::new())),
            registered_notifications: Arc::new(Mutex::new(HashMap::new())),
            workflow_capacity: config.workflow_capacity,
            activity_capacity: config.activity_capacity,
            // previous_workflows: Arc::new(Mutex::new(HashMap::new())),
            app_data: Arc::new(AppData::default()),
        };
        worker.workflow_thread(rx);
        worker.activity_thread(arx);
        worker.outbox_thread();
        worker.call_thread(crx);
        Ok((worker, srx))
    }

    pub async fn register_wf(
        &mut self,
        workflow_type: impl Into<String>,
        wf_function: impl Into<WorkflowFunction>,
        schema: (Vec<Schema>, Schema),
    ) {
        let mut registered_workflows = self.registered_workflows.lock().await;
        registered_workflows.insert(
            workflow_type.into(),
            (
                wf_function.into(),
                WfSchema {
                    args: schema.0,
                    output: schema.1,
                },
            ),
        );
        // .workflow_fns
        // .get_mut()
        // .insert(workflow_type.into(), wf_function.into());
    }

    // pub async fn register_wf(
    //     &mut self,
    //     workflow_type: impl Into<String>,
    //     wf_function: impl Into<WorkflowFunction>,
    // ) {
    //     let mut registered_workflows = self.registered_workflows.lock().await;
    //     registered_workflows.insert(workflow_type.into(), wf_function.into());
    // .workflow_fns
    // .get_mut()
    // .insert(workflow_type.into(), wf_function.into());
    // }
    pub async fn register_activity<A: schemars::JsonSchema, R, O: schemars::JsonSchema>(
        &mut self,
        activity_type: impl Into<String>,
        act_function: impl IntoActivityFunc<A, R, O>,
    ) {
        let arg_schema = schema_for!(A);
        let out_schema = schema_for!(O);
        let mut registered_activities = self.registered_activities.lock().await;
        registered_activities.insert(
            activity_type.into(),
            (
                ActivityFunction {
                    act_func: act_function.into_activity_fn(),
                },
                ActivitySchema {
                    args: arg_schema,
                    output: out_schema,
                },
            ),
        );
    }

    pub async fn register_call<A: schemars::JsonSchema, R, O: schemars::JsonSchema>(
        &mut self,
        call_type: impl Into<String>,
        call_function: impl IntoCallFunc<A, R, O>,
    ) {
        let arg_schema = schema_for!(A);
        let out_schema = schema_for!(O);
        let mut registered_calls = self.registered_calls.lock().await;
        registered_calls.insert(
            call_type.into(),
            (
                CallFunction {
                    call_func: call_function.into_call_fn(),
                },
                CallSchema {
                    args: arg_schema,
                    output: out_schema,
                },
            ),
        );
    }

    pub async fn register_notification<A: schemars::JsonSchema, R>(
        &mut self,
        notification_type: impl Into<String>,
        notification_function: impl IntoNotificationFunc<A, R>,
    ) {
        let arg_schema = schema_for!(A);
        let mut registered_notifications = self.registered_notifications.lock().await;
        registered_notifications.insert(
            notification_type.into(),
            (
                NotificationFunction {
                    notification_func: notification_function.into_notification_fn(),
                },
                NotificationSchema { args: arg_schema },
            ),
        );
    }

    /// Insert Custom App Context for Workflows and Activities
    pub fn insert_app_data<T: Send + Sync + 'static>(&mut self, data: T) {
        if let Some(app_data) = Arc::get_mut(&mut self.app_data) {
            app_data.insert(data);
        } else {
            // If you *do* want to allow inserts after clones exist,
            // switch AppData to interior mutability (see note below).
            tracing::warn!("insert_app_data called after worker started; ignoring");
        }
    }

    async fn main_thread2(
        &mut self,
        rx: WorkerOutboundReceiver,
        register_immortal_worker: RegisterImmortalWorkerV1,
        safe_app_data: &Arc<AppData>,
    ) -> anyhow::Result<()> {
        let mut stream = self
            .client
            .register_worker(stream! {
                yield ImmortalServerActionVersion {
                    version: Some(immortal_server_action_version::Version::V1(ImmortalServerActionV1 {
                        action: Some(immortal_server_action_v1::Action::RegisterWorker(register_immortal_worker.clone()))
                    }
                    ))
                };
                loop {
                    let y = rx.recv().await;
                    yield ImmortalServerActionVersion {
                        version: Some(immortal_server_action_version::Version::V1(y))
                    }
                }
            })
            .await?
            .into_inner();

        println!("WORKER REGISTERED");
        let _ = self.connected_tx.send(true);
        self.outbox_notify.notify_one();
        // info!("Worker registered");
        // on failure this needs to reconnect
        while let Some(feature) = stream.message().await? {
            // println!("NOTE = {:?}", feature);
            match feature.version {
                Some(immortal_worker_action_version::Version::V1(x)) => match x.action {
                    Some(Action::KillWorkflow(workflow_id)) => {
                        println!("received kill workflow");
                        self.kill_workflow(&workflow_id).await;
                    }
                    Some(Action::KillActivity(activity_id)) => {
                        println!("received kill activity");
                        self.kill_activity(&activity_id, false).await;
                    }
                    Some(Action::TimeoutActivity(activity_id)) => {
                        println!("received timeout activity");
                        self.kill_activity(&activity_id, true).await;
                    }
                    Some(Action::KillCall(call_id)) => {
                        self.kill_call(&call_id).await;
                    }
                    Some(Action::StartWorkflow(workflow)) => {
                        self.start_workflow_v1(&workflow).await;
                    }
                    Some(Action::StartActivity(activity)) => {
                        println!(
                            "received start acitivity: run_id: {}",
                            activity.activity_run_id
                        );
                        self.start_activity(
                            &activity.workflow_id,
                            &activity.activity_type,
                            &activity.activity_id,
                            &activity.activity_run_id,
                            activity
                                .activity_input
                                .unwrap_or(Payload::new(&None::<String>)),
                            safe_app_data,
                            activity.workflow_epoch,
                            activity
                                .heartbeat_timeout
                                .and_then(|d| Duration::try_from(d).ok()),
                        )
                        .await;
                    }
                    Some(Action::SetActivityCapacity(capacity)) => {
                        self.server_channel.set_activity_capacity(capacity);
                    }
                    Some(Action::StartCall(call)) => {
                        self.start_call(
                            &call.call_type,
                            &call.call_id,
                            &call.call_run_id,
                            call.call_input.unwrap_or(Payload::new(&None::<String>)),
                            safe_app_data,
                        )
                        .await;
                    }
                    Some(Action::Notify(notification)) => {
                        self.start_notification(
                            &notification.notification_id,
                            &notification.notification_type,
                            notification
                                .notification_input
                                .unwrap_or(Payload::new(&None::<String>)),
                            safe_app_data,
                        )
                        .await;
                    }
                    _ => {}
                },
                _ => {}
            }
        }

        Ok(())
    }

    async fn main_thread3(
        &mut self,
        rx: &WorkerOutboundReceiver,
        stream_tx: &broadcast::Sender<Metrics>,
    ) -> anyhow::Result<()> {
        let mut sub = stream_tx.subscribe();
        let rx = rx.clone();

        let running_workflows = {
            let guard = self.running_workflows.lock().await;
            guard
                .iter()
                .map(|(id, properties)| immortal_lib::immortal::RunningWorkflow {
                    workflow_id: id.clone(),
                    epoch: properties.epoch,
                })
                .collect()
        };
        let running_activities = {
            let guard = self.running_activities.lock().await;
            guard
                .iter()
                .map(|(id, properties)| immortal_lib::immortal::RunningActivity {
                    activity_id: id.clone(),
                    workflow_id: properties.workflow_id.clone(),
                    activity_run_id: properties.run_id.clone(),
                })
                .collect()
        };
        let register_immortal_worker = RegisterImmortalWorkerV1 {
            instance_id: self.instance_id.to_string(),
            workflow_capacity: self.workflow_capacity,
            activity_capacity: self.activity_capacity,
            accepts_activity_capacity: true,
            task_queue: self.task_queue.clone(),
            worker_id: self.workery_key.clone(),
            worker_type: self.task_queue.clone(),
            running_workflows,
            running_activities,
            registered_notifications: self
                .registered_notifications
                .lock()
                .await
                .iter()
                .map(|x| RegisteredNotification {
                    notification_type: x.0.clone(),
                    args: simd_json::to_vec(&x.1 .1.args.clone()).unwrap(),
                })
                .collect(),
            registered_calls: self
                .registered_calls
                .lock()
                .await
                .iter()
                .map(|x| RegisteredCall {
                    call_type: x.0.clone(),
                    args: simd_json::to_vec(&x.1 .1.args.clone()).unwrap(),
                    output: simd_json::to_vec(&x.1 .1.output.clone()).unwrap(),
                })
                .collect(),
            registered_activities: self
                .registered_activities
                .lock()
                .await
                .iter()
                .map(|x| RegisteredActivity {
                    activity_type: x.0.clone(),
                    args: simd_json::to_vec(&x.1 .1.args.clone()).unwrap(),
                    output: simd_json::to_vec(&x.1 .1.output.clone()).unwrap(),
                })
                .collect(),
            registered_workflows: self
                .registered_workflows
                .lock()
                .await
                .iter()
                .map(|x| RegisteredWorkflow {
                    workflow_type: x.0.clone(),
                    args: simd_json::to_vec(&x.1 .1.args.clone()).unwrap(),
                    output: simd_json::to_vec(&x.1 .1.output.clone()).unwrap(),
                })
                .collect(),
        };

        let safe_app_data = Arc::clone(&self.app_data);

        let server_sender = self.server_channel.clone();
        let handle = tokio::spawn(async move {
            while let Ok(x) = sub.recv().await {
                if let Err(e) = server_sender.send(ImmortalServerActionV1 {
                    action: Some(
                        immortal_lib::immortal::immortal_server_action_v1::Action::Metrics(
                            immortal::Metrics {
                                cput_pct: x.cpu_pct,
                                mem_used: x.mem_used,
                                mem_total: x.mem_total,
                            },
                        ),
                    ),
                }) {
                    println!("ERROR: {}", e);
                    break;
                }
            }
        });

        match self
            .main_thread2(rx, register_immortal_worker, &safe_app_data)
            .await
        {
            Ok(_) => {
                // println!("1");
            }
            // This is the only place the registration/stream error surfaces. Swallowing it is
            // what makes a worker that can never re-register look like a silent worker.
            Err(e) => {
                error!("worker stream ended: {e:#}");
            }
        }
        // we can probably just move this up a level instead of spawning and canceling
        handle.abort();
        // let temp_stream = BroadcastStream::new(rx)
        //     .filter_map(|item| async move {
        //         // ignore receive errors
        //         item.ok()
        //     })
        //     .map(Ok);

        // self.app_data = Some(
        //     Arc::try_unwrap(safe_app_data)
        //         .map_err(|_| anyhow!("some references of AppData exist on worker shutdown"))?,
        // );
        Ok(())
    }

    pub async fn main_thread(mut self, rx: WorkerOutboundReceiver) -> anyhow::Result<()> {
        let serverless_mode = std::env::var("SERVERLESS_MODE").unwrap_or_default();
        if serverless_mode == "true" {
            println!("Starting serverless mode");
            // let _safe_app_data = Arc::new(
            //     self.app_data
            //         .take()
            //         .ok_or_else(|| anyhow!("app_data should exist on run"))
            //         .unwrap(),
            // );
            // let _ = serverless::main(self, safe_app_data).await;
        } else {
            let outbound = self.server_channel.clone();
            tokio::spawn(async move {
                let mut previous = outbound.stats();
                let mut interval = tokio::time::interval(Duration::from_secs(30));
                interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
                loop {
                    interval.tick().await;
                    let current = outbound.stats();
                    if current != previous {
                        warn!(?current, "worker outbound lane statistics changed");
                        previous = current;
                    }
                }
            });
            let (latest_tx, _latest_rx) = watch::channel(Metrics {
                // ts_ms: 0,
                cpu_pct: 0.0,
                mem_used: 0,
                mem_total: 0,
            });
            let (stream_tx, _) = broadcast::channel::<Metrics>(1024);

            // optional history buffer (e.g., last 120 samples)
            let history = Arc::new(RwLock::new(VecDeque::with_capacity(120)));

            tokio::spawn(sampler(latest_tx, stream_tx.clone(), history.clone()));

            loop {
                let _ = self.connected_tx.send(false);
                let _ = self.main_thread3(&rx, &stream_tx).await;
                tokio::time::sleep(Duration::from_secs(1)).await;
                println!("Main thread loop. Reconnecting...");
            }
        }

        Ok(())
    }

    pub async fn start_workflow_v1(&mut self, workflow_options: &StartWorkflowOptionsV1) {
        let registered_workflows = Arc::clone(&self.registered_workflows);
        let workflow_type = workflow_options.workflow_type.to_string();
        let sender = self.workflow_sender.clone();
        let client = self.client.clone();
        // let args = serde_json::from_slice(&workflow_options.input).unwrap();
        let workflow_id = workflow_options.workflow_id.clone();
        let wf_handle;
        {
            let mut wf2 = registered_workflows.lock().await;
            if let Some(wf) = wf2.get_mut(&workflow_type) {
                let connected_rx = self.connected_rx.clone();
                wf_handle = wf.0.start_workflow(
                    client,
                    workflow_options
                        .input
                        .clone()
                        .unwrap_or(Payloads::default()),
                    workflow_type.clone(),
                    workflow_id.clone(),
                    self.config.namespace.clone(),
                    self.config.task_queue.clone(),
                    connected_rx,
                    workflow_options.epoch,
                );
            } else {
                if let Err(e) = sender.send((
                    workflow_id.to_string(),
                    Err(anyhow!("Workflow doesn't exist")),
                    workflow_options.epoch,
                )) {
                    eprintln!("Error sending to sender: {}", e.to_string())
                }

                return;
            }
        }
        let handle;
        {
            let workflow_id = workflow_id.clone();
            let epoch = workflow_options.epoch;
            handle = tokio::spawn(async move {
                let res = wf_handle.await;

                if let Err(e) = sender.send((workflow_id.clone(), res, epoch)) {
                    eprintln!("Error sending to sender: {}", e.to_string());
                }
                // let res = tokio::spawn(wf_handle);
                // match res.await {
                //     Ok(res) => {
                //         if let Err(e) = sender.send((workflow_id.to_string(), res)) {
                //             eprintln!("Error sending to sender: {}", e.to_string())
                //         }
                //     }
                //     Err(e) => {
                //         if let Err(e) = sender.send((workflow_id.to_string(), Err(e.into()))) {
                //             eprintln!("Error sending to sender: {}", e.to_string())
                //         }
                //     }
                // }
            });
            //handle = tokio::spawn(async move {
            //    let res = wf_handle.await;
            //    match sender.send((workflow_id.clone(), res)) {
            //        Ok(_) => {}
            //        Err(e) => println!("ERROR: {:?}", e),
            //    }
            //});
        }

        let running_workflow = RunningWorkflow {
            workflow_id: workflow_id.clone(),
            epoch: workflow_options.epoch.clone(),
            join_handle: handle,
        };
        self.running_workflows
            .lock()
            .await
            .insert(workflow_id.to_string(), running_workflow);
    }

    pub fn workflow_thread(
        &mut self,
        mut rx: UnboundedReceiver<(String, Result<WfExitValue<OwnedValue>, Error>, u64)>,
    ) {
        // new problem, what if a workflow get's rescheduled but just a different epoch???
        let running_workflows_arc = Arc::clone(&self.running_workflows);
        let outbox = self.outbox.clone();
        let instance_id = self.instance_id.clone();
        let worker_key = self.workery_key.clone();
        let outbox_notify = self.outbox_notify.clone();
        let outbox_space_notify = self.outbox_space_notify.clone();
        let max_records = self.config.completion_outbox_max_records;
        let max_bytes = self.config.completion_outbox_max_bytes;
        tokio::spawn(async move {
            while let Some(result) = rx.recv().await {
                // NEW BUG. THIS UNWRAPS WHEN RUNNING WORKFLOW IS NO LONGER IN RUNNING
                // THIS COULD BE BECAUSE OUTBOX NEVER SENDS THEN A KILL COMMAND IS SENT OUT
                // I GUESS WE COULD GO AHEAD AND MOVE EPOCH TO RESULT
                // let epoch = {
                //     let running_workflows = running_workflows_arc.lock().await;
                //     running_workflows.get(&result.0).unwrap().epoch
                // };
                let epoch = result.2;
                let res = match result.1 {
                    Ok(res) => WorkflowResultV1 {
                        epoch,
                        worker_instance_id: instance_id.to_string(),
                        worker_id: worker_key.clone(),
                        workflow_id: result.0.clone(),
                        status: Some(workflow_result_v1::Status::Completed(ImmortalSuccess {
                            result: Some(Payload::new(&res)),
                        })),
                    },
                    Err(e) => WorkflowResultV1 {
                        worker_id: worker_key.clone(),
                        epoch,
                        worker_instance_id: instance_id.to_string(),
                        workflow_id: result.0.clone(),
                        status: Some(workflow_result_v1::Status::Failed(ImmortalFailure {
                            failure: Some(Failure {
                                message: e.to_string(),
                                source: "worker".to_string(),
                                stack_trace: e.backtrace().to_string(),
                                encoded_attributes: None,
                                cause: None,
                                failure_info: None,
                            }),
                        })),
                    },
                };
                enqueue_completion(
                    &outbox,
                    &outbox_notify,
                    &outbox_space_notify,
                    OutboxItem::Workflow(Arc::new(res)),
                    max_records,
                    max_bytes,
                )
                .await;

                let mut running_workflows = running_workflows_arc.lock().await;
                // let running_workflow = running_workflows.get("test").unwrap();
                // running_workflow.join_handle.abort();
                running_workflows.remove(&result.0);
            }
        });
    }

    pub fn activity_thread(
        &mut self,
        mut rx: UnboundedReceiver<(
            String,
            String,
            String,
            Result<ActExitValue<OwnedValue>, ActivityError>,
            u64,
        )>,
    ) {
        let running_activities_arc = Arc::clone(&self.running_activities);
        let server_channel = self.server_channel.clone();

        let outbox_notify = self.outbox_notify.clone();
        let outbox_space_notify = self.outbox_space_notify.clone();
        let max_records = self.config.completion_outbox_max_records;
        let max_bytes = self.config.completion_outbox_max_bytes;
        let outbox = self.outbox.clone();
        tokio::spawn(async move {
            while let Some(result) = rx.recv().await {
                let res = match result.3 {
                    Ok(ActExitValue::Normal(p)) => ActivityResultV1::ok(
                        result.0.clone(),
                        result.1.clone(),
                        result.2.clone(),
                        Some(Payload::new(&p)),
                        result.4,
                    ),

                    Err(err) => match err {
                        ActivityError::Retryable {
                            source,
                            explicit_delay,
                        } => ActivityResultV1::fail(
                            result.0.clone(),
                            result.1.clone(),
                            result.2.clone(),
                            {
                                let mut f = Failure::application_failure_from_error(source, false);
                                if let Some(d) = explicit_delay {
                                    if let Some(FailureInfo::ApplicationFailureInfo(fi)) =
                                        f.failure_info.as_mut()
                                    {
                                        fi.next_retry_delay = d.try_into().ok();
                                    }
                                }
                                f
                            },
                            result.4,
                        ),
                        ActivityError::Cancelled { details } => {
                            ActivityResultV1::cancel_from_details(
                                result.0.clone(),
                                result.1.clone(),
                                result.2.clone(),
                                match details {
                                    Some(d) => {
                                        if let Ok(x) = simd_json::to_vec(&d) {
                                            Some(vec![x])
                                        } else {
                                            None
                                        }
                                    }
                                    None => None,
                                },
                                result.4,
                            )
                        }
                        ActivityError::NonRetryable(nre) => ActivityResultV1::fail(
                            result.0.clone(),
                            result.1.clone(),
                            result.2.clone(),
                            Failure::application_failure_from_error(nre, true),
                            result.4,
                        ),
                    },
                };
                // Deactivate liveness identity as soon as execution settles. Completion delivery
                // may backpressure during a long disconnect, but detached tasks must not keep a
                // finished activity alive by logging while the result waits for queue capacity.
                server_channel.finish_activity(&result.1, &result.2);
                running_activities_arc.lock().await.remove(&result.1);

                enqueue_completion(
                    &outbox,
                    &outbox_notify,
                    &outbox_space_notify,
                    OutboxItem::Activity(Arc::new(res)),
                    max_records,
                    max_bytes,
                )
                .await;
            }
        });
    }

    pub fn call_thread(
        &mut self,
        mut rx: UnboundedReceiver<(String, String, Result<CallExitValue<OwnedValue>, CallError>)>,
    ) {
        let running_calls_arc = Arc::clone(&self.running_calls);

        let outbox_notify = self.outbox_notify.clone();
        let outbox_space_notify = self.outbox_space_notify.clone();
        let max_records = self.config.completion_outbox_max_records;
        let max_bytes = self.config.completion_outbox_max_bytes;
        let outbox = self.outbox.clone();
        tokio::spawn(async move {
            while let Some(result) = rx.recv().await {
                let res = match result.2 {
                    Ok(CallExitValue::Normal(p)) => {
                        CallResultV1::ok(result.0.clone(), result.1.clone(), Some(Payload::new(&p)))
                    }

                    Err(err) => match err {
                        CallError::Retryable {
                            source,
                            explicit_delay,
                        } => CallResultV1::fail(result.0.clone(), result.1.clone(), {
                            let mut f = Failure::application_failure_from_error(source, false);
                            if let Some(d) = explicit_delay {
                                if let Some(FailureInfo::ApplicationFailureInfo(fi)) =
                                    f.failure_info.as_mut()
                                {
                                    fi.next_retry_delay = d.try_into().ok();
                                }
                            }
                            f
                        }),
                        CallError::Cancelled { details } => CallResultV1::cancel_from_details(
                            result.0.clone(),
                            result.1.clone(),
                            match details {
                                Some(d) => {
                                    if let Ok(x) = simd_json::to_vec(&d) {
                                        Some(vec![x])
                                    } else {
                                        None
                                    }
                                }
                                None => None,
                            },
                        ),
                        CallError::NonRetryable(nre) => CallResultV1::fail(
                            result.0.clone(),
                            result.1.clone(),
                            Failure::application_failure_from_error(nre, true),
                        ),
                    },
                };
                enqueue_completion(
                    &outbox,
                    &outbox_notify,
                    &outbox_space_notify,
                    OutboxItem::Call(Arc::new(res)),
                    max_records,
                    max_bytes,
                )
                .await;

                let mut running_calls = running_calls_arc.lock().await;
                // let running_activity = running_activities.get("test").unwrap();
                // running_activity.join_handle.abort();
                running_calls.remove(&result.0);
            }
        });
    }

    // this is chatgpt'd and I am not sure if this is the best approach, seems a little
    // dangerous...
    fn unwrap_or_clone<T: Clone>(v: Arc<T>) -> T {
        match Arc::try_unwrap(v) {
            Ok(inner) => inner,
            Err(shared) => (*shared).clone(),
        }
    }
    pub fn outbox_thread(&mut self) {
        let outbox = self.outbox.clone();
        let notify = self.outbox_notify.clone();
        let space_notify = self.outbox_space_notify.clone();
        let mut client = self.client.clone();

        let connected_rx = self.connected_rx.clone();
        tokio::spawn(async move {
            let mut interval = tokio::time::interval(Duration::from_millis(500));
            interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);

            // Retrying the head forever is what makes a single unacceptable result block every
            // completion behind it, so give up eventually. Only the head is ever retried, so one
            // counter tracks it: any success resets it, and a failure puts that same item back at
            // the front. Attempts are consumed only while connected, since the drain is skipped
            // entirely otherwise -- a server restart costs nothing here.
            const MAX_ATTEMPTS: u32 = 12;
            const BASE_BACKOFF: Duration = Duration::from_millis(500);
            const MAX_BACKOFF: Duration = Duration::from_secs(30);
            let mut head_attempts: u32 = 0;

            loop {
                tokio::select! {
                    _ = notify.notified() => {}
                    _ = interval.tick() => {}
                }

                let is_connected = *connected_rx.borrow();
                if !is_connected {
                    // Attempts only mean anything while there is a server there to reject us.
                    // A reconnect gap must not count toward giving up on a valid result.
                    head_attempts = 0;
                    continue;
                }

                loop {
                    let item = {
                        let mut q = outbox.lock().await;
                        q.begin_send()
                    };

                    let Some(item) = item else { break };
                    let item_bytes = item.encoded_len();

                    let send_res = match &item {
                        OutboxItem::Call(res) => {
                            let owned = Self::unwrap_or_clone(Arc::clone(res));
                            client
                                .completed_call(CallResultVersion {
                                    version: Some(call_result_version::Version::V1(owned)),
                                })
                                .await
                        }
                        OutboxItem::Activity(res) => {
                            let owned = Self::unwrap_or_clone(Arc::clone(res));
                            client
                                .completed_activity(ActivityResultVersion {
                                    version: Some(activity_result_version::Version::V1(owned)),
                                })
                                .await
                        }
                        OutboxItem::Workflow(res) => {
                            let owned = Self::unwrap_or_clone(Arc::clone(res));
                            client
                                .completed_workflow(WorkflowResultVersion {
                                    version: Some(workflow_result_version::Version::V1(owned)),
                                })
                                .await
                        }
                    };

                    if let Err(e) = send_res {
                        head_attempts += 1;

                        if Self::is_terminal_outbox_error(&e) || head_attempts >= MAX_ATTEMPTS {
                            // Dropping a result is not free -- the workflow re-runs at a new
                            // epoch -- but it is recoverable, and blocking the outbox is not.
                            error!(
                                "dropping outbox item after {head_attempts} attempt(s); \
                                 last error: {e}"
                            );
                            outbox.lock().await.finish_send(item_bytes);
                            space_notify.notify_waiters();
                            head_attempts = 0;
                            continue; // drop it and keep draining
                        }

                        eprintln!("outbox send failed: {e}");

                        {
                            let mut q = outbox.lock().await;
                            q.requeue_front(item);
                        }

                        let backoff = BASE_BACKOFF
                            .saturating_mul(1u32 << (head_attempts - 1).min(6))
                            .min(MAX_BACKOFF);
                        tokio::time::sleep(backoff).await;
                        break; // stop draining on failure
                    }

                    outbox.lock().await.finish_send(item_bytes);
                    space_notify.notify_waiters();
                    head_attempts = 0;
                }
            }
        });
    }

    /// Errors the server will keep returning no matter how many times an item is resent.
    ///
    /// The outbox preserves order and only ever retries its head, so treating one of these as
    /// retryable wedges every later completion behind it forever. Capacity is restored only
    /// through the completion paths, so a wedged outbox also ends with the worker holding slots
    /// it will never get back.
    pub fn is_terminal_outbox_error(e: &tonic::Status) -> bool {
        use tonic::Code;
        matches!(
            e.code(),
            Code::InvalidArgument
                | Code::NotFound
                | Code::AlreadyExists
                | Code::PermissionDenied
                | Code::Unauthenticated
                | Code::FailedPrecondition
                | Code::OutOfRange
                | Code::Unimplemented
        )
    }

    pub fn is_retryable_rpc_error(e: &tonic::Status) -> bool {
        use tonic::Code;
        match e.code() {
            Code::Unavailable | Code::DeadlineExceeded => true,
            Code::Unknown => {
                // This is what you're seeing: "transport error" + hyper ConnectionReset
                let msg = e.message().to_ascii_lowercase();
                msg.contains("transport error")
                    || msg.contains("connection reset")
                    || msg.contains("broken pipe")
                    || msg.contains("tcp")
                    || msg.contains("io error")
            }
            _ => false,
        }
    }

    pub async fn activity(
        &mut self,
        workflow_id: String,
        activity_options: ActivityOptions,
    ) -> anyhow::Result<OwnedValue> {
        // let idempotency_key = format!(
        //     "{}:{}:{}",
        //     workflow_id,
        //     activity_options.activity_type,
        //     // for MVP you can hash the input bytes
        //     blake3::hash(&activity_options.input.data).to_hex()
        // );

        let mut req = RequestStartActivityOptionsV1 {
            activity_type: activity_options.activity_type,
            activity_input: Some(activity_options.input),
            workflow_id: workflow_id.clone(),
            task_queue: activity_options
                .task_queue
                .unwrap_or(self.task_queue.clone()),
            // add your idempotency key to the request (see note below)
            // idempotency_key: idempotency_key.clone(),
            ..Default::default()
        };
        req.set_cancellation_type(activity_options.cancellation_type);

        let mut backoff = Duration::from_millis(200);
        let max_backoff = Duration::from_secs(5);

        loop {
            // Don’t even try if offline
            self.wait_until_connected().await;

            match self
                .client
                .start_activity(RequestStartActivityOptionsVersion {
                    version: Some(request_start_activity_options_version::Version::V1(
                        req.clone(),
                    )),
                })
                .await
            {
                Ok(activity_result) => match activity_result.into_inner().version {
                    Some(activity_result_version::Version::V1(x)) => match x.status {
                        Some(activity_result_v1::Status::Failed(x)) => {
                            return Err(anyhow!("{:#?}", x));
                        }
                        Some(activity_result_v1::Status::Timeout(x)) => {
                            return Err(anyhow!("{:#?}", x));
                        }
                        Some(activity_result_v1::Status::Cancelled(x)) => {
                            return Err(anyhow!("{:#?}", x));
                        }
                        Some(activity_result_v1::Status::Completed(y)) => {
                            return Ok(simd_json::from_slice(
                                &mut y.result.ok_or(anyhow!("No payload"))?.data,
                            )?);
                        }
                        None => return Err(anyhow!("Activity failed")),
                    },
                    None => return Err(anyhow!("Activity failed")),
                },
                Err(e) if Self::is_retryable_rpc_error(&e) => {
                    // We treat this as "disconnected"
                    // let _ = self.connected_tx.send(false);

                    tokio::time::sleep(backoff).await;
                    backoff = std::cmp::min(backoff * 2, max_backoff);
                    continue;
                }
                Err(e) => return Err(anyhow!("Activity failed: {:?}", e)),
            }
        }
    }

    pub async fn run_serverless_activity(
        &mut self,
        workflow_id: &str,
        activity_type: &str,
        activity_id: &str,
        activity_run_id: &str,
        payload: Payload,
        safe_app_data: &Arc<AppData>,
        workflow_epoch: u64,
    ) -> anyhow::Result<ActivityResultV1> {
        let registered_activities = Arc::clone(&self.registered_activities);
        let running_activities_arc = Arc::clone(&self.running_activities);
        let activity_type = activity_type.to_string();

        // let sender = self.activity_sender.clone();

        let (atx, mut arx) = mpsc::unbounded_channel();
        let mut act2 = registered_activities.lock().await;
        let act = act2.get_mut(&activity_type).unwrap();

        let aid = activity_id.to_string();
        let aid_run = activity_run_id.to_string();
        let wid = workflow_id.to_string();

        if !self.server_channel.start_activity(
            activity_id,
            activity_run_id,
            workflow_id,
            workflow_epoch,
        ) {
            return Err(anyhow!(
                "activity lane capacity exhausted before starting activity {} run {}",
                activity_id,
                activity_run_id
            ));
        }

        let heartbeater = ActivityHeartbeater::new(
            self.server_channel.clone(),
            ActivityHeartbeatV1 {
                activity_id: activity_id.to_string(),
                activity_run_id: activity_run_id.to_string(),
                workflow_id: workflow_id.to_string(),
                workflow_epoch,
                details: None,
            },
            self.heartbeat_throttle_interval(None),
        );

        let act_handle = act.0.start_activity(
            payload,
            safe_app_data.clone(),
            activity_type,
            workflow_id.to_string(),
            activity_id.to_string(),
            activity_run_id.to_string(),
            Some(heartbeater),
        );
        let handle = tokio::spawn(async move {
            let res = act_handle.await;

            if let Err(e) = atx.send((wid.to_string(), aid, aid_run, res, workflow_epoch)) {
                eprintln!("Error atx send: {}", e.to_string())
            }
        });
        let running_workflow = RunningActivity {
            workflow_id: workflow_id.to_string(),
            activity_id: activity_id.to_string(),
            run_id: activity_run_id.to_string(),
            join_handle: handle,
            workflow_epoch,
        };
        self.running_activities
            .lock()
            .await
            .insert(activity_id.to_string(), running_workflow);
        loop {
            if let Some(result) = arx.recv().await {
                let res = match result.3 {
                    // Err(e) => ActivityExecutionResult::fail(Failure::application_failure(
                    //     format!("Activity function panicked: {}", panic_formatter(e)),
                    //     true,
                    // )),
                    Ok(ActExitValue::Normal(p)) => ActivityResultV1::ok(
                        result.0.clone(),
                        result.1.clone(),
                        result.2.clone(),
                        Some(Payload::new(&p)),
                        result.4.clone(),
                    ),

                    Err(err) => match err {
                        ActivityError::Retryable {
                            source,
                            explicit_delay,
                        } => ActivityResultV1::fail(
                            result.0.clone(),
                            result.1.clone(),
                            result.2.clone(),
                            {
                                let mut f = Failure::application_failure_from_error(source, false);
                                if let Some(d) = explicit_delay {
                                    if let Some(FailureInfo::ApplicationFailureInfo(fi)) =
                                        f.failure_info.as_mut()
                                    {
                                        fi.next_retry_delay = d.try_into().ok();
                                    }
                                }
                                f
                            },
                            result.4.clone(),
                        ),
                        ActivityError::Cancelled { details } => {
                            ActivityResultV1::cancel_from_details(
                                result.0.clone(),
                                result.1.clone(),
                                result.2.clone(),
                                match details {
                                    Some(d) => Some(vec![simd_json::to_vec(&d).unwrap()]),
                                    None => None,
                                },
                                result.4.clone(),
                            )
                        }
                        ActivityError::NonRetryable(nre) => ActivityResultV1::fail(
                            result.0.clone(),
                            result.1.clone(),
                            result.2.clone(),
                            Failure::application_failure_from_error(nre, true),
                            result.4.clone(),
                        ),
                    },
                };

                let mut running_activities = running_activities_arc.lock().await;
                // let running_activity = running_activities.get("test").unwrap();
                // running_activity.join_handle.abort();
                running_activities.remove(&result.1);
                self.server_channel.finish_activity(&result.1, &result.2);
                return Ok(res);
            }
        }
        // self.app_data = Some(
        //     Arc::try_unwrap(safe_app_data)
        //         .map_err(|_| anyhow!("some references of AppData exist on worker shutdown"))
        //         .unwrap(),
        // );
    }

    /// Shortest gap the worker will leave between two heartbeats sent for one activity.
    ///
    /// Activity code is expected to call `record_heartbeat` freely; this is what keeps that from
    /// flooding the stream. The 0.8 factor leaves the activity a fifth of its timeout of slack to
    /// get the next heartbeat out before the server's watchdog fires.
    fn heartbeat_throttle_interval(&self, heartbeat_timeout: Option<Duration>) -> Duration {
        const THROTTLE_FRACTION: f64 = 0.8;

        match heartbeat_timeout {
            Some(timeout) => timeout
                .mul_f64(THROTTLE_FRACTION)
                .min(self.config.max_heartbeat_throttle_interval),
            None => self
                .config
                .default_heartbeat_throttle_interval
                .min(self.config.max_heartbeat_throttle_interval),
        }
    }

    pub async fn start_activity(
        &mut self,
        workflow_id: &str,
        activity_type: &str,
        activity_id: &str,
        activity_run_id: &str,
        payload: Payload,
        safe_app_data: &Arc<AppData>,
        workflow_epoch: u64,
        heartbeat_timeout: Option<Duration>,
    ) {
        let registered_activities = Arc::clone(&self.registered_activities);
        let activity_type = activity_type.to_string();

        let sender = self.activity_sender.clone();
        let mut act2 = registered_activities.lock().await;
        let act = act2.get_mut(&activity_type).unwrap();

        let aid = activity_id.to_string();
        let aid_run = activity_run_id.to_string();
        let wid = workflow_id.to_string();

        if !self.server_channel.start_activity(
            activity_id,
            activity_run_id,
            workflow_id,
            workflow_epoch,
        ) {
            error!(
                "activity lane capacity exhausted before starting activity {} run {}",
                activity_id, activity_run_id
            );
            let _ = sender.send((
                workflow_id.to_owned(),
                activity_id.to_owned(),
                activity_run_id.to_owned(),
                Err(ActivityError::Retryable {
                    source: anyhow!("worker activity lane capacity exhausted"),
                    explicit_delay: Some(Duration::from_secs(1)),
                }),
                workflow_epoch,
            ));
            return;
        }

        // Handed to the activity so it can report its own progress. Nothing else may beat on its
        // behalf: an activity wedged on a lock or a dead socket has to go quiet, or the watchdog
        // cannot tell it apart from one that is working. Activities that log as they go are
        // already covered -- a Log from inside the activity span refreshes the same clock.
        let heartbeater = ActivityHeartbeater::new(
            self.server_channel.clone(),
            ActivityHeartbeatV1 {
                activity_id: activity_id.to_string(),
                activity_run_id: activity_run_id.to_string(),
                workflow_id: workflow_id.to_string(),
                workflow_epoch,
                details: None,
            },
            self.heartbeat_throttle_interval(heartbeat_timeout),
        );

        let act_handle = act.0.start_activity(
            payload,
            safe_app_data.clone(),
            activity_type,
            workflow_id.to_string(),
            activity_id.to_string(),
            activity_run_id.to_string(),
            Some(heartbeater),
        );

        let handle = tokio::spawn(async move {
            let res = act_handle.await;

            if let Err(e) = sender.send((wid.clone(), aid, aid_run, res, workflow_epoch)) {
                eprintln!("{}", e);
            }
        });
        let running_workflow = RunningActivity {
            workflow_id: workflow_id.to_string(),
            activity_id: activity_id.to_string(),
            run_id: activity_run_id.to_string(),
            join_handle: handle,
            workflow_epoch,
        };
        self.running_activities
            .lock()
            .await
            .insert(activity_id.to_string(), running_workflow);
        // self.app_data = Some(
        //     Arc::try_unwrap(safe_app_data)
        //         .map_err(|_| anyhow!("some references of AppData exist on worker shutdown"))
        //         .unwrap(),
        // );
    }

    pub async fn kill_workflow(&mut self, workflow_id: &str) {
        let mut running_workflows = self.running_workflows.lock().await;
        if let Some(running_workflow) = running_workflows.get(workflow_id) {
            running_workflow.join_handle.abort();
            println!("aborting {workflow_id}");
            let cancelled_err = anyhow!("workflow {workflow_id} cancelled");

            if let Err(e) = self.workflow_sender.send((
                workflow_id.to_string(),
                Err(cancelled_err),
                running_workflow.epoch,
            )) {
                eprintln!("Error sending cancelled workflow result: {}", e);
            }
            // let is_cancelled = join_handle.await.unwrap_err().is_cancelled();

            // println!("aborted {workflow_id} {is_cancelled}");

            // DEFINITELY A RACE CONDITION
            running_workflows.remove(workflow_id);
        } else {
            println!("COULD NOT FIND WORKFLOW: {workflow_id}")
        }
    }

    pub async fn kill_activity(&mut self, activity_id: &str, timeout: bool) {
        let mut running_activities = self.running_activities.lock().await;
        if let Some(running_activity) = running_activities.remove(activity_id) {
            // 1) Abort the running task
            running_activity.join_handle.abort();

            // 2) Synthesize a "cancelled" result and send it into the normal path
            if let Err(e) = self.activity_sender.send((
                running_activity.workflow_id.clone(),
                running_activity.activity_id.clone(),
                running_activity.run_id.clone(),
                match timeout {
                    true => Err(ActivityError::Retryable {
                        source: anyhow!("Activity Timeout"),
                        explicit_delay: None,
                    }),
                    false => Err(ActivityError::Cancelled { details: None }),
                },
                running_activity.workflow_epoch,
            )) {
                println!("ERROR SENDING KILL ACTIVITY: {:#?}", e);
                error!("ERROR SENDING KILL ACTIVITY: {:#?}", e);
            }
        } else {
            println!("COULD NOT FIND ACTIVITY: {activity_id}");
        }
    }

    pub async fn kill_call(&mut self, call_id: &str) {
        let mut running_calls = self.running_calls.lock().await;
        if let Some(running_call) = running_calls.get(call_id) {
            let _ = running_call.join_handle.abort();
            running_calls.remove(call_id);
        }
    }

    pub async fn start_call(
        &mut self,
        call_type: &str,
        call_id: &str,
        call_run_id: &str,
        payload: Payload,
        safe_app_data: &Arc<AppData>,
    ) {
        let registered_calls = Arc::clone(&self.registered_calls);
        let registered_activities = Arc::clone(&self.registered_activities);
        let call_type = call_type.to_string();

        let sender = self.call_sender.clone();
        let mut act2 = registered_calls.lock().await;
        if let Some(act) = act2.get_mut(&call_type) {
            let cid = call_id.to_string();
            let crid = call_run_id.to_string();

            let act_handle = act.0.start_call(
                payload,
                safe_app_data.clone(),
                call_type.to_string(),
                call_id.to_string(),
            );

            let handle = tokio::spawn(async move {
                let res = act_handle.await;
                match res {
                    Ok(res) => {
                        if let Err(e) = sender.send((cid.clone(), crid.clone(), Ok(res))) {
                            eprintln!("error sending to sender: {}", e.to_string())
                        }
                    }
                    Err(e) => {
                        if let Err(e) = sender.send((cid, crid, Err(e.into()))) {
                            eprintln!("error sending to sender: {}", e.to_string())
                        }
                    }
                }
            });
            let running_workflow = RunningCall {
                call_id: call_id.to_string(),
                call_run_id: call_run_id.to_string(),
                join_handle: handle,
            };
            self.running_calls
                .lock()
                .await
                .insert(call_id.to_string(), running_workflow);
        } else {
            let mut act2 = registered_activities.lock().await;
            let act = act2.get_mut(&call_type).unwrap();
            let cid = call_id.to_string();
            let crid = call_run_id.to_string();

            let act_handle = act.0.start_activity(
                payload,
                safe_app_data.clone(),
                call_type.to_string(),
                Uuid::new_v4().to_string(),
                call_id.to_string(),
                "0".to_string(),
                // Calls reuse the activity dispatch path but never land in the server's running
                // activities, so a heartbeat from one would have nothing to refresh.
                None,
            );

            let handle = tokio::spawn(async move {
                let res = act_handle.await;
                let mapped = match res {
                    Ok(ActExitValue::Normal(y)) => Ok(CallExitValue::Normal(y)),
                    Err(ActivityError::Retryable {
                        source,
                        explicit_delay,
                    }) => Err(CallError::Retryable {
                        source,
                        explicit_delay,
                    }),
                    Err(ActivityError::Cancelled { details }) => {
                        Err(CallError::Cancelled { details })
                    }
                    Err(ActivityError::NonRetryable(e)) => Err(CallError::NonRetryable(e)),
                };

                if let Err(e) = sender.send((cid.clone(), crid.clone(), mapped)) {
                    eprintln!("error sending to sender: {}", e.to_string())
                }
            });
            let running_workflow = RunningCall {
                call_id: call_id.to_string(),
                call_run_id: call_run_id.to_string(),
                join_handle: handle,
            };
            self.running_calls
                .lock()
                .await
                .insert(call_id.to_string(), running_workflow);
        }

        // self.app_data = Some(
        //     Arc::try_unwrap(safe_app_data)
        //         .map_err(|_| anyhow!("some references of AppData exist on worker shutdown"))
        //         .unwrap(),
        // );
    }

    pub async fn start_notification(
        &mut self,
        notification_id: &str,
        notification_type: &str,
        payload: Payload,
        safe_app_data: &Arc<AppData>,
    ) {
        let registered_notifications = Arc::clone(&self.registered_notifications);
        let notification_type = notification_type.to_string();

        let mut act2 = registered_notifications.lock().await;
        if let Some(act) = act2.get_mut(&notification_type) {
            let act_handle = act.0.start_notification(
                payload,
                safe_app_data.clone(),
                notification_type,
                notification_id.to_string(),
            );
            tokio::spawn(async move {
                let res = tokio::spawn(act_handle);
                match res.await {
                    Err(e) => {
                        println!("ERROR IN NOTIFICATION: {}", e.to_string());
                    }

                    _ => {}
                }
            });
        }

        // let nid = notification_id.to_string();
    }
}

/// Defines per-worker configuration options
#[derive(Clone, derive_builder::Builder)]
#[builder(setter(into))]
#[non_exhaustive]
pub struct WorkerConfig {
    /// The Temporal service namespace this worker is bound to
    pub namespace: String,
    /// What task queue will this worker poll from? This task queue name will be used for both
    /// workflow and activity polling.
    pub task_queue: String,
    /// A string that should be unique to the set of code this worker uses. IE: All the workflow,
    /// activity, interceptor, and data converter code.
    pub worker_build_id: String,
    pub url: String,

    // custom
    #[builder(default = "1")]
    pub workflow_capacity: i32,

    #[builder(default = "1")]
    pub activity_capacity: i32,

    /// Maximum number of full log records retained in the general outbound lane.
    #[builder(default = "4096")]
    pub log_queue_max_records: usize,

    /// Maximum encoded bytes retained in the general outbound log lane.
    #[builder(default = "32 * 1024 * 1024")]
    pub log_queue_max_bytes: usize,

    /// Maximum encoded size of one outbound log or heartbeat record.
    #[builder(default = "256 * 1024")]
    pub log_max_record_bytes: usize,

    /// Maximum encoded bytes retained by the latest-log-per-activity fallback lane.
    #[builder(default = "4 * 1024 * 1024")]
    pub activity_log_fallback_max_bytes: usize,

    /// Maximum number of miscellaneous control responses waiting for the worker stream.
    #[builder(default = "256")]
    pub control_queue_max_records: usize,

    /// Maximum number of completion results retained while the server is unavailable. Producers
    /// backpressure at this boundary; completion results are never silently discarded to make
    /// room for newer ones.
    #[builder(default = "4096")]
    pub completion_outbox_max_records: usize,

    /// Maximum encoded bytes retained in the completion outbox.
    #[builder(default = "32 * 1024 * 1024")]
    pub completion_outbox_max_bytes: usize,

    /// Maximum general logs scheduled before a pending latest metrics sample is emitted.
    #[builder(default = "256")]
    pub log_batch_max_records: usize,

    /// A human-readable string that can identify this worker. Using something like sdk version
    /// and host name is a good default. If set, overrides the identity set (if any) on the client
    /// used by this worker.
    #[builder(default)]
    pub client_identity_override: Option<String>,
    /// If set nonzero, workflows will be cached and sticky task queues will be used, meaning that
    /// history updates are applied incrementally to suspended instances of workflow execution.
    /// Workflows are evicted according to a least-recently-used policy one the cache maximum is
    /// reached. Workflows may also be explicitly evicted at any time, or as a result of errors
    /// or failures.
    #[builder(default = "0")]
    pub max_cached_workflows: usize,
    /// Set a [WorkerTuner] for this worker. Either this or at least one of the `max_outstanding_*`
    /// fields must be set.
    // #[builder(setter(into = false, strip_option), default)]
    // pub tuner: Option<Arc<dyn WorkerTuner + Send + Sync>>,
    /// Maximum number of concurrent poll workflow task requests we will perform at a time on this
    /// worker's task queue. See also [WorkerConfig::nonsticky_to_sticky_poll_ratio]. Must be at
    /// least 1.
    // #[builder(default = "MAX_CONCURRENT_WFT_POLLS_DEFAULT")]
    // pub max_concurrent_wft_polls: usize,
    /// [WorkerConfig::max_concurrent_wft_polls] * this number = the number of max pollers that will
    /// be allowed for the nonsticky queue when sticky tasks are enabled. If both defaults are used,
    /// the sticky queue will allow 4 max pollers while the nonsticky queue will allow one. The
    /// minimum for either poller is 1, so if `max_concurrent_wft_polls` is 1 and sticky queues are
    /// enabled, there will be 2 concurrent polls.
    #[builder(default = "0.2")]
    pub nonsticky_to_sticky_poll_ratio: f32,
    /// Maximum number of concurrent poll activity task requests we will perform at a time on this
    /// worker's task queue
    #[builder(default = "5")]
    pub max_concurrent_at_polls: usize,
    /// If set to true this worker will only handle workflow tasks and local activities, it will not
    /// poll for activity tasks.
    #[builder(default = "false")]
    pub no_remote_activities: bool,
    /// How long a workflow task is allowed to sit on the sticky queue before it is timed out
    /// and moved to the non-sticky queue where it may be picked up by any worker.
    #[builder(default = "Duration::from_secs(10)")]
    pub sticky_queue_schedule_to_start_timeout: Duration,

    /// Longest interval for throttling activity heartbeats
    #[builder(default = "Duration::from_secs(60)")]
    pub max_heartbeat_throttle_interval: Duration,

    /// Interval for throttling activity heartbeats in case `ActivityOptions.heartbeat_timeout`
    /// is unset. When the timeout *is* set, throttling is set to `heartbeat_timeout * 0.8`.
    ///
    /// The server monitors every activity, falling back to a 30s heartbeat_timeout for one that
    /// declares none, so this has to stay under that 30s or a throttled heartbeat would land
    /// after the watchdog had already fired.
    #[builder(default = "Duration::from_secs(24)")]
    pub default_heartbeat_throttle_interval: Duration,

    /// Sets the maximum number of activities per second the task queue will dispatch, controlled
    /// server-side. Note that this only takes effect upon an activity poll request. If multiple
    /// workers on the same queue have different values set, they will thrash with the last poller
    /// winning.
    #[builder(default)]
    pub max_task_queue_activities_per_second: Option<f64>,

    /// Limits the number of activities per second that this worker will process. The worker will
    /// not poll for new activities if by doing so it might receive and execute an activity which
    /// would cause it to exceed this limit. Negative, zero, or NaN values will cause building
    /// the options to fail.
    #[builder(default)]
    pub max_worker_activities_per_second: Option<f64>,

    /// # UNDER DEVELOPMENT
    /// If set to true this worker will opt-in to the whole-worker versioning feature.
    /// `worker_build_id` will be used as the version.
    /// todo: link to feature docs
    #[builder(default = "false")]
    pub use_worker_versioning: bool,

    /// If set false (default), shutdown will not finish until all pending evictions have been
    /// issued and replied to. If set true shutdown will be considered complete when the only
    /// remaining work is pending evictions.
    ///
    /// This flag is useful during tests to avoid needing to deal with lots of uninteresting
    /// evictions during shutdown. Alternatively, if a lang implementation finds it easy to clean
    /// up during shutdown, setting this true saves some back-and-forth.
    #[builder(default = "false")]
    pub ignore_evicts_on_shutdown: bool,

    /// Maximum number of next page (or initial) history event listing requests we'll make
    /// concurrently. I don't this it's worth exposing this to users until we encounter a reason.
    #[builder(default = "5")]
    pub fetching_concurrency: usize,

    /// If set, core will issue cancels for all outstanding activities after shutdown has been
    /// initiated and this amount of time has elapsed.
    #[builder(default)]
    pub graceful_shutdown_period: Option<Duration>,

    /// The amount of time core will wait before timing out activities using its own local timers
    /// after one of them elapses. This is to avoid racing with server's own tracking of the
    /// timeout.
    #[builder(default = "Duration::from_secs(5)")]
    pub local_timeout_buffer_for_activities: Duration,

    /// Any error types listed here will cause any workflow being processed by this worker to fail,
    /// rather than simply failing the workflow task.
    // #[builder(default)]
    // pub workflow_failure_errors: HashSet<WorkflowErrorType>,

    /// Like [WorkerConfig::workflow_failure_errors], but specific to certain workflow types (the
    /// map key).
    // #[builder(default)]
    // pub workflow_types_to_failure_errors: HashMap<String, HashSet<WorkflowErrorType>>,

    /// The maximum allowed number of workflow tasks that will ever be given to this worker at one
    /// time. Note that one workflow task may require multiple activations - so the WFT counts as
    /// "outstanding" until all activations it requires have been completed.
    ///
    /// Mutually exclusive with `tuner`
    #[builder(setter(into, strip_option), default)]
    pub max_outstanding_workflow_tasks: Option<usize>,
    /// The maximum number of activity tasks that will ever be given to this worker concurrently
    ///
    /// Mutually exclusive with `tuner`
    #[builder(setter(into, strip_option), default)]
    pub max_outstanding_activities: Option<usize>,
    /// The maximum number of local activity tasks that will ever be given to this worker
    /// concurrently
    ///
    /// Mutually exclusive with `tuner`
    #[builder(setter(into, strip_option), default)]
    pub max_outstanding_local_activities: Option<usize>,
}

pub(crate) trait _WorkerClient: Sync + Send {
    // async fn poll_workflow_task(
    //     &self,
    //     task_queue: TaskQueue,
    // ) -> Result<PollWorkflowTaskQueueResponse>;
    // async fn poll_activity_task(
    //     &self,
    //     task_queue: String,
    //     max_tasks_per_sec: Option<f64>,
    // ) -> Result<PollActivityTaskQueueResponse>;
    // async fn complete_workflow_task(
    //     &self,
    //     request: WorkflowTaskCompletion,
    // ) -> Result<RespondWorkflowTaskCompletedResponse>;
    // async fn complete_activity_task(
    //     &self,
    //     task_token: TaskToken,
    //     result: Option<Payloads>,
    // ) -> Result<RespondActivityTaskCompletedResponse>;
    // async fn record_activity_heartbeat(
    //     &self,
    //     task_token: TaskToken,
    //     details: Option<Payloads>,
    // ) -> Result<RecordActivityTaskHeartbeatResponse>;
    // async fn cancel_activity_task(
    //     &self,
    //     task_token: TaskToken,
    //     details: Option<Payloads>,
    // ) -> Result<RespondActivityTaskCanceledResponse>;
    // async fn fail_activity_task(
    //     &self,
    //     task_token: TaskToken,
    //     failure: Option<Failure>,
    // ) -> Result<RespondActivityTaskFailedResponse>;
    // async fn fail_workflow_task(
    //     &self,
    //     task_token: TaskToken,
    //     cause: WorkflowTaskFailedCause,
    //     failure: Option<Failure>,
    // ) -> Result<RespondWorkflowTaskFailedResponse>;
    // async fn get_workflow_execution_history(
    //     &self,
    //     workflow_id: String,
    //     run_id: Option<String>,
    //     page_token: Vec<u8>,
    // ) -> Result<GetWorkflowExecutionHistoryResponse>;
    // async fn respond_legacy_query(
    //     &self,
    //     task_token: TaskToken,
    //     query_result: QueryResult,
    // ) -> Result<RespondQueryTaskCompletedResponse>;
    // async fn describe_namespace(&self) -> Result<DescribeNamespaceResponse>;
    //
    // fn replace_client(&self, new_client: RetryClient<Client>);
    // fn capabilities(&self) -> Option<Capabilities>;
    // fn workers(&self) -> Arc<SlotManager>;
    // fn is_mock(&self) -> bool;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Emit one info-level event inside a workflow span and return whatever the channel layer
    /// forwarded, given the layer filter and the filter applied to the rest of the stack.
    fn capture(
        channel_filter: EnvFilter,
        console_filter: EnvFilter,
    ) -> Option<ImmortalServerActionV1> {
        let (tx, rx) = outbound_channel(
            OutboundLimits {
                log_records: 16,
                log_bytes: 64 * 1024,
                max_record_bytes: 16 * 1024,
                activity_records: 4,
                activity_fallback_bytes: 16 * 1024,
                control_records: 4,
                log_batch_records: 4,
            }
            .validate()
            .unwrap(),
        );
        let layer = ChannelLayer {
            sender: tx,
            worker_instance_id: Uuid::nil(),
            event_sequence: Arc::new(AtomicU64::new(0)),
        };

        let subscriber = Registry::default()
            .with(layer.with_filter(channel_filter))
            .with(tracing_subscriber::fmt::Layer::default().with_filter(console_filter));

        tracing::subscriber::with_default(subscriber, || {
            let span = tracing::info_span!("activity", workflow_id = "wf-1", activity_id = "act-1");
            let _guard = span.enter();
            tracing::info!("still working");
        });

        rx.try_recv()
    }

    /// The regression this guards: activity liveness rides on the channel layer, so a console log
    /// level of `error` must not stop log events from reaching the server.
    #[test]
    fn channel_layer_is_not_gated_by_console_log_level() {
        let action = capture(EnvFilter::new("info"), EnvFilter::new("error"))
            .expect("channel layer should emit despite a quiet console filter");

        match action.action {
            Some(immortal_server_action_v1::Action::LogEvent(log)) => {
                assert_eq!(log.workflow_id, "wf-1");
                assert_eq!(log.activity_id.as_deref(), Some("act-1"));
                assert_eq!(log.message, "still working");
            }
            other => panic!("expected a LogEvent, got {other:?}"),
        }
    }

    /// The channel layer's own filter still applies, so IMMORTAL_LOG remains a working knob.
    #[test]
    fn channel_layer_honours_its_own_filter() {
        assert!(
            capture(EnvFilter::new("error"), EnvFilter::new("info")).is_none(),
            "an info event should be filtered out by an error-level channel filter"
        );
    }

    fn call_completion(id: &str) -> OutboxItem {
        OutboxItem::Call(Arc::new(CallResultV1::ok(
            id.to_owned(),
            "run".to_owned(),
            None,
        )))
    }

    #[tokio::test]
    async fn completion_outbox_backpressures_at_record_limit() {
        let outbox = Arc::new(Mutex::new(CompletionOutbox::default()));
        let item_notify = Arc::new(Notify::new());
        let space_notify = Arc::new(Notify::new());
        enqueue_completion(
            &outbox,
            &item_notify,
            &space_notify,
            call_completion("first"),
            1,
            1024,
        )
        .await;

        let task = tokio::spawn({
            let outbox = Arc::clone(&outbox);
            let item_notify = Arc::clone(&item_notify);
            let space_notify = Arc::clone(&space_notify);
            async move {
                enqueue_completion(
                    &outbox,
                    &item_notify,
                    &space_notify,
                    call_completion("second"),
                    1,
                    1024,
                )
                .await
            }
        });
        tokio::time::sleep(Duration::from_millis(10)).await;
        assert!(
            !task.is_finished(),
            "producer must wait instead of growing the queue"
        );
        assert_eq!(outbox.lock().await.items.len(), 1);

        let in_flight = outbox.lock().await.begin_send().unwrap();
        // Even a spurious wakeup cannot let a producer steal capacity owned by an in-flight item.
        space_notify.notify_waiters();
        tokio::time::sleep(Duration::from_millis(10)).await;
        assert!(
            !task.is_finished(),
            "in-flight delivery must retain capacity"
        );

        let in_flight_bytes = in_flight.encoded_len();
        outbox.lock().await.requeue_front(in_flight);
        assert_eq!(outbox.lock().await.records, 1);
        assert_eq!(outbox.lock().await.items.len(), 1);

        let delivered = outbox.lock().await.begin_send().unwrap();
        assert_eq!(delivered.encoded_len(), in_flight_bytes);
        outbox.lock().await.finish_send(in_flight_bytes);
        space_notify.notify_waiters();
        tokio::time::timeout(Duration::from_secs(1), task)
            .await
            .expect("producer wakes when capacity returns")
            .unwrap();
        assert_eq!(outbox.lock().await.items.len(), 1);
    }

    #[test]
    fn completion_outbox_accounts_encoded_bytes() {
        let mut outbox = CompletionOutbox::default();
        let item = call_completion("call");
        let bytes = item.encoded_len();
        assert!(outbox.has_capacity(bytes, 1, bytes));
        outbox.push_back(item);
        assert_eq!(outbox.records, 1);
        assert_eq!(outbox.bytes, bytes);
        assert!(!outbox.has_capacity(1, 1, bytes));
        let item = outbox.begin_send().unwrap();
        assert_eq!(outbox.records, 1);
        assert_eq!(outbox.bytes, bytes);
        assert!(!outbox.has_capacity(1, 1, bytes));
        outbox.finish_send(item.encoded_len());
        assert_eq!(outbox.records, 0);
        assert_eq!(outbox.bytes, 0);
    }
}
