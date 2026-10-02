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
static ACTIVITY_FLUSH_PENDING: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
fn store() -> &'static Mutex<Store> {
    STORE.get_or_init(|| Mutex::new(Store::default()))
}

#[derive(Clone, Default, Serialize, Deserialize)]
struct Store {
    keys: Vec<Credential>,
    active_id: Option<String>,
    model: String,
    next_id: u64,
    #[serde(default)]
    routing: Routing,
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
    routing: Routing,
}

/// Unassigned tasks use the existing active configuration. Classification is
/// opt-in because it sends catalogue candidates to a cloud provider.
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Routing {
    pub tasks: std::collections::BTreeMap<String, ModelSelection>,
    pub fallback: Option<ModelSelection>,
}

/// Model configuration is independent of credentials and can be saved before
/// adding any tokens. A usable credential is resolved only at request time.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelSelection {
    pub provider: Provider,
    pub model: String,
}

pub fn initialize() -> io::Result<()> {
    let vault = Vault::from_env()?;
    let state = if let Some(ref vault) = vault {
        match vault.load()? {
            Some(data) => restore_store(&data)?,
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

/// Upgrade token-bound task selections in existing vaults without changing
/// their models or provider. The next save writes only provider/model pairs.
fn restore_store(data: &[u8]) -> io::Result<Store> {
    let invalid = || io::Error::new(io::ErrorKind::InvalidData, "Invalid AI vault data");
    let mut value: serde_json::Value = serde_json::from_slice(data).map_err(|_| invalid())?;
    let providers: std::collections::BTreeMap<String, serde_json::Value> = value["keys"]
        .as_array()
        .ok_or_else(invalid)?
        .iter()
        .filter_map(|key| {
            Some((
                key["meta"]["id"].as_str()?.into(),
                key["meta"]["provider"].clone(),
            ))
        })
        .collect();
    let migrate = |selection: &mut serde_json::Value| -> io::Result<()> {
        if let Some(id) = selection.get("id").and_then(|id| id.as_str()) {
            let provider = providers.get(id).ok_or_else(invalid)?.clone();
            let fields = selection.as_object_mut().ok_or_else(invalid)?;
            fields.remove("id");
            fields.insert("provider".into(), provider);
        }
        Ok(())
    };
    if let Some(routing) = value.get_mut("routing") {
        if let Some(tasks) = routing
            .get_mut("tasks")
            .and_then(|tasks| tasks.as_object_mut())
        {
            for selection in tasks.values_mut() {
                migrate(selection)?;
            }
        }
        if let Some(fallback) = routing
            .get_mut("fallback")
            .filter(|fallback| !fallback.is_null())
        {
            migrate(fallback)?;
        }
    }
    serde_json::from_value(value).map_err(|_| invalid())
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
        routing: Routing::default(),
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
        routing: s.routing.clone(),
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

#[cfg(test)]
pub fn current() -> Option<Active> {
    let s = store().lock().ok()?;
    default_selection(&s).and_then(|selection| resolve(&s, &selection))
}

fn default_selection(s: &Store) -> Option<ModelSelection> {
    let key = s
        .keys
        .iter()
        .find(|key| Some(&key.meta.id) == s.active_id.as_ref())?;
    Some(ModelSelection {
        provider: key.meta.provider,
        model: s.model.clone(),
    })
}

fn resolve(s: &Store, selection: &ModelSelection) -> Option<Active> {
    let usable = |key: &&Credential| {
        key.meta.provider == selection.provider && !expired(key.meta.expires_on)
    };
    let key = s
        .keys
        .iter()
        .filter(usable)
        .find(|key| Some(&key.meta.id) == s.active_id.as_ref())
        .or_else(|| s.keys.iter().rev().find(usable))?;
    Some(Active {
        id: key.meta.id.clone(),
        model: selection.model.clone(),
        provider: selection.provider,
        secret: key.secret.clone(),
    })
}

fn validate_routing(routing: &Routing) -> Result<(), StatusCode> {
    if routing.tasks.len() > 32 {
        return Err(StatusCode::BAD_REQUEST);
    }
    for task in routing.tasks.keys() {
        if task.is_empty()
            || task.len() > 64
            || !task.bytes().all(|c| c.is_ascii_lowercase() || c == b'_')
        {
            return Err(StatusCode::BAD_REQUEST);
        }
    }
    for selection in routing.tasks.values().chain(routing.fallback.iter()) {
        if selection.model.trim().is_empty()
            || selection.model.len() > 120
            || selection.model != selection.model.trim()
            || selection.model.chars().any(char::is_control)
            || (selection.provider != Provider::Openrouter && selection.model.contains('/'))
        {
            return Err(StatusCode::BAD_REQUEST);
        }
    }
    Ok(())
}

pub async fn set_routing(Json(routing): Json<Routing>) -> Result<Json<Status>, StatusCode> {
    let mut s = store()
        .lock()
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    validate_routing(&routing)?;
    let mut next = s.clone();
    next.routing = routing;
    save(&next)?;
    *s = next;
    Ok(Json(snapshot(&s)))
}

pub fn configured(task: &str) -> bool {
    store()
        .lock()
        .is_ok_and(|s| s.routing.tasks.contains_key(task))
}

pub struct PlannedAttempt {
    pub selection: ModelSelection,
    pub credential: Option<Active>,
    pub fallback: bool,
}

/// Keep missing credentials in the plan so diagnostics distinguish a skipped
/// primary from a failed request or a successfully used fallback.
pub fn plan(task: &str) -> Vec<PlannedAttempt> {
    let Ok(s) = store().lock() else {
        return vec![];
    };
    plan_from(&s, task)
}

fn plan_from(s: &Store, task: &str) -> Vec<PlannedAttempt> {
    let default = default_selection(s);
    let primary = s.routing.tasks.get(task).or(default.as_ref());
    let mut plan: Vec<_> = primary
        .into_iter()
        .map(|selection| PlannedAttempt {
            selection: selection.clone(),
            credential: resolve(s, selection),
            fallback: false,
        })
        .collect();
    if let Some(fallback) = &s.routing.fallback {
        if !plan.iter().any(|attempt| attempt.selection == *fallback) {
            plan.push(PlannedAttempt {
                selection: fallback.clone(),
                credential: resolve(s, fallback),
                fallback: true,
            });
        }
    }
    plan
}

#[cfg(test)]
pub fn attempts(task: &str) -> Vec<Active> {
    plan(task)
        .into_iter()
        .filter_map(|attempt| attempt.credential)
        .collect()
}

#[cfg(test)]
fn attempts_from(s: &Store, task: &str) -> Vec<Active> {
    plan_from(s, task)
        .into_iter()
        .filter_map(|attempt| attempt.credential)
        .collect()
}

pub fn used(id: &str) {
    let changed = if let Ok(mut s) = store().lock() {
        if let Some(key) = s.keys.iter_mut().find(|key| key.meta.id == id) {
            key.meta.last_used = Some(Utc::now().to_rfc3339());
            true
        } else {
            false
        }
    } else {
        false
    };
    if !changed || VAULT.get().is_none() {
        return;
    }
    let Ok(runtime) = tokio::runtime::Handle::try_current() else {
        return;
    };
    use std::sync::atomic::Ordering;
    if ACTIVITY_FLUSH_PENDING.swap(true, Ordering::AcqRel) {
        return;
    }
    // Age's password KDF is expensive. Never run it for every food decision
    // on the async executor. Read current state at flush time, under the same
    // lock as configuration saves, so a stale snapshot cannot resurrect keys.
    runtime.spawn(async {
        tokio::time::sleep(std::time::Duration::from_secs(60)).await;
        let flushed = tokio::task::spawn_blocking(|| {
            let s = store()
                .lock()
                .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
            save(&s)
        })
        .await;
        if !matches!(flushed, Ok(Ok(()))) {
            eprintln!("Could not persist AI credential last-used timestamps");
        }
        ACTIVITY_FLUSH_PENDING.store(false, Ordering::Release);
    });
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
        let _ = set_routing(Json(Routing {
            tasks: [(
                "label_scan".into(),
                ModelSelection {
                    provider: Provider::Openai,
                    model: "vision-model".into(),
                },
            )]
            .into(),
            fallback: Some(ModelSelection {
                provider: Provider::Openai,
                model: "backup-model".into(),
            }),
        }))
        .await
        .unwrap();
        assert_eq!(attempts("label_scan")[0].model, "vision-model");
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
        remove(Path(id.clone())).await.unwrap();
        assert!(current().is_none());
        let routing = status().await.unwrap().0.routing;
        assert_eq!(routing.tasks["label_scan"].model, "vision-model");
        assert_eq!(routing.fallback.unwrap().model, "backup-model");
        assert_ne!(attempts("label_scan")[0].id, id);
        let _ = set_routing(Json(Routing::default())).await.unwrap();
    }

    #[test]
    fn task_routing_is_explicit_validated_and_backward_compatible() {
        let mut s = env_credential("openrouter", "test-token", Some("default/model")).unwrap();
        let classifier = ModelSelection {
            provider: Provider::Openrouter,
            model: "classifier/model".into(),
        };
        s.routing
            .tasks
            .insert("food_classifier".into(), classifier.clone());
        s.routing.fallback = Some(ModelSelection {
            model: "fallback/model".into(),
            ..classifier.clone()
        });
        assert!(validate_routing(&s.routing).is_ok());
        let attempts = attempts_from(&s, "food_classifier");
        assert_eq!(
            attempts
                .iter()
                .map(|active| active.model.as_str())
                .collect::<Vec<_>>(),
            ["classifier/model", "fallback/model"]
        );
        assert_eq!(attempts_from(&s, "future_task")[0].model, "default/model");
        let json = serde_json::to_string(&snapshot(&s)).unwrap();
        assert!(!json.contains("test-token"));
        assert!(
            serde_json::to_value(&s.routing).unwrap()["tasks"]["food_classifier"]
                .get("id")
                .is_none()
        );
        let restored = restore_store(&serde_json::to_vec(&s).unwrap()).unwrap();
        assert_eq!(
            restored.routing.tasks["food_classifier"].model,
            "classifier/model"
        );
        let mut legacy = serde_json::to_value(&s).unwrap();
        legacy.as_object_mut().unwrap().remove("routing");
        let legacy = restore_store(&serde_json::to_vec(&legacy).unwrap()).unwrap();
        assert!(legacy.routing.tasks.is_empty());
        assert_eq!(attempts_from(&legacy, "describe")[0].model, "default/model");
        s.routing.fallback = Some(classifier);
        assert_eq!(attempts_from(&s, "food_classifier").len(), 1);
        s.keys[0].meta.expires_on = Some(NaiveDate::from_ymd_opt(2000, 1, 1).unwrap());
        assert!(validate_routing(&s.routing).is_ok());
        assert!(attempts_from(&s, "food_classifier").is_empty());
    }

    #[test]
    fn all_task_models_can_be_saved_without_tokens_including_the_classifier() {
        for provider in [
            Provider::Openai,
            Provider::Anthropic,
            Provider::Gemini,
            Provider::Openrouter,
        ] {
            let routing = Routing {
                tasks: [
                    "describe",
                    "label_scan",
                    "food_classifier",
                    "recipe_url",
                    "recipe_photo",
                    "serving_lookup",
                ]
                .map(|task| {
                    (
                        task.into(),
                        ModelSelection {
                            provider,
                            model: "my-new-model".into(),
                        },
                    )
                })
                .into(),
                fallback: Some(ModelSelection {
                    provider,
                    model: "backup-model".into(),
                }),
            };
            assert!(validate_routing(&routing).is_ok());
            let mut s = Store {
                routing,
                ..Store::default()
            };
            assert!(attempts_from(&s, "food_classifier").is_empty());
            let plan = plan_from(&s, "food_classifier");
            assert_eq!(plan.len(), 2);
            assert!(plan.iter().all(|attempt| attempt.credential.is_none()));
            assert!(!plan[0].fallback);
            assert!(plan[1].fallback);
            s.keys = env_credential(
                match provider {
                    Provider::Openai => "openai",
                    Provider::Anthropic => "anthropic",
                    Provider::Gemini => "gemini",
                    Provider::Openrouter => "openrouter",
                },
                "new-token",
                None,
            )
            .unwrap()
            .keys;
            assert_eq!(
                attempts_from(&s, "food_classifier")[0].model,
                "my-new-model"
            );
            s.routing
                .tasks
                .get_mut("food_classifier")
                .unwrap()
                .model
                .clear();
            assert!(validate_routing(&s.routing).is_err());
        }
    }

    #[test]
    fn legacy_token_bound_routing_migrates_to_provider_models() {
        let s = env_credential("openrouter", "secret", None).unwrap();
        let mut legacy = serde_json::to_value(s).unwrap();
        legacy["routing"] = serde_json::json!({
            "tasks": {"food_classifier": {"id":"environment", "model":"old/classifier"}},
            "fallback": {"id":"environment", "model":"old/backup"}
        });
        let restored = restore_store(&serde_json::to_vec(&legacy).unwrap()).unwrap();
        assert_eq!(
            restored.routing.tasks["food_classifier"].provider,
            Provider::Openrouter
        );
        assert_eq!(
            restored.routing.tasks["food_classifier"].model,
            "old/classifier"
        );
        assert_eq!(restored.routing.fallback.unwrap().model, "old/backup");
        legacy["routing"]["tasks"]["food_classifier"]["id"] = "missing".into();
        assert!(restore_store(&serde_json::to_vec(&legacy).unwrap()).is_err());
    }

    #[test]
    fn task_models_survive_token_rotation_and_use_matching_live_credentials() {
        let mut s = env_credential("openai", "first-token", None).unwrap();
        s.routing.tasks.insert(
            "describe".into(),
            ModelSelection {
                provider: Provider::Openai,
                model: "description-model".into(),
            },
        );
        let mut newest = s.keys[0].clone();
        newest.meta.id = "newest".into();
        newest.secret = "replacement-token".into();
        s.keys.push(newest);
        let mut wrong_provider = s.keys[0].clone();
        wrong_provider.meta.id = "other".into();
        wrong_provider.meta.provider = Provider::Gemini;
        s.keys.push(wrong_provider);
        assert_eq!(attempts_from(&s, "describe")[0].secret, "first-token");
        s.keys[0].meta.expires_on = Some(NaiveDate::from_ymd_opt(2000, 1, 1).unwrap());
        assert_eq!(attempts_from(&s, "describe")[0].secret, "replacement-token");
        s.keys.remove(0);
        assert_eq!(attempts_from(&s, "describe")[0].model, "description-model");
        s.keys.retain(|key| key.meta.provider != Provider::Openai);
        assert!(attempts_from(&s, "describe").is_empty());
        assert_eq!(s.routing.tasks["describe"].model, "description-model");
    }

    #[test]
    fn expired_primary_does_not_prevent_a_valid_fallback() {
        let mut s = env_credential("openrouter", "first", None).unwrap();
        let mut backup = s.keys[0].clone();
        backup.meta.id = "backup".into();
        backup.meta.provider = Provider::Openai;
        s.keys.push(backup);
        s.keys[0].meta.expires_on = Some(NaiveDate::from_ymd_opt(2000, 1, 1).unwrap());
        s.routing.fallback = Some(ModelSelection {
            provider: Provider::Openai,
            model: "fallback-model".into(),
        });
        assert_eq!(attempts_from(&s, "label_scan").len(), 1);
        assert_eq!(attempts_from(&s, "label_scan")[0].id, "backup");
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
            routing: Routing {
                tasks: [(
                    "label_scan".into(),
                    ModelSelection {
                        provider: Provider::Openrouter,
                        model: "vision/model".into(),
                    },
                )]
                .into(),
                fallback: Some(ModelSelection {
                    provider: Provider::Openrouter,
                    model: "fallback/model".into(),
                }),
            },
        };
        vault.save(&serde_json::to_vec(&state).unwrap()).unwrap();
        let restored = restore_store(&vault.load().unwrap().unwrap()).unwrap();
        assert_eq!(restored.keys[0].secret, "api-token");
        assert_eq!(
            restored.keys[0].meta.last_used.as_deref(),
            Some("2026-01-02T00:00:00Z")
        );
        assert_eq!(restored.active_id.as_deref(), Some("17"));
        assert_eq!(restored.model, "deepseek/deepseek-v4.1-flash");
        assert_eq!(restored.next_id, 17);
        assert_eq!(restored.routing.tasks["label_scan"].model, "vision/model");
        assert_eq!(restored.routing.fallback.unwrap().model, "fallback/model");
    }
}
