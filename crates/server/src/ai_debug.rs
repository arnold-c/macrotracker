//! Temporary, opt-in payload logs. Never log auth headers, keys or image data.
use crate::ai_key::Active;
use axum::{
    Json, Router,
    extract::{Query, State},
    http::StatusCode,
    routing::get,
};
use chrono::{NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs::{File, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

const MAX_BYTES: u64 = 10 * 1024 * 1024;
const MAX_BODY: usize = 256 * 1024;
const LIFETIME: Duration = Duration::from_secs(3600);
static LOGGING: OnceLock<Arc<Mutex<Logging>>> = OnceLock::new();
static NEXT_ID: AtomicU64 = AtomicU64::new(0);

tokio::task_local! { pub static USER: String; }

fn current_user() -> Option<String> {
    USER.try_with(Clone::clone).ok()
}

/// Never put a caller-controlled owner ID into a filesystem path.
fn user_base(base: &Path, user: Option<&str>) -> PathBuf {
    let Some(user) = user else {
        return base.to_owned();
    };
    let stem = base.file_stem().unwrap_or_default().to_string_lossy();
    let extension = base
        .extension()
        .unwrap_or_else(|| std::ffi::OsStr::new("jsonl"))
        .to_string_lossy();
    let hash = format!("{:x}", Sha256::digest(user.as_bytes()));
    base.with_file_name(format!("{stem}-user-{hash}.{extension}"))
}

fn daily_path(base: &Path, day: NaiveDate) -> PathBuf {
    let stem = base.file_stem().unwrap_or_default().to_string_lossy();
    let extension = base
        .extension()
        .unwrap_or_else(|| std::ffi::OsStr::new("jsonl"))
        .to_string_lossy();
    base.with_file_name(format!("{stem}-{day}.{extension}"))
}

fn open_file(path: &Path) -> io::Result<File> {
    if let Some(parent) = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        std::fs::create_dir_all(parent)?;
    }
    let mut options = OpenOptions::new();
    options.create(true).append(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        options.mode(0o600);
        if path.exists() {
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
        }
    }
    options.open(path)
}

struct Logger {
    started: Instant,
    expires_at: String,
    prefix: String,
    file: File,
    day: NaiveDate,
    user: Option<String>,
    written: u64,
}

impl Logger {
    fn open(base: &Path, day: NaiveDate, generation: u64) -> io::Result<Self> {
        Ok(Self {
            started: Instant::now(),
            expires_at: (Utc::now() + chrono::Duration::seconds(LIFETIME.as_secs() as i64))
                .to_rfc3339(),
            prefix: format!(
                "{}-{}-{generation}-",
                Utc::now().timestamp_millis(),
                std::process::id()
            ),
            file: open_file(&daily_path(base, day))?,
            day,
            user: None,
            written: 0,
        })
    }

    fn stop_reason(&self) -> io::Result<Option<&'static str>> {
        if self.started.elapsed() >= LIFETIME {
            return Ok(Some("expired"));
        }
        if self.written >= MAX_BYTES || self.file.metadata()?.len() >= MAX_BYTES {
            return Ok(Some("size_limit"));
        }
        Ok(None)
    }

    fn append(&mut self, base: &Path, day: NaiveDate, record: &Value) -> io::Result<bool> {
        if self.stop_reason()?.is_some() {
            return Ok(false);
        }
        let mut line = serde_json::to_vec(record)?;
        line.push(b'\n');
        let user = record
            .get("user_id")
            .and_then(Value::as_str)
            .map(str::to_owned);
        if self.day != day || self.user != user {
            self.file = open_file(&daily_path(&user_base(base, user.as_deref()), day))?;
            self.day = day;
            self.user = user;
        }
        let bytes = line.len() as u64;
        if self.written.saturating_add(bytes) > MAX_BYTES
            || self.file.metadata()?.len().saturating_add(bytes) > MAX_BYTES
        {
            return Ok(false);
        }
        self.file.write_all(&line)?;
        self.written += bytes;
        Ok(true)
    }
}

