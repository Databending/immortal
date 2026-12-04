//! Construction helpers for tests.
//!
//! The point of this module is that `AppState` used to be unbuildable outside `main`: it needs a
//! `pub_key` read from `jwt.pem` with an `.expect`, an `ImmortalService` whose `cron_manager`
//! came from `KubeClient::try_default()`, and a live Redis pool. Nothing under `tests/` could
//! construct one, so no route could be driven. See `docs/http-port-prerequisites.md` item 2.1.
//!
//! Two things make it buildable in-process:
//!
//! * `bb8::Pool::builder().build_unchecked()` returns a pool without connecting. Checkout fails
//!   at request time, which is exactly what a test asserting "a Redis failure is a 500, not a
//!   panic" wants.
//! * `CronManager::new` only *stores* its `KubeClient`; it never contacts a cluster. So a client
//!   built from a `Config` pointing at an unreachable address is enough, and no production type
//!   had to grow an `Option` for testing.
//!
//! This is compiled into the library rather than gated behind `#[cfg(test)]` because integration
//! tests are separate crates and cannot see another crate's test-only items.

use bb8_redis::{bb8, RedisConnectionManager};
use kube::Client as KubeClient;
use std::sync::Arc;
use tokio::sync::Mutex;

use std::collections::BTreeSet;

use crate::auth::dev::DisabledVerifier;
use crate::auth::layer::AuthLayer;
use crate::auth::Verifier;
use crate::cron::CronManager;
use crate::service::ImmortalService;
use crate::state::{AppState, JwtPublicBytes};

/// A Redis pool that never connects. Checkout returns an error rather than blocking.
pub fn unconnected_redis_pool() -> bb8::Pool<RedisConnectionManager> {
    let manager = RedisConnectionManager::new("redis://127.0.0.1:1")
        .expect("a syntactically valid redis url");
    bb8::Pool::builder()
        // Short, because every checkout against this pool is expected to fail and the default
        // 30s timeout would make the failure-path tests the slowest in the suite.
        .connection_timeout(std::time::Duration::from_millis(50))
        .build_unchecked(manager)
}

/// A pool against a real server, for tests that need one (`IMMORTAL_TEST_REDIS_URL`).
pub async fn redis_pool_from_env() -> Option<bb8::Pool<RedisConnectionManager>> {
    let url = std::env::var("IMMORTAL_TEST_REDIS_URL").ok()?;
    let manager = RedisConnectionManager::new(url).ok()?;
    bb8::Pool::builder().build(manager).await.ok()
}

/// A cron manager with no reachable cluster. Reads and writes of cron state will fail; a test
/// that only needs the routes mounted does not care.
pub async fn offline_cron_manager() -> Arc<Mutex<CronManager>> {
    let config = kube::Config::new(
        "http://127.0.0.1:1"
            .parse()
            .expect("a valid uri"),
    );
    let client = KubeClient::try_from(config).expect("kube client construction is lazy");
    Arc::new(Mutex::new(
        CronManager::new(client)
            .await
            .expect("the scheduler starts in-process"),
    ))
}

/// An `AppState` over the given pool, with an empty signing key and an offline cron manager.
pub async fn test_app_state(pool: bb8::Pool<RedisConnectionManager>) -> AppState {
    let immortal_service = Arc::new(ImmortalService::new(
        pool.clone(),
        offline_cron_manager().await,
    ));
    AppState {
        pub_key: JwtPublicBytes(Vec::new()),
        immortal_service,
        redis: pool,
        without_validation_arguments: (),
    }
}

/// A verifier that accepts every request and grants `admin`: deployment tier 1, "admin mode".
///
/// This is what `IMMORTAL_AUTH_MODE=disabled` with `IMMORTAL_AUTH_DISABLED_ROLES=admin` builds,
/// so route tests run through the stack a tier-1 deployment actually serves.
pub fn admin_verifier() -> Arc<dyn Verifier> {
    let roles = BTreeSet::from(["admin".to_string()]);
    Arc::new(DisabledVerifier::new("default", roles).expect("the admin identity is well formed"))
}

/// The shipped `/api` stack in admin mode, with state, ready for `tower::ServiceExt::oneshot`.
///
/// This goes through the same `api::router_with_auth` the server mounts — layer included — so a
/// test cannot pass against a stack that production does not use.
pub async fn test_router(pool: bb8::Pool<RedisConnectionManager>) -> axum::Router {
    test_router_with_verifier(pool, admin_verifier()).await
}

/// The shipped `/api` stack behind a given verifier, for tests about rejection.
pub async fn test_router_with_verifier(
    pool: bb8::Pool<RedisConnectionManager>,
    verifier: Arc<dyn Verifier>,
) -> axum::Router {
    let state = test_app_state(pool).await;
    crate::api::router_with_auth(AuthLayer::new(verifier)).with_state(state)
}
