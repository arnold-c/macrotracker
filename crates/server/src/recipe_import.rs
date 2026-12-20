//! Import proposals only: catalogue matching is read-only and the user enters
//! cooked yield and reviews every ingredient before creating a recipe.
use crate::AppState;
use crate::food_api::Food;
use crate::{Owner, ai, outbound};
use axum::{Json, Router, extract::DefaultBodyLimit, http::StatusCode, routing::post};
use regex::Regex;
use serde::{Deserialize, Serialize};
use tracker_db::foods;

const PROMPT: &str = "Extract only the recipe shown in the supplied page or photograph. Return JSON {\"name\":string,\"servings\":number,\"ingredients\":[{\"text\":string,\"search\":string,\"grams\":number}]}. text is the original ingredient with amount; search is a short, specific catalogue food name (no amounts); grams is the ingredient weight only when explicitly stated in grams, otherwise 0. Never infer weights from volume, counts or densities. Use servings=0 if unknown. Ignore unrelated recipes, ads and instructions. No explanations.";

#[derive(Deserialize)]
pub(crate) struct ModelRecipe {
    pub(crate) name: String,
    pub(crate) servings: f64,
    pub(crate) ingredients: Vec<ModelIngredient>,
}
#[derive(Deserialize)]
pub(crate) struct ModelIngredient {
    pub(crate) text: String,
    pub(crate) search: String,
    pub(crate) grams: f64,
    #[serde(default)]
    pub(crate) measure: Option<Measure>,
    /// A USDA FoodData Central ID supplied by a structured source, offered as
    /// the first match. Never read from model output.
    #[serde(skip)]
    pub(crate) usda_id: Option<String>,
}

/// An amount in the unit the source recorded. Review converts it with the
/// matched food's own portions; no mass is inferred here.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
pub(crate) struct Measure {
    pub(crate) amount: f64,
    pub(crate) unit: String,
}

impl Measure {
    fn valid(&self) -> bool {
        self.amount.is_finite()
            && self.amount > 0.0
            && self.amount <= 100000.0
            && !self.unit.trim().is_empty()
            && self.unit.len() <= 40
    }
}

#[derive(Serialize)]
pub struct IngredientProposal {
    text: String,
    search: String,
    grams: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    measure: Option<Measure>,
    /// The mass already reviewed for this unchanged line in a saved recipe.
    #[serde(skip_serializing_if = "Option::is_none")]
    reviewed_grams: Option<f64>,
    matches: Vec<Food>,
}

/// An ingredient line as reviewed and saved in an existing recipe.
pub(crate) struct Reviewed {
    pub(crate) text: String,
    pub(crate) food: Food,
    pub(crate) grams: f64,
}

impl Proposal {
    /// Keep the reviewed food and mass of source lines whose text is
    /// unchanged. Returns the reviewed lines the source no longer has.
    pub(crate) fn carry_over(&mut self, reviewed: Vec<Reviewed>) -> Vec<String> {
        let mut remaining = reviewed;
        for item in &mut self.ingredients {
            if let Some(index) = remaining.iter().position(|r| r.text == item.text) {
                let line = remaining.remove(index);
                item.matches.retain(|food| food.id != line.food.id);
                item.matches.insert(0, line.food);
                item.reviewed_grams = Some(line.grams);
            }
        }
        remaining.into_iter().map(|line| line.text).collect()
    }
}
#[derive(Serialize)]
pub struct Proposal {
    name: String,
    servings: f64,
    ingredients: Vec<IngredientProposal>,
}

fn validate(recipe: &ModelRecipe) -> Result<(), StatusCode> {
    if recipe.name.trim().is_empty()
        || recipe.name.len() > 200
        || !recipe.servings.is_finite()
        || !(0.0..=10000.0).contains(&recipe.servings)
        || recipe.ingredients.is_empty()
        || recipe.ingredients.len() > 100
        || recipe.ingredients.iter().any(|item| {
            item.text.trim().is_empty()
                || item.text.len() > 500
                || item.search.trim().is_empty()
                || item.search.len() > 200
                || !item.grams.is_finite()
                || !(0.0..=100000.0).contains(&item.grams)
                || item.measure.as_ref().is_some_and(|m| !m.valid())
        })
    {
        return Err(StatusCode::BAD_GATEWAY);
    }
    Ok(())
}

