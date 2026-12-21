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
    /// Not downloaded: this path in the data directory does not exist, so
    /// the source is skipped.
    Missing(PathBuf),
    /// Skipped: no data directory and no path for this source.
    NotGiven,
}

/// A reference catalogue, in import order (see [`Source::ALL`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Cnf,
    Fdc(fdc::Dataset),
    Off,
}

impl Source {
    pub const ALL: [Source; 6] = [
        Source::Cnf,
        Source::Fdc(fdc::Dataset::Foundation),
        Source::Fdc(fdc::Dataset::SrLegacy),
        Source::Fdc(fdc::Dataset::Fndds),
        Source::Fdc(fdc::Dataset::Branded),
        Source::Off,
    ];

    /// The command-line option giving this source's path.
    pub fn flag(self) -> &'static str {
        match self {
            Source::Cnf => "--cnf",
            Source::Fdc(fdc::Dataset::Foundation) => "--fdc-foundation",
            Source::Fdc(fdc::Dataset::SrLegacy) => "--fdc-sr-legacy",
            Source::Fdc(fdc::Dataset::Fndds) => "--fdc-fndds",
            Source::Fdc(fdc::Dataset::Branded) => "--fdc-branded",
            Source::Off => "--off",
        }
    }

    pub fn from_flag(flag: &str) -> Option<Source> {
        Source::ALL.into_iter().find(|source| source.flag() == flag)
    }

    pub fn name(self) -> &'static str {
        match self {
            Source::Cnf => "cnf",
            Source::Fdc(fdc::Dataset::Foundation) => "foundation",
            Source::Fdc(fdc::Dataset::SrLegacy) => "sr-legacy",
            Source::Fdc(fdc::Dataset::Fndds) => "fndds",
            Source::Fdc(fdc::Dataset::Branded) => "branded",
            Source::Off => "off",
        }
    }

    /// Where the source is expected inside a data directory. For OFF, the
    /// uncompressed export if present, else the gzip as downloaded.
    fn path_in(self, data: &Path) -> PathBuf {
        match self {
            Source::Cnf => data.join("cnf"),
            Source::Fdc(_) => data.join("fdc").join(self.name()),
            Source::Off => {
                let csv = data.join("off/en.openfoodfacts.org.products.csv");
                if csv.exists() {
                    csv
                } else {
                    csv.with_extension("csv.gz")
                }
            }
        }
    }

    fn import(self, conn: &mut Connection, path: &Path) -> Result<ImportStats, Error> {
        match self {
            Source::Cnf => cnf::import(conn, path),
            Source::Fdc(dataset) => fdc::import(conn, path, dataset),
            Source::Off => off::import(conn, path, &["en:canada", "en:united-states"]),
        }
    }
}

/// Where to find the downloaded sources: an optional data directory laid
/// out as in the install guide, and paths given for individual sources,
/// which win over it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Locations {
    pub data: Option<PathBuf>,
    pub given: Vec<(Source, PathBuf)>,
}

enum Location {
    /// No data directory and no path given.
    Unset,
    /// Inside the data directory; skipped if not downloaded.
    Expected(PathBuf),
    /// Given explicitly, so it must exist.
    Given(PathBuf),
}

impl Locations {
    fn of(&self, source: Source) -> Location {
        if let Some((_, path)) = self.given.iter().find(|(given, _)| *given == source) {
            Location::Given(path.clone())
        } else if let Some(data) = &self.data {
            Location::Expected(source.path_in(data))
        } else {
            Location::Unset
        }
    }
}

/// Every source that was downloaded or given, in [`Source::ALL`] order,
/// so any subset works. A given path that does not exist, or a source
/// that is present but incomplete or malformed, is an error naming it.
/// Each importer retains its existing transactions and repeat-import
/// behavior; this is not an atomic batch.
pub fn import(
    conn: &mut Connection,
    locations: &Locations,
    allow_existing: bool,
) -> Result<Vec<(Source, Outcome)>, Error> {
    ensure_catalogue_only(conn, allow_existing)?;
    match &locations.data {
        // A mistyped data directory would otherwise skip every source.
        Some(data) if !data.is_dir() => {
            return Err(format!("data directory {} not found", data.display()).into());
        }
        None if locations.given.is_empty() => {
            return Err("nothing to import: give a data directory or a source path".into());
        }
        _ => {}
    }
    Source::ALL
        .into_iter()
        .map(|source| Ok((source, import_from(conn, source, locations.of(source))?)))
        .collect()
}

fn import_from(
    conn: &mut Connection,
    source: Source,
    location: Location,
) -> Result<Outcome, Error> {
    let path = match location {
        Location::Unset => return Ok(Outcome::NotGiven),
        Location::Expected(path) if !path.exists() => return Ok(Outcome::Missing(path)),
        Location::Expected(path) | Location::Given(path) => path,
    };
    if !path.exists() {
        return Err(failure(source, &path, "not found"));
    }
    source
        .import(conn, &path)
        .map(Outcome::Imported)
        .map_err(|error| failure(source, &path, error))
}

