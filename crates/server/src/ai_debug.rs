//! Temporary, opt-in payload logs. Never log auth headers, keys or image data.
use crate::ai_key::Active;
use serde_json::{Value, json};
use std::{
    fs::{File, OpenOptions},
    io::{self, Write},
    path::Path,
    sync::{Mutex, OnceLock, atomic::{AtomicU64, Ordering}},
    time::{Duration, Instant},
};

const MAX_BYTES: u64 = 10 * 1024 * 1024;
const MAX_BODY: usize = 256 * 1024;
const LIFETIME: Duration = Duration::from_secs(3600);
static LOGGER: OnceLock<Option<Logger>> = OnceLock::new();
static NEXT_ID: AtomicU64 = AtomicU64::new(0);

struct Logger {
    started: Instant,
    file: Mutex<File>,
}

impl Logger {
    fn open(path: &Path) -> io::Result<Self> {
        if let Some(parent) = path.parent().filter(|parent| !parent.as_os_str().is_empty()) {
            std::fs::create_dir_all(parent)?;
        }
        let mut options = OpenOptions::new();
        options.create(true).append(true);
        #[cfg(unix)] {
            use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
            options.mode(0o600);
            if path.exists() { std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?; }
        }
        Ok(Self { started: Instant::now(), file: Mutex::new(options.open(path)?) })
    }

    fn append(&self, record: &Value) -> io::Result<bool> {
        if self.started.elapsed() >= LIFETIME { return Ok(false); }
        let mut line = serde_json::to_vec(record)?;
        line.push(b'\n');
        let mut file = self.file.lock().map_err(|_| io::Error::other("AI debug log lock failed"))?;
        if file.metadata()?.len().saturating_add(line.len() as u64) > MAX_BYTES { return Ok(false); }
        file.write_all(&line)?;
        Ok(true)
    }
}

fn logger() -> Option<&'static Logger> {
    LOGGER.get_or_init(|| {
        let path = std::env::var_os("TRACKER_AI_DEBUG_LOG")?;
        if path.is_empty() { return None; }
        match Logger::open(Path::new(&path)) {
            Ok(logger) => {
                eprintln!("AI payload logging enabled for one hour, capped at 10 MiB; food descriptions are sensitive. Authentication and images are redacted.");
                Some(logger)
            }
            Err(_) => { eprintln!("Could not open AI payload log; payload logging disabled"); None }
        }
    }).as_ref()
}

pub struct Call {
    id: String,
    task: String,
    started: Instant,
    endpoint_override: bool,
}

pub fn begin(task: &str, active: &Active, body: &Value, endpoint_override: bool) -> Option<Call> {
    let logger = logger()?;
    let call = Call {
        id: format!("{}-{}-{}", chrono::Utc::now().timestamp_millis(), std::process::id(), NEXT_ID.fetch_add(1, Ordering::Relaxed)),
        task: task.into(), started: Instant::now(), endpoint_override,
    };
    let record = call.record(active, "request", body, None, endpoint_override);
    match logger.append(&record) {
        Ok(true) => Some(call),
        Ok(false) => None,
        Err(_) => { eprintln!("Could not append AI payload log"); None }
    }
}

impl Call {
    pub fn id(&self) -> &str { &self.id }

    pub fn finish(&self, active: &Active, body: &Value, http_status: Option<u16>) {
        if let Some(logger) = logger() {
            if logger.append(&self.record(active, if http_status.is_some() { "response" } else { "network_failure" }, body, http_status, self.endpoint_override)).is_err() {
                eprintln!("Could not append AI payload log");
            }
        }
    }