#[derive(Serialize)]
pub struct Status {
    enabled: bool,
    expires_at: Option<String>,
    file: String,
    stopped_reason: Option<&'static str>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    enabled: bool,
}

// One lock serializes writes, rollover and toggles. Once disable returns, even
// responses from in-flight requests cannot append to the old logging session.
struct Logging {
    base: PathBuf,
    logger: Option<Logger>,
    generation: u64,
    stopped_reason: Option<&'static str>,
}

impl Logging {
    fn new(base: PathBuf) -> Self {
        Self {
            base,
            logger: None,
            generation: 0,
            stopped_reason: None,
        }
    }

    fn stop(&mut self, reason: Option<&'static str>) {
        self.logger = None;
        self.stopped_reason = reason;
    }

    fn refresh(&mut self) {
        let reason = self
            .logger
            .as_ref()
            .and_then(|logger| logger.stop_reason().unwrap_or(Some("write_failed")));
        if let Some(reason) = reason {
            self.stop(Some(reason));
        }
    }

    fn status(&mut self, day: NaiveDate) -> Status {
        self.refresh();
        Status {
            enabled: self.logger.is_some(),
            expires_at: self.logger.as_ref().map(|logger| logger.expires_at.clone()),
            file: daily_path(&self.base, day).to_string_lossy().into_owned(),
            stopped_reason: self.stopped_reason,
        }
    }

    fn set(&mut self, enabled: bool, day: NaiveDate) -> io::Result<Status> {
        self.refresh();
        if !enabled {
            self.stop(None);
        } else if self.logger.is_none() {
            self.generation += 1;
            self.logger = Some(Logger::open(&self.base, day, self.generation)?);
            self.stopped_reason = None;
        }
        Ok(self.status(day))
    }

    fn append(&mut self, call_id: &str, record: &Value, day: NaiveDate) -> bool {
        self.refresh();
        let Some(logger) = &mut self.logger else {
            return false;
        };
        // A new session never captures responses/outcomes from an earlier one.
        if !call_id.starts_with(&logger.prefix) {
            return false;
        }
        match logger.append(&self.base, day, record) {
            Ok(true) => true,
            Ok(false) => {
                self.refresh();
                if self.logger.is_some() {
                    self.stop(Some("size_limit"));
                }
                false
            }
            Err(_) => {
                self.stop(Some("write_failed"));
                eprintln!("Could not append AI payload log; payload logging disabled");
                false
            }
        }
    }
}

fn logging() -> &'static Arc<Mutex<Logging>> {
    LOGGING.get_or_init(|| {
        // This environment setting now selects the base path only. Sensitive
        // payload logging always starts off, regardless of launch environment.
        let base = std::env::var_os("TRACKER_AI_DEBUG_LOG")
            .filter(|path| !path.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(".env/ai-debug.jsonl"));
        Arc::new(Mutex::new(Logging::new(base)))
    })
}

type SettingsError = (StatusCode, Json<Value>);

async fn access(
    logging: Arc<Mutex<Logging>>,
    change: Option<bool>,
) -> Result<Json<Status>, SettingsError> {
    tokio::task::spawn_blocking(move || {
        let mut logging = logging.lock().map_err(|_| io::Error::other("AI debug log lock failed"))?;
        let day = Utc::now().date_naive();
        match change { Some(enabled) => logging.set(enabled, day), None => Ok(logging.status(day)) }
    }).await.unwrap_or_else(|_| Err(io::Error::other("AI debug log worker failed")))
        .map(Json).map_err(|_| (StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({"message":"Could not update AI payload logging. Check the server log directory and permissions."}))))
}

async fn status(State(logging): State<Arc<Mutex<Logging>>>) -> Result<Json<Status>, SettingsError> {
    access(logging, None).await
}

