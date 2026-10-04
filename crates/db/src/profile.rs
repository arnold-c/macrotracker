//! Editable single-user inputs for the cold-start expenditure formula.

use rusqlite::{Connection, Error, OptionalExtension, Result, params};

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Profile {
    pub formula_sex: String,
    pub birth_date: String,
    pub height_cm: f64,
    pub activity_factor: f64,
}

pub fn get(conn: &Connection, user_id: &str) -> Result<Option<Profile>> {
    conn.query_row(
        "SELECT formula_sex, birth_date, height_cm, activity_factor FROM profiles
        WHERE user_id = ?1 AND deleted_at IS NULL",
        [user_id],
        |row| {
            Ok(Profile {
                formula_sex: row.get(0)?,
                birth_date: row.get(1)?,
                height_cm: row.get(2)?,
                activity_factor: row.get(3)?,
            })
        },
    )
    .optional()
}

pub fn save(conn: &Connection, user_id: &str, profile: &Profile) -> Result<()> {
    if !matches!(profile.formula_sex.as_str(), "male" | "female")
        || profile.birth_date.is_empty()
        || !profile.height_cm.is_finite()
        || profile.height_cm <= 0.0
        || !profile.activity_factor.is_finite()
        || profile.activity_factor <= 0.0
    {
        return Err(Error::InvalidParameterName("profile".into()));
    }
    conn.execute(
        "INSERT INTO profiles (user_id, formula_sex, birth_date, height_cm, activity_factor)
        VALUES (?1, ?2, ?3, ?4, ?5)
        ON CONFLICT(user_id) DO UPDATE SET formula_sex = excluded.formula_sex,
        birth_date = excluded.birth_date, height_cm = excluded.height_cm,
        activity_factor = excluded.activity_factor,
        updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now'), deleted_at = NULL",
        params![
            user_id,
            profile.formula_sex,
            profile.birth_date,
            profile.height_cm,
            profile.activity_factor
        ],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::open_in_memory;

    #[test]
    fn saves_and_revises_profile() {
        let conn = open_in_memory().unwrap();
        conn.execute("INSERT INTO users(id) VALUES ('user')", [])
            .unwrap();
        assert_eq!(get(&conn, "user").unwrap(), None);
        let mut profile = Profile {
            formula_sex: "female".into(),
            birth_date: "1990-01-01".into(),
            height_cm: 165.0,
            activity_factor: 1.3,
        };
        save(&conn, "user", &profile).unwrap();
        profile.height_cm = 166.0;
        save(&conn, "user", &profile).unwrap();
        assert_eq!(get(&conn, "user").unwrap(), Some(profile));
    }
}