    fn record(&self, active: &Active, event: &str, body: &Value, http_status: Option<u16>, endpoint_override: bool) -> Value {
        let mut body = redact(body, &active.secret);
        let serialized = body.to_string();
        let truncated = serialized.len() > MAX_BODY;
        if truncated { body = Value::String(serialized.chars().take(MAX_BODY / 4).collect()); }
        json!({
            "at": chrono::Utc::now().to_rfc3339(), "call_id": self.id, "task": self.task,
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
    if let Some(logger) = logger() {
        let saved = outcome_record(task, call_id, active, attempt).map_err(io::Error::other)
            .and_then(|record| logger.append(&record));
        if saved.is_err() { eprintln!("Could not append AI payload log"); }
    }
}

fn outcome_record(task: &str, call_id: &str, active: &Active, attempt: &impl serde::Serialize) -> serde_json::Result<Value> {
    let mut record = serde_json::to_value(attempt)?;
    record["at"] = json!(chrono::Utc::now().to_rfc3339());
    record["event"] = json!("outcome");
    record["task"] = json!(task);
    record["call_id"] = json!(call_id);
    Ok(redact(&record, &active.secret))
}

fn redact(value: &Value, secret: &str) -> Value {
    match value {
        Value::String(text) if text.starts_with("data:image/") => json!({"redacted": "image", "characters": text.len()}),
        Value::String(text) => Value::String(if secret.is_empty() { text.clone() } else { text.replace(secret, "[REDACTED]") }),
        Value::Array(items) => Value::Array(items.iter().map(|item| redact(item, secret)).collect()),
        Value::Object(fields) => Value::Object(fields.iter().map(|(key, value)| {
            let protected = ["authorization", "api_key", "apikey", "x-api-key", "x-goog-api-key", "secret", "access_token", "token"].contains(&key.to_lowercase().as_str());
            let image = key == "data" && (fields.contains_key("media_type") || fields.contains_key("mime_type"));
            (if secret.is_empty() { key.clone() } else { key.replace(secret, "[REDACTED]") }, if protected { json!("[REDACTED]") }
                else if image { json!({"redacted": "image", "characters": value.as_str().map(str::len)}) }
                else { redact(value, secret) })
        }).collect()),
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
        let active = Active { id: "7".into(), provider: crate::ai_key::Provider::Openrouter,
            secret: "private-api-token".into(), model: "classifier".into() };
        let call = Call { id: "local-123".into(), task: "food_classifier".into(), started: Instant::now(), endpoint_override: true };
        let request = call.record(&active, "request", &json!({"messages":[{"content":"two eggs"}]}), None, true);
        let response = call.record(&active, "response", &json!({"error":"Rejected private-api-token"}), Some(401), true);
        assert_eq!(request["call_id"], response["call_id"]);
        assert_eq!(response["http_status"], 401);
        assert!(response["endpoint_override"].as_bool().unwrap());
        assert!(!response.to_string().contains("private-api-token"));
        let oversized = call.record(&active, "response", &json!("x".repeat(MAX_BODY * 2)), Some(200), false);
        assert_eq!(oversized["truncated"], true);
        assert!(oversized.to_string().len() < MAX_BODY);
    }

    #[test]
    fn records_domain_rejections_separately_from_successful_http_responses() {
        let active = Active { id: "7".into(), provider: crate::ai_key::Provider::Openrouter,
            secret: "private-api-token".into(), model: "parser".into() };
        let record = outcome_record("describe", "local-123", &active,
            &json!({"outcome":"failed", "http_status":200, "reason":"invalid_proposal",
                "validation_error":"empty_unit", "request_id":"echoed-private-api-token"})).unwrap();
        assert_eq!(record["call_id"], "local-123");
        assert_eq!(record["event"], "outcome");
        assert_eq!(record["http_status"], 200);
        assert_eq!(record["validation_error"], "empty_unit");
        assert!(!record.to_string().contains("private-api-token"));
    }

    #[test]
    fn appends_json_lines_and_stops_after_expiry_or_the_size_cap() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("debug.jsonl");
        let mut logger = Logger::open(&path).unwrap();
        #[cfg(unix)] {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        }
        assert!(logger.append(&json!({"event":"request"})).unwrap());
        assert!(logger.append(&json!({"event":"response"})).unwrap());
        assert_eq!(std::fs::read_to_string(&path).unwrap().lines().count(), 2);
        logger.started = Instant::now() - LIFETIME;
        assert!(!logger.append(&json!({"event":"expired"})).unwrap());
        logger.started = Instant::now();
        logger.file.lock().unwrap().set_len(MAX_BYTES).unwrap();
        assert!(!logger.append(&json!({"event":"over_limit"})).unwrap());
    }
}