pub(crate) async fn match_recipe(
    state: Owner,
    recipe: ModelRecipe,
) -> Result<Proposal, StatusCode> {
    validate(&recipe)?;
    let proposal = state
        .db(move |conn, user_id| {
            let ingredients = recipe
                .ingredients
                .into_iter()
                .map(|item| {
                    let groups = foods::search_groups(
                        conn,
                        &foods::SearchQuery::new(user_id, &item.search, 5),
                    )?;
                    let usda = match &item.usda_id {
                        Some(id) => foods::usda_food(conn, id)?,
                        None => None,
                    };
                    let first = usda.as_ref().map(|food| food.id.clone());
                    let searched = groups
                        .custom
                        .into_iter()
                        .chain(groups.common)
                        .chain(groups.branded)
                        .filter(|food| first.as_ref() != Some(&food.id));
                    let matches = usda.into_iter().chain(searched).map(Food::from).collect();
                    Ok(IngredientProposal {
                        text: item.text,
                        search: item.search,
                        grams: item.grams,
                        measure: item.measure,
                        reviewed_grams: None,
                        matches,
                    })
                })
                .collect::<tracker_db::rusqlite::Result<Vec<_>>>()?;
            Ok(Proposal {
                name: recipe.name,
                servings: recipe.servings,
                ingredients,
            })
        })
        .await?;
    Ok(proposal)
}

fn recipe_node(value: &serde_json::Value) -> Option<&serde_json::Value> {
    match value {
        serde_json::Value::Array(items) => items.iter().find_map(recipe_node),
        serde_json::Value::Object(map) => {
            let kind = map.get("@type").or_else(|| map.get("type"));
            let is_recipe = kind.is_some_and(|kind| match kind {
                serde_json::Value::String(s) => s == "Recipe" || s.ends_with("/Recipe"),
                serde_json::Value::Array(items) => items.iter().any(|v| {
                    v.as_str()
                        .is_some_and(|s| s == "Recipe" || s.ends_with("/Recipe"))
                }),
                _ => false,
            });
            if is_recipe {
                return Some(value);
            }
            map.get("@graph").and_then(recipe_node)
        }
        _ => None,
    }
}

fn ingredient_from_text(text: &str) -> ModelIngredient {
    // Search without the common quantity/unit prefix; never interpret cups as grams.
    let prefix = Regex::new(r"(?i)^\s*(?:\d+(?:[.,]\d+)?|[¼½¾⅓⅔⅛]|\d+\s*/\s*\d+)(?:\s+(?:to\s+)?(?:\d+(?:[.,]\d+)?|[¼½¾⅓⅔⅛]|\d+\s*/\s*\d+))?\s*(?:g|grams?|kg|oz|ounces?|ml|cups?|tbsp|tablespoons?|tsp|teaspoons?|lbs?|pounds?|cloves?|slices?|cans?|pieces?)?\s*(?:of\s+)?").unwrap();
    let search = prefix.replace(text, "").trim().to_string();
    let grams_pattern = Regex::new(r"(?i)^\s*(\d+(?:\.\d+)?)\s*(g|grams?|kg)\b").unwrap();
    let grams = grams_pattern
        .captures(text)
        .and_then(|m| {
            let amount = m[1].parse::<f64>().ok()?;
            Some(if m[2].eq_ignore_ascii_case("kg") {
                amount * 1000.0
            } else {
                amount
            })
        })
        .unwrap_or(0.0);
    ModelIngredient {
        text: text.into(),
        search: if search.is_empty() {
            text.into()
        } else {
            search
        },
        grams,
        measure: None,
        usda_id: None,
    }
}

fn jsonld_recipe(html: &str) -> Option<ModelRecipe> {
    let scripts = Regex::new(
        r#"(?is)<script\b[^>]*\btype\s*=\s*['"]?application/ld\+json['"]?[^>]*>(.*?)</script\s*>"#,
    )
    .unwrap();
    for script in scripts.captures_iter(html) {
        let Ok(value) = serde_json::from_str::<serde_json::Value>(&script[1]) else {
            continue;
        };
        let Some(node) = recipe_node(&value) else {
            continue;
        };
        let Some(name) = node.get("name").and_then(|v| v.as_str()) else {
            continue;
        };
        let Some(items) = node.get("recipeIngredient").and_then(|v| v.as_array()) else {
            continue;
        };
        let ingredients = items
            .iter()
            .filter_map(|v| v.as_str())
            .map(ingredient_from_text)
            .collect();
        let yield_text = node
            .get("recipeYield")
            .and_then(|v| v.as_str())
            .map(str::to_string)
            .or_else(|| {
                node.get("recipeYield")
                    .and_then(|v| v.as_array())
                    .and_then(|a| a.first())
                    .and_then(|v| v.as_str())
                    .map(str::to_string)
            });
        let servings = yield_text
            .as_deref()
            .and_then(|s| Regex::new(r"\d+(?:\.\d+)?").unwrap().find(s))
            .and_then(|m| m.as_str().parse().ok())
            .unwrap_or(0.0);
        return Some(ModelRecipe {
            name: name.into(),
            servings,
            ingredients,
        });
    }
    None
}

#[derive(Deserialize)]
pub struct UrlRequest {
    url: String,
}

