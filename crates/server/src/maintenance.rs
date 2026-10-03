//! Host-local maintenance. No HTTP service, browser session or AI secrets needed.
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{BufWriter, Read, Write},
    path::{Path, PathBuf},
    time::Duration,
};
use tracker_db::rusqlite::Connection;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const MAX_BACKUP_BYTES: u64 = 512 * 1024 * 1024;
const HELP: &str = "Local maintenance (run as the server OS user):
  tracker-server recover-admin --database PATH --user-id ID
  tracker-server backup --database PATH --user-id ID --output-dir DIR
  tracker-server backup-cron --database PATH --user-id ID --output-dir DIR
      --time HH:MM --frequency daily|weekly [--weekday 0-6]
  tracker-server restore-backup --database NEW_PATH --input BACKUP.json

Recovery prompts twice for a hidden temporary password; all sessions are revoked.
backup-cron prints a crontab entry, it does not install it. Paths must be absolute.
Weekly schedules require --weekday (0=Sunday). Cron uses the host's local timezone.
restore-backup refuses to overwrite a file and preserves the backup's user ID.
These commands bypass browser login: protect access to the host and its files.";

/// Return false only for normal server startup. Never fall through on malformed
/// maintenance arguments (in particular, don't accidentally create a database).
pub(super) fn run(args: Vec<String>) -> Result<bool> {
    let Some(command) = args.first().map(String::as_str) else {
        return Ok(false);
    };
    if matches!(command, "--help" | "-h") {
        println!("{HELP}");
        return Ok(true);
    }
    let allowed: &[&str] = match command {
        "recover-admin" => &["database", "user-id"],
        "backup" => &["database", "user-id", "output-dir"],
        "backup-cron" => &[
            "database",
            "user-id",
            "output-dir",
            "time",
            "frequency",
            "weekday",
        ],
        "restore-backup" => &["database", "input"],
        "--with-pass-cli" if args.len() == 1 => return Ok(false),
        _ => return Err(format!("Unknown command.\n{HELP}").into()),
    };
    let options = parse_options(&args[1..], allowed)?;
    let database = Path::new(required(&options, "database")?);
    match command {
        "recover-admin" => {
            let user = required(&options, "user-id")?;
            let mut conn = existing(database)?;
            let password = temporary_password()?;
            let username = crate::auth::recover_admin(&mut conn, user, &password)?;
            println!(
                "Administrator {username} recovered. All sessions revoked; change the temporary password on next login."
            );
        }
        "backup" => {
            let destination = write_backup(
                database,
                required(&options, "user-id")?,
                Path::new(required(&options, "output-dir")?),
            )?;
            println!("{}", destination.display());
        }
        "backup-cron" => {
            let line = cron_entry(
                &std::env::current_exe()?,
                database,
                required(&options, "user-id")?,
                Path::new(required(&options, "output-dir")?),
                required(&options, "time")?,
                required(&options, "frequency")?,
                options.get("weekday").map(String::as_str),
            )?;
            println!("{line}");
        }
        "restore-backup" => {
            let user = restore_backup(database, Path::new(required(&options, "input")?))?;
            println!(
                "Restored {}. Set TRACKER_USER_ID={user} and bootstrap a new administrator on server startup. Credentials and AI keys are not in JSON backups.",
                database.display()
            );
        }
        _ => unreachable!(),
    }
    Ok(true)
}

fn parse_options(args: &[String], allowed: &[&str]) -> Result<BTreeMap<String, String>> {
    if args.len() % 2 != 0 {
        return Err("Options require --name VALUE pairs".into());
    }
    let mut options = BTreeMap::new();
    for pair in args.chunks_exact(2) {
        let name = pair[0].strip_prefix("--").ok_or("Expected --option")?;
        if !allowed.contains(&name) || pair[1].is_empty() || pair[1].starts_with("--") {
            return Err(format!("Invalid option: {}", pair[0]).into());
        }
        if options.insert(name.to_owned(), pair[1].clone()).is_some() {
            return Err(format!("Duplicate option: --{name}").into());
        }
    }
    Ok(options)
}
fn required<'a>(options: &'a BTreeMap<String, String>, name: &str) -> Result<&'a str> {
    options
        .get(name)
        .map(String::as_str)
        .ok_or_else(|| format!("Missing --{name}").into())
}
fn existing(database: &Path) -> Result<Connection> {
    let conn = tracker_db::open_existing(database)?;
    conn.busy_timeout(Duration::from_secs(30))?;
    Ok(conn)
}

fn write_backup(database: &Path, user_id: &str, directory: &Path) -> Result<PathBuf> {
    let conn = existing(database)?;
    let known: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM users WHERE id=?1)",
        [user_id],
        |row| row.get(0),
    )?;
    if !known {
        return Err("Unknown user ID; no backup written".into());
    }
    let backup = crate::personal_export::backup(&conn, user_id)?;
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(directory)?;
    // Same-directory temporary file + no-clobber publication: partial exports
    // never look like successful backups, and concurrent runs cannot overwrite.
    let mut temporary = tempfile::NamedTempFile::new_in(directory)?;
    {
        let mut writer = BufWriter::new(temporary.as_file_mut());
        serde_json::to_writer(&mut writer, &backup)?;
        writer.write_all(b"\n")?;
        writer.flush()?;
    }
    temporary.as_file().sync_all()?;
    let name = format!(
        "fitness-tracker-{}-{}.json",
        chrono::Utc::now().format("%Y%m%dT%H%M%SZ"),
        uuid::Uuid::now_v7()
    );
    let destination = directory.join(name);
    temporary.persist_noclobber(&destination)?;
    sync_directory(directory)?;
    Ok(destination)
}

