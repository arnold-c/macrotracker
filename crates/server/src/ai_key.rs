//! Single-user AI credentials: in memory, optionally encrypted at rest.
use crate::ai_vault::Vault;
use axum::{Json, extract::Path, http::StatusCode};
use chrono::{NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use std::{
    io,
    sync::{Mutex, OnceLock},
};

static STORE: OnceLock<Mutex<Store>> = OnceLock::new();
static VAULT: OnceLock<Vault> = OnceLock::new();
fn store() -> &'static Mutex<Store> {
    STORE.get_or_init(|| Mutex::new(Store::default()))
}

#[derive(Clone, Default, Serialize, Deserialize)]
struct Store {
    keys: Vec<Credential>,
    active_id: Option<String>,
    model: String,
    next_id: u64,
}
#[derive(Clone, Serialize, Deserialize)]
struct Credential {
    meta: Metadata,
    secret: String,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Metadata {
    id: String,
    provider: Provider,
    created_at: String,
    last_used: Option<String>,
    expires_on: Option<NaiveDate>,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Provider {
    Openrouter,
    Openai,
    Anthropic,
    Gemini,
}

#[derive(Serialize)]
pub struct Status {
    keys: Vec<Metadata>,
    active_id: Option<String>,
    model: String,
    persistent: bool,
}

pub fn initialize() -> io::Result<()> {
    let vault = Vault::from_env()?;
    let state = if let Some(ref vault) = vault {
        match vault.load()? {
            Some(data) => serde_json::from_slice::<Store>(&data)
                .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "Invalid AI vault data"))?,
            None => Store::default(),
        }
    } else {
        let key = std::env::var("TRACKER_AI_API_KEY").ok();
        let provider = std::env::var("TRACKER_AI_PROVIDER").unwrap_or_else(|_| "openai".into());
        let model = std::env::var("TRACKER_AI_MODEL").ok();
        match key {
            Some(key) => env_credential(&provider, &key, model.as_deref())?,
            None => Store::default(),
        }
    };
    STORE
        .set(Mutex::new(state))
        .map_err(|_| io::Error::other("AI credentials already initialized"))?;
    if let Some(vault) = vault {
        VAULT
            .set(vault)
            .map_err(|_| io::Error::other("AI vault already initialized"))?;
    }
    Ok(())
}

fn env_credential(provider: &str, key: &str, model: Option<&str>) -> io::Result<Store> {
    let provider = match provider {
        "openai" => Provider::Openai,
        "openrouter" => Provider::Openrouter,
        "anthropic" => Provider::Anthropic,
        "gemini" => Provider::Gemini,
        _ => {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Invalid TRACKER_AI_PROVIDER",
            ));
        }
    };
    if key.trim().is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Empty TRACKER_AI_API_KEY",
        ));
    }
    let model = model.unwrap_or_else(|| default_model(provider)).trim();
    if model.is_empty()
        || model.len() > 120
        || (provider != Provider::Openrouter && model.contains('/'))
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Invalid TRACKER_AI_MODEL",
        ));
    }
    Ok(Store {
        keys: vec![Credential {
            meta: Metadata {
                id: "environment".into(),
                provider,
                created_at: Utc::now().to_rfc3339(),
                last_used: None,
                expires_on: None,
            },
            secret: key.trim().into(),
        }],
        active_id: Some("environment".into()),
        model: model.into(),
        next_id: 0,
    })
}

fn save(next: &Store) -> Result<(), StatusCode> {
    if let Some(vault) = VAULT.get() {
        let data = serde_json::to_vec(next).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        vault
            .save(&data)
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    }
    Ok(())
}

fn snapshot(s: &Store) -> Status {
    Status {
        keys: s.keys.iter().map(|c| c.meta.clone()).collect(),
        active_id: s.active_id.clone(),
        model: if s.model.is_empty() {
            default_model(Provider::Openai).into()
        } else {
            s.model.clone()
        },
        persistent: VAULT.get().is_some(),
    }
}

fn default_model(provider: Provider) -> &'static str {
    match provider {
        Provider::Openai => "gpt-4o-mini",
        Provider::Openrouter => "deepseek/deepseek-v4.1-flash",
        Provider::Anthropic => "claude-3-5-haiku-latest",
        Provider::Gemini => "gemini-2.0-flash",
    }
}

pub async fn status() -> Result<Json<Status>, StatusCode> {
    let s = store()
        .lock()
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(Json(snapshot(&s)))
}

#[derive(Deserialize)]
pub struct NewKey {
    provider: Provider,
    key: String,
    expires_on: Option<NaiveDate>,
}

pub async fn add(Json(input): Json<NewKey>) -> Result<(StatusCode, Json<Status>), StatusCode> {
    let secret = input.key.trim();
    if secret.is_empty()
        || secret.len() > 512
        || input
            .expires_on
            .is_some_and(|d| d < Utc::now().date_naive())
    {
        return Err(StatusCode::BAD_REQUEST);
    }
    let mut s = store()
        .lock()
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let mut next = s.clone();
    next.next_id += 1;
    let id = next.next_id.to_string();
    next.keys.push(Credential {
        meta: Metadata {
            id: id.clone(),
            provider: input.provider,
            created_at: Utc::now().to_rfc3339(),
            last_used: None,
            expires_on: input.expires_on,
        },
        secret: secret.into(),
    });
    if next.active_id.is_none() {
        next.active_id = Some(id);
        next.model = default_model(input.provider).into();
    }
    save(&next)?;
    *s = next;
    Ok((StatusCode::CREATED, Json(snapshot(&s))))
}

#[derive(Deserialize)]
pub struct Selection {
    id: String,
    model: String,
}

