use axum::{extract::State, http::StatusCode, Json};
use immortal_lib::immortal::{
    call_version, client_start_workflow_options_version, CallVersion,
    ClientStartWorkflowOptionsVersion,
};

use crate::error::AppError;
use crate::state::AppState;

/// `POST /workflow/run`.
///
/// This used to `println!` the whole deserialized body, which carries the caller's workflow
/// arguments, and then `.unwrap()` the dispatch. The body is deliberately not logged at any
/// level: nothing in the request distinguishes a payload field from a routing field, so the only
/// safe rule is to log the routing fields by name and nothing else. See
/// `docs/http-port-prerequisites.md` item 2.8.
pub async fn run_workflow(
    State(state): State<AppState>,
    Json(workflow_options): Json<ClientStartWorkflowOptionsVersion>,
) -> Result<StatusCode, AppError> {
    match workflow_options.version.as_ref() {
        Some(client_start_workflow_options_version::Version::V1(v1)) => {
            tracing::info!(
                workflow_type = %v1.workflow_type,
                task_queue = %v1.task_queue,
                "starting workflow"
            );
        }
        None => {
            return Err(AppError::BadRequest(
                "workflow options carried no version".to_string(),
            ))
        }
    }

    state
        .immortal_service
        .start_workflow_internal(workflow_options, None)
        .await
        .map_err(|status| {
            tracing::error!("starting workflow failed: {status}");
            AppError::Error(anyhow::anyhow!("{status}"))
        })?;

    Ok(StatusCode::CREATED)
}

/// `POST /activity/run`.
///
/// Dispatches a Call, not an activity — see §6 of `docs/http-port-prerequisites.md` for why the
/// route name is wrong and why renaming it is not a prerequisite.
///
/// Note that `start_activity_internal` waits on the call result with no timeout, so a
/// `call_type` no worker serves pins this request. Returning an error instead of panicking does
/// not change that; the timeout belongs with the call queue.
pub async fn run_activity(
    State(state): State<AppState>,
    Json(call): Json<CallVersion>,
) -> Result<StatusCode, AppError> {
    match call.version.as_ref() {
        Some(call_version::Version::V1(v1)) => {
            tracing::info!(call_type = %v1.call_type, "starting call");
        }
        None => return Err(AppError::BadRequest("call carried no version".to_string())),
    }

    state
        .immortal_service
        .start_activity_internal(call)
        .await
        .map_err(|e| {
            tracing::error!("starting call failed: {e:#}");
            AppError::Error(e)
        })?;

    Ok(StatusCode::CREATED)
}