async fn set(
    State(logging): State<Arc<Mutex<Logging>>>,
    Json(settings): Json<Settings>,
) -> Result<Json<Status>, SettingsError> {
    access(logging, Some(settings.enabled)).await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LogQuery {
    user_id: Option<String>,
    date: Option<String>,
}

#[derive(Serialize)]
struct LogFile {
    date: String,
    bytes: u64,
}

async fn logs(
    State(logging): State<Arc<Mutex<Logging>>>,
    Query(query): Query<LogQuery>,
) -> Result<Json<Value>, SettingsError> {
    let date = query
        .date
        .as_deref()
        .map(|date| NaiveDate::parse_from_str(date, "%Y-%m-%d"))
        .transpose()
        .map_err(|_| {
            (
                StatusCode::BAD_REQUEST,
                Json(json!({"message":"Choose a valid log date."})),
            )
        })?;
    tokio::task::spawn_blocking(move || {
        let base = logging.lock().map_err(|_| io::Error::other("AI log lock failed"))?.base.clone();
        let base = user_base(&base, query.user_id.as_deref().filter(|user| !user.is_empty()));
        if let Some(date) = date {
            let path = daily_path(&base, date);
            // A bounded read, even if the file was modified outside the server.
            use std::io::Read;
            let file = File::open(path)?;
            let mut content = String::new();
            file.take(MAX_BYTES + 1).read_to_string(&mut content)?;
            if content.len() as u64 > MAX_BYTES { return Err(io::Error::other("AI log exceeds read limit")); }
            return Ok(json!({"date":date.to_string(),"content":content}));
        }
        let parent = base.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or_else(|| Path::new("."));
        let entries = match std::fs::read_dir(parent) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(json!([])),
            Err(error) => return Err(error),
        };
        let mut files = Vec::new();
        for entry in entries {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().into_owned();
            let stem = base.file_stem().unwrap_or_default().to_string_lossy();
            let extension = base.extension().unwrap_or_else(|| std::ffi::OsStr::new("jsonl")).to_string_lossy();
            if let Some(date) = name.strip_prefix(&format!("{stem}-")).and_then(|s| s.strip_suffix(&format!(".{extension}")))
                .and_then(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok()) {
                let metadata = entry.metadata()?;
                if metadata.is_file() { files.push(LogFile { date: date.to_string(), bytes: metadata.len() }); }
            }
        }
        files.sort_by(|a, b| b.date.cmp(&a.date));
        files.truncate(90);
        Ok(json!(files))
    }).await.unwrap_or_else(|_| Err(io::Error::other("AI log worker failed")))
        .map(Json).map_err(|error| (if error.kind() == io::ErrorKind::NotFound { StatusCode::NOT_FOUND } else { StatusCode::INTERNAL_SERVER_ERROR },
            Json(json!({"message":"Could not read AI logs. Check the selected date and server permissions."}))))
}

fn route_with<S: Clone + Send + Sync + 'static>(logging: Arc<Mutex<Logging>>) -> Router<S> {
    Router::new()
        .route("/api/v1/ai/logging", get(status).put(set))
        .route("/api/v1/ai/logs", get(logs))
        .with_state(logging)
}

pub fn route() -> Router<crate::AppState> {
    route_with(logging().clone())
}

pub struct Call {
    id: String,
    task: String,
    started: Instant,
    endpoint_override: bool,
    user: Option<String>,
}

pub fn begin(task: &str, active: &Active, body: &Value, endpoint_override: bool) -> Option<Call> {
    let mut logging = logging().lock().ok()?;
    logging.refresh();
    let logger = logging.logger.as_ref()?;
    let call = Call {
        id: format!(
            "{}{}",
            logger.prefix,
            NEXT_ID.fetch_add(1, Ordering::Relaxed)
        ),
        task: task.into(),
        started: Instant::now(),
        endpoint_override,
        user: current_user(),
    };
    let record = call.record(active, "request", body, None, endpoint_override);
    logging
        .append(&call.id, &record, Utc::now().date_naive())
        .then_some(call)
}

impl Call {
    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn finish(&self, active: &Active, body: &Value, http_status: Option<u16>) {
        if let Ok(mut logging) = logging().lock() {
            let record = self.record(
                active,
                if http_status.is_some() {
                    "response"
                } else {
                    "network_failure"
                },
                body,
                http_status,
                self.endpoint_override,
            );
            logging.append(&self.id, &record, Utc::now().date_naive());
        }
    }

