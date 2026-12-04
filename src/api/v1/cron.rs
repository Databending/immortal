use crate::{
    cron::{CronSpec, CronStatus},
    error::AppError,
    state::AppState,
};
use axum::{
    extract::{Path, State},
    response::IntoResponse,
    Json,
};
use uuid::Uuid;

pub async fn get_crons(State(state): State<AppState>) -> impl IntoResponse {
    let crons: Vec<CronSpec>;
    {
        let cron_manager = state.immortal_service.cron_manager.lock().await;
        crons = cron_manager.installed3.iter().map(|f| f.clone()).collect();
    }
    Json(crons)
}

pub async fn get_cron(
    State(state): State<AppState>,
    Path(cron_id): Path<Uuid>,
) -> impl IntoResponse {
    let cron;
    {
        let cron_manager = state.immortal_service.cron_manager.lock().await;
        cron = cron_manager
            .installed3
            .iter()
            .find(|f| f.id == cron_id)
            .cloned();
    }
    Json(cron)
}

pub async fn create_cron(
    State(state): State<AppState>,
    Json(cron): Json<CronSpec>,
) -> Result<Json<()>, AppError> {
    {
        let cron_manager = state.immortal_service.cron_manager.lock().await;
        cron_manager.create_cron(cron).await?;
    }
    Ok(Json(()))
}

/// `PATCH /crons/{id}`.
///
/// The path id is authoritative. It previously bound `Path(_cron_id)` and discarded it, so the
/// cron that got mutated was whichever one the body's `id` named — and the path id is the only
/// thing an access decision in front of this route can scope by. A principal permitted to patch
/// one cron could patch any other by changing a field. See
/// `docs/http-port-prerequisites.md` item 2.4.
pub async fn update_cron(
    State(state): State<AppState>,
    Path(cron_id): Path<Uuid>,
    Json(cron): Json<CronSpec>,
) -> Result<Json<()>, AppError> {
    if cron.id != cron_id {
        // Rejected rather than silently overridden: a caller that sent a different id meant
        // something by it, and guessing which they meant is its own surprise.
        return Err(AppError::BadRequest(format!(
            "cron id in path ({cron_id}) does not match id in body ({})",
            cron.id
        )));
    }
    {
        let cron_manager = state.immortal_service.cron_manager.lock().await;
        // `CronManager::update_cron` falls through an `if let Some(index)` with no `else`, so
        // without this check a patch to a nonexistent cron reports success.
        if !cron_manager.installed3.iter().any(|f| f.id == cron_id) {
            return Err(AppError::NotFound(format!("no cron with id {cron_id}")));
        }
        cron_manager.update_cron(cron).await?;
    }
    Ok(Json(()))
}

pub async fn update_cron_status(
    State(state): State<AppState>,
    Path(cron_id): Path<Uuid>,
    Json(status): Json<CronStatus>,
) -> Result<Json<()>, AppError> {
    {
        let cron_manager = state.immortal_service.cron_manager.lock().await;
        if !cron_manager.installed3.iter().any(|f| f.id == cron_id) {
            return Err(AppError::NotFound(format!("no cron with id {cron_id}")));
        }
        cron_manager.update_cron_status(cron_id, status).await?;
    }
    Ok(Json(()))
}

pub async fn delete_cron(
    State(state): State<AppState>,
    Path(cron_id): Path<Uuid>,
) -> Result<Json<()>, AppError> {
    {
        let cron_manager = state.immortal_service.cron_manager.lock().await;
        cron_manager.delete_cron(cron_id).await?;
    }
    Ok(Json(()))
}
