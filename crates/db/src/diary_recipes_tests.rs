use crate::{
    diary,
    diary_recipes::{self, IngredientChange},
    foods::{self, NewFood},
    open_in_memory, recipes,
};
use tracker_core::food::FoodSource;

fn fixture() -> (rusqlite::Connection, String, String, String) {
    let mut conn = open_in_memory().unwrap();
    conn.execute("INSERT INTO users(id) VALUES ('a'),('b')", [])
        .unwrap();
    let foods: Vec<_> = [100.0, 200.0]
        .iter()
        .enumerate()
        .map(|(index, kcal)| {
            foods::insert_food(
                &conn,
                &NewFood {
                    source: FoodSource::Custom,
                    source_id: None,
                    name: format!("Ingredient {index}"),
                    brand: None,
                    aliases: None,
                    nutrients: vec![
                        ("energy", *kcal),
                        ("protein", 10.0),
                        ("carbohydrate", 10.0),
                        ("fat", 1.0),
                    ],
                    portions: vec![],
                    barcodes: vec![],
                },
            )
            .unwrap()
            .unwrap()
        })
        .collect();
    let items: Vec<_> = foods
        .iter()
        .map(|food| recipes::RecipeIngredient {
            food_id: food,
            portion_id: foods::GRAMS_1_ID,
            quantity: 100.0,
            source: None,
        })
        .collect();
    // Cooking halves the raw mass; keep that ratio in one-time edits.
    let recipe = recipes::create(
        &mut conn,
        &recipes::RecipeInput::new("a", "Cooked recipe", 100.0, 2.0, &items),
    )
    .unwrap();
    let mut log = || {
        diary::add_entry(
            &mut conn,
            &diary::NewEntry {
                user_id: "a",
                food_id: &recipe,
                portion_id: foods::GRAMS_1_ID,
                quantity: 25.0,
                eaten_at: "2026-01-01T12:00:00Z",
                local_date: "2026-01-01",
                time_zone: "UTC",
            },
        )
        .unwrap()
    };
    let first = log();
    let second = log();
    (conn, recipe, first, second)
}
fn calories(conn: &rusqlite::Connection, id: &str) -> f64 {
    conn.query_row(
        "SELECT amount FROM log_nutrients WHERE entry_id=?1 AND nutrient_key='energy'",
        [id],
        |r| r.get(0),
    )
    .unwrap()
}

#[test]
fn one_time_edits_are_entry_scoped_persistent_recipe_variants() {
    let (mut conn, recipe, id, other) = fixture();
    let before = recipes::get(&conn, "a", &recipe).unwrap().unwrap();
    let detail = diary_recipes::get(&conn, "a", &id).unwrap().unwrap();
    assert_eq!(detail.recipe.ingredients[0].grams, 25.0);
    assert_eq!(detail.recipe.cooked_grams, 25.0);
    assert!(!detail.modified);
    assert!(
        diary_recipes::save(
            &mut conn,
            "a",
            &id,
            &[IngredientChange {
                index: 0,
                grams: 50.0
            }]
        )
        .unwrap()
    );
    let edited = diary_recipes::get(&conn, "a", &id).unwrap().unwrap();
    assert!(edited.modified);
    assert_eq!(edited.original_food_id, recipe);
    assert_eq!(edited.recipe.ingredients.len(), 1);
    assert_eq!(edited.recipe.ingredients[0].grams, 50.0);
    assert_eq!(edited.recipe.cooked_grams, 25.0);
    assert_eq!(calories(&conn, &id), 50.0);
    assert_eq!(calories(&conn, &other), 75.0);
    let after = recipes::get(&conn, "a", &recipe).unwrap().unwrap();
    assert_eq!(before.ingredients[0].grams, after.ingredients[0].grams);
    assert_eq!(before.cooked_grams, after.cooked_grams);
    assert_eq!(recipes::list(&conn, "a").unwrap().len(), 1);
    assert_eq!(crate::library::foods(&conn, "a").unwrap().len(), 1);
    let row = diary::entries_for_day(&conn, "a", "2026-01-01")
        .unwrap()
        .into_iter()
        .find(|row| row.id == id)
        .unwrap();
    assert_eq!(row.eaten_at, "2026-01-01T12:00:00Z");
    assert_eq!(row.portion_id, "1g");
    assert_eq!(row.quantity, 25.0);
    assert!(diary::update_amount(&mut conn, "a", &id, "1g", 50.0).unwrap());
    assert_eq!(
        diary_recipes::get(&conn, "a", &id)
            .unwrap()
            .unwrap()
            .recipe
            .ingredients[0]
            .grams,
        100.0
    );
    assert_eq!(calories(&conn, &id), 100.0);
}

