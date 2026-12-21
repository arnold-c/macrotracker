//! The server chosen on the setup page, kept in the app's config
//! directory (ADR 0013).

use std::{fs, io, path::Path};

use tauri::Url;

use crate::server;

const FILE: &str = "server-origin.txt";

/// The saved server, if one was saved and still parses as an origin.
pub fn load(dir: &Path) -> Option<Url> {
    let raw = fs::read_to_string(dir.join(FILE)).ok()?;
    server::origin(raw.trim()).ok()
}

pub fn store(dir: &Path, origin: &Url) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    fs::write(dir.join(FILE), origin.as_str())
}

#[cfg(test)]
mod tests {
    use super::{FILE, load, store};
    use std::{fs, path::PathBuf};
    use tauri::Url;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("tracker-app-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn round_trips_an_origin() {
        let dir = scratch("round-trip");
        assert_eq!(load(&dir), None);
        let origin = Url::parse("https://fitness.example.com").unwrap();
        store(&dir, &origin).unwrap();
        assert_eq!(load(&dir), Some(origin));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn ignores_a_file_that_is_not_an_origin() {
        let dir = scratch("invalid");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(FILE), "http://fitness.example.com/diary").unwrap();
        assert_eq!(load(&dir), None);
        fs::remove_dir_all(dir).unwrap();
    }
}
