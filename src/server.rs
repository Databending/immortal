use tonic::codec::CompressionEncoding;
use tracing::info;
use tracing_subscriber::prelude::*;
use tracing_subscriber::EnvFilter;
// use redis::RedisError;
use socketioxide::SocketIo;
#[cfg(not(target_env = "msvc"))]
use tikv_jemallocator::Jemalloc;

#[cfg(not(target_env = "msvc"))]
#[global_allocator]
static GLOBAL: Jemalloc = Jemalloc;

// #[cfg(not(feature = "server"))]
// compile_error!("This binary crate requires `--features server`.");
// easy break: run and didn't instantly die

use kube::Client as KubeClient;
// pub mod immortal {
//     tonic::include_proto!("immortal");
// }
use axum;
use dotenvy::dotenv;
// use history::Status as HistoryStatus;
// use history::{ActivityHistory, ActivityRun, History, WorkflowHistory};
// use immortal_lib::common;
// use bb8_redis::redis::AsyncCommands;
use bb8_redis::{bb8, RedisConnectionManager};
use immortal_lib::immortal::immortal_server::ImmortalServer;

use std::collections::VecDeque;
use std::sync::{
    atomic::AtomicUsize,
    Arc,
};
use tokio::sync::RwLock;
use tonic::transport::Server;
use tower::ServiceBuilder;
use tower_http::cors::CorsLayer;
use tracing::error;
use tracing::warn;

use immortal::logging_state::*;
use immortal::cron::start_watcher;
use immortal::cron::CronManager;

// use crate::history3::ActivityRunHistoryMetadata;
use immortal::auth::config::AuthConfig;
use immortal::auth::layer::AuthLayer;
use immortal::service::ImmortalService;
use immortal::state::AppState;
use immortal::state::JwtPublicBytes;
use immortal::ws::on_connect;
use immortal::ws::WsState;
use std::path::Path;
use tokio::io::AsyncReadExt;
use tokio::sync::Mutex;



pub async fn get_file_as_byte_vec() -> JwtPublicBytes {
    let filename = Path::new("jwt.pem").to_str().unwrap();
    let mut f = tokio::fs::File::open(&filename)
        .await
        .expect("no file found");
    let metadata = tokio::fs::metadata(&filename)
        .await
        .expect("unable to read metadata");
    let mut buffer = vec![0; metadata.len() as usize];
    f.read(&mut buffer).await.expect("buffer overflow");

    JwtPublicBytes(buffer)
}


