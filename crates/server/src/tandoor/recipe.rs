//! Deterministic mapping from Tandoor's recipe API to an import proposal.
//! Amounts keep Tandoor's recorded units; Tandoor's own unit conversions are
//! not used, and masses are only taken from explicit gram units.
use crate::recipe_import::{Measure, ModelIngredient, ModelRecipe};
use serde::Deserialize;
use sha2::{Digest, Sha256};

#[derive(Deserialize)]
pub(crate) struct Recipe {
    pub(crate) id: i64,
    name: String,
    #[serde(default, deserialize_with = "number")]
    servings: Option<f64>,
    #[serde(default)]
    steps: Vec<Step>,
}

#[derive(Deserialize)]
struct Step {
    #[serde(default)]
    ingredients: Vec<Ingredient>,
}

#[derive(Deserialize)]
struct Ingredient {
    #[serde(default)]
    id: Option<i64>,
    #[serde(default)]
    food: Option<Named>,
    #[serde(default)]
    unit: Option<Named>,
    #[serde(default, deserialize_with = "number")]
    amount: Option<f64>,
    #[serde(default)]
    note: Option<String>,
    #[serde(default)]
    is_header: bool,
    #[serde(default)]
    no_amount: bool,
    #[serde(default)]
    original_text: Option<String>,
}

#[derive(Deserialize)]
struct Named {
    name: String,
    #[serde(default, deserialize_with = "number")]
    fdc_id: Option<f64>,
}

/// Tandoor serializes decimals as numbers or strings depending on version.
fn number<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<Option<f64>, D::Error> {
    Ok(
        match Option::<serde_json::Value>::deserialize(deserializer)? {
            Some(serde_json::Value::Number(n)) => n.as_f64(),
            Some(serde_json::Value::String(s)) => s.trim().parse().ok(),
            _ => None,
        }
        .filter(|n: &f64| n.is_finite()),
    )
}

fn clip(text: &str, limit: usize) -> String {
    text.trim().chars().take(limit).collect()
}

fn display(amount: f64) -> String {
    let rounded = (amount * 1000.0).round() / 1000.0;
    format!("{rounded}")
}

impl Ingredient {
    fn amount(&self) -> Option<f64> {
        self.amount.filter(|a| !self.no_amount && *a > 0.0)
    }

    fn unit(&self) -> Option<&str> {
        self.unit
            .as_ref()
            .map(|u| u.name.trim())
            .filter(|u| !u.is_empty())
    }

    /// Tandoor's original line, or one composed from its parsed fields.
    fn text(&self, food: &str) -> String {
        if let Some(original) = self
            .original_text
            .as_deref()
            .filter(|t| !t.trim().is_empty())
        {
            return clip(original, 500);
        }
        let note = self
            .note
            .as_deref()
            .map(str::trim)
            .filter(|n| !n.is_empty());
        let parts: Vec<String> = [
            self.amount().map(display),
            self.unit().map(str::to_owned),
            Some(food.to_owned()),
            note.map(|n| format!("({n})")),
        ]
        .into_iter()
        .flatten()
        .collect();
        clip(&parts.join(" "), 500)
    }

    /// Unitless counts use `piece`, as Describe does for counted foods.
    fn measure(&self) -> Option<Measure> {
        Some(Measure {
            amount: self.amount()?,
            unit: clip(self.unit().unwrap_or("piece"), 40),
        })
    }

    fn grams(&self) -> f64 {
        let factor = match self.unit().map(str::to_ascii_lowercase).as_deref() {
            Some("g" | "gram" | "grams" | "gramm") => 1.0,
            Some("kg" | "kilogram" | "kilograms") => 1000.0,
            _ => return 0.0,
        };
        self.amount().map_or(0.0, |amount| amount * factor)
    }
}

impl Recipe {
    fn ingredients(&self) -> impl Iterator<Item = &Ingredient> {
        self.steps
            .iter()
            .flat_map(|step| &step.ingredients)
            .filter(|item| !item.is_header)
    }

    /// Header lines and ingredients without a food are not importable.
    pub(crate) fn proposal(&self) -> ModelRecipe {
        ModelRecipe {
            name: clip(&self.name, 200),
            servings: self.servings.filter(|s| *s > 0.0).unwrap_or(0.0),
            ingredients: self
                .ingredients()
                .filter_map(|item| {
                    let food = item.food.as_ref()?;
                    let name = food.name.trim();
                    (!name.is_empty()).then(|| ModelIngredient {
                        text: item.text(name),
                        search: clip(name, 200),
                        grams: item.grams(),
                        measure: item.measure(),
                        usda_id: food
                            .fdc_id
                            .filter(|id| *id > 0.0 && id.fract() == 0.0)
                            .map(|id| format!("{id:.0}")),
                    })
                })
                .collect(),
        }
    }

