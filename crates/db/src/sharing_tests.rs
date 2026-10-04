use super::*;
use crate::{foods, recipes};
use tracker_core::food::FoodSource;

fn setup() -> Connection {
    let conn = crate::open_in_memory().unwrap();
    for user in ["alice", "bob", "carol", "disabled"] {
        conn.execute("INSERT INTO users(id) VALUES (?1)", [user])
            .unwrap();
        conn.execute("INSERT INTO auth_accounts(user_id,username,password_hash,disabled) VALUES (?1,?1,'unused',?2)", params![user,user=="disabled"]).unwrap();
    }
    conn
}
fn food(conn: &Connection, owner: Option<&str>, name: &str) -> String {
    let id = foods::insert_food(
        conn,
        &foods::NewFood {
            source: if owner.is_some() {
                FoodSource::Custom
            } else {
                FoodSource::Cnf
            },
            source_id: None,
            name: name.into(),
            brand: Some("Brand".into()),
            aliases: Some("Alias".into()),
            nutrients: vec![("energy", 123.0), ("protein", 7.0)],
            portions: vec![foods::NewPortion {
                name: "1 cup".into(),
                grams: 42.0,
                is_label_serving: true,
            }],
            barcodes: vec!["00000000000123".into()],
        },
    )
    .unwrap()
    .unwrap();
    conn.execute(
        "UPDATE foods SET user_id=?1 WHERE id=?2",
        params![owner, id],
    )
    .unwrap();
    id
}
fn recipe(conn: &mut Connection, name: &str, ingredients: &[&str]) -> String {
    recipes::create(
        conn,
        &recipes::RecipeInput::new(
            "alice",
            name,
            200.0,
            2.0,
            &ingredients
                .iter()
                .map(|id| recipes::RecipeIngredient {
                    food_id: id,
                    portion_id: foods::GRAMS_1_ID,
                    quantity: 100.0,
                    source: None,
                })
                .collect::<Vec<_>>(),
        ),
    )
    .unwrap()
}
fn copied(conn: &Connection, recipient: &str, source: &str) -> String {
    conn.query_row(
        "SELECT copy_food_id FROM shared_food_copies WHERE recipient_id=?1 AND source_food_id=?2",
        params![recipient, source],
        |r| r.get(0),
    )
    .unwrap()
}
fn send(conn: &mut Connection, ids: &[&str], photos: bool) -> Vec<Delivery> {
    share(
        conn,
        "alice",
        &ids.iter().map(|id| (*id).into()).collect::<Vec<_>>(),
        &["bob".into()],
        photos,
    )
    .unwrap()
}

