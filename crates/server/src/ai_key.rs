//! Ephemeral, single-user AI credentials. Never persist or return secrets.
use std::sync::{Mutex, OnceLock};
use axum::{Json, extract::Path, http::StatusCode};
use chrono::{NaiveDate, Utc};
use serde::{Deserialize, Serialize};

static STORE: OnceLock<Mutex<Store>> = OnceLock::new();
fn store() -> &'static Mutex<Store> { STORE.get_or_init(|| Mutex::new(Store::default())) }

#[derive(Default)]
struct Store { keys: Vec<Credential>, active_id: Option<String>, model: String, next_id: u64 }
struct Credential { meta: Metadata, secret: String }

#[derive(Clone, Serialize)]
pub struct Metadata {
    id: String,
    provider: Provider,
    created_at: String,
    last_used: Option<String>,
    expires_on: Option<NaiveDate>,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Provider { Openrouter, Openai, Anthropic, Gemini }

#[derive(Serialize)]
pub struct Status { keys: Vec<Metadata>, active_id: Option<String>, model: String }

fn snapshot(s: &Store) -> Status {
    Status { keys: s.keys.iter().map(|c| c.meta.clone()).collect(),
        active_id: s.active_id.clone(), model: if s.model.is_empty() { default_model(Provider::Openai).into() } else { s.model.clone() } }
}

fn default_model(provider: Provider) -> &'static str {
    match provider {
        Provider::Openai => "gpt-4o-mini", Provider::Openrouter => "deepseek/deepseek-v4.1-flash",
        Provider::Anthropic => "claude-3-5-haiku-latest", Provider::Gemini => "gemini-2.0-flash",
    }
}

pub async fn status() -> Result<Json<Status>, StatusCode> {
    let s = store().lock().map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(Json(snapshot(&s)))
}

#[derive(Deserialize)]
pub struct NewKey { provider: Provider, key: String, expires_on: Option<NaiveDate> }

pub async fn add(Json(input): Json<NewKey>) -> Result<(StatusCode, Json<Status>), StatusCode> {
    let secret = input.key.trim();
    if secret.is_empty() || secret.len() > 512 || input.expires_on.is_some_and(|d| d < Utc::now().date_naive()) {
        return Err(StatusCode::BAD_REQUEST);
    }
    let mut s = store().lock().map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    s.next_id += 1;
    let id = s.next_id.to_string();
    s.keys.push(Credential { meta: Metadata { id: id.clone(), provider: input.provider,
        created_at: Utc::now().to_rfc3339(), last_used: None, expires_on: input.expires_on }, secret: secret.into() });
    if s.active_id.is_none() { s.active_id = Some(id); s.model = default_model(input.provider).into(); }
    Ok((StatusCode::CREATED, Json(snapshot(&s))))
}

#[derive(Deserialize)]
pub struct Selection { id: String, model: String }

pub async fn select(Json(selection): Json<Selection>) -> Result<Json<Status>, StatusCode> {
    let model = selection.model.trim();
    if model.is_empty() || model.len() > 120 { return Err(StatusCode::BAD_REQUEST); }
    let mut s = store().lock().map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let key = s.keys.iter().find(|c| c.meta.id == selection.id).ok_or(StatusCode::NOT_FOUND)?;
    if expired(key.meta.expires_on) || (key.meta.provider != Provider::Openrouter && model.contains('/')) {
        return Err(StatusCode::BAD_REQUEST);
    }
    s.active_id = Some(selection.id);
    s.model = model.into();
    Ok(Json(snapshot(&s)))
}

pub async fn remove(Path(id): Path<String>) -> Result<StatusCode, StatusCode> {
    let mut s = store().lock().map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let position = s.keys.iter().position(|c| c.meta.id == id).ok_or(StatusCode::NOT_FOUND)?;
    s.keys.remove(position);
    if s.active_id.as_deref() == Some(&id) { s.active_id = None; s.model.clear(); }
    Ok(StatusCode::NO_CONTENT)
}

fn expired(expires_on: Option<NaiveDate>) -> bool {
    expires_on.is_some_and(|date| date < Utc::now().date_naive())
}

#[derive(Clone)]
pub struct Active { pub id: String, pub provider: Provider, pub secret: String, pub model: String }

pub fn current() -> Option<Active> {
    let s = store().lock().ok()?;
    let key = s.keys.iter().find(|c| Some(&c.meta.id) == s.active_id.as_ref())?;
    if expired(key.meta.expires_on) { return None; }
    Some(Active { id: key.meta.id.clone(), provider: key.meta.provider,
        secret: key.secret.clone(), model: s.model.clone() })
}

pub fn used(id: &str) {
    if let Ok(mut s) = store().lock() {
        if let Some(key) = s.keys.iter_mut().find(|c| c.meta.id == id) {
            key.meta.last_used = Some(Utc::now().to_rfc3339());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn multiple_keys_are_redacted_and_selection_is_explicit() {
        let (_, Json(first)) = add(Json(NewKey { provider: Provider::Openai,
            key: "first-secret".into(), expires_on: None })).await.unwrap();
        let (_, Json(second)) = add(Json(NewKey { provider: Provider::Openai,
            key: "second-secret".into(), expires_on: None })).await.unwrap();
        assert_eq!(second.keys.len(), first.keys.len() + 1);
        assert!(!serde_json::to_string(&second).unwrap().contains("secret"));
        let id = second.keys.last().unwrap().id.clone();
        let _ = select(Json(Selection { id: id.clone(), model: "gpt-4o".into() })).await.unwrap();
        assert_eq!(current().unwrap().secret, "second-secret");
        assert!(matches!(select(Json(Selection { id: id.clone(),
            model: "google/gemini-3.1-flash-lite".into() })).await, Err(StatusCode::BAD_REQUEST)));
        assert_eq!(current().unwrap().model, "gpt-4o");
        used(&id);
        assert!(status().await.unwrap().0.keys.last().unwrap().last_used.is_some());
        remove(Path(id)).await.unwrap();
        assert!(current().is_none());
    }
}
