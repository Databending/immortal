//! The auth layer, driven over a throwaway router. It is not installed in the real one.

use std::collections::BTreeSet;
use std::sync::Arc;

use axum::body::Body;
use axum::http::request::Parts;
use axum::http::{Request, StatusCode};
use axum::routing::get;
use axum::Router;
use immortal::auth::dev::StaticTokenVerifier;
use immortal::auth::layer::AuthLayer;
use immortal::auth::{AuthError, Identity, PrincipalKind, Verifier};
use tower::ServiceExt;

struct Unavailable;

#[async_trait::async_trait]
impl Verifier for Unavailable {
    async fn verify(&self, _: &Parts) -> Result<Identity, AuthError> {
        Err(AuthError::ProviderUnavailable)
    }
    fn describe(&self) -> &'static str {
        "always unavailable"
    }
}

fn app(verifier: Arc<dyn Verifier>) -> Router {
    Router::new()
        .route("/whoami", get(|id: Identity| async move { id.subject }))
        .route("/bare", get(|| async { "ok" }))
        .layer(AuthLayer::new(verifier))
}

fn static_app() -> Router {
    let id = Identity::new("iss", "alice", "default", PrincipalKind::User, BTreeSet::new()).unwrap();
    app(Arc::new(StaticTokenVerifier::new().with_token("good", id)))
}

async fn call(app: Router, auth: Option<&str>) -> (StatusCode, String) {
    let mut req = Request::builder().uri("/whoami");
    if let Some(a) = auth {
        req = req.header("authorization", a);
    }
    let res = app.oneshot(req.body(Body::empty()).unwrap()).await.unwrap();
    let status = res.status();
    let bytes = axum::body::to_bytes(res.into_body(), 1 << 16).await.unwrap();
    (status, String::from_utf8_lossy(&bytes).into_owned())
}

#[tokio::test]
async fn a_valid_token_reaches_the_handler_with_its_identity() {
    let (status, body) = call(static_app(), Some("Bearer good")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, "alice");
}

#[tokio::test]
async fn a_missing_credential_is_401() {
    assert_eq!(call(static_app(), None).await.0, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn a_wrong_token_is_401() {
    assert_eq!(call(static_app(), Some("Bearer bad")).await.0, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn provider_unavailable_is_503_not_401() {
    let (status, body) = call(app(Arc::new(Unavailable)), Some("Bearer x")).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert!(body.contains("identity provider unavailable"));
}

#[tokio::test]
async fn the_401_body_gives_no_reason() {
    let (_, missing) = call(static_app(), None).await;
    let (_, wrong) = call(static_app(), Some("Bearer bad")).await;
    let (_, scheme) = call(static_app(), Some("Basic abc")).await;
    for body in [&missing, &wrong, &scheme] {
        assert!(body.contains("invalid credentials"), "{body}");
        for leak in ["credential presented", "malformed", "Bearer", "expired", "scheme"] {
            assert!(!body.contains(leak), "body leaks {leak:?}: {body}");
        }
    }
    assert_eq!(missing, wrong);
    assert_eq!(wrong, scheme);
}

#[tokio::test]
async fn the_extractor_is_403_when_no_layer_ran() {
    let app = Router::new().route("/whoami", get(|id: Identity| async move { id.subject }));
    assert_eq!(call(app, None).await.0, StatusCode::FORBIDDEN);
}