fn failure(source: Source, path: &Path, error: impl std::fmt::Display) -> Error {
    format!("{} ({}): {error}", source.name(), path.display()).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn in_data(data: &Path) -> Locations {
        Locations {
            data: Some(data.to_path_buf()),
            given: Vec::new(),
        }
    }

    #[test]
    fn refuses_personal_database_before_reading_inputs_and_preserves_rows() {
        let mut conn = tracker_db::open_in_memory().unwrap();
        assert!(ensure_catalogue_only(&conn, false).is_ok());
        conn.execute("INSERT INTO users(id) VALUES ('owner')", [])
            .unwrap();
        assert!(
            import(&mut conn, &in_data(Path::new("missing-inputs")), false)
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

    fn outcomes(locations: &Locations) -> Result<Vec<(Source, Outcome)>, Error> {
        let mut conn = tracker_db::open_in_memory().unwrap();
        import(&mut conn, locations, false)
    }

    fn imported(results: &[(Source, Outcome)]) -> Vec<&'static str> {
        results
            .iter()
            .filter(|(_, outcome)| matches!(outcome, Outcome::Imported(stats) if stats.added > 0))
            .map(|(source, _)| source.name())
            .collect()
    }

    fn missing(results: &[(Source, Outcome)]) -> Vec<(&'static str, PathBuf)> {
        results
            .iter()
            .filter_map(|(source, outcome)| match outcome {
                Outcome::Missing(path) => Some((source.name(), path.clone())),
                _ => None,
            })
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

        let results = outcomes(&in_data(data.path())).unwrap();
        assert_eq!(imported(&results), ["cnf", "off"]);
        assert_eq!(
            missing(&results),
            ["foundation", "sr-legacy", "fndds", "branded"]
                .map(|name| (name, data.path().join("fdc").join(name)))
        );
    }

    #[test]
    fn imports_sources_from_given_paths_without_a_data_directory() {
        let locations = Locations {
            data: None,
            given: vec![
                (Source::Cnf, fixture("cnf")),
                (Source::Fdc(fdc::Dataset::SrLegacy), fixture("fdc/sr")),
                (Source::Off, fixture("off/products.csv")),
            ],
        };
        let results = outcomes(&locations).unwrap();
        assert_eq!(imported(&results), ["cnf", "sr-legacy", "off"]);
        let not_given: Vec<_> = results
            .iter()
            .filter(|(_, outcome)| *outcome == Outcome::NotGiven)
            .map(|(source, _)| source.name())
            .collect();
        assert_eq!(not_given, ["foundation", "fndds", "branded"]);
    }

    #[test]
    fn a_given_path_wins_over_the_data_directory() {
        let data = tempfile::tempdir().unwrap();
        let mut locations = in_data(data.path());
        locations.given.push((Source::Cnf, fixture("cnf")));
        let results = outcomes(&locations).unwrap();
        assert_eq!(imported(&results), ["cnf"]);
        assert_eq!(missing(&results).len(), 5);
    }

    #[test]
    fn a_given_path_must_exist() {
        let data = tempfile::tempdir().unwrap();
        let mut locations = in_data(data.path());
        locations
            .given
            .push((Source::Off, data.path().join("off.csv.gz")));
        let error = outcomes(&locations).unwrap_err().to_string();
        assert!(error.starts_with("off ("), "{error}");
        assert!(error.ends_with("): not found"), "{error}");
    }

    #[test]
    fn an_empty_data_directory_imports_nothing() {
        let data = tempfile::tempdir().unwrap();
        let results = outcomes(&in_data(data.path())).unwrap();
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
    fn rejects_a_missing_data_directory_or_nothing_to_import() {
        let error = outcomes(&in_data(Path::new("missing-inputs"))).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("data directory missing-inputs not found")
        );
        let error = outcomes(&Locations::default()).unwrap_err();
        assert!(error.to_string().starts_with("nothing to import"));
    }

    #[test]
    fn names_a_source_that_is_present_but_incomplete() {
        let data = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(data.path().join("fdc/sr-legacy")).unwrap();
        let error = outcomes(&in_data(data.path())).unwrap_err().to_string();
        assert!(error.starts_with("sr-legacy ("), "{error}");
    }

    #[test]
    fn every_source_has_a_distinct_flag() {
        for source in Source::ALL {
            assert_eq!(Source::from_flag(source.flag()), Some(source));
        }
        assert_eq!(Source::from_flag("--usda"), None);
    }

    #[test]
    fn spike_database_is_outside_the_input_directory() {
        let (dir, conn) = crate::spike::fresh_db("spike.sqlite");
        assert!(!dir.path().starts_with(crate::spike::data_dir()));
        assert!(dir.path().join("spike.sqlite").exists());
        assert!(!tracker_db::has_personal_data(&conn).unwrap());
    }
}