    fn record(
        &self,
        active: &Active,
        event: &str,
        body: &Value,
        http_status: Option<u16>,
        endpoint_override: bool,
    ) -> Value {
        let mut body = redact(body, &active.secret);
        let serialized = body.to_string();
        let truncated = serialized.len() > MAX_BODY;
        if truncated {
            body = Value::String(serialized.chars().take(MAX_BODY / 4).collect());
        }
        json!({
            "at": chrono::Utc::now().to_rfc3339(), "call_id": self.id, "task": self.task, "user_id": self.user,
            "event": event, "provider": active.provider, "model": active.model,
            "credential_id": active.id, "http_status": http_status,
            "elapsed_ms": self.started.elapsed().as_millis(), "endpoint_override": endpoint_override,
            "body": body, "truncated": truncated
        })
    }
}

/// Correlate validation/fallback outcomes with the payload records. An HTTP 200
/// body can be valid JSON but still fail domain validation.
pub fn outcome(task: &str, call_id: &str, active: &Active, attempt: &impl serde::Serialize) {
    if let Ok(mut logging) = logging().lock() {
        if let Ok(record) = outcome_record(task, call_id, active, attempt) {
            logging.append(call_id, &record, Utc::now().date_naive());
        }
    }
}

fn outcome_record(
    task: &str,
    call_id: &str,
    active: &Active,
    attempt: &impl serde::Serialize,
) -> serde_json::Result<Value> {
    let mut record = serde_json::to_value(attempt)?;
    record["at"] = json!(chrono::Utc::now().to_rfc3339());
    record["event"] = json!("outcome");
    record["task"] = json!(task);
    record["call_id"] = json!(call_id);
    record["user_id"] = json!(current_user());
    Ok(redact(&record, &active.secret))
}

