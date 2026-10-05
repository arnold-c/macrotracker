//! User-reviewed custom foods (including future label-scan proposals).

use crate::foods::{self, NewFood, NewPortion};
use rusqlite::{Connection, Error, Result, params};
use tracker_core::{barcode, food::FoodSource, nutrients};

/// Original web-sourced estimate, separate from the user's editable portions.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct PortionReference {
    pub quantity: f64,
    pub label: String,
    pub grams: f64,
    pub url: String,
    pub quote: String,
    pub note: String,
}

impl PortionReference {
    pub fn valid(&self) -> bool {
        self.quantity.is_finite()
            && self.quantity > 0.0
            && self.quantity <= 10000.0
            && self.grams.is_finite()
            && self.grams > 0.0
            && self.grams <= 1_000_000.0
            && !self.label.trim().is_empty()
            && self.label.len() <= 40
            && self.url.starts_with("https://")
            && self.url.len() <= 2000
            && !self.quote.trim().is_empty()
            && self.quote.len() <= 2000
            && self.note.len() <= 1000
    }
}

pub struct CustomFood<'a> {
    pub name: &'a str,
    pub brand: Option<&'a str>,
    /// Nutrient registry key and amount per 100 g. Missing means unknown.
    pub nutrients: &'a [(&'a str, f64)],
    pub portions: &'a [NewPortion],
    pub barcodes: &'a [&'a str],
}

pub struct CreateCustomFood<'a> {
    pub user_id: &'a str,
    pub food: &'a CustomFood<'a>,
    pub staging_id: Option<&'a str>,
    pub reference: Option<&'a PortionReference>,
}

impl<'a> CreateCustomFood<'a> {
    pub fn new(user_id: &'a str, food: &'a CustomFood<'a>) -> Self {
        Self {
            user_id,
            food,
            staging_id: None,
            reference: None,
        }
    }
}

/// Optional staging resolution and immutable web evidence are explicit inputs;
/// one transaction preserves the same owner/category/state guards and payload.
pub fn create(conn: &mut Connection, input: &CreateCustomFood<'_>) -> Result<String> {
    let user_id = input.user_id;
    let food = input.food;
    let staging_id = input.staging_id;
    let reference = input.reference;
    let bad = || Error::InvalidParameterName("custom food".into());
    if reference.is_some_and(|r| !r.valid())
        || food.name.trim().is_empty()
        || food
            .portions
            .iter()
            .any(|p| p.name.trim().is_empty() || !p.grams.is_finite() || p.grams <= 0.0)
    {
        return Err(bad());
    }
    let nutrient_values: Vec<_> = food
        .nutrients
        .iter()
        .map(|(key, amount)| {
            let nutrient = nutrients::by_key(key).ok_or_else(bad)?;
            if !amount.is_finite() || *amount < 0.0 {
                return Err(bad());
            }
            Ok((nutrient.key, *amount))
        })
        .collect::<Result<_>>()?;
    let barcodes: Vec<_> = food
        .barcodes
        .iter()
        .map(|code| {
            let digits: String = code.chars().filter(|c| !c.is_ascii_whitespace()).collect();
            barcode::normalize(&digits)
                .or_else(|| {
                    // UPC-E does not necessarily satisfy the EAN-8 checksum.
                    (digits.len() == 8 && digits.bytes().all(|c| c.is_ascii_digit()))
                        .then(|| format!("{digits:0>14}"))
                })
                .ok_or_else(bad)
        })
        .collect::<Result<_>>()?;
    let tx = conn.transaction()?;
    if let Some(staging_id) = staging_id {
        let valid: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM library_imports WHERE id=?1 AND user_id=?2 AND category='custom' AND food_id IS NULL AND state='needs_review')", params![staging_id,user_id], |r| r.get(0))?;
        if !valid {
            return Err(bad());
        }
    }
    let id = foods::insert_food(
        &tx,
        &NewFood {
            source: FoodSource::Custom,
            source_id: None,
            name: food.name.trim().into(),
            brand: food.brand.map(str::to_owned),
            aliases: None,
            nutrients: nutrient_values,
            portions: food.portions.to_vec(),
            barcodes,
        },
    )?
    .ok_or_else(bad)?;
    tx.execute(
        "UPDATE foods SET user_id = ?1, portion_reference = ?3 WHERE id = ?2",
        params![
            user_id,
            id,
            reference
                .map(serde_json::to_string)
                .transpose()
                .map_err(|_| bad())?
        ],
    )?;
    if let Some(staging_id) = staging_id {
        tx.execute("UPDATE library_imports SET food_id=?3,state='ready',error='',updated_at=strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE id=?1 AND user_id=?2", params![staging_id,user_id,id])?;
    }
    tx.commit()?;
    Ok(id)
}

