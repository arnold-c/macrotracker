//! Pulled Tandoor versions wait for review. The Library recipe stays in use,
//! unchanged, until the user approves the update in the recipe editor.
use super::{Api, Error, fetch_recipe, proposal_error};
use crate::Owner;
use crate::food_api::Food;
use crate::recipe_import::{self, Proposal, Reviewed};
use serde::Serialize;
use tracker_db::rusqlite::{self, Connection};
use tracker_db::{foods, recipes, tandoor as store};

#[derive(Serialize)]
struct LocalIngredient {
    food_id: String,
    name: String,
    grams: f64,
}

#[derive(Serialize)]
struct UpdateProposal {
    #[serde(flatten)]
    proposal: Proposal,
    /// Reviewed Tandoor lines the new version no longer has; they are dropped.
    removed: Vec<String>,
    /// Ingredients added in the tracker rather than imported; they are kept.
    local: Vec<LocalIngredient>,
}

/// The saved recipe's reviewed Tandoor lines and its local additions. Lines
/// whose food was since deleted are matched afresh.
fn saved_lines(
    conn: &Connection,
    user: &str,
    food_id: &str,
) -> rusqlite::Result<(Vec<Reviewed>, Vec<LocalIngredient>)> {
    let detail = recipes::get(conn, user, food_id)?.ok_or(rusqlite::Error::QueryReturnedNoRows)?;
    let mut reviewed = Vec::new();
    let mut local = Vec::new();
    for item in detail.ingredients {
        match item.source.map(|s| s.text).filter(|t| !t.trim().is_empty()) {
            Some(text) => match foods::summary_for_owner(conn, user, &item.food_id) {
                Ok(food) => reviewed.push(Reviewed {
                    text,
                    food: Food::from(food),
                    grams: item.grams,
                }),
                Err(rusqlite::Error::QueryReturnedNoRows) => {}
                Err(error) => return Err(error),
            },
            None => local.push(LocalIngredient {
                food_id: item.food_id,
                name: item.name,
                grams: item.grams,
            }),
        }
    }
    Ok((reviewed, local))
}

/// Fetch Tandoor's current version of each selected linked recipe into
/// review. Unchanged recipes are marked current; missing ones removed.
pub(super) async fn pull_with(
    state: Owner,
    api: &impl Api,
    food_ids: &[String],
    revise_history: bool,
) -> Result<(), Error> {
    let links = state
        .clone()
        .db(|conn, user| store::links(conn, user))
        .await?;
    for food_id in food_ids {
        let link = links
            .iter()
            .find(|link| &link.food_id == food_id)
            .ok_or(Error::NotLinked)?;
        let food_id = food_id.clone();
        let recipe = match fetch_recipe(api, link.tandoor_id).await {
            Ok(recipe) => recipe,
            Err(Error::NotFound) => {
                state
                    .clone()
                    .db(move |conn, user| {
                        store::record_state(conn, user, &food_id, store::LinkState::Removed)
                    })
                    .await?;
                continue;
            }
            Err(error) => return Err(error),
        };
        let fingerprint = recipe.fingerprint();
        if fingerprint == link.fingerprint {
            state
                .clone()
                .db(move |conn, user| {
                    store::record_state(conn, user, &food_id, store::LinkState::Current)
                })
                .await?;
            continue;
        }
        let mut proposal = recipe_import::match_recipe(state.clone(), recipe.proposal())
            .await
            .map_err(proposal_error)?;
        let id = food_id.clone();
        let (reviewed, local) = state
            .clone()
            .db(move |conn, user| saved_lines(conn, user, &id))
            .await?;
        let removed = proposal.carry_over(reviewed);
        let json = serde_json::to_string(&UpdateProposal {
            proposal,
            removed,
            local,
        })
        .map_err(|_| Error::InvalidResponse)?;
        state
            .clone()
            .db(move |conn, user| {
                store::save_update(conn, user, &food_id, &fingerprint, &json, revise_history)
            })
            .await?
            .ok_or(Error::NotLinked)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tandoor::recipe::tests::{soup, soup_fingerprint};
    use crate::tandoor::tests::Recorded;
    use std::sync::Arc;
    use tracker_db::recipes::{IngredientSource, RecipeIngredient, RecipeInput};

    #[tokio::test]
    async fn pulled_updates_keep_reviewed_lines_local_additions_and_list_removed_lines() {
        let (_dir, database, mut conn) = crate::fixtures::database(&["user"]);
        let food =
            |name: &str| tracker_db::test_support::catalogue_food(&conn, name, &[("energy", 10.0)]);
        let (carrot, oil, pepper) = (food("Carrot"), food("Olive oil"), food("Pepper"));
        let carrot_source = IngredientSource {
            text: "500 g carrots, peeled".into(),
            grams: Some(500.0),
        };
        let cream_source = IngredientSource {
            text: "100 ml cream".into(),
            grams: None,
        };
        let ingredients = [
            RecipeIngredient {
                food_id: &carrot,
                portion_id: "1g",
                quantity: 480.0,
                source: Some(&carrot_source),
            },
            RecipeIngredient {
                food_id: &oil,
                portion_id: "1g",
                quantity: 100.0,
                source: Some(&cream_source),
            },
            RecipeIngredient {
                food_id: &pepper,
                portion_id: "1g",
                quantity: 2.0,
                source: None,
            },
        ];
        let recipe = recipes::create(
            &mut conn,
            &RecipeInput::new("user", "Soup", 600.0, 4.0, &ingredients),
        )
        .unwrap();
        store::link(&conn, "user", &recipe, 42, &"0".repeat(64)).unwrap();
        let owner = Owner {
            database: Arc::new(database),
            user_id: "user".into(),
        };
        let api = Recorded(vec![("api/recipe/42/", Ok(soup()))]);
        pull_with(owner.clone(), &api, &[recipe.clone()], true)
            .await
            .unwrap();
        let link = &store::links(&conn, "user").unwrap()[0];
        let update = store::pending_update(&conn, "user", link.pending_update.as_ref().unwrap())
            .unwrap()
            .unwrap();
        assert!(update.revise_history);
        assert_eq!(update.fingerprint, soup_fingerprint());
        let proposal: serde_json::Value = serde_json::from_str(&update.proposal).unwrap();
        let carrots = &proposal["ingredients"][0];
        assert_eq!(carrots["text"], "500 g carrots, peeled");
        assert_eq!(carrots["matches"][0]["id"], carrot);
        assert_eq!(carrots["reviewed_grams"], 480.0);
        assert!(proposal["ingredients"][1]["reviewed_grams"].is_null());
        assert_eq!(proposal["removed"], serde_json::json!(["100 ml cream"]));
        assert_eq!(proposal["local"][0]["food_id"], pepper);
        assert_eq!(
            pull_with(owner, &api, &["missing".into()], false).await,
            Err(Error::NotLinked)
        );
    }
}
