//! Pausing queues and workers and changing worker limits, against the real dispatchers and
//! workers connected over gRPC. Needs `IMMORTAL_TEST_REDIS_URL`; without it these pass untested.
//!
//! `Worker::new` installs the process's tracing subscriber, so only one test here can run a real
//! worker. The others speak the protocol themselves.

use std::collections::VecDeque;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use futures::StreamExt;
use http_body_util::BodyExt;
use immortal::service::ImmortalService;
use immortal::state::AppState;
use immortal::testing::{redis_pool_from_env, test_app_state};
use immortal_lib::common::Payload;
use immortal_lib::immortal::immortal_client::ImmortalClient;
use immortal_lib::immortal::immortal_server::ImmortalServer;
use immortal_lib::immortal::{
    immortal_server_action_v1, immortal_server_action_version, immortal_worker_action_v1,
    immortal_worker_action_version, ClientStartWorkflowOptionsV1, ImmortalServerActionV1,
    ImmortalServerActionVersion, RegisterImmortalWorkerV1, RegisteredActivity, RegisteredWorkflow,
    RequestStartActivityOptionsV1,
};
use immortal_worker_lib::models::activity::{ActContext, ActivityError};
use immortal_worker_lib::models::worker::{Worker, WorkerConfigBuilder};
use serde_json::{json, Value};
use tokio::sync::Semaphore;
use tower::ServiceExt;
use uuid::Uuid;

/// One server. `AppState` over the same Redis, with its dispatchers running.
struct Immortal {
    state: AppState,
    addr: SocketAddr,
}