async fn fetch_page(raw: &str) -> Result<String, StatusCode> {
    let url = reqwest::Url::parse(raw).map_err(|_| StatusCode::BAD_REQUEST)?;
    if url.scheme() != "https"
        || url.username() != ""
        || url.password().is_some()
        || url.port_or_known_default() != Some(443)
        || raw.len() > 2048
    {
        return Err(StatusCode::BAD_REQUEST);
    }
    let host = url.host_str().ok_or(StatusCode::BAD_REQUEST)?;
    let addresses = outbound::resolve_public(host, 443).await?;
    let response = outbound::pinned_client(host, &addresses)?
        .get(url)
        .send()
        .await
        .map_err(|_| StatusCode::BAD_GATEWAY)?;
    if !response.status().is_success()
        || !response
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v.to_ascii_lowercase().starts_with("text/html"))
    {
        return Err(StatusCode::BAD_GATEWAY);
    }
    let bytes = outbound::read_limited(response, 1_000_000).await?;
    String::from_utf8(bytes).map_err(|_| StatusCode::BAD_GATEWAY)
}

pub async fn from_url(
    state: Owner,
    Json(request): Json<UrlRequest>,
) -> Result<Json<Proposal>, StatusCode> {
    let html = fetch_page(&request.url).await?;
    if let Some(recipe) = jsonld_recipe(&html) {
        if validate(&recipe).is_ok() {
            return match_recipe(state, recipe).await.map(Json);
        }
    }
    let stripped = Regex::new(r"(?is)<(?:script|style)\b[^>]*>.*?</(?:script|style)\s*>|<[^>]+>")
        .unwrap()
        .replace_all(&html, " ");
    let plain = stripped.split_whitespace().collect::<Vec<_>>().join(" ");
    let recipe = ai::request(
        "recipe_url",
        ai::RequestInput::Text {
            prompt: PROMPT,
            text: &plain.chars().take(30000).collect::<String>(),
            image: None,
        },
        |value| {
            if (|recipe| validate(recipe).is_ok())(value) {
                Ok(())
            } else {
                Err("invalid_proposal")
            }
        },
    )
    .await
    .result?;
    match_recipe(state, recipe).await.map(Json)
}

pub fn url_route() -> Router<AppState> {
    Router::new().route("/api/v1/recipes/import-url", post(from_url))
}

#[derive(Deserialize)]
pub struct PhotoRequest {
    image: String,
}

pub async fn from_photo(
    state: Owner,
    Json(request): Json<PhotoRequest>,
) -> Result<Json<Proposal>, StatusCode> {
    ai::image_parts(&request.image)?;
    let recipe = ai::request(
        "recipe_photo",
        ai::RequestInput::Text {
            prompt: PROMPT,
            text: "Read this single cookbook recipe page.",
            image: Some(&request.image),
        },
        |value| {
            if (|recipe| validate(recipe).is_ok())(value) {
                Ok(())
            } else {
                Err("invalid_proposal")
            }
        },
    )
    .await
    .result?;
    match_recipe(state, recipe).await.map(Json)
}

pub fn photo_route() -> Router<AppState> {
    Router::new()
        .route("/api/v1/recipes/import-photo", post(from_photo))
        .layer(DefaultBodyLimit::max(8_100_000))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_graph_recipe_without_ai_and_does_not_infer_cup_mass() {
        let html = r#"<script type="application/ld+json">{"@graph":[{"@type":"WebPage"},{"@type":["Thing","Recipe"],"name":"Soup","recipeYield":"4 servings","recipeIngredient":["2 cups carrots","150 g potatoes"]}]}</script>"#;
        let recipe = jsonld_recipe(html).unwrap();
        assert_eq!(recipe.name, "Soup");
        assert_eq!(recipe.servings, 4.0);
        assert_eq!(recipe.ingredients[0].search, "carrots");
        assert_eq!(recipe.ingredients[0].grams, 0.0);
        assert_eq!(recipe.ingredients[1].search, "potatoes");
        assert_eq!(recipe.ingredients[1].grams, 150.0);
    }
    #[test]
    fn accepts_recorded_units_but_rejects_invalid_measures() {
        let recipe = |amount: f64, unit: &str| ModelRecipe {
            name: "Soup".into(),
            servings: 2.0,
            ingredients: vec![ModelIngredient {
                text: "1 cup carrots".into(),
                search: "carrots".into(),
                grams: 0.0,
                measure: Some(Measure {
                    amount,
                    unit: unit.into(),
                }),
                usda_id: None,
            }],
        };
        assert!(validate(&recipe(1.0, "cup")).is_ok());
        for (amount, unit) in [(0.0, "cup"), (f64::NAN, "cup"), (1.0, " ")] {
            assert!(validate(&recipe(amount, unit)).is_err());
        }
        assert!(validate(&recipe(1.0, &"x".repeat(41))).is_err());
    }
    #[test]
    fn rejects_bad_proposals() {
        assert!(
            validate(&ModelRecipe {
                name: "x".into(),
                servings: 0.0,
                ingredients: vec![]
            })
            .is_err()
        );
    }
}
