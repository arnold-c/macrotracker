//! Entry-scoped recipe editing, separate from Library recipe updates.
use crate::Owner;
use crate::request_context::no_content_or_not_found;
use axum::{Json, extract::Path, http::StatusCode};
use serde::Deserialize;
use tracker_db::diary_recipes::{self, DiaryRecipe, IngredientChange};

pub async fn get(state: Owner, Path(id): Path<String>) -> Result<Json<DiaryRecipe>, StatusCode> {
    state
        .db(move |conn, user| diary_recipes::get(conn, user, &id))
        .await?
        .map(Json)
        .ok_or(StatusCode::NOT_FOUND)
}

#[derive(Deserialize)]
pub struct Changes {
    ingredients: Vec<IngredientChange>,
}

pub async fn save(
    state: Owner,
    Path(id): Path<String>,
    Json(changes): Json<Changes>,
) -> Result<StatusCode, StatusCode> {
    no_content_or_not_found(
        state
            .db(move |conn, user| diary_recipes::save(conn, user, &id, &changes.ingredients))
            .await?,
    )
}
