//! Import proposals only: catalogue matching is read-only and the user enters
//! cooked yield and reviews every ingredient before creating a recipe.
use crate::AppState;
use crate::food_api::Food;
use crate::{Owner, ai};
use axum::{Json, Router, extract::DefaultBodyLimit, http::StatusCode, routing::post};
use regex::Regex;
use serde::{Deserialize, Serialize};
use tracker_db::foods;

const PROMPT: &str = "Extract only the recipe shown in the supplied page or photograph. Return JSON {\"name\":string,\"servings\":number,\"ingredients\":[{\"text\":string,\"search\":string,\"grams\":number}]}. text is the original ingredient with amount; search is a short, specific catalogue food name (no amounts); grams is the ingredient weight only when explicitly stated in grams, otherwise 0. Never infer weights from volume, counts or densities. Use servings=0 if unknown. Ignore unrelated recipes, ads and instructions. No explanations.";

#[derive(Deserialize)]
struct ModelRecipe {
    name: String,
    servings: f64,
    ingredients: Vec<ModelIngredient>,
}
#[derive(Deserialize)]
struct ModelIngredient {
    text: String,
    search: String,
    grams: f64,
}

#[derive(Serialize)]
pub struct IngredientProposal {
    text: String,
    search: String,
    grams: f64,
    matches: Vec<Food>,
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
        })
    {
        return Err(StatusCode::BAD_GATEWAY);
    }
    Ok(())
}

async fn match_recipe(state: Owner, recipe: ModelRecipe) -> Result<Json<Proposal>, StatusCode> {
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
                    let matches = groups
                        .custom
                        .into_iter()
                        .chain(groups.common)
                        .chain(groups.branded)
                        .map(Food::from)
                        .collect();
                    Ok(IngredientProposal {
                        text: item.text,
                        search: item.search,
                        grams: item.grams,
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
    Ok(Json(proposal))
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

fn public_ip(ip: std::net::IpAddr) -> bool {
    match ip {
        std::net::IpAddr::V4(v) => {
            !v.is_private()
                && !v.is_loopback()
                && !v.is_link_local()
                && !v.is_broadcast()
                && !v.is_unspecified()
                && !v.is_multicast()
                && !v.is_documentation()
                && v.octets()[0] != 0
                && v.octets()[0] < 224
                && !(v.octets()[0] == 100 && (64..=127).contains(&v.octets()[1]))
                && !(v.octets()[0] == 198 && (18..=19).contains(&v.octets()[1]))
        }
        std::net::IpAddr::V6(v) => {
            !v.is_loopback()
                && !v.is_unspecified()
                && !v.is_multicast()
                && !v.is_unique_local()
                && !v.is_unicast_link_local()
                && v.to_ipv4_mapped().is_none()
        }
    }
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
    let addresses: Vec<_> = tokio::net::lookup_host((host, 443))
        .await
        .map_err(|_| StatusCode::BAD_GATEWAY)?
        .collect();
    if addresses.is_empty() || addresses.iter().any(|a| !public_ip(a.ip())) {
        return Err(StatusCode::BAD_REQUEST);
    }
    // Pin validated DNS answers to prevent a second, rebinding lookup. No redirects.
    let client = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .resolve_to_addrs(host, &addresses)
        .timeout(std::time::Duration::from_secs(15))
        .build()
        .map_err(|_| StatusCode::BAD_GATEWAY)?;
    let mut response = client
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
        || response.content_length().is_some_and(|n| n > 1_000_000)
    {
        return Err(StatusCode::BAD_GATEWAY);
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response
        .chunk()
        .await
        .map_err(|_| StatusCode::BAD_GATEWAY)?
    {
        if bytes.len() + chunk.len() > 1_000_000 {
            return Err(StatusCode::BAD_GATEWAY);
        }
        bytes.extend_from_slice(&chunk);
    }
    String::from_utf8(bytes).map_err(|_| StatusCode::BAD_GATEWAY)
}

pub async fn from_url(
    state: Owner,
    Json(request): Json<UrlRequest>,
) -> Result<Json<Proposal>, StatusCode> {
    let html = fetch_page(&request.url).await?;
    if let Some(recipe) = jsonld_recipe(&html) {
        if validate(&recipe).is_ok() {
            return match_recipe(state, recipe).await;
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
        (|value| {
            if (|recipe| validate(recipe).is_ok())(value) {
                Ok(())
            } else {
                Err("invalid_proposal")
            }
        }),
    )
    .await
    .result?;
    match_recipe(state, recipe).await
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
        (|value| {
            if (|recipe| validate(recipe).is_ok())(value) {
                Ok(())
            } else {
                Err("invalid_proposal")
            }
        }),
    )
    .await
    .result?;
    match_recipe(state, recipe).await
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
    fn rejects_private_addresses_and_bad_proposals() {
        assert!(!public_ip("127.0.0.1".parse().unwrap()));
        assert!(!public_ip("::ffff:127.0.0.1".parse().unwrap()));
        assert!(!public_ip("169.254.169.254".parse().unwrap()));
        assert!(!public_ip("10.0.0.1".parse().unwrap()));
        assert!(public_ip("8.8.8.8".parse().unwrap()));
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
