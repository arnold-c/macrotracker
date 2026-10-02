//! Entry-scoped recipe editing, separate from Library recipe updates.
use crate::request_context::OwnerState as State;
use crate::{AppState, with_db};
use axum::{Json, extract::Path, http::StatusCode};
use serde::Deserialize;
use tracker_db::diary_recipes::{self, DiaryRecipe, IngredientChange};

pub async fn get(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<DiaryRecipe>, StatusCode> {
    let user = state.user_id.clone();
    with_db(state, move |conn| diary_recipes::get(conn, &user, &id))
        .await?
        .map(Json)
        .ok_or(StatusCode::NOT_FOUND)
}

#[derive(Deserialize)]
pub struct Changes {
    ingredients: Vec<IngredientChange>,
}

pub async fn save(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(changes): Json<Changes>,
) -> Result<StatusCode, StatusCode> {
    let user = state.user_id.clone();
    if with_db(state, move |conn| {
        diary_recipes::save(conn, &user, &id, &changes.ingredients)
    })
    .await?
    {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(StatusCode::NOT_FOUND)
    }
}
