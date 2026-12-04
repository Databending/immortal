//! Route-level tests against the shipped router.
//!
//! These are the first tests in the repository that issue a request to a handler. They exist
//! because every acceptance criterion in `docs/http-port-prerequisites.md` describes a request
//! and a response, and until the library target landed the crate could not express one.
//!
//! The router here is `api::router()` — the same one `main` mounts — so a test cannot pass
//! against a router production does not use. No socket is bound: `tower::ServiceExt::oneshot`
//! drives the `Router` directly.

use std::sync::Arc;

use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use immortal::auth::dev::StaticTokenVerifier;
use immortal::testing::{test_router, test_router_with_verifier, unconnected_redis_pool};
use tower::ServiceExt;

/// The shipped stack authenticates before it dispatches.
///
/// Admin mode accepts every request, so no other test in this file would notice if the layer
/// were dropped from `api::router_with_auth`. This one puts a verifier that accepts nothing
/// behind the same composition and asserts a real route answers `401` without reaching its
/// handler. `logging_metrics_route_is_reachable` asserts the same route answers `200` in admin
/// mode, so what differs between them is the credential and not the route.
#[tokio::test]
async fn the_shipped_router_authenticates_before_dispatch() {
    let app = test_router_with_verifier(
        unconnected_redis_pool(),
        Arc::new(StaticTokenVerifier::new()),
    )
    .await;

    let response = app
        .oneshot(
            Request::builder()
                .uri("/v1/logging/metrics")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
    // RFC 7235: a 401 has to say how to authenticate.
    assert_eq!(
        response.headers().get(header::WWW_AUTHENTICATE).unwrap(),
        "Bearer"
    );
}

/// The harness itself: the router builds, mounts `/v1`, and dispatches to a handler.
///
/// `GET /v1/logging/metrics` is the right route for this because its handler takes no `State`
/// and touches no Redis, so a pass means the router and the `AppState` seam work and nothing
/// else is being tested.
#[tokio::test]
async fn logging_metrics_route_is_reachable() {
    let app = test_router(unconnected_redis_pool()).await;

    let response = app
        .oneshot(
            Request::builder()
                .uri("/v1/logging/metrics")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
}

/// An unknown path is a 404 rather than a panic or a hang — a second check that dispatch is real.
#[tokio::test]
async fn unknown_route_is_not_found() {
    let app = test_router(unconnected_redis_pool()).await;

    let response = app
        .oneshot(
            Request::builder()
                .uri("/v1/no-such-route")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::NOT_FOUND);
}

/// Item 2.2: a handler that cannot reach Redis answers with a status.
///
/// `get_history` used to `.unwrap()` the connection checkout, so against an unconnected pool it
/// panicked the request task and the client saw a dropped connection rather than a `500`.
#[tokio::test]
async fn history_route_reports_redis_failure_as_500() {
    let app = test_router(unconnected_redis_pool()).await;

    let response = app
        .oneshot(
            Request::builder()
                .uri("/v1/history")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
}

/// Item 2.4: the path id is authoritative on `PATCH /crons/{id}`.
///
/// The handler used to bind `Path(_cron_id)` and discard it, mutating whichever cron the body's
/// `id` named — so a principal scoped to one cron could patch another. A mismatch is now a
/// `400`, which this asserts without a reachable cron store: the check runs before any lookup.
///
/// The body is built from the real `CronSpec` rather than hand-written JSON, so a change to the
/// type fails this at compile time instead of silently turning it into a 422 that would pass for
/// the wrong reason.
#[tokio::test]
async fn patching_a_cron_rejects_a_body_id_that_contradicts_the_path() {
    use immortal::cron::{CronJob, CronSpec, CronStatus};
    use immortal_lib::immortal::{
        client_start_workflow_options_version::Version, ClientStartWorkflowOptionsV1,
    };
    use uuid::Uuid;

    let path_id = Uuid::new_v4();
    let body_id = Uuid::new_v4();
    assert_ne!(path_id, body_id);

    let spec = CronSpec {
        id: body_id,
        label: "a-cron".to_string(),
        description: None,
        status: CronStatus::Running,
        schedule: "0 * * * * *".to_string(),
        job: CronJob::Workflow(Version::V1(ClientStartWorkflowOptionsV1 {
            workflow_type: "w".to_string(),
            task_queue: "q".to_string(),
            ..Default::default()
        })),
    };

    let app = test_router(unconnected_redis_pool()).await;
    let response = app
        .oneshot(
            Request::builder()
                .method("PATCH")
                .uri(format!("/v1/crons/{path_id}"))
                .header("content-type", "application/json")
                .body(Body::from(serde_json::to_vec(&spec).unwrap()))
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(
        response.status(),
        StatusCode::BAD_REQUEST,
        "a path/body id mismatch must be refused, not silently retargeted"
    );
}

/// Item 2.6: a set-valued log filter is refused rather than answered with an empty page.
///
/// `POST /logs` and `/logs/v2` used to return `200` with no logs for a `Worker` filter, because
/// the non-`Workflow` arms of `fetch_log_history_from_redis` are a commented-out body and an
/// empty match arm. An empty success for a request shape the route does not implement is
/// indistinguishable from "no logs" and, under a policy, from a denial.
#[tokio::test]
async fn set_valued_log_filter_is_refused_on_both_log_routes() {
    for uri in ["/v1/logs", "/v1/logs/v2"] {
        let app = test_router(unconnected_redis_pool()).await;
        let response = app
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri(uri)
                    .header("content-type", "application/json")
                    .body(Body::from(
                        r#"{"fetch_type":{"type":"Worker","spec":["w1"]}}"#,
                    ))
                    .unwrap(),
            )
            .await
            .unwrap();

        assert_eq!(
            response.status(),
            StatusCode::BAD_REQUEST,
            "{uri} must refuse a Worker filter, not answer with an empty page"
        );
    }
}

/// Item 2.6: `FetchLogs::TaskQueue` no longer exists, so naming it is an unknown variant.
///
/// It was a no-op in both producers — a subscriber joined a room nothing emitted into — and its
/// room id collided with `Worker`'s. Deleting it removes both defects by construction; this is
/// the regression test for the deletion.
#[tokio::test]
async fn task_queue_log_filter_is_not_a_known_variant() {
    let app = test_router(unconnected_redis_pool()).await;
    let response = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/v1/logs")
                .header("content-type", "application/json")
                .body(Body::from(
                    r#"{"fetch_type":{"type":"TaskQueue","spec":["q1"]}}"#,
                ))
                .unwrap(),
        )
        .await
        .unwrap();

    assert!(
        response.status().is_client_error(),
        "a deleted variant must not deserialize; got {}",
        response.status()
    );
}

/// Item 2.3: a raw Redis key is no longer accepted.
///
/// `GET /history/blob?path=<key>` passed the caller's string straight to `GET`, so the check and
/// the effect were the same untrusted input and any blob in the instance was readable. The
/// request shape no longer exists.
#[tokio::test]
async fn blob_route_rejects_a_raw_redis_key() {
    let app = test_router(unconnected_redis_pool()).await;
    let response = app
        .oneshot(
            Request::builder()
                .uri("/v1/history/blob?path=immortal:history:workflow:other:output")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert!(
        response.status().is_client_error(),
        "a bare `path` must not be accepted; got {}",
        response.status()
    );
}

/// Item 2.3: each field arm is total over the parameters it needs.
///
/// `workflow_arg` without an `index` would otherwise build a key with an empty segment.
#[tokio::test]
async fn blob_route_requires_the_companion_parameter_for_its_field() {
    let workflow_id = uuid::Uuid::new_v4();
    let app = test_router(unconnected_redis_pool()).await;
    let response = app
        .oneshot(
            Request::builder()
                .uri(format!(
                    "/v1/history/blob?workflow_id={workflow_id}&field=workflow_arg"
                ))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
}

/// Item 2.3: `activity_output` is not a field, because nothing writes that key.
///
/// The superseded draft of this work listed "activity output" among the four shapes. It is only
/// ever deleted, never written — `activity_input` is the one that reaches a client. An arm for it
/// would have been permanently null while activity input became unfetchable, and no test of the
/// happy path would have caught it.
#[tokio::test]
async fn blob_route_has_no_activity_output_field() {
    let workflow_id = uuid::Uuid::new_v4();
    let app = test_router(unconnected_redis_pool()).await;
    let response = app
        .oneshot(
            Request::builder()
                .uri(format!(
                    "/v1/history/blob?workflow_id={workflow_id}&field=activity_output&activity_id=a"
                ))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();

    assert!(
        response.status().is_client_error(),
        "activity_output must not be a recognised field; got {}",
        response.status()
    );
}
