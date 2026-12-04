use axum::Router;

use crate::auth::layer::AuthLayer;
use crate::state::AppState;

pub mod v1;

/// The `/api` routes with **no** authentication. Prefer [`router_with_auth`]; this stays public
/// only for tests that mean to drive a handler with no layer in front of it.
pub fn router() -> Router<AppState> {
    Router::new().nest("/v1", v1::router())
}

/// The `/api` routes behind authentication.
///
/// `main` and the tests both compose the stack here, so a route test cannot pass against a
/// stack production does not serve.
///
/// The layer is applied to this router rather than to the whole app deliberately: engine.io is
/// served at `/socket.io`, registered outside this nest, so it does not pass through the layer.
/// The websocket plane is therefore still unauthenticated.
pub fn router_with_auth(auth: AuthLayer) -> Router<AppState> {
    router().layer(auth)
}
