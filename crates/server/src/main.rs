//! Startup, maintenance dispatch and credential-safe launcher.

mod ai;
mod ai_debug;
mod ai_key;
mod ai_vault;
mod application;
mod auth;
mod check_ins;
mod custom_foods;
mod describe;
mod diary;
mod diary_recipes;
#[cfg(test)]
mod diary_recipes_tests;
#[cfg(test)]
mod fixtures;
mod food_api;
mod food_classifier;
mod goals;
mod import;
mod import_staging;
mod label_scan;
mod library;
mod macro_reports;
mod maintenance;
mod off;
mod outbound;
mod personal_data;
mod personal_export;
mod programs;
mod recipe_import;
mod recipes;
mod reporting;
mod request_context;
mod restore;
mod serving_lookup;
mod sharing;
mod tandoor;
mod user_settings;
#[cfg(feature = "web")]
mod web_assets;
mod weigh_ins;
use request_context::Owner;

use std::{
    net::SocketAddr,
    path::{Path as FilePath, PathBuf},
    process::Command,
    sync::Arc,
};

#[derive(Clone)]
struct AppState {
    database: Arc<PathBuf>,
}

impl From<Owner> for AppState {
    fn from(owner: Owner) -> Self {
        Self {
            database: owner.database,
        }
    }
}

// Cargo aliases cannot wrap external commands. The run-web alias builds
// the binary normally, then this launcher re-executes it via Proton Pass CLI.
// No secret is injected into Cargo or its build scripts.
fn pass_cli_command(executable: &FilePath) -> Command {
    let mut command = Command::new("pass-cli");
    command
        .args(["run", "--env-file", ".env/server.env", "--"])
        .arg(executable);
    command
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    if maintenance::run(std::env::args().skip(1).collect())? {
        return Ok(());
    }
    if std::env::args_os()
        .skip(1)
        .any(|arg| arg == std::ffi::OsStr::new("--with-pass-cli"))
    {
        let status = pass_cli_command(&std::env::current_exe()?).status()?;
        if !status.success() {
            std::process::exit(status.code().unwrap_or(1));
        }
        return Ok(());
    }
    let database = std::env::var_os("TRACKER_DATABASE")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("data/tracker.sqlite"));
    let address: SocketAddr = std::env::var("TRACKER_LISTEN")
        .unwrap_or_else(|_| "127.0.0.1:3000".into())
        .parse()?;
    let user_id = std::env::var("TRACKER_USER_ID").unwrap_or_else(|_| "single-user".into());
    drop(tracker_db::open(&database)?);
    let state = AppState {
        database: Arc::new(database),
    };
    let auth = auth::initialize(state.clone(), &user_id)?;
    ai_key::initialize()?;
    tandoor::initialize()?;
    let listener = tokio::net::TcpListener::bind(address).await?;
    library::start(state.clone())
        .await
        .map_err(|code| format!("Could not resume library imports: {code}"))?;
    tandoor::start(state.clone());
    axum::serve(listener, auth::protect(application::app(state), auth)).await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::pass_cli_command;
    #[test]
    fn run_web_launches_pass_cli_without_passing_a_secret_on_command_line() {
        let command = pass_cli_command(std::path::Path::new("/tmp/tracker-server"));
        assert_eq!(command.get_program(), "pass-cli");
        let args: Vec<_> = command.get_args().collect();
        assert_eq!(
            args,
            [
                "run",
                "--env-file",
                ".env/server.env",
                "--",
                "/tmp/tracker-server"
            ]
        );
    }
}