#[test]
fn copies_full_graph_once_with_independent_identity_and_no_history() {
    let mut conn = setup();
    let custom = food(&conn, Some("alice"), "Stock");
    let reference = food(&conn, None, "Carrot");
    let nested = recipe(&mut conn, "Sauce", &[&custom]);
    let root = recipe(&mut conn, "Soup", &[&custom, &nested, &reference]);
    conn.execute("UPDATE recipes SET nutrition_basis='exported',export_notes='Original ingredients',reference_url='https://example.com',item_label='bowl',item_count=4 WHERE food_id=?1", [&root]).unwrap();
    conn.execute(
        "UPDATE recipe_ingredients SET source_text='100 g stock',source_grams=100 WHERE food_id=?1",
        [&custom],
    )
    .unwrap();
    conn.execute(
        "UPDATE foods SET portion_reference='evidence' WHERE id=?1",
        [&custom],
    )
    .unwrap();
    conn.execute("INSERT INTO favorite_foods VALUES ('alice',?1)", [&custom])
        .unwrap();
    crate::diary::add_entry(
        &mut conn,
        &crate::diary::NewEntry {
            user_id: "alice",
            food_id: &custom,
            portion_id: foods::GRAMS_1_ID,
            quantity: 12.0,
            eaten_at: "2026-01-01T12:00:00Z",
            local_date: "2026-01-01",
            time_zone: "UTC",
        },
    )
    .unwrap();
    let result = send(&mut conn, &[&root, &custom, &root], false);
    assert_eq!(result[0].copied.len(), 3);
    assert!(result[0].skipped.is_empty());
    let stock = copied(&conn, "bob", &custom);
    let sauce = copied(&conn, "bob", &nested);
    let soup = copied(&conn, "bob", &root);
    assert_ne!(stock, custom);
    assert_eq!(
        foods::nutrients(&conn, &stock).unwrap(),
        foods::nutrients(&conn, &custom).unwrap()
    );
    assert_ne!(
        foods::portions(&conn, &stock).unwrap()[0].id,
        foods::portions(&conn, &custom).unwrap()[0].id
    );
    let detail = recipes::get(&conn, "bob", &soup).unwrap().unwrap();
    assert_eq!(detail.nutrition_basis, "exported");
    assert_eq!(detail.export_notes, "Original ingredients");
    assert_eq!(detail.item_yield.unwrap().count, 4.0);
    assert_eq!(detail.reference_url.as_deref(), Some("https://example.com"));
    assert_eq!(
        detail
            .ingredients
            .iter()
            .map(|i| i.food_id.as_str())
            .collect::<Vec<_>>(),
        vec![stock.as_str(), sauce.as_str(), reference.as_str()]
    );
    assert_eq!(
        detail.ingredients[0].source.as_ref().unwrap().text,
        "100 g stock"
    );
    assert!(
        crate::diary::last_used(&conn, &crate::diary::UsageQuery::latest("bob", &stock))
            .unwrap()
            .is_none()
    );
    assert!(foods::favorite_ids(&conn, "bob").unwrap().is_empty());
    assert_eq!(
        conn.query_row(
            "SELECT count(*) FROM log_entries WHERE user_id='bob'",
            [],
            |r| r.get::<_, i64>(0)
        )
        .unwrap(),
        0
    );
    conn.execute("UPDATE foods SET name='Bob stock' WHERE id=?1", [&stock])
        .unwrap();
    foods::set_nutrient(&conn, &custom, "energy", 999.0).unwrap();
    crate::library::delete(&mut conn, "alice", &root).unwrap();
    assert_eq!(
        foods::nutrients(&conn, &stock)
            .unwrap()
            .iter()
            .find(|(key, _)| key == "energy")
            .unwrap()
            .1,
        123.0
    );
    assert!(recipes::get(&conn, "bob", &soup).unwrap().is_some());
}

#[test]
fn repeat_shares_warn_and_preserve_recipient_edits_and_reuse_dependencies() {
    let mut conn = setup();
    let stock = food(&conn, Some("alice"), "Stock");
    send(&mut conn, &[&stock], false);
    let copy = copied(&conn, "bob", &stock);
    conn.execute("UPDATE foods SET name='My stock' WHERE id=?1", [&copy])
        .unwrap();
    let result = send(&mut conn, &[&stock], true);
    assert!(result[0].copied.is_empty());
    assert_eq!(result[0].skipped[0].id, copy);
    let soup = recipe(&mut conn, "Soup", &[&stock]);
    let result = send(&mut conn, &[&soup], false);
    assert_eq!(result[0].copied.len(), 1);
    assert_eq!(result[0].skipped.len(), 1);
    let detail = recipes::get(&conn, "bob", &copied(&conn, "bob", &soup))
        .unwrap()
        .unwrap();
    assert_eq!(detail.ingredients[0].food_id, copy);
    assert_eq!(detail.ingredients[0].name, "My stock");
}