#[cfg(test)]
mod import_tests {
    use super::*;

    #[test]
    fn correction_is_atomic_user_scoped_and_preserves_the_export() {
        let mut conn = crate::open_in_memory().unwrap();
        conn.execute_batch("INSERT INTO users(id) VALUES ('user'),('other');
            INSERT INTO library_imports(id,user_id,category,name,payload,state,error)
            VALUES ('stage','user','custom','Bread','original export','needs_review','Missing mass');").unwrap();
        let portions = [NewPortion {
            name: "2 slices".into(),
            grams: 60.0,
            is_label_serving: true,
        }];
        let food = CustomFood {
            name: "Corrected bread",
            brand: None,
            nutrients: &[("energy", 250.0)],
            portions: &portions,
            barcodes: &[],
        };
        assert!(
            create(
                &mut conn,
                &CreateCustomFood {
                    staging_id: Some("stage"),
                    ..CreateCustomFood::new("other", &food)
                }
            )
            .is_err()
        );
        assert!(list(&conn, "other").unwrap().is_empty());
        let id = create(
            &mut conn,
            &CreateCustomFood {
                staging_id: Some("stage"),
                ..CreateCustomFood::new("user", &food)
            },
        )
        .unwrap();
        let saved: (String, String, String) = conn
            .query_row(
                "SELECT food_id,state,payload FROM library_imports WHERE id='stage'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        assert_eq!(saved, (id, "ready".into(), "original export".into()));
        assert!(crate::library::imports(&conn, "user").unwrap().is_empty());
        assert!(
            create(
                &mut conn,
                &CreateCustomFood {
                    staging_id: Some("stage"),
                    ..CreateCustomFood::new("user", &food)
                }
            )
            .is_err()
        );
        assert_eq!(list(&conn, "user").unwrap().len(), 1);
    }
}

pub fn list(conn: &Connection, user_id: &str) -> Result<Vec<foods::FoodSummary>> {
    conn.prepare_cached("SELECT id,name,brand,source FROM foods WHERE user_id=?1 AND source='custom' AND deleted_at IS NULL ORDER BY name")?
        .query_map([user_id], |row| Ok(foods::FoodSummary { id: row.get(0)?, name: row.get(1)?, brand: row.get(2)?, source: row.get(3)? }))?
        .collect()
}

/// Replace the current definition; historical snapshots change only on opt-in.
/// Saving an imported food promotes it to custom in the same transaction.
/// Old portions remain for existing entries, but cannot be selected for new logs.
pub fn update(
    conn: &mut Connection,
    user_id: &str,
    id: &str,
    food: &CustomFood<'_>,
    revise_history: bool,
) -> Result<bool> {
    let bad = || Error::InvalidParameterName("custom food".into());
    if food.name.trim().is_empty()
        || food.portions.is_empty()
        || food
            .portions
            .iter()
            .any(|p| p.name.trim().is_empty() || !p.grams.is_finite() || p.grams <= 0.0)
        || food.nutrients.iter().any(|(key, amount)| {
            nutrients::by_key(key).is_none() || !amount.is_finite() || *amount < 0.0
        })
    {
        return Err(bad());
    }
    let codes: Vec<String> = food
        .barcodes
        .iter()
        .map(|code| {
            let digits: String = code.chars().filter(|c| !c.is_ascii_whitespace()).collect();
            barcode::normalize(&digits)
                .or_else(|| {
                    (digits.len() == 8 && digits.bytes().all(|c| c.is_ascii_digit()))
                        .then(|| format!("{digits:0>14}"))
                })
                .ok_or_else(bad)
        })
        .collect::<Result<_>>()?;
    let tx = conn.transaction()?;
    if tx.execute("UPDATE foods SET name=?1, brand=?2, source='custom', updated_at=strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE id=?3 AND user_id=?4 AND source IN ('custom','import') AND library_hidden=0 AND deleted_at IS NULL",
        params![food.name.trim(), food.brand, id, user_id])? == 0 { return Ok(false); }
    // Retain old portion rows for the historical entry foreign keys.
    tx.execute("UPDATE portions SET deleted_at=strftime('%Y-%m-%dT%H:%M:%fZ','now') WHERE food_id=?1 AND deleted_at IS NULL", [id])?;
    foods::add_portions(&tx, id, food.portions)?;
    tx.execute("DELETE FROM food_nutrients WHERE food_id=?1", [id])?;
    for (key, amount) in food.nutrients {
        foods::set_nutrient(&tx, id, key, *amount)?;
    }
    tx.execute("DELETE FROM barcodes WHERE food_id=?1", [id])?;
    foods::add_barcodes(&tx, id, &codes)?;
    if revise_history {
        foods::remap_logged_portions(&tx, user_id, id)?;
        foods::refresh_history(&tx, user_id, id)?;
    }
    crate::library::reviewed(&tx, user_id, id)?;
    tx.commit()?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::open_in_memory;

    #[test]
    fn saving_imported_edits_promotes_in_place_only_after_a_successful_save() {
        let mut conn = open_in_memory().unwrap();
        conn.execute_batch("INSERT INTO users(id) VALUES ('user'),('other');")
            .unwrap();
        let portions = [NewPortion {
            name: "1 bar".into(),
            grams: 40.0,
            is_label_serving: true,
        }];
        let original = CustomFood {
            name: "Imported bar",
            brand: None,
            nutrients: &[("energy", 200.0)],
            portions: &portions,
            barcodes: &["027000612323"],
        };
        let id = create(&mut conn, &CreateCustomFood::new("user", &original)).unwrap();
        conn.execute(
            "UPDATE foods SET source='import',source_id='user:Imported bar' WHERE id=?1",
            [&id],
        )
        .unwrap();
        let portion_id = foods::portions(&conn, &id).unwrap()[0].id.clone();
        let entry = crate::diary::add_entry(
            &mut conn,
            &crate::diary::NewEntry {
                user_id: "user",
                food_id: &id,
                portion_id: &portion_id,
                quantity: 1.0,
                eaten_at: "2026-01-01T12:00:00Z",
                local_date: "2026-01-01",
                time_zone: "UTC",
            },
        )
        .unwrap();
        foods::set_favorite(&conn, "user", &id, true).unwrap();
        foods::hide_search_food(&conn, "user", &id).unwrap();
        let source = |conn: &Connection| {
            conn.query_row("SELECT source FROM foods WHERE id=?1", [&id], |r| {
                r.get::<_, String>(0)
            })
            .unwrap()
        };
        let edited = CustomFood {
            name: "Corrected bar",
            nutrients: &[("energy", 300.0)],
            ..original
        };
        assert!(!update(&mut conn, "other", &id, &edited, false).unwrap());
        assert!(
            update(
                &mut conn,
                "user",
                &id,
                &CustomFood { name: "", ..edited },
                false
            )
            .is_err()
        );
        assert_eq!(source(&conn), "import");
        assert!(list(&conn, "user").unwrap().is_empty());
        assert!(update(&mut conn, "user", &id, &edited, false).unwrap());
        assert_eq!(source(&conn), "custom");
        assert_eq!(list(&conn, "user").unwrap()[0].id, id);
        assert_eq!(crate::library::foods(&conn, "user").unwrap().len(), 1);
        assert_eq!(
            foods::favorite_ids(&conn, "user").unwrap(),
            vec![id.clone()]
        );
        assert_eq!(
            foods::hidden_search_ids(&conn, "user").unwrap(),
            vec![id.clone()]
        );
        assert_eq!(
            foods::foods_by_barcode(&conn, "00027000612323").unwrap()[0].id,
            id
        );
        let saved: (String, String) = conn
            .query_row("SELECT source_id,name FROM foods WHERE id=?1", [&id], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .unwrap();
        assert_eq!(saved, ("user:Imported bar".into(), "Corrected bar".into()));
        let snapshot = |conn: &Connection| {
            conn.query_row(
                "SELECT amount FROM log_nutrients WHERE entry_id=?1 AND nutrient_key='energy'",
                [&entry],
                |r| r.get::<_, f64>(0),
            )
            .unwrap()
        };
        assert_eq!(snapshot(&conn), 80.0);
        assert_eq!(
            conn.query_row(
                "SELECT portion_id FROM log_entries WHERE id=?1",
                [&entry],
                |r| r.get::<_, String>(0)
            )
            .unwrap(),
            portion_id
        );
        assert!(update(&mut conn, "user", &id, &edited, true).unwrap());
        assert_eq!(snapshot(&conn), 120.0);
    }

    #[test]
    fn edits_change_history_only_when_requested() {
        let mut conn = open_in_memory().unwrap();
        conn.execute("INSERT INTO users(id) VALUES ('user')", [])
            .unwrap();
        let portion = [NewPortion {
            name: "1 bar".into(),
            grams: 40.0,
            is_label_serving: true,
        }];
        let original = CustomFood {
            name: "Bar",
            brand: None,
            nutrients: &[("energy", 200.0)],
            portions: &portion,
            barcodes: &[],
        };
        let id = create(&mut conn, &CreateCustomFood::new("user", &original)).unwrap();
        let portion_id = foods::portions(&conn, &id).unwrap()[0].id.clone();
        let entry = crate::diary::add_entry(
            &mut conn,
            &crate::diary::NewEntry {
                user_id: "user",
                food_id: &id,
                portion_id: &portion_id,
                quantity: 1.0,
                eaten_at: "2026-01-01T12:00:00Z",
                local_date: "2026-01-01",
                time_zone: "UTC",
            },
        )
        .unwrap();
        let edited = CustomFood {
            name: "Better bar",
            nutrients: &[("energy", 300.0)],
            ..original
        };
        assert!(!update(&mut conn, "other", &id, &edited, true).unwrap());
        update(&mut conn, "user", &id, &edited, false).unwrap();
        let energy = |conn: &Connection| -> f64 {
            conn.query_row(
                "SELECT amount FROM log_nutrients WHERE entry_id=?1 AND nutrient_key='energy'",
                [&entry],
                |row| row.get(0),
            )
            .unwrap()
        };
        assert_eq!(energy(&conn), 80.0);
        let heavier = [NewPortion {
            name: "1 bar".into(),
            grams: 50.0,
            is_label_serving: true,
        }];
        let edited = CustomFood {
            portions: &heavier,
            ..edited
        };
        update(&mut conn, "user", &id, &edited, true).unwrap();
        assert_eq!(energy(&conn), 150.0);
        assert_eq!(foods::portions(&conn, &id).unwrap().len(), 1);
    }

    #[test]
    fn preserves_explicit_volume_to_mass_equivalences() {
        let mut conn = open_in_memory().unwrap();
        conn.execute("INSERT INTO users(id) VALUES ('user')", [])
            .unwrap();
        let id = create(
            &mut conn,
            &CreateCustomFood::new(
                "user",
                &CustomFood {
                    name: "Measured sauce",
                    brand: None,
                    nutrients: &[("energy", 120.0)],
                    portions: &[
                        NewPortion {
                            name: "1 tbsp".into(),
                            grams: 14.0,
                            is_label_serving: true,
                        },
                        NewPortion {
                            name: "1 mL".into(),
                            grams: 14.0 / 15.0,
                            is_label_serving: false,
                        },
                    ],
                    barcodes: &[],
                },
            ),
        )
        .unwrap();
        let ml = foods::portions(&conn, &id).unwrap().remove(1);
        let entry = crate::diary::add_entry(
            &mut conn,
            &crate::diary::NewEntry {
                user_id: "user",
                food_id: &id,
                portion_id: &ml.id,
                quantity: 30.0,
                eaten_at: "2026-01-01T12:00:00Z",
                local_date: "2026-01-01",
                time_zone: "UTC",
            },
        )
        .unwrap();
        let energy: f64 = conn
            .query_row(
                "SELECT amount FROM log_nutrients WHERE entry_id=?1 AND nutrient_key='energy'",
                [&entry],
                |row| row.get(0),
            )
            .unwrap();
        assert!((energy - 33.6).abs() < 1e-9);
    }

    #[test]
    fn creates_owned_food_with_named_portion_and_barcode() {
        let mut conn = open_in_memory().unwrap();
        conn.execute("INSERT INTO users(id) VALUES ('user')", [])
            .unwrap();
        let portions = [NewPortion {
            name: "1 bar".into(),
            grams: 40.0,
            is_label_serving: true,
        }];
        let food = CustomFood {
            name: "Protein bar",
            brand: None,
            nutrients: &[("energy", 200.0)],
            portions: &portions,
            barcodes: &["027000612323"],
        };
        let id = create(&mut conn, &CreateCustomFood::new("user", &food)).unwrap();
        assert_eq!(
            foods::foods_by_barcode(&conn, "00027000612323").unwrap()[0].id,
            id
        );
        let owner: String = conn
            .query_row("SELECT user_id FROM foods WHERE id = ?1", [&id], |row| {
                row.get(0)
            })
            .unwrap();
        assert_eq!(owner, "user");
        assert!(
            create(
                &mut conn,
                &CreateCustomFood::new(
                    "user",
                    &CustomFood {
                        nutrients: &[("unknown", 1.0)],
                        ..food
                    }
                )
            )
            .is_err()
        );
        let upc_e = create(
            &mut conn,
            &CreateCustomFood::new(
                "user",
                &CustomFood {
                    barcodes: &["06407014"],
                    ..food
                },
            ),
        )
        .unwrap();
        assert_eq!(
            foods::foods_by_barcode(&conn, "00000006407014").unwrap()[0].id,
            upc_e
        );
    }
}
