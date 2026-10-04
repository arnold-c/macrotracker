//! Test-only file-backed database setup; the caller retains the temporary dir.
pub(crate) mod workbook;

use std::path::PathBuf;
use tracker_db::rusqlite::Connection;

pub(crate) fn database(users: &[&str]) -> (tempfile::TempDir, PathBuf, Connection) {
    let dir = tempfile::tempdir().unwrap();
    let database = dir.path().join("tracker.sqlite");
    let conn = tracker_db::open(&database).unwrap();
    tracker_db::test_support::users(&conn, users);
    (dir, database, conn)
}