    /// Hash of the fields that affect nutrition. Instructions, images,
    /// keywords and ratings are excluded, so editing them is not a change.
    pub(crate) fn fingerprint(&self) -> String {
        let ingredients: Vec<_> = self
            .ingredients()
            .map(|item| {
                serde_json::json!([
                    item.id,
                    item.food.as_ref().map(|f| f.name.trim()),
                    item.unit(),
                    item.amount,
                    item.note.as_deref().map(str::trim),
                    item.no_amount,
                    item.original_text.as_deref().map(str::trim),
                ])
            })
            .collect();
        let canonical = serde_json::json!([self.name.trim(), self.servings, ingredients]);
        Sha256::digest(canonical.to_string().as_bytes())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Shape of `GET /api/recipe/{id}/` from Tandoor 2.x, trimmed to the
    /// fields used here plus some that must be ignored.
    pub(crate) fn soup() -> serde_json::Value {
        serde_json::json!({
            "id": 42,
            "name": "Carrot soup",
            "servings": 4,
            "servings_text": "bowls",
            "description": "Warming",
            "keywords": [{"name": "winter"}],
            "steps": [{
                "instruction": "Chop everything.",
                "ingredients": [
                    {"id": 1, "food": null, "unit": null, "amount": 0, "note": "",
                     "is_header": true, "no_amount": true, "original_text": "For the soup"},
                    {"id": 2, "food": {"name": "Carrot", "fdc_id": 2258586},
                     "unit": {"name": "g"}, "amount": "500.000", "note": "peeled",
                     "is_header": false, "no_amount": false,
                     "original_text": "500 g carrots, peeled"},
                    {"id": 3, "food": {"name": "Olive oil", "fdc_id": null},
                     "unit": {"name": "tbsp"}, "amount": 1.5, "note": "",
                     "is_header": false, "no_amount": false, "original_text": null},
                    {"id": 4, "food": {"name": "Onion"}, "unit": null, "amount": 2,
                     "note": "", "is_header": false, "no_amount": false},
                    {"id": 5, "food": {"name": "Salt"}, "unit": null, "amount": 0,
                     "note": "to taste", "is_header": false, "no_amount": true},
                    {"id": 6, "food": {"name": "Stock"}, "unit": {"name": "kg"},
                     "amount": 1, "note": "", "is_header": false, "no_amount": false}
                ]
            }]
        })
    }

    fn recipe(value: serde_json::Value) -> Recipe {
        serde_json::from_value(value).unwrap()
    }

    pub(crate) fn soup_fingerprint() -> String {
        recipe(soup()).fingerprint()
    }

    #[test]
    fn maps_recorded_units_without_inferring_masses() {
        let model = recipe(soup()).proposal();
        assert_eq!(model.name, "Carrot soup");
        assert_eq!(model.servings, 4.0);
        let rows: Vec<_> = model
            .ingredients
            .iter()
            .map(|i| {
                (
                    i.text.as_str(),
                    i.search.as_str(),
                    i.grams,
                    i.measure.clone().map(|m| (m.amount, m.unit)),
                    i.usda_id.as_deref(),
                )
            })
            .collect();
        assert_eq!(
            rows,
            [
                (
                    "500 g carrots, peeled",
                    "Carrot",
                    500.0,
                    Some((500.0, "g".into())),
                    Some("2258586")
                ),
                (
                    "1.5 tbsp Olive oil",
                    "Olive oil",
                    0.0,
                    Some((1.5, "tbsp".into())),
                    None
                ),
                ("2 Onion", "Onion", 0.0, Some((2.0, "piece".into())), None),
                ("Salt (to taste)", "Salt", 0.0, None, None),
                (
                    "1 kg Stock",
                    "Stock",
                    1000.0,
                    Some((1.0, "kg".into())),
                    None
                ),
            ]
        );
    }

    #[test]
    fn fingerprint_changes_with_ingredients_but_not_instructions() {
        let base = recipe(soup()).fingerprint();
        assert_eq!(base.len(), 64);
        let mut edited = soup();
        edited["steps"][0]["instruction"] = "Chop finely.".into();
        edited["description"] = "Even more warming".into();
        assert_eq!(recipe(edited).fingerprint(), base);
        let mut changed = soup();
        changed["steps"][0]["ingredients"][1]["amount"] = "600".into();
        assert_ne!(recipe(changed).fingerprint(), base);
        let mut servings = soup();
        servings["servings"] = 6.into();
        assert_ne!(recipe(servings).fingerprint(), base);
    }
}
