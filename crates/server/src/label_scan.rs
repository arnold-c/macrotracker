//! Extract a Nutrition Facts draft; only the existing reviewed custom-food API saves it.
use crate::{AppState, ai, ai_key};
use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, State},
    http::StatusCode,
    routing::post,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

const PROMPT: &str = "Read the photographed US or Canadian Nutrition Facts label. Return only JSON: {\"name\":string,\"brand\":string|null,\"serving_quantity\":number,\"serving_unit\":string,\"serving_grams\":number,\"nutrients\":object}. Nutrients are amounts PER LABEL SERVING in the units printed on the label, keyed by the supplied nutrient keys. Omit any nutrient you cannot read. Never infer missing values or convert % daily value into amounts. For energy use kcal, sodium/cholesterol/potassium/calcium/iron and vitamins use their displayed units specified by the keys. If a serving mass in grams is not visible set serving_grams to 0; the user must supply it before saving. Name/brand can be empty if absent. Do not interpret a barcode from the label image.";

#[derive(Deserialize)]
pub struct Request {
    image: String,
}

#[derive(Deserialize, Serialize)]
pub struct Draft {
    name: String,
    brand: Option<String>,
    serving_quantity: f64,
    serving_unit: String,
    serving_grams: f64,
    nutrients: BTreeMap<String, f64>,
}

fn validate(draft: &Draft) -> Result<(), StatusCode> {
    if draft.name.len() > 200
        || draft.brand.as_ref().is_some_and(|b| b.len() > 200)
        || !draft.serving_quantity.is_finite()
        || draft.serving_quantity <= 0.0
        || draft.serving_quantity > 10000.0
        || draft.serving_unit.trim().is_empty()
        || draft.serving_unit.len() > 60
        || !draft.serving_grams.is_finite()
        || !(0.0..=100000.0).contains(&draft.serving_grams)
        || draft.nutrients.len() > 100
        || draft.nutrients.iter().any(|(key, value)| {
            tracker_core::nutrients::by_key(key).is_none()
                || !value.is_finite()
                || *value < 0.0
                || *value > 1_000_000.0
        })
    {
        return Err(StatusCode::BAD_GATEWAY);
    }
    Ok(())
}

pub async fn scan(
    State(_state): State<AppState>,
    Json(request): Json<Request>,
) -> Result<Json<Draft>, StatusCode> {
    ai::image_parts(&request.image)?;
    let active = ai_key::current().ok_or(StatusCode::SERVICE_UNAVAILABLE)?;
    let keys = tracker_core::nutrients::NUTRIENTS
        .iter()
        .map(|n| format!("{} ({} {})", n.key, n.name, n.unit.symbol()))
        .collect::<Vec<_>>()
        .join(", ");
    let draft: Draft = ai::complete(
        PROMPT,
        &format!("Allowed nutrient keys and units: {keys}"),
        Some(&request.image),
        &active,
        &ai::endpoint(&active),
    )
    .await?;
    validate(&draft)?;
    ai_key::used(&active.id);
    Ok(Json(draft))
}

pub fn route() -> Router<AppState> {
    Router::new()
        .route("/api/v1/label-scan", post(scan))
        .layer(DefaultBodyLimit::max(8_100_000))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_unknown_nutrients_and_missing_mass_is_allowed_for_review() {
        let mut draft = Draft {
            name: "Bread".into(),
            brand: None,
            serving_quantity: 1.0,
            serving_unit: "slice".into(),
            serving_grams: 0.0,
            nutrients: BTreeMap::new(),
        };
        assert!(validate(&draft).is_ok());
        draft.nutrients.insert("fiction".into(), 10.0);
        assert!(validate(&draft).is_err());
    }
}