fn restore_backup(database: &Path, input: &Path) -> Result<String> {
    if database.exists() {
        return Err("Destination already exists; restore into a new database path".into());
    }
    let mut bytes = Vec::new();
    File::open(input)?
        .take(MAX_BACKUP_BYTES + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_BACKUP_BYTES {
        return Err("Backup exceeds 512 MiB".into());
    }
    let backup = serde_json::from_slice(&bytes)?;
    let parent = database
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let temporary = tempfile::NamedTempFile::new_in(parent)?;
    let mut conn = tracker_db::open(temporary.path())?;
    // Publish a standalone database, never one dependent on temporary WAL files.
    conn.pragma_update(None, "journal_mode", "DELETE")?;
    let user = crate::restore::restore_fresh(&mut conn, &backup)?;
    conn.close().map_err(|(_, e)| e)?;
    temporary.as_file().sync_all()?;
    temporary.persist_noclobber(database)?;
    sync_directory(parent)?;
    Ok(user)
}

fn sync_directory(directory: &Path) -> Result<()> {
    #[cfg(unix)]
    File::open(directory)?.sync_all()?;
    #[cfg(not(unix))]
    let _ = directory;
    Ok(())
}

fn cron_entry(
    binary: &Path,
    database: &Path,
    user: &str,
    directory: &Path,
    time: &str,
    frequency: &str,
    weekday: Option<&str>,
) -> Result<String> {
    for path in [binary, database, directory] {
        if !path.is_absolute() {
            return Err("Cron requires absolute binary, database and output paths".into());
        }
    }
    let parts: Vec<_> = time.split(':').collect();
    if parts.len() != 2
        || parts
            .iter()
            .any(|p| p.len() != 2 || !p.bytes().all(|b| b.is_ascii_digit()))
    {
        return Err("Time must be HH:MM (24-hour host-local time)".into());
    }
    let hour: u8 = parts[0].parse()?;
    let minute: u8 = parts[1].parse()?;
    if hour > 23 || minute > 59 {
        return Err("Invalid backup time".into());
    }
    let day = match (frequency, weekday) {
        ("daily", None) => "*",
        ("weekly", Some(day)) if matches!(day, "0" | "1" | "2" | "3" | "4" | "5" | "6") => day,
        _ => return Err("Use daily without --weekday, or weekly with --weekday 0-6".into()),
    };
    let binary = binary.to_str().ok_or("Cron paths must be UTF-8")?;
    let database = database.to_str().ok_or("Cron paths must be UTF-8")?;
    let directory = directory.to_str().ok_or("Cron paths must be UTF-8")?;
    Ok(format!(
        "{minute} {hour} * * {day} {} backup --database {} --user-id {} --output-dir {}",
        cron_quote(binary)?,
        cron_quote(database)?,
        cron_quote(user)?,
        cron_quote(directory)?
    ))
}
fn cron_quote(value: &str) -> Result<String> {
    if value.contains(['\n', '\r', '\0', '\\']) {
        return Err("Cron values cannot contain newlines, NUL or backslashes".into());
    }
    // Cron interprets % before the shell, even inside single quotes.
    Ok(format!("'{}'", value.replace('\'', "'\"'\"'")).replace('%', "\\%"))
}

#[cfg(unix)]
fn temporary_password() -> Result<String> {
    use std::{
        io::{BufRead, BufReader},
        process::{Command, Stdio},
    };
    // Never accept a secret in argv, environment or piped stdin. Read the
    // controlling terminal, not the server's potentially redirected stdin.
    let mut tty = fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open("/dev/tty")?;
    let saved = Command::new("stty")
        .arg("-g")
        .stdin(Stdio::from(tty.try_clone()?))
        .output()?;
    if !saved.status.success() {
        return Err("Cannot read terminal settings".into());
    }
    let mode = String::from_utf8(saved.stdout)?.trim().to_owned();
    struct Terminal {
        tty: File,
        mode: String,
    }
    impl Drop for Terminal {
        fn drop(&mut self) {
            if let Ok(tty) = self.tty.try_clone() {
                let _ = Command::new("stty")
                    .arg(&self.mode)
                    .stdin(Stdio::from(tty))
                    .status();
            }
        }
    }
    let _restore = Terminal {
        tty: tty.try_clone()?,
        mode,
    };
    if !Command::new("stty")
        .arg("-echo")
        .stdin(Stdio::from(tty.try_clone()?))
        .status()?
        .success()
    {
        return Err("Cannot disable terminal echo".into());
    }
    let mut read = |prompt: &str| -> Result<String> {
        tty.write_all(prompt.as_bytes())?;
        tty.flush()?;
        let mut bytes = Vec::new();
        BufReader::new(tty.try_clone()?)
            .take(1027)
            .read_until(b'\n', &mut bytes)?;
        tty.write_all(b"\n")?;
        if bytes.last() != Some(&b'\n') {
            return Err("Password input too long or terminal closed".into());
        }
        bytes.pop();
        if bytes.last() == Some(&b'\r') {
            bytes.pop();
        }
        Ok(String::from_utf8(bytes)?)
    };
    let password = read("New temporary password: ")?;
    if password != read("Confirm temporary password: ")? {
        return Err("Passwords do not match; nothing changed".into());
    }
    Ok(password)
}
#[cfg(not(unix))]
fn temporary_password() -> Result<String> {
    Err("Interactive recovery is supported on Unix hosts (including macOS)".into())
}

#[cfg(test)]
#[path = "maintenance_tests.rs"]
mod tests;