pub async fn select(Json(selection): Json<Selection>) -> Result<Json<Status>, StatusCode> {
    let model = selection.model.trim();
    if model.is_empty() || model.len() > 120 {
        return Err(StatusCode::BAD_REQUEST);
    }
    let mut s = store()
        .lock()
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let key = s
        .keys
        .iter()
        .find(|c| c.meta.id == selection.id)
        .ok_or(StatusCode::NOT_FOUND)?;
    if expired(key.meta.expires_on)
        || (key.meta.provider != Provider::Openrouter && model.contains('/'))
    {
        return Err(StatusCode::BAD_REQUEST);
    }
    let mut next = s.clone();
    next.active_id = Some(selection.id);
    next.model = model.into();
    save(&next)?;
    *s = next;
    Ok(Json(snapshot(&s)))
}

pub async fn remove(Path(id): Path<String>) -> Result<StatusCode, StatusCode> {
    let mut s = store()
        .lock()
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let position = s
        .keys
        .iter()
        .position(|c| c.meta.id == id)
        .ok_or(StatusCode::NOT_FOUND)?;
    let mut next = s.clone();
    next.keys.remove(position);
    if next.active_id.as_deref() == Some(&id) {
        next.active_id = None;
        next.model.clear();
    }
    save(&next)?;
    *s = next;
    Ok(StatusCode::NO_CONTENT)
}

fn expired(expires_on: Option<NaiveDate>) -> bool {
    expires_on.is_some_and(|date| date < Utc::now().date_naive())
}

#[derive(Clone)]
pub struct Active {
    pub id: String,
    pub provider: Provider,
    pub secret: String,
    pub model: String,
}

pub fn current() -> Option<Active> {
    let s = store().lock().ok()?;
    let key = s
        .keys
        .iter()
        .find(|c| Some(&c.meta.id) == s.active_id.as_ref())?;
    if expired(key.meta.expires_on) {
        return None;
    }
    Some(Active {
        id: key.meta.id.clone(),
        provider: key.meta.provider,
        secret: key.secret.clone(),
        model: s.model.clone(),
    })
}

pub fn used(id: &str) {
    if let Ok(mut s) = store().lock() {
        let mut next = s.clone();
        if let Some(key) = next.keys.iter_mut().find(|c| c.meta.id == id) {
            key.meta.last_used = Some(Utc::now().to_rfc3339());
            if save(&next).is_ok() {
                *s = next;
            } else {
                eprintln!("Could not update AI credential last-used time");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn multiple_keys_are_redacted_and_selection_is_explicit() {
        let (_, Json(first)) = add(Json(NewKey {
            provider: Provider::Openai,
            key: "first-secret".into(),
            expires_on: None,
        }))
        .await
        .unwrap();
        let (_, Json(second)) = add(Json(NewKey {
            provider: Provider::Openai,
            key: "second-secret".into(),
            expires_on: None,
        }))
        .await
        .unwrap();
        assert_eq!(second.keys.len(), first.keys.len() + 1);
        assert!(!serde_json::to_string(&second).unwrap().contains("secret"));
        let id = second.keys.last().unwrap().id.clone();
        let _ = select(Json(Selection {
            id: id.clone(),
            model: "gpt-4o".into(),
        }))
        .await
        .unwrap();
        assert_eq!(current().unwrap().secret, "second-secret");
        assert!(matches!(
            select(Json(Selection {
                id: id.clone(),
                model: "google/gemini-3.1-flash-lite".into()
            }))
            .await,
            Err(StatusCode::BAD_REQUEST)
        ));
        assert_eq!(current().unwrap().model, "gpt-4o");
        used(&id);
        assert!(
            status()
                .await
                .unwrap()
                .0
                .keys
                .last()
                .unwrap()
                .last_used
                .is_some()
        );
        remove(Path(id)).await.unwrap();
        assert!(current().is_none());
    }

    #[test]
    fn proton_pass_injected_token_can_seed_provider_without_writing_a_file() {
        let state = env_credential("openrouter", "test-token", None).unwrap();
        assert_eq!(state.keys[0].meta.provider, Provider::Openrouter);
        assert_eq!(state.model, "deepseek/deepseek-v4.1-flash");
        assert_eq!(state.keys[0].secret, "test-token");
        assert!(env_credential("openai", "token", Some("google/gemini-3.1-flash-lite")).is_err());
        assert!(env_credential("unknown", "token", None).is_err());
    }

    #[test]
    fn encrypted_vault_restores_all_credentials_and_active_selection() {
        let dir = tempfile::tempdir().unwrap();
        let vault = Vault::new(
            dir.path().join("keys.age"),
            "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
            None,
        )
        .unwrap();
        let state = Store {
            keys: vec![Credential {
                meta: Metadata {
                    id: "17".into(),
                    provider: Provider::Openrouter,
                    created_at: "2026-01-01T00:00:00Z".into(),
                    last_used: Some("2026-01-02T00:00:00Z".into()),
                    expires_on: None,
                },
                secret: "api-token".into(),
            }],
            active_id: Some("17".into()),
            model: "deepseek/deepseek-v4.1-flash".into(),
            next_id: 17,
        };
        vault.save(&serde_json::to_vec(&state).unwrap()).unwrap();
        let restored: Store = serde_json::from_slice(&vault.load().unwrap().unwrap()).unwrap();
        assert_eq!(restored.keys[0].secret, "api-token");
        assert_eq!(
            restored.keys[0].meta.last_used.as_deref(),
            Some("2026-01-02T00:00:00Z")
        );
        assert_eq!(restored.active_id.as_deref(), Some("17"));
        assert_eq!(restored.model, "deepseek/deepseek-v4.1-flash");
        assert_eq!(restored.next_id, 17);
    }
}