//
// async fn service_status(reporter: HealthReporter) {
//     reporter
//         .set_serving::<ImmortalServer<ImmortalService>>()
//         .await;
// }

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    // rustls 0.23 resolves its crypto provider through
    // `CryptoProvider::get_default_or_install_from_crate_features()`, which panics when the
    // rustls crate has zero or more than one backend feature enabled. Exactly one is enabled
    // today (`ring`, via kube -> hyper-rustls), so this works by luck: the first dependency to
    // pull in `aws-lc-rs` would turn the first TLS handshake into a panic, somewhere deep inside
    // the Kubernetes client. Installing the provider explicitly pins the choice and turns that
    // latent panic into a deterministic failure here, before anything builds a TLS config.
    rustls::crypto::ring::default_provider()
        .install_default()
        .expect("no rustls crypto provider may be installed before this point");
    dotenv().ok();
    let limits = server_log_limits()
        .map_err(|error| format!("invalid server log configuration: {error}"))?;
    SERVER_LOG_LIMITS
        .set(limits)
        .map_err(|_| "server log limits already initialized")?;
    SERVER_LOG_QUEUED_BYTES
        .set(Arc::new(AtomicUsize::new(0)))
        .map_err(|_| "server log byte accounting already initialized")?;
    LOG_ARCHIVE_CONFIG
        .set(log_archive_config().map_err(|error| format!("invalid log archive configuration: {error}"))?)
        .map_err(|_| "log archive configuration already initialized")?;
    let _guard = sentry::init(("https://961020bbea942af57e22b66f1825355b@o4510499360014336.ingest.us.sentry.io/4510540688588800", sentry::ClientOptions {
    release: sentry::release_name!(),
    // Capture user IPs and potentially sensitive headers when using HTTP server integrations
    // see https://docs.sentry.io/platforms/rust/data-management/data-collected for more info
    send_default_pii: true,
    ..Default::default()
  }));
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    tracing_subscriber::registry()
        .with(filter)
        .with(tracing_subscriber::fmt::layer())
        .with(sentry::integrations::tracing::layer())
        .init();
    // tracing::subscriber::set_global_default(FmtSubscriber::default())?;
    // Authentication is resolved before any dependency is contacted, so a misconfigured
    // deployment fails to start rather than booting and refusing every request. `from_env`
    // errors when IMMORTAL_AUTH_MODE is unset: there is no default, because a default would let
    // a deployment that forgot to configure authentication run with none.
    let auth = AuthConfig::from_env().map_err(|error| format!("authentication: {error}"))?;
    let verifier = auth.build().await.map_err(|error| format!("authentication: {error}"))?;
    if verifier.is_development_only() {
        warn!(
            "control plane authentication is {}. Every caller is accepted; do not run this \
             outside development.",
            verifier.describe()
        );
    } else {
        info!("control plane authentication: {}", verifier.describe());
    }
    let auth_layer = AuthLayer::from(verifier);

    let addr = "0.0.0.0:10000".parse().unwrap();

    let redis_username = std::env::var("REDIS_USERNAME").unwrap_or("default".to_string());
    let redis_password = std::env::var("REDIS_PASSWORD").unwrap_or("".to_string());
    let redis_host = std::env::var("REDIS_HOST").unwrap_or("127.0.0.1".to_string());
    let redis_port = std::env::var("REDIS_PORT").unwrap_or("30379".to_string());
    let redis_url = format!("redis://{redis_username}:{redis_password}@{redis_host}:{redis_port}/");
    let archiver_enabled = immortal::log_archiver::enabled_from_env()?;
    let log_archiver = archiver_enabled
        .then(|| immortal::log_archiver::LogArchiverService::from_env(redis_url.clone()))
        .transpose()?;
    let loki_shipper = loki_is_archive()
        .then(|| immortal::log_archiver::LogArchiverService::loki_from_env(redis_url.clone()))
        .transpose()?;
    // let (tx, _rx) = broadcast::channel(100);

    // let log_streams = Arc::new(Mutex::new(HashMap::new()));
    let manager = RedisConnectionManager::new(redis_url).unwrap();
    let pool = bb8::Pool::builder().build(manager).await.unwrap();

    if let Some(log_archiver) = log_archiver {
        info!("Starting in-process log archiver service");
        tokio::spawn(async move {
            loop {
                if let Err(error) = log_archiver.clone().run().await {
                    error!("In-process log archiver service stopped: {error:#}");
                }
                tokio::time::sleep(std::time::Duration::from_secs(1)).await;
                warn!("Restarting in-process log archiver service");
            }
        });
    } else if LOG_ARCHIVE_CONFIG
        .get()
        .is_some_and(|config| config.enabled && !config.loki_enabled)
    {
        warn!(
            "Log archive production is enabled while the in-process archiver is disabled; Redis archive streams will grow to their configured safety ceiling"
        );
    }

    if let Some(loki_shipper) = loki_shipper {
        info!("Loki is the log archive; new logs are not sent to S3. Starting in-process Loki log shipper");
        tokio::spawn(async move {
            loop {
                if let Err(error) = loki_shipper.clone().run().await {
                    error!("In-process Loki log shipper stopped: {error:#}");
                }
                tokio::time::sleep(std::time::Duration::from_secs(1)).await;
                warn!("Restarting in-process Loki log shipper");
            }
        });
    }

    let kube_client = KubeClient::try_default().await?;
    let cron_manager = Arc::new(Mutex::new(CronManager::new(kube_client).await?));
    let immortal_service = Arc::new(ImmortalService::new(
        pool.clone(),
        Arc::clone(&cron_manager),
    ));
    let stream_tx = immortal_service.metrics_stream.clone();
    let notification_tx = (*immortal_service.notification_tx).clone();

    // let _ = immortal_service.orphaned_workflows().await;

    immortal_service.load_dispatch_settings().await?;
    immortal_service.clone().resurrect();
    immortal_service.workflow_queue_thread();
    immortal_service.activity_queue_thread();
    immortal_service.call_queue_thread();
    immortal_service.clone().watchdog();
    tokio::spawn(immortal::utils::log::reconcile_archive_deletions(pool.clone()));
    let svc = ImmortalServer::new((*immortal_service).clone())
        .send_compressed(CompressionEncoding::Zstd)
        .accept_compressed(CompressionEncoding::Zstd);
    // let (health_reporter, health_service) = tonic_health::server::health_reporter();
    // health_reporter
    //     .set_serving::<ImmortalServer<ImmortalService>>()
    //     .await;

    immortal_service.history.sync_workflow_index().await?;
    // let immortal_service = Arc::new(immortal_service);
    // tokio::spawn(service_status(health_reporter.clone()));
    let use_tokio_console = std::env::var("ENABLE_TOKIO_CONSOLE").unwrap_or("false".to_string());
    if use_tokio_console.as_str() == "true" {
        console_subscriber::ConsoleLayer::builder()
            // set how long the console will retain data from completed tasks
            // set the address the server is bound to
            .server_addr(([0, 0, 0, 0], 6669))
            // ... other configurations ...
            .init();
    }

    {
        // let (_latest_tx, _latest_rx) = watch::channel(IdentifiableMetrics {
        //     // ts_ms: 0,
        //     cpu_pct: 0.0,
        //     mem_used: 0,
        //     mem_total: 0,
        //     worker_id: "server".to_string(),
        // });

        // optional history buffer (e.g., last 120 samples)
        let history = Arc::new(RwLock::new(VecDeque::with_capacity(120)));

        // spawn sampler
        tokio::spawn(immortal::metrics::server_sampler(stream_tx.clone(), history.clone()));
        let cors = CorsLayer::very_permissive();

        let (layer, io) = SocketIo::builder()
            // .with_state(tx.clone())
            // .with_state(log_streams)
            .with_state(pool.clone())
            .with_state(notification_tx)
            .with_state(stream_tx)
            .with_state(WsState::default())
            .with_state(Arc::clone(&immortal_service))
            .build_layer();
        io.ns("/api", on_connect);
        let app = axum::Router::new()
            .nest("/api", immortal::api::router_with_auth(auth_layer))
            .layer(cors)
            .layer(
                ServiceBuilder::new()
                    .layer(CorsLayer::permissive())
                    .layer(layer),
            )
            .with_state(AppState {
                redis: pool,
                without_validation_arguments: (),
                pub_key: get_file_as_byte_vec().await,
                immortal_service,
            });

        let listener = tokio::net::TcpListener::bind("0.0.0.0:3001").await.unwrap();
        tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });
    }
    let enable_cron = std::env::var("ENABLE_CRON")
        .unwrap_or_else(|_| "true".into())
        .to_lowercase()
        == "true";

    if enable_cron {
        tokio::spawn(async move {
            loop {
                println!("watcher started");
                tokio::time::sleep(std::time::Duration::from_secs(5)).await;
                if let Err(e) = start_watcher(Arc::clone(&cron_manager)).await {
                    println!("{:#?}", e)
                }
            }
        });
    }

    info!("Immortal Server Started");

    // Transport security is decided once, here, before the listener exists. There is no
    // per-connection permissive mode: either the acceptor demands a client certificate signed
    // by our CA or it does not, so there is no path where a peer fails verification and is
    // served anyway.
    let mut builder = Server::builder();
    match immortal::tls::server_tls_config()? {
        Some(tls) => {
            info!(
                "worker plane: mTLS enabled on {addr}, client certificates required (certs from {})",
                immortal::tls::tls_dir().expect("tls_dir is Some when server_tls_config is").display()
            );
            builder = builder.tls_config(tls)?;
        }
        None => warn!(
            "worker plane: plaintext gRPC on {addr}. Set {} to a directory holding ca.crt, \
             server.crt and server.key to require mTLS.",
            immortal::tls::TLS_DIR_ENV
        ),
    }

    builder
        // Without these a dead peer is never noticed: the stream stays "open" forever, the
        // worker keeps writing into a socket nobody reads, and neither side reconnects.
        .http2_keepalive_interval(Some(std::time::Duration::from_secs(20)))
        .http2_keepalive_timeout(Some(std::time::Duration::from_secs(10)))
        .tcp_keepalive(Some(std::time::Duration::from_secs(20)))
        .add_service(svc)
        // .add_service(health_service)
        .serve(addr)
        .await?;

    Ok(())
}