fn redact(value: &Value, secret: &str) -> Value {
    match value {
        Value::String(text) if text.starts_with("data:image/") => {
            json!({"redacted": "image", "characters": text.len()})
        }
        Value::String(text) => Value::String(if secret.is_empty() {
            text.clone()
        } else {
            text.replace(secret, "[REDACTED]")
        }),
        Value::Array(items) => {
            Value::Array(items.iter().map(|item| redact(item, secret)).collect())
        }
        Value::Object(fields) => Value::Object(
            fields
                .iter()
                .map(|(key, value)| {
                    let protected = [
                        "authorization",
                        "api_key",
                        "apikey",
                        "x-api-key",
                        "x-goog-api-key",
                        "secret",
                        "access_token",
                        "token",
                    ]
                    .contains(&key.to_lowercase().as_str());
                    let image = key == "data"
                        && (fields.contains_key("media_type") || fields.contains_key("mime_type"));
                    (
                        if secret.is_empty() {
                            key.clone()
                        } else {
                            key.replace(secret, "[REDACTED]")
                        },
                        if protected {
                            json!("[REDACTED]")
                        } else if image {
                            json!({"redacted": "image", "characters": value.as_str().map(str::len)})
                        } else {
                            redact(value, secret)
                        },
                    )
                })
                .collect(),
        ),
        _ => value.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserves_text_and_options_but_redacts_credentials_and_all_provider_images() {
        let input = json!({"model":"classifier", "text":"two eggs", "options":["raw", "boiled"],
            "authorization":"Bearer test-secret", "error":"echoed test-secret",
            "openai":{"url":"data:image/png;base64,IMAGE_BYTES"},
            "anthropic":{"media_type":"image/png", "data":"IMAGE_BYTES"},
            "gemini":{"mime_type":"image/png", "data":"IMAGE_BYTES"}});
        let output = redact(&input, "test-secret");
        assert_eq!(output["text"], "two eggs");
        assert_eq!(output["options"], input["options"]);
        let text = output.to_string();
        assert!(!text.contains("test-secret"));
        assert!(!text.contains("IMAGE_BYTES"));
    }

    #[test]
    fn request_and_error_response_records_are_correlated_redacted_and_bounded() {
        let active = Active {
            id: "7".into(),
            provider: crate::ai_key::Provider::Openrouter,
            secret: "private-api-token".into(),
            model: "classifier".into(),
        };
        let call = Call {
            id: "local-123".into(),
            task: "food_classifier".into(),
            started: Instant::now(),
            endpoint_override: true,
            user: Some("owner".into()),
        };
        let request = call.record(
            &active,
            "request",
            &json!({"messages":[{"content":"two eggs"}]}),
            None,
            true,
        );
        let response = call.record(
            &active,
            "response",
            &json!({"error":"Rejected private-api-token"}),
            Some(401),
            true,
        );
        assert_eq!(request["call_id"], response["call_id"]);
        assert_eq!(response["http_status"], 401);
        assert!(response["endpoint_override"].as_bool().unwrap());
        assert!(!response.to_string().contains("private-api-token"));
        let oversized = call.record(
            &active,
            "response",
            &json!("x".repeat(MAX_BODY * 2)),
            Some(200),
            false,
        );
        assert_eq!(oversized["truncated"], true);
        assert!(oversized.to_string().len() < MAX_BODY);
    }

    #[test]
    fn records_domain_rejections_separately_from_successful_http_responses() {
        let active = Active {
            id: "7".into(),
            provider: crate::ai_key::Provider::Openrouter,
            secret: "private-api-token".into(),
            model: "parser".into(),
        };
        let record = outcome_record(
            "describe",
            "local-123",
            &active,
            &json!({"outcome":"failed", "http_status":200, "reason":"invalid_proposal",
                "validation_error":"empty_unit", "request_id":"echoed-private-api-token"}),
        )
        .unwrap();
        assert_eq!(record["call_id"], "local-123");
        assert_eq!(record["event"], "outcome");
        assert_eq!(record["http_status"], 200);
        assert_eq!(record["validation_error"], "empty_unit");
        assert!(!record.to_string().contains("private-api-token"));
    }

    #[test]
    fn toggles_immediately_and_does_not_capture_old_calls_after_reenabling() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().join("ai-debug.jsonl");
        let day = NaiveDate::from_ymd_opt(2026, 9, 30).unwrap();
        let mut logging = Logging::new(base.clone());
        assert!(!logging.status(day).enabled);
        assert!(!daily_path(&base, day).exists());
        assert!(!logging.append("not-started", &json!({"event":"request"}), day));
        assert!(logging.set(true, day).unwrap().enabled);
        let first = format!("{}0", logging.logger.as_ref().unwrap().prefix);
        assert!(logging.append(&first, &json!({"event":"request"}), day));
        let started = logging.logger.as_ref().unwrap().started;
        assert!(logging.set(true, day).unwrap().enabled);
        assert_eq!(logging.logger.as_ref().unwrap().started, started);
        assert!(!logging.set(false, day).unwrap().enabled);
        assert!(!logging.append(&first, &json!({"event":"response"}), day));
        assert!(logging.set(true, day).unwrap().enabled);
        assert!(!logging.append(&first, &json!({"event":"outcome"}), day));
        let second = format!("{}1", logging.logger.as_ref().unwrap().prefix);
        assert!(logging.append(&second, &json!({"event":"request"}), day));
        assert_eq!(
            std::fs::read_to_string(daily_path(&base, day))
                .unwrap()
                .lines()
                .count(),
            2
        );
        assert!(
            !Logging::new(base).status(day).enabled,
            "restarts must not restore logging"
        );
    }

    #[test]
    fn rolls_over_at_utc_midnight_without_resetting_expiry_or_session_budget() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().join("ai-debug.jsonl");
        let before = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
        let after = before.succ_opt().unwrap();
        let mut logging = Logging::new(base.clone());
        logging.set(true, before).unwrap();
        let id = format!("{}0", logging.logger.as_ref().unwrap().prefix);
        let expires = logging.status(before).expires_at;
        assert!(logging.append(&id, &json!({"event":"request"}), before));
        assert!(logging.append(&id, &json!({"event":"response"}), after));
        assert_eq!(logging.status(after).expires_at, expires);
        let old = dir.path().join("ai-debug-2026-12-31.jsonl");
        let new = dir.path().join("ai-debug-2027-01-01.jsonl");
        assert_eq!(std::fs::read_to_string(&old).unwrap().lines().count(), 1);
        assert_eq!(std::fs::read_to_string(&new).unwrap().lines().count(), 1);
        assert_eq!(
            logging.logger.as_ref().unwrap().written,
            std::fs::metadata(old).unwrap().len() + std::fs::metadata(new).unwrap().len()
        );
        assert!(!base.exists());
        logging.logger.as_mut().unwrap().written = MAX_BYTES;
        let status = logging.status(after);
        assert!(!status.enabled);
        assert_eq!(status.stopped_reason, Some("size_limit"));
    }

    #[test]
    fn reenabling_cannot_bypass_a_full_daily_file_and_rollover_keeps_private_permissions() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().join("ai-debug.jsonl");
        let day = NaiveDate::from_ymd_opt(2026, 9, 30).unwrap();
        let mut logging = Logging::new(base.clone());
        logging.set(true, day).unwrap();
        logging
            .logger
            .as_ref()
            .unwrap()
            .file
            .set_len(MAX_BYTES)
            .unwrap();
        assert_eq!(logging.status(day).stopped_reason, Some("size_limit"));
        assert!(!logging.set(true, day).unwrap().enabled);
        let tomorrow = day.succ_opt().unwrap();
        assert!(logging.set(true, tomorrow).unwrap().enabled);
        let id = format!("{}0", logging.logger.as_ref().unwrap().prefix);
        assert!(logging.append(&id, &json!({"event":"request"}), tomorrow));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                std::fs::metadata(daily_path(&base, tomorrow))
                    .unwrap()
                    .permissions()
                    .mode()
                    & 0o777,
                0o600
            );
        }
        assert_eq!(
            std::fs::metadata(daily_path(&base, day)).unwrap().len(),
            MAX_BYTES
        );
    }

    #[test]
    fn exposes_expiry_and_write_failures_as_disabled_status() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().join("ai-debug.jsonl");
        let day = NaiveDate::from_ymd_opt(2026, 9, 30).unwrap();
        let mut logging = Logging::new(base);
        logging.set(true, day).unwrap();
        logging.logger.as_mut().unwrap().started = Instant::now() - LIFETIME;
        let status = logging.status(day);
        assert!(!status.enabled);
        assert_eq!(status.stopped_reason, Some("expired"));
        assert!(status.expires_at.is_none());
        logging.set(true, day).unwrap();
        let id = format!("{}0", logging.logger.as_ref().unwrap().prefix);
        let blocked = dir.path().join("blocked");
        std::fs::write(&blocked, "not a directory").unwrap();
        logging.base = blocked.join("ai-debug.jsonl");
        assert!(!logging.append(&id, &json!({"event":"request"}), day.succ_opt().unwrap()));
        assert_eq!(logging.status(day).stopped_reason, Some("write_failed"));
        assert!(!logging.status(day).enabled);
    }

    #[tokio::test]
    async fn user_logs_are_isolated_and_owner_paths_are_not_caller_controlled() {
        use axum::{
            body::{Body, to_bytes},
            http::Request,
        };
        use tower::ServiceExt;
        let directory = tempfile::tempdir().unwrap();
        let base = directory.path().join("ai-debug.jsonl");
        let day = Utc::now().date_naive();
        let logging = Arc::new(Mutex::new(Logging::new(base.clone())));
        {
            let mut logging = logging.lock().unwrap();
            logging.set(true, day).unwrap();
            let id = format!("{}0", logging.logger.as_ref().unwrap().prefix);
            assert!(logging.append(
                &id,
                &json!({"user_id":"alice","task":"describe","body":"private alice"}),
                day
            ));
            assert!(logging.append(
                &id,
                &json!({"user_id":"bob","task":"label","body":"private bob"}),
                day
            ));
        }
        let alice =
            std::fs::read_to_string(daily_path(&user_base(&base, Some("alice")), day)).unwrap();
        assert!(alice.contains("private alice"));
        assert!(!alice.contains("private bob"));
        assert_eq!(
            user_base(&base, Some("../../secret")).parent(),
            base.parent()
        );
        let app = route_with::<()>(logging);
        let response = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/v1/ai/logs?user_id=alice")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let index: Value =
            serde_json::from_slice(&to_bytes(response.into_body(), usize::MAX).await.unwrap())
                .unwrap();
        assert_eq!(index[0]["date"], day.to_string());
        let bad = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/v1/ai/logs?date=not-a-date")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(bad.status(), StatusCode::BAD_REQUEST);
        let response = app
            .oneshot(
                Request::builder()
                    .uri(format!("/api/v1/ai/logs?user_id=alice&date={day}"))
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let data: Value =
            serde_json::from_slice(&to_bytes(response.into_body(), usize::MAX).await.unwrap())
                .unwrap();
        assert!(!data["content"].as_str().unwrap().contains("private bob"));
        USER.scope("background-owner".into(), async {
            assert_eq!(current_user().as_deref(), Some("background-owner"));
        })
        .await;
        assert!(current_user().is_none());
    }

    #[tokio::test]
    async fn settings_api_controls_local_logging_and_rejects_client_paths() {
        use axum::{
            body::{Body, to_bytes},
            http::Request,
        };
        use tower::ServiceExt;
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().join("ai-debug.jsonl");
        let logging = Arc::new(Mutex::new(Logging::new(base.clone())));
        let app = route_with::<()>(logging.clone());
        let response = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/api/v1/ai/logging")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let status: Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 10000).await.unwrap()).unwrap();
        assert_eq!(status["enabled"], false);
        assert!(!daily_path(&base, Utc::now().date_naive()).exists());
        for enabled in [true, false] {
            let response = app
                .clone()
                .oneshot(
                    Request::builder()
                        .method("PUT")
                        .uri("/api/v1/ai/logging")
                        .header("content-type", "application/json")
                        .body(Body::from(json!({"enabled":enabled}).to_string()))
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::OK);
            let status: Value =
                serde_json::from_slice(&to_bytes(response.into_body(), 10000).await.unwrap())
                    .unwrap();
            assert_eq!(status["enabled"], enabled);
            assert_eq!(status["expires_at"].is_string(), enabled);
        }
        for invalid in [
            json!({}),
            json!({"enabled":"yes"}),
            json!({"enabled":true,"file":"other.jsonl"}),
        ] {
            let response = app
                .clone()
                .oneshot(
                    Request::builder()
                        .method("PUT")
                        .uri("/api/v1/ai/logging")
                        .header("content-type", "application/json")
                        .body(Body::from(invalid.to_string()))
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::UNPROCESSABLE_ENTITY);
            assert!(logging.lock().unwrap().logger.is_none());
        }
        let blocked = dir.path().join("blocked");
        std::fs::write(&blocked, "not a directory").unwrap();
        logging.lock().unwrap().base = blocked.join("ai-debug.jsonl");
        let response = app
            .oneshot(
                Request::builder()
                    .method("PUT")
                    .uri("/api/v1/ai/logging")
                    .header("content-type", "application/json")
                    .body(Body::from("{\"enabled\":true}"))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::INTERNAL_SERVER_ERROR);
        assert!(logging.lock().unwrap().logger.is_none());
    }

    #[test]
    fn appends_json_lines_and_stops_after_expiry_or_the_size_cap() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("debug.jsonl");
        let day = NaiveDate::from_ymd_opt(2026, 9, 30).unwrap();
        let mut logger = Logger::open(&path, day, 1).unwrap();
        let daily = daily_path(&path, day);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                std::fs::metadata(&daily).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
        assert!(
            logger
                .append(&path, day, &json!({"event":"request"}))
                .unwrap()
        );
        assert!(
            logger
                .append(&path, day, &json!({"event":"response"}))
                .unwrap()
        );
        assert_eq!(std::fs::read_to_string(&daily).unwrap().lines().count(), 2);
        logger.started = Instant::now() - LIFETIME;
        assert!(
            !logger
                .append(&path, day, &json!({"event":"expired"}))
                .unwrap()
        );
        logger.started = Instant::now();
        logger.file.set_len(MAX_BYTES).unwrap();
        assert!(
            !logger
                .append(&path, day, &json!({"event":"over_limit"}))
                .unwrap()
        );
    }
}
