//! User-reviewed custom foods (including future label-scan proposals).

use rusqlite::{Connection, Error, Result, params};
use tracker_core::{barcode, food::FoodSource, nutrients};
use crate::foods::{self, NewFood, NewPortion};

pub struct CustomFood<'a> {
    pub name: &'a str,
    pub brand: Option<&'a str>,
    /// Nutrient registry key and amount per 100 g. Missing means unknown.
    pub nutrients: &'a [(&'a str, f64)],
    pub portions: &'a [NewPortion],
    pub barcodes: &'a [&'a str],
}

pub fn create(conn: &mut Connection, user_id: &str, food: &CustomFood<'_>) -> Result<String> {
    let bad = || Error::InvalidParameterName("custom food".into());
    if food.name.trim().is_empty() || food.portions.iter().any(|p| p.name.trim().is_empty()
        || !p.grams.is_finite() || p.grams <= 0.0) { return Err(bad()); }
    let nutrient_values: Vec<_> = food.nutrients.iter().map(|(key, amount)| {
        let nutrient = nutrients::by_key(key).ok_or_else(bad)?;
        if !amount.is_finite() || *amount < 0.0 { return Err(bad()); }
        Ok((nutrient.key, *amount))
    }).collect::<Result<_>>()?;
    let barcodes: Vec<_> = food.barcodes.iter().map(|code| {
        let digits: String = code.chars().filter(|c| !c.is_ascii_whitespace()).collect();
        barcode::normalize(&digits).or_else(|| {
            // UPC-E does not necessarily satisfy the EAN-8 checksum.
            (digits.len() == 8 && digits.bytes().all(|c| c.is_ascii_digit()))
                .then(|| format!("{digits:0>14}"))
        }).ok_or_else(bad)
    }).collect::<Result<_>>()?;
    let tx = conn.transaction()?;
    let id = foods::insert_food(&tx, &NewFood {
        source: FoodSource::Custom, source_id: None, name: food.name.trim().into(),
        brand: food.brand.map(str::to_owned), aliases: None,
        nutrients: nutrient_values, portions: food.portions.to_vec(), barcodes,
    })?.ok_or_else(bad)?;
    tx.execute("UPDATE foods SET user_id = ?1 WHERE id = ?2", params![user_id, id])?;
    tx.commit()?;
    Ok(id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::open_in_memory;

    #[test]
    fn creates_owned_food_with_named_portion_and_barcode() {
        let mut conn = open_in_memory().unwrap();
        conn.execute("INSERT INTO users(id) VALUES ('user')", []).unwrap();
        let portions = [NewPortion { name: "1 bar".into(), grams: 40.0, is_label_serving: true }];
        let food = CustomFood { name: "Protein bar", brand: None, nutrients: &[("energy", 200.0)],
            portions: &portions, barcodes: &["027000612323"] };
        let id = create(&mut conn, "user", &food).unwrap();
        assert_eq!(foods::foods_by_barcode(&conn, "00027000612323").unwrap()[0].id, id);
        let owner: String = conn.query_row("SELECT user_id FROM foods WHERE id = ?1", [&id], |row| row.get(0)).unwrap();
        assert_eq!(owner, "user");
        assert!(create(&mut conn, "user", &CustomFood { nutrients: &[("unknown", 1.0)], ..food }).is_err());
        let upc_e = create(&mut conn, "user", &CustomFood {
            barcodes: &["06407014"], ..food
        }).unwrap();
        assert_eq!(foods::foods_by_barcode(&conn, "00000006407014").unwrap()[0].id, upc_e);
    }
}
