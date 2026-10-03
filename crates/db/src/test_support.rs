//! Synthetic setup shared by database, importer and server tests only.
//! No credentials, permissions, global state or production paths are supplied.
use crate::rusqlite::Connection;

pub fn users(conn: &Connection, ids: &[&str]) {
    for id in ids {
        conn.execute("INSERT INTO users(id) VALUES (?1)", [id])
            .unwrap();
    }
}

pub fn memory(ids: &[&str]) -> Connection {
    let conn = crate::open_in_memory().unwrap();
    users(&conn, ids);
    conn
}

/// A shared catalogue food, with no invented portions or missing nutrients.
pub fn catalogue_food(conn: &Connection, name: &str, nutrients: &[(&'static str, f64)]) -> String {
    crate::foods::insert_food(
        conn,
        &crate::foods::NewFood {
            source: tracker_core::food::FoodSource::Cnf,
            source_id: None,
            name: name.into(),
            brand: None,
            aliases: None,
            nutrients: nutrients.to_vec(),
            portions: vec![],
            barcodes: vec![],
        },
    )
    .unwrap()
    .expect("new synthetic food")
}

/// Noon UTC is explicit fixture policy, not the policy for real recorded days.
pub fn weigh_in(conn: &Connection, user: &str, date: &str, kg: f64) -> String {
    crate::weigh_ins::add(
        conn,
        &crate::weigh_ins::NewWeighIn {
            user_id: user,
            measured_at: &format!("{date}T12:00:00Z"),
            local_date: date,
            time_zone: "UTC",
            kg,
        },
    )
    .unwrap()
}

/// A dated zero-rate fixture with stable identity. Keep SQL setup separate
/// from the public program-start operation so tests can pin explicit IDs.
pub fn maintenance_program(
    conn: &Connection,
    user: &str,
    id: &str,
    date: &str,
    prior: tracker_core::expenditure::Prior,
) {
    conn.execute("INSERT INTO goals(id,user_id,rate_kg_week,protein_g_kg,fat_g_kg,started_on,prior_mean,prior_sd)
        VALUES (?1,?2,0,1.5,0.8,?3,?4,?5)",crate::rusqlite::params![id,user,date,prior.mean,prior.sd]).unwrap();
}

#[cfg(test)]
mod tests {
    use super::{catalogue_food, maintenance_program, memory, weigh_in};
    #[test]
    fn setup_is_explicit_and_preserves_unknowns_and_owner_scope() {
        let conn = memory(&["a", "b"]);
        let food = catalogue_food(&conn, "Food", &[("energy", 0.0)]);
        assert_eq!(
            crate::foods::nutrients(&conn, &food).unwrap(),
            vec![("energy".into(), 0.0)]
        );
        weigh_in(&conn, "a", "2026-01-02", 80.0);
        assert_eq!(
            crate::weigh_ins::list(&conn, "a").unwrap()[0].local_date,
            "2026-01-02"
        );
        assert!(crate::weigh_ins::list(&conn, "b").unwrap().is_empty());
        maintenance_program(
            &conn,
            "a",
            "goal",
            "2026-01-01",
            tracker_core::expenditure::Prior::new(2500.0, 300.0).unwrap(),
        );
        let goal = crate::goals::current(&conn, "a").unwrap().unwrap();
        assert_eq!(goal.id, "goal");
        assert_eq!(goal.rate_kg_week, 0.0);
        assert_eq!(goal.prior_mean, Some(2500.0));
    }
}