#[test]
fn photos_are_opt_in_for_nested_recipes_and_urls_are_always_kept() {
    let mut conn = setup();
    let stock = food(&conn, Some("alice"), "Stock");
    let photo = recipe(&mut conn, "Photo sauce", &[&stock]);
    conn.execute(
        "UPDATE recipes SET import_source=?1 WHERE food_id=?2",
        params![
            r#"{"kind":"photo","image":"data:image/jpeg;base64,AA=="}"#,
            photo
        ],
    )
    .unwrap();
    let url = recipe(&mut conn, "URL soup", &[&photo]);
    conn.execute(
        "UPDATE recipes SET import_source=?1 WHERE food_id=?2",
        params![r#"{"kind":"url","url":"https://example.com"}"#, url],
    )
    .unwrap();
    send(&mut conn, &[&url], false);
    assert!(
        recipes::get(&conn, "bob", &copied(&conn, "bob", &photo))
            .unwrap()
            .unwrap()
            .import_source
            .is_none()
    );
    assert!(matches!(
        recipes::get(&conn, "bob", &copied(&conn, "bob", &url))
            .unwrap()
            .unwrap()
            .import_source,
        Some(recipes::RecipeSource::Url { .. })
    ));
    share(&mut conn, "alice", &[url.clone()], &["carol".into()], true).unwrap();
    assert!(matches!(
        recipes::get(&conn, "carol", &copied(&conn, "carol", &photo))
            .unwrap()
            .unwrap()
            .import_source,
        Some(recipes::RecipeSource::Photo { .. })
    ));
}

#[test]
fn recipient_list_and_mutation_reject_foreign_catalogue_hidden_and_disabled_inputs() {
    let mut conn = setup();
    assert_eq!(
        recipients(&conn, "alice")
            .unwrap()
            .iter()
            .map(|r| r.id.as_str())
            .collect::<Vec<_>>(),
        vec!["bob", "carol"]
    );
    let mine = food(&conn, Some("alice"), "Mine");
    let foreign = food(&conn, Some("carol"), "Private");
    let reference = food(&conn, None, "Catalogue");
    for id in [&foreign, &reference] {
        assert!(
            share(
                &mut conn,
                "alice",
                &[mine.clone(), id.clone()],
                &["bob".into()],
                false
            )
            .is_err()
        );
    }
    for recipient in ["alice", "disabled", "missing"] {
        assert!(
            share(
                &mut conn,
                "alice",
                &[mine.clone()],
                &["bob".into(), recipient.into()],
                false
            )
            .is_err()
        );
    }
    conn.execute("UPDATE foods SET library_hidden=1 WHERE id=?1", [&mine])
        .unwrap();
    assert!(!eligible(&conn, "alice", &mine).unwrap());
    assert_eq!(
        conn.query_row("SELECT count(*) FROM shared_food_copies", [], |r| r
            .get::<_, i64>(0))
            .unwrap(),
        0
    );
}

#[test]
fn foreign_dependencies_cycles_and_excessive_depth_fail_without_partial_copies() {
    let mut conn = setup();
    let stock = food(&conn, Some("alice"), "Stock");
    let root = recipe(&mut conn, "Soup", &[&stock]);
    conn.execute("UPDATE recipe_ingredients SET food_id=?1 WHERE recipe_id=(SELECT id FROM recipes WHERE food_id=?1)", [&root]).unwrap();
    assert!(share(&mut conn, "alice", &[root.clone()], &["bob".into()], false).is_err());
    let foreign = food(&conn, Some("carol"), "Foreign");
    conn.execute("UPDATE recipe_ingredients SET food_id=?1 WHERE recipe_id=(SELECT id FROM recipes WHERE food_id=?2)", params![foreign,root]).unwrap();
    assert!(share(&mut conn, "alice", &[root], &["bob".into()], false).is_err());
    let mut deep = stock.clone();
    for n in 0..34 {
        deep = recipe(&mut conn, &format!("Nested {n}"), &[&deep]);
    }
    assert!(share(&mut conn, "alice", &[stock, deep], &["bob".into()], false).is_err());
    assert_eq!(
        conn.query_row("SELECT count(*) FROM shared_food_copies", [], |r| r
            .get::<_, i64>(0))
            .unwrap(),
        0
    );
}

#[test]
fn a_write_failure_rolls_back_all_recipients_and_dependency_copies() {
    let mut conn = setup();
    let stock = food(&conn, Some("alice"), "Stock");
    let soup = recipe(&mut conn, "Soup", &[&stock]);
    conn.execute_batch("CREATE TRIGGER fail_carol BEFORE INSERT ON shared_food_copies WHEN NEW.recipient_id='carol'
        BEGIN SELECT RAISE(ABORT,'fixture failure'); END;").unwrap();
    assert!(
        share(
            &mut conn,
            "alice",
            &[soup],
            &["bob".into(), "carol".into()],
            false
        )
        .is_err()
    );
    assert_eq!(
        conn.query_row(
            "SELECT count(*) FROM foods WHERE user_id IN ('bob','carol')",
            [],
            |r| r.get::<_, i64>(0)
        )
        .unwrap(),
        0
    );
    assert_eq!(
        conn.query_row("SELECT count(*) FROM shared_food_copies", [], |r| r
            .get::<_, i64>(0))
            .unwrap(),
        0
    );
}

#[test]
fn entry_only_variant_becomes_an_editable_independent_library_recipe() {
    let mut conn = setup();
    let stock = food(&conn, Some("alice"), "Stock");
    let soup = recipe(&mut conn, "Soup", &[&stock]);
    let entry = crate::diary::add_entry(
        &mut conn,
        &crate::diary::NewEntry {
            user_id: "alice",
            food_id: &soup,
            portion_id: foods::GRAMS_1_ID,
            quantity: 100.0,
            eaten_at: "2026-01-01T12:00:00Z",
            local_date: "2026-01-01",
            time_zone: "UTC",
        },
    )
    .unwrap();
    crate::diary_recipes::save(
        &mut conn,
        "alice",
        &entry,
        &[crate::diary_recipes::IngredientChange {
            index: 0,
            grams: 75.0,
        }],
    )
    .unwrap();
    let variant = crate::diary::entries_for_day(&conn, "alice", "2026-01-01")
        .unwrap()
        .remove(0);
    assert!(variant.can_share && variant.recipe_modified);
    send(&mut conn, &[&variant.food_id], false);
    let copy = copied(&conn, "bob", &variant.food_id);
    let detail = recipes::get(&conn, "bob", &copy).unwrap().unwrap();
    assert_eq!(detail.ingredients[0].grams, 75.0);
    assert_eq!(crate::library::foods(&conn, "bob").unwrap().len(), 2);
    assert!(
        conn.query_row(
            "SELECT original_recipe_food_id IS NULL FROM recipes WHERE food_id=?1",
            [&copy],
            |r| r.get::<_, bool>(0)
        )
        .unwrap()
    );
    assert!(
        recipes::update(
            &mut conn,
            &recipes::RecipeUpdate {
                revise_history: false,
                ..recipes::RecipeUpdate::new(
                    &copy,
                    recipes::RecipeInput::new(
                        "bob",
                        "My soup",
                        detail.cooked_grams,
                        1.0,
                        &[recipes::RecipeIngredient {
                            food_id: &detail.ingredients[0].food_id,
                            portion_id: foods::GRAMS_1_ID,
                            quantity: 25.0,
                            source: None,
                        }]
                    )
                )
            }
        )
        .unwrap()
    );
    assert_eq!(
        recipes::get(&conn, "alice", &variant.food_id)
            .unwrap()
            .unwrap()
            .ingredients[0]
            .grams,
        75.0
    );
}

#[test]
fn deleted_dependency_is_copied_and_deleted_recipient_copy_is_not_resurrected() {
    let mut conn = setup();
    let stock = food(&conn, Some("alice"), "Stock");
    let soup = recipe(&mut conn, "Soup", &[&stock]);
    send(&mut conn, &[&stock], false);
    let old = copied(&conn, "bob", &stock);
    crate::library::delete(&mut conn, "bob", &old).unwrap();
    crate::library::delete(&mut conn, "alice", &stock).unwrap();
    send(&mut conn, &[&soup], false);
    assert_ne!(copied(&conn, "bob", &stock), old);
    assert!(
        conn.query_row(
            "SELECT deleted_at IS NOT NULL FROM foods WHERE id=?1",
            [&old],
            |r| r.get::<_, bool>(0)
        )
        .unwrap()
    );
}