#[test]
fn later_one_time_edits_do_not_mutate_copies_or_nested_recipes() {
    let (mut conn, _, id, _) = fixture();
    diary_recipes::save(
        &mut conn,
        "a",
        &id,
        &[IngredientChange {
            index: 0,
            grams: 50.0,
        }],
    )
    .unwrap();
    diary::transfer_entries(
        &mut conn,
        &diary::TransferInput {
            user_id: "a",
            ids: &[id.clone()],
            times: diary::TransferTimes::Uniform("2026-01-02T12:00:00Z"),
            local_date: "2026-01-02",
            time_zone: "UTC",
            action: diary::TransferAction::Copy,
        },
    )
    .unwrap();
    let copied = diary::entries_for_day(&conn, "a", "2026-01-02")
        .unwrap()
        .remove(0);
    let nested = recipes::create(
        &mut conn,
        &recipes::RecipeInput::new(
            "a",
            "Nested",
            25.0,
            1.0,
            &[recipes::RecipeIngredient {
                food_id: &copied.food_id,
                portion_id: "1g",
                quantity: 25.0,
                source: None,
            }],
        ),
    )
    .unwrap();
    diary_recipes::save(
        &mut conn,
        "a",
        &id,
        &[IngredientChange {
            index: 0,
            grams: 100.0,
        }],
    )
    .unwrap();
    assert_eq!(calories(&conn, &copied.id), 50.0);
    assert_eq!(
        diary_recipes::get(&conn, "a", &copied.id)
            .unwrap()
            .unwrap()
            .recipe
            .ingredients[0]
            .grams,
        50.0
    );
    assert_eq!(
        recipes::get(&conn, "a", &nested)
            .unwrap()
            .unwrap()
            .ingredients[0]
            .food_id,
        copied.food_id
    );
    assert!(
        !recipes::update(
            &mut conn,
            &recipes::RecipeUpdate {
                revise_history: true,
                ..recipes::RecipeUpdate::new(
                    &copied.food_id,
                    recipes::RecipeInput::new(
                        "a",
                        "Mutate snapshot",
                        100.0,
                        1.0,
                        &[recipes::RecipeIngredient {
                            food_id: &nested,
                            portion_id: "1g",
                            quantity: 25.0,
                            source: None,
                        }]
                    )
                )
            }
        )
        .unwrap()
    );
}

#[test]
fn invalid_changes_and_other_users_cannot_change_the_entry() {
    let (mut conn, _, id, _) = fixture();
    assert!(diary_recipes::get(&conn, "b", &id).unwrap().is_none());
    assert!(
        !diary_recipes::save(
            &mut conn,
            "b",
            &id,
            &[IngredientChange {
                index: 0,
                grams: 1.0
            }]
        )
        .unwrap()
    );
    for changes in [
        vec![],
        vec![IngredientChange {
            index: 99,
            grams: 1.0,
        }],
        vec![IngredientChange {
            index: 0,
            grams: 0.0,
        }],
        vec![IngredientChange {
            index: 0,
            grams: f64::NAN,
        }],
        vec![
            IngredientChange {
                index: 0,
                grams: 1.0,
            },
            IngredientChange {
                index: 0,
                grams: 2.0,
            },
        ],
    ] {
        assert!(diary_recipes::save(&mut conn, "a", &id, &changes).is_err());
        assert_eq!(calories(&conn, &id), 75.0);
        assert_eq!(recipes::list(&conn, "a").unwrap().len(), 1);
        assert!(
            !diary_recipes::get(&conn, "a", &id)
                .unwrap()
                .unwrap()
                .modified
        );
    }
}
