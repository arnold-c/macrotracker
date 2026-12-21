//! Ordered local reference-catalogue loading; never replaces the database.

use std::path::{Path, PathBuf};
use tracker_db::rusqlite::Connection;

use crate::{Error, ImportStats, cnf, fdc, off};

/// Refuse any owned database unless the operator explicitly opts in. This
/// includes owners without activity so new personal categories stay protected.
pub fn ensure_catalogue_only(conn: &Connection, allow_existing: bool) -> Result<(), Error> {
    if !allow_existing && tracker_db::has_personal_data(conn)? {
        return Err("database contains personal data; use --allow-existing to import catalogues alongside it".into());
    }
    Ok(())
}

/// What the catalogue import did with one source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Imported(ImportStats),
    /// Not downloaded: this path does not exist, so the source is skipped.
    Missing(PathBuf),
}

/// CNF, four FDC datasets, then OFF, each only if it was downloaded, so
/// any subset works. A source that is present but incomplete or malformed
/// is an error naming it. Each importer retains its existing transactions
/// and repeat-import behavior; this is not an atomic batch.
pub fn import(
    conn: &mut Connection,
    data: &Path,
    allow_existing: bool,
) -> Result<Vec<(&'static str, Outcome)>, Error> {
    ensure_catalogue_only(conn, allow_existing)?;
    // A mistyped data directory would otherwise skip every source.
    if !data.is_dir() {
        return Err(format!("data directory {} not found", data.display()).into());
    }
    let mut results = vec![(
        "cnf",
        import_if_present("cnf", data.join("cnf"), |dir| cnf::import(conn, dir))?,
    )];
    for (name, dataset) in [
        ("foundation", fdc::Dataset::Foundation),
        ("sr-legacy", fdc::Dataset::SrLegacy),
        ("fndds", fdc::Dataset::Fndds),
        ("branded", fdc::Dataset::Branded),
    ] {
        let dir = data.join("fdc").join(name);
        results.push((
            name,
            import_if_present(name, dir, |dir| fdc::import(conn, dir, dataset))?,
        ));
    }
    results.push((
        "off",
        import_if_present("off", off_path(data), |path| {
            off::import(conn, path, &["en:canada", "en:united-states"])
        })?,
    ));
    Ok(results)
}

/// The uncompressed OFF export if present, else the gzip as downloaded.
fn off_path(data: &Path) -> PathBuf {
    let csv = data.join("off/en.openfoodfacts.org.products.csv");
    if csv.exists() {
        csv
    } else {
        csv.with_extension("csv.gz")
    }
}

fn import_if_present(
    name: &str,
    path: PathBuf,
    import: impl FnOnce(&Path) -> Result<ImportStats, Error>,
) -> Result<Outcome, Error> {
    if !path.exists() {
        return Ok(Outcome::Missing(path));
    }
    import(&path)
        .map(Outcome::Imported)
        .map_err(|error| format!("{name} ({}): {error}", path.display()).into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refuses_personal_database_before_reading_inputs_and_preserves_rows() {
        let mut conn = tracker_db::open_in_memory().unwrap();
        assert!(ensure_catalogue_only(&conn, false).is_ok());
        conn.execute("INSERT INTO users(id) VALUES ('owner')", [])
            .unwrap();
        assert!(
            import(&mut conn, Path::new("missing-inputs"), false)
                .unwrap_err()
                .to_string()
                .contains("--allow-existing")
        );
        assert!(ensure_catalogue_only(&conn, true).is_ok());
        assert!(tracker_db::has_personal_data(&conn).unwrap());
    }

    fn fixture(path: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(path)
    }

    fn outcomes(data: &Path) -> Result<Vec<(&'static str, Outcome)>, Error> {
        let mut conn = tracker_db::open_in_memory().unwrap();
        import(&mut conn, data, false)
    }

    fn imported(results: &[(&'static str, Outcome)]) -> Vec<&'static str> {
        results
            .iter()
            .filter(|(_, outcome)| matches!(outcome, Outcome::Imported(stats) if stats.added > 0))
            .map(|(name, _)| *name)
            .collect()
    }

    #[test]
    fn imports_only_the_downloaded_sources() {
        let data = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(data.path().join("cnf")).unwrap();
        for file in std::fs::read_dir(fixture("cnf")).unwrap() {
            let file = file.unwrap();
            std::fs::copy(file.path(), data.path().join("cnf").join(file.file_name())).unwrap();
        }
        std::fs::create_dir_all(data.path().join("off")).unwrap();
        std::fs::copy(
            fixture("off/products.csv"),
            data.path().join("off/en.openfoodfacts.org.products.csv"),
        )
        .unwrap();

        let results = outcomes(data.path()).unwrap();
        assert_eq!(imported(&results), ["cnf", "off"]);
        let missing: Vec<_> = results
            .iter()
            .filter_map(|(name, outcome)| match outcome {
                Outcome::Missing(path) => Some((*name, path.clone())),
                Outcome::Imported(_) => None,
            })
            .collect();
        assert_eq!(
            missing,
            ["foundation", "sr-legacy", "fndds", "branded"]
                .map(|name| (name, data.path().join("fdc").join(name)))
        );
    }

    #[test]
    fn an_empty_data_directory_imports_nothing() {
        let data = tempfile::tempdir().unwrap();
        let results = outcomes(data.path()).unwrap();
        assert_eq!(results.len(), 6);
        assert!(
            results
                .iter()
                .all(|(_, outcome)| matches!(outcome, Outcome::Missing(_)))
        );
        assert_eq!(
            results.last().unwrap().1,
            Outcome::Missing(data.path().join("off/en.openfoodfacts.org.products.csv.gz"))
        );
    }

    #[test]
    fn rejects_a_missing_data_directory() {
        let error = outcomes(Path::new("missing-inputs")).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("data directory missing-inputs not found")
        );
    }

    #[test]
    fn names_a_source_that_is_present_but_incomplete() {
        let data = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(data.path().join("fdc/sr-legacy")).unwrap();
        let error = outcomes(data.path()).unwrap_err().to_string();
        assert!(error.starts_with("sr-legacy ("), "{error}");
    }

    #[test]
    fn spike_database_is_outside_the_input_directory() {
        let (dir, conn) = crate::spike::fresh_db("spike.sqlite");
        assert!(!dir.path().starts_with(crate::spike::data_dir()));
        assert!(dir.path().join("spike.sqlite").exists());
        assert!(!tracker_db::has_personal_data(&conn).unwrap());
    }
}
