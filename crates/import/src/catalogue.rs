//! Ordered local reference-catalogue loading; never replaces the database.

use std::path::Path;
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

/// CNF, four FDC datasets, then OFF. Each importer retains its existing
/// transactions and repeat-import behavior; this is not an atomic batch.
pub fn import(
    conn: &mut Connection,
    data: &Path,
    allow_existing: bool,
) -> Result<Vec<(&'static str, ImportStats)>, Error> {
    ensure_catalogue_only(conn, allow_existing)?;
    let mut results = vec![("cnf", cnf::import(conn, &data.join("cnf"))?)];
    for (name, dataset) in [
        ("foundation", fdc::Dataset::Foundation),
        ("sr-legacy", fdc::Dataset::SrLegacy),
        ("fndds", fdc::Dataset::Fndds),
        ("branded", fdc::Dataset::Branded),
    ] {
        results.push((
            name,
            fdc::import(conn, &data.join("fdc").join(name), dataset)?,
        ));
    }
    let csv = data.join("off/en.openfoodfacts.org.products.csv");
    let off_path = if csv.exists() {
        csv
    } else {
        csv.with_extension("csv.gz")
    };
    results.push((
        "off",
        off::import(conn, &off_path, &["en:canada", "en:united-states"])?,
    ));
    Ok(results)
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

    #[test]
    fn spike_database_is_outside_the_input_directory() {
        let (dir, conn) = crate::spike::fresh_db("spike.sqlite");
        assert!(!dir.path().starts_with(crate::spike::data_dir()));
        assert!(dir.path().join("spike.sqlite").exists());
        assert!(!tracker_db::has_personal_data(&conn).unwrap());
    }
}