impl Immortal {
    async fn start() -> Option<Self> {
        let Some(pool) = redis_pool_from_env().await else {
            eprintln!("skipped: IMMORTAL_TEST_REDIS_URL is not set");
            return None;
        };
        // What `main` sets before it serves.
        use immortal::logging_state::*;
        let _ = SERVER_LOG_LIMITS.set(server_log_limits().unwrap());
        let _ = SERVER_LOG_QUEUED_BYTES.set(Arc::new(AtomicUsize::new(0)));
        let _ = LOG_ARCHIVE_CONFIG.set(log_archive_config().unwrap());

        let state = test_app_state(pool).await;
        let service = &state.immortal_service;
        service.load_dispatch_settings().await.unwrap();
        service.workflow_queue_thread();
        service.activity_queue_thread();
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        drop(listener);
        tokio::spawn(
            tonic::transport::Server::builder()
                .add_service(
                    ImmortalServer::new((**service).clone())
                        .send_compressed(tonic::codec::CompressionEncoding::Zstd)
                        .accept_compressed(tonic::codec::CompressionEncoding::Zstd),
                )
                .serve(addr),
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
        Some(Self { state, addr })
    }

    fn service(&self) -> &ImmortalService {
        &self.state.immortal_service
    }

    async fn call(&self, method: &str, path: &str, body: Option<Value>) -> (StatusCode, Value) {
        let app = immortal::api::router_with_auth(immortal::auth::layer::AuthLayer::new(
            immortal::testing::admin_verifier(),
        ))
        .with_state(self.state.clone());
        let response = app
            .oneshot(
                Request::builder()
                    .method(method)
                    .uri(format!("/v1/{path}"))
                    .header("content-type", "application/json")
                    .body(body.map_or(Body::empty(), |body| Body::from(body.to_string())))
                    .unwrap(),
            )
            .await
            .unwrap();
        let status = response.status();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
    }

    /// The worker of a queue, once it has connected.
    async fn worker(&self, queue: &str) -> Value {
        for _ in 0..100 {
            let (_, workers) = self.call("GET", "workers", None).await;
            let found = workers.as_array().unwrap().iter().find(|w| w["task_queue"] == queue);
            if let Some(worker) = found {
                return worker.clone();
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("no worker connected to {queue}");
    }

    async fn update(&self, queue: &str, change: Value) -> StatusCode {
        let id = self.worker(queue).await["id"].as_str().unwrap().to_string();
        self.call("PATCH", &format!("workers/{id}"), Some(change)).await.0
    }

    async fn queue_activities(&self, queue: &str, count: usize) {
        let mut queues = self.service().activity_queue.lock().await;
        let waiting = queues.entry(queue.to_string()).or_insert_with(VecDeque::new);
        for _ in 0..count {
            waiting.push_back(Box::new((
                RequestStartActivityOptionsV1 {
                    activity_type: "hold".to_string(),
                    activity_input: Some(Payload::new(&json!("x"))),
                    workflow_id: Uuid::new_v4().to_string(),
                    task_queue: queue.to_string(),
                    idempotency_key: Uuid::new_v4().to_string(),
                    ..Default::default()
                },
                vec![],
                chrono::Utc::now(),
                0,
                None,
            )));
        }
        drop(queues);
        self.service().activity_notify.notify_one();
    }

    async fn queue_workflow(&self, queue: &str) {
        let mut queues = self.service().workflow_queue.lock().await;
        let waiting = queues.entry(queue.to_string()).or_insert_with(VecDeque::new);
        waiting.push_back(Box::new((
            Uuid::new_v4().to_string(),
            ClientStartWorkflowOptionsV1 {
                workflow_type: "flow".to_string(),
                task_queue: queue.to_string(),
                ..Default::default()
            },
            None,
        )));
        drop(queues);
        self.service().workflow_notify.notify_one();
    }
}

/// Exactly this many, and no more follow.
async fn expect(started: &AtomicUsize, count: usize) {
    for _ in 0..100 {
        if started.load(Ordering::SeqCst) >= count {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    // Longer than the dispatchers' retry tick.
    tokio::time::sleep(Duration::from_millis(600)).await;
    assert_eq!(started.load(Ordering::SeqCst), count);
}

/// Connects as a worker with room for 2 workflows and 1 activity, and never finishes any.
#[derive(Default)]
struct Scripted {
    activities: AtomicUsize,
    workflows: AtomicUsize,
    /// The activity capacity it was told, and how many activities it had been given by then.
    told: Mutex<Vec<(i32, usize)>>,
}

impl Scripted {
    async fn connect(addr: SocketAddr, queue: &str) -> (Arc<Self>, tokio::task::JoinHandle<()>) {
        let schema = || b"{}".to_vec();
        let register = RegisterImmortalWorkerV1 {
            worker_id: "test-worker".to_string(),
            instance_id: Uuid::new_v4().to_string(),
            task_queue: queue.to_string(),
            workflow_capacity: 2,
            activity_capacity: 1,
            accepts_activity_capacity: true,
            registered_activities: vec![RegisteredActivity {
                activity_type: "hold".to_string(),
                args: schema(),
                output: schema(),
            }],
            registered_workflows: vec![RegisteredWorkflow {
                workflow_type: "flow".to_string(),
                args: b"[]".to_vec(),
                output: schema(),
            }],
            ..Default::default()
        };
        let mut client = ImmortalClient::connect(format!("http://{addr}"))
            .await
            .unwrap()
            .accept_compressed(tonic::codec::CompressionEncoding::Zstd);
        let first = ImmortalServerActionVersion {
            version: Some(immortal_server_action_version::Version::V1(ImmortalServerActionV1 {
                action: Some(immortal_server_action_v1::Action::RegisterWorker(register)),
            })),
        };
        let outgoing = futures::stream::iter([first]).chain(futures::stream::pending());
        let mut incoming = client.register_worker(outgoing).await.unwrap().into_inner();
        let worker = Arc::new(Self::default());
        let shared = Arc::clone(&worker);
        let task = tokio::spawn(async move {
            while let Ok(Some(message)) = incoming.message().await {
                let Some(immortal_worker_action_version::Version::V1(message)) = message.version
                else {
                    continue;
                };
                use immortal_worker_action_v1::Action;
                match message.action {
                    Some(Action::StartActivity(_)) => {
                        shared.activities.fetch_add(1, Ordering::SeqCst);
                    }
                    Some(Action::StartWorkflow(_)) => {
                        shared.workflows.fetch_add(1, Ordering::SeqCst);
                    }
                    Some(Action::SetActivityCapacity(capacity)) => {
                        let given = shared.activities.load(Ordering::SeqCst);
                        shared.told.lock().unwrap().push((capacity, given));
                    }
                    _ => {}
                }
            }
        });
        (worker, task)
    }
}

fn queue_name() -> String {
    format!("test-{}", Uuid::new_v4())
}

#[tokio::test(flavor = "multi_thread")]
async fn limits_change_while_the_worker_runs() {
    let Some(immortal) = Immortal::start().await else { return };
    let queue = queue_name();
    let config = WorkerConfigBuilder::default()
        .namespace("default".to_string())
        .task_queue(queue.clone())
        .worker_build_id("test-worker".to_string())
        .workflow_capacity(2)
        .activity_capacity(1)
        .url(format!("http://{}", immortal.addr))
        .build()
        .unwrap();
    let (mut worker, rx) = Worker::new(config).await.unwrap();
    let started = Arc::new(AtomicUsize::new(0));
    let release = Arc::new(Semaphore::new(0));
    let shared = (Arc::clone(&started), Arc::clone(&release));
    worker
        .register_activity("hold", move |_: ActContext, input: String| {
            let (started, release) = shared.clone();
            async move {
                started.fetch_add(1, Ordering::SeqCst);
                release.acquire().await.unwrap().forget();
                Ok::<String, ActivityError>(input)
            }
        })
        .await;
    tokio::spawn(async move {
        let _ = worker.main_thread(rx).await;
    });
    immortal.worker(&queue).await;

    immortal.queue_activities(&queue, 10).await;
    expect(&started, 1).await;

    // More than it started with, which the worker itself has to agree to.
    assert_eq!(immortal.update(&queue, json!({ "max_activity_capacity": 4 })).await, StatusCode::NO_CONTENT);
    expect(&started, 4).await;

    // Fewer than are running: none is stopped, and none starts until enough have finished.
    assert_eq!(immortal.update(&queue, json!({ "max_activity_capacity": 2 })).await, StatusCode::NO_CONTENT);
    assert_eq!(immortal.worker(&queue).await["activity_capacity"], -2);
    release.add_permits(2);
    expect(&started, 4).await;
    release.add_permits(1);
    expect(&started, 5).await;

    // Back to its own.
    assert_eq!(immortal.update(&queue, json!({ "max_activity_capacity": null })).await, StatusCode::NO_CONTENT);
    let worker = immortal.worker(&queue).await;
    assert_eq!(worker["max_activity_capacity"], 1);
    assert_eq!(worker["max_workflow_capacity"], 2);
    release.add_permits(1);
    expect(&started, 5).await;
    release.add_permits(1);
    expect(&started, 6).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_paused_worker_gets_nothing_and_holds_up_no_other_queue() {
    let Some(immortal) = Immortal::start().await else { return };
    // Several, as the order in which the dispatcher visits queues is random.
    let mut paused = Vec::new();
    for _ in 0..4 {
        let queue = queue_name();
        let (held, _) = Scripted::connect(immortal.addr, &queue).await;
        assert_eq!(immortal.update(&queue, json!({ "paused": true })).await, StatusCode::NO_CONTENT);
        immortal.queue_activities(&queue, 1).await;
        immortal.queue_workflow(&queue).await;
        paused.push((queue, held));
    }
    let other = queue_name();
    let (free, _) = Scripted::connect(immortal.addr, &other).await;
    immortal.worker(&other).await;
    immortal.queue_activities(&other, 1).await;
    immortal.queue_workflow(&other).await;
    expect(&free.activities, 1).await;
    expect(&free.workflows, 1).await;

    for (queue, held) in paused {
        assert_eq!(held.activities.load(Ordering::SeqCst), 0);
        assert_eq!(held.workflows.load(Ordering::SeqCst), 0);
        assert_eq!(immortal.update(&queue, json!({ "paused": false })).await, StatusCode::NO_CONTENT);
        expect(&held.activities, 1).await;
        expect(&held.workflows, 1).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn settings_survive_a_restart_of_the_server_and_the_worker() {
    let Some(before) = Immortal::start().await else { return };
    let queue = queue_name();
    let (_, worker) = Scripted::connect(before.addr, &queue).await;
    let change = json!({ "paused": true, "max_workflow_capacity": 0, "max_activity_capacity": 3 });
    assert_eq!(before.update(&queue, change).await, StatusCode::NO_CONTENT);
    let (status, _) = before.call("POST", &format!("queues/{queue}/pause"), None).await;
    assert_eq!(status, StatusCode::OK);
    worker.abort();

    // A server with nothing but the same Redis, and a new worker of the same name.
    let after = Immortal::start().await.unwrap();
    let (held, _worker) = Scripted::connect(after.addr, &queue).await;
    let worker = after.worker(&queue).await;
    assert_eq!(worker["paused"], true);
    assert_eq!(worker["max_workflow_capacity"], 0);
    assert_eq!(worker["max_activity_capacity"], 3);
    assert_eq!(worker["configured_activity_capacity"], 1);

    after.queue_activities(&queue, 5).await;
    expect(&held.activities, 0).await;
    assert_eq!(after.update(&queue, json!({ "paused": false })).await, StatusCode::NO_CONTENT);
    expect(&held.activities, 0).await; // the queue is still paused
    after.call("POST", &format!("queues/{queue}/resume"), None).await;
    expect(&held.activities, 3).await;
    // The new worker was told of the raised limit before it was given anything.
    assert_eq!(held.told.lock().unwrap()[0], (3, 0));

    // No new workflows while activities go on: how to let a worker finish up.
    after.queue_workflow(&queue).await;
    expect(&held.workflows, 0).await;

    // Undone settings leave nothing behind.
    let own = json!({ "max_workflow_capacity": null, "max_activity_capacity": null });
    assert_eq!(after.update(&queue, own).await, StatusCode::NO_CONTENT);
    let mut con = after.state.redis.get().await.unwrap();
    let (queues, workers) = immortal::dispatch_settings::load(&mut *con).await.unwrap();
    assert!(!queues.contains(&queue));
    assert!(!workers.contains_key(&(queue, "test-worker".to_string())));
}

#[tokio::test(flavor = "multi_thread")]
async fn bad_changes_are_refused_and_change_nothing() {
    let Some(immortal) = Immortal::start().await else { return };
    let queue = queue_name();
    let (_, _worker) = Scripted::connect(immortal.addr, &queue).await;
    let before = immortal.worker(&queue).await;
    for change in [
        json!({ "max_activity_capacity": -1 }),
        json!({ "max_workflow_capacity": 1001 }),
        json!({ "max_activity_capacity": "5" }),
        json!({ "limit": 5 }),
    ] {
        let status = immortal.update(&queue, change.clone()).await;
        assert!(status.is_client_error(), "{change}: {status}");
    }
    let unknown = format!("workers/{}", Uuid::new_v4());
    let (status, _) = immortal.call("PATCH", &unknown, Some(json!({ "paused": true }))).await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    // A worker from before limits could change: lower only.
    for worker in immortal.service().workers.write().await.values_mut() {
        if worker.task_queue == queue {
            worker.accepts_activity_capacity = false;
        }
    }
    assert_eq!(immortal.update(&queue, json!({ "max_activity_capacity": 3 })).await, StatusCode::BAD_REQUEST);
    let after = immortal.worker(&queue).await;
    assert_eq!(after["max_activity_capacity"], before["max_activity_capacity"]);
    assert_eq!(immortal.update(&queue, json!({ "max_activity_capacity": 1 })).await, StatusCode::NO_CONTENT);
    assert_eq!(immortal.update(&queue, json!({ "max_workflow_capacity": 9 })).await, StatusCode::NO_CONTENT);
}
