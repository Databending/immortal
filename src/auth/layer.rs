//! The authentication tower layer.
//!
//! [`AuthLayer`] runs a [`Verifier`] against every request that reaches it. On success it puts
//! the [`Identity`] in the request extensions; on failure it answers without calling the inner
//! service. It does authentication only. There is deliberately no authorization here and no
//! mechanism that tries to guarantee every route is covered (RC1 in
//! `docs/reviews/auth-plan/consolidated_review_report.md` is still open).
//!
//! The layer is self-contained: it assumes nothing about which routes it wraps. It is installed
//! on the nested `/api` router alone, by [`crate::api::router_with_auth`], so that engine.io
//! traffic — served at `/socket.io`, outside `.nest("/api")` — never passes through it. That also
//! means the websocket plane is not authenticated.
//!
//! Remember that `axum::Router::layer` wraps only the routes registered before the call.

use std::convert::Infallible;
use std::sync::Arc;
use std::task::{Context, Poll};

use axum::body::Body;
use axum::extract::FromRequestParts;
use axum::http::request::Parts;
use axum::http::{header, HeaderValue, Request, StatusCode};
use axum::response::{IntoResponse, Response};
use futures::future::BoxFuture;
use tower::{Layer, Service};

use super::{AuthError, Identity, Verifier};
use crate::error::AppError;

/// Wraps a service so every request must present a credential the verifier accepts.
#[derive(Clone)]
pub struct AuthLayer {
    verifier: Arc<dyn Verifier>,
}

impl AuthLayer {
    pub fn new(verifier: Arc<dyn Verifier>) -> Self {
        Self { verifier }
    }
}

impl From<Box<dyn Verifier>> for AuthLayer {
    fn from(verifier: Box<dyn Verifier>) -> Self {
        Self::new(Arc::from(verifier))
    }
}

impl<S> Layer<S> for AuthLayer {
    type Service = AuthService<S>;

    fn layer(&self, inner: S) -> Self::Service {
        AuthService {
            inner,
            verifier: self.verifier.clone(),
        }
    }
}

#[derive(Clone)]
pub struct AuthService<S> {
    inner: S,
    verifier: Arc<dyn Verifier>,
}

/// The response for a failed verification.
///
/// Built from `AppError` so every error body in the service has one shape. Neither variant
/// carries detail: `AuthError`'s `Display` text names which part of a token was wrong, and
/// putting that in a response would make it an oracle. It is logged at `debug` instead.
fn rejection(error: &AuthError) -> Response {
    let mut response = if error.is_unavailable() {
        AppError::ServiceUnavailable(error.public_message()).into_response()
    } else {
        AppError::Unauthorized.into_response()
    };
    if response.status() == StatusCode::UNAUTHORIZED {
        // RFC 7235: a 401 says how to authenticate.
        response
            .headers_mut()
            .insert(header::WWW_AUTHENTICATE, HeaderValue::from_static("Bearer"));
    }
    response
}

impl<S> Service<Request<Body>> for AuthService<S>
where
    S: Service<Request<Body>, Response = Response, Error = Infallible> + Clone + Send + 'static,
    S::Future: Send + 'static,
{
    type Response = Response;
    type Error = Infallible;
    type Future = BoxFuture<'static, Result<Response, Infallible>>;

    fn poll_ready(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        self.inner.poll_ready(cx)
    }

    fn call(&mut self, request: Request<Body>) -> Self::Future {
        // Take the instance that was polled ready and leave a fresh clone behind.
        let clone = self.inner.clone();
        let mut inner = std::mem::replace(&mut self.inner, clone);
        let verifier = self.verifier.clone();

        Box::pin(async move {
            let (mut parts, body) = request.into_parts();
            match verifier.verify(&parts).await {
                Ok(identity) => {
                    parts.extensions.insert(identity);
                    inner.call(Request::from_parts(parts, body)).await
                }
                Err(error) => {
                    tracing::debug!(%error, "request rejected by authentication");
                    Ok(rejection(&error))
                }
            }
        })
    }
}

/// Lets a handler take `identity: Identity`. Absent means the route is not behind [`AuthLayer`],
/// which is answered `403` rather than a panic.
impl<S: Send + Sync> FromRequestParts<S> for Identity {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        parts
            .extensions
            .get::<Identity>()
            .cloned()
            .ok_or(AppError::Forbidden)
    }
}
