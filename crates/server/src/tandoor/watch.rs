//! Change checks compare each linked recipe's current Tandoor fingerprint
//! with the accepted one. They only warn; no Library recipe changes.
use super::{Api, Error, client_for, fetch_recipe};
use crate::request_context::with_db;
use crate::{AppState, Owner};
use std::time::Duration;
use tracker_db::tandoor::{self as store, LinkState};

/// Check every linked recipe, stopping at the first connection-level failure
/// so one outage does not mark recipes as removed.
async fn check_links(state: Owner, api: &impl Api) -> Result<(), Error> {
    let links = state
        .clone()
        .db(|conn, user| store::links(conn, user))
        .await?;
    for link in links {
        let next = match fetch_recipe(api, link.tandoor_id).await {
            Ok(recipe) if recipe.fingerprint() == link.fingerprint => LinkState::Current,
            Ok(_) => LinkState::Changed,
            Err(Error::NotFound) => LinkState::Removed,
            Err(error) => return Err(error),
        };
        state
            .clone()
            .db(move |conn, user| store::record_state(conn, user, &link.food_id, next))
            .await?;
    }
    Ok(())
}

async fn finish(state: Owner, result: Result<(), Error>) -> Result<(), Error> {
    let message = result.err().map(Error::message).unwrap_or_default();
    state
        .db(move |conn, user| store::finish_check(conn, user, message))
        .await?;
    result
}

pub(super) async fn check_with(state: Owner, api: &impl Api) -> Result<(), Error> {
    let result = check_links(state.clone(), api).await;
    finish(state, result).await
}

/// Check the user's links now, recording the outcome on their connection.
pub(super) async fn check(state: Owner) -> Result<(), Error> {
    match client_for(state.clone()).await {
        Ok((client, _)) => check_with(state, &client).await,
        Err(Error::NotConnected) => Err(Error::NotConnected),
        Err(error) => finish(state, Err(error)).await,
    }
}

/// Every 15 minutes, check users who opted in and were not checked for a
/// day. Failures are recorded on the connection, so they are not retried
/// until the next day.
pub(crate) fn start(state: AppState) {
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(15 * 60));
        loop {
            interval.tick().await;
            let users = with_db(state.clone(), |conn| store::due_watchers(conn))
                .await
                .unwrap_or_default();
            for user in users {
                let owner = Owner {
                    database: state.database.clone(),
                    user_id: user.into(),
                };
                let _ = check(owner).await;
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tandoor::recipe::tests::{soup, soup_fingerprint};
    use crate::tandoor::tests::Recorded;
    use std::sync::Arc;

    #[tokio::test]
    async fn checks_mark_changed_and_removed_recipes_but_stop_on_connection_errors() {
        let (_dir, database, conn) = crate::fixtures::database(&["user"]);
        store::save_connection(&conn, "user", "https://r.example/", "sealed", true).unwrap();
        for (food, tandoor_id) in [("soup", 42), ("stew", 43), ("gone", 44)] {
            conn.execute(
                "INSERT INTO foods(id,source,name,user_id) VALUES (?1,'recipe',?1,'user')",
                [food],
            )
            .unwrap();
            store::link(&conn, "user", food, tandoor_id, &soup_fingerprint()).unwrap();
        }
        let mut stew = soup();
        stew["id"] = 43.into();
        stew["servings"] = 6.into();
        let owner = Owner {
            database: Arc::new(database),
            user_id: "user".into(),
        };
        let states = || {
            store::links(&conn, "user")
                .unwrap()
                .into_iter()
                .map(|link| (link.food_id, link.state))
                .collect::<Vec<_>>()
        };
        let api = Recorded(vec![
            ("api/recipe/42/", Ok(soup())),
            ("api/recipe/43/", Ok(stew)),
        ]);
        check_with(owner.clone(), &api).await.unwrap();
        assert_eq!(
            states(),
            [
                ("gone".to_string(), LinkState::Removed),
                ("soup".to_string(), LinkState::Current),
                ("stew".to_string(), LinkState::Changed),
            ]
        );
        assert_eq!(
            store::connection(&conn, "user")
                .unwrap()
                .unwrap()
                .check_error,
            ""
        );
        let offline = Recorded(
            ["api/recipe/42/", "api/recipe/43/", "api/recipe/44/"]
                .map(|path| (path, Err(Error::Unreachable)))
                .into(),
        );
        conn.execute("UPDATE tandoor_links SET state='current'", [])
            .unwrap();
        assert_eq!(check_with(owner, &offline).await, Err(Error::Unreachable));
        assert!(
            states()
                .iter()
                .all(|(_, state)| *state == LinkState::Current)
        );
        assert_eq!(
            store::connection(&conn, "user")
                .unwrap()
                .unwrap()
                .check_error,
            Error::Unreachable.message()
        );
    }
}
