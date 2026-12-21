//! Per-user Tandoor connection (ADR 0012, `plan-tandoor.md`). Requests use
//! the user's own read token; responses only ever become reviewed proposals.
mod client;
mod recipe;
mod token;
mod update;
mod watch;

pub(crate) use watch::start;

use crate::recipe_import::{self, Proposal};
use crate::{AppState, Owner};
use axum::{
    Json, Router,
    extract::Query,
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post},
};
use client::{Api, Client};
use recipe::Recipe;
use reqwest::Url;
use serde::{Deserialize, Serialize};
use tracker_db::tandoor::{self as store, TandoorConnection};

pub(crate) fn initialize() -> std::io::Result<()> {
    client::initialize();
    token::initialize()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Error {
    Unavailable,
    TokenUnreadable,
    NotConnected,
    InvalidReference,
    AlreadyImported,
    Unimportable,
    NotLinked,
    NoUpdate,
    InvalidUrl,
    InvalidToken,
    InvalidHost,
    PrivateHost,
    Unauthorized,
    NotFound,
    Redirected,
    Unreachable,
    InvalidResponse,
    Database(StatusCode),
}

impl Error {
    fn status(self) -> StatusCode {
        match self {
            Self::Unavailable => StatusCode::SERVICE_UNAVAILABLE,
            Self::NotConnected | Self::AlreadyImported | Self::TokenUnreadable => {
                StatusCode::CONFLICT
            }
            Self::InvalidReference => StatusCode::BAD_REQUEST,
            Self::Unimportable => StatusCode::UNPROCESSABLE_ENTITY,
            Self::NotLinked | Self::NoUpdate => StatusCode::NOT_FOUND,
            Self::InvalidUrl
            | Self::InvalidToken
            | Self::InvalidHost
            | Self::PrivateHost
            | Self::Unauthorized => StatusCode::BAD_REQUEST,
            Self::NotFound => StatusCode::NOT_FOUND,
            Self::Redirected | Self::Unreachable | Self::InvalidResponse => StatusCode::BAD_GATEWAY,
            Self::Database(status) => status,
        }
    }

    /// Shown to the user, and stored as the watcher's last check error.
    pub(crate) fn message(self) -> &'static str {
        match self {
            Self::Unavailable => {
                "Tandoor connections need the server's TRACKER_AI_VAULT_KEY to store tokens securely."
            }
            Self::InvalidUrl => {
                "Enter the HTTPS address of your Tandoor, without login details, a query or a fragment."
            }
            Self::InvalidToken => "Enter a Tandoor API token.",
            Self::InvalidHost => {
                "Enter up to 50 host names only, such as recipes.example.com, without https://, a port or a path."
            }
            Self::NotConnected => "Connect Tandoor in Settings first.",
            Self::TokenUnreadable => {
                "The saved Tandoor token can no longer be read, usually because the server key changed. Enter it again in Settings → Tandoor."
            }
            Self::InvalidReference => {
                "Enter a Tandoor recipe ID, or a recipe link from your connected Tandoor."
            }
            Self::AlreadyImported => {
                "This Tandoor recipe is already in your Library. Edit that recipe instead."
            }
            Self::Unimportable => {
                "This Tandoor recipe has no importable ingredients, or too many to import."
            }
            Self::NotLinked => "This recipe is not linked to a Tandoor recipe.",
            Self::NoUpdate => "This Tandoor update is no longer waiting for review.",
            Self::PrivateHost => {
                "This Tandoor address resolves to a private network. An administrator must allow its host name in Administration → Tandoor."
            }
            Self::Unauthorized => "Tandoor rejected the API token. Check that it has read access.",
            Self::NotFound => "Tandoor has no such recipe.",
            Self::Redirected => {
                "Tandoor redirected the request. Use the final HTTPS address shown in your browser."
            }
            Self::Unreachable => "Could not reach Tandoor.",
            Self::InvalidResponse => "Tandoor returned an unexpected response.",
            Self::Database(_) => "Could not read or save Tandoor data.",
        }
    }

    fn code(self) -> &'static str {
        match self {
            Self::Unavailable => "tandoor_unavailable",
            Self::NotConnected => "tandoor_not_connected",
            Self::TokenUnreadable => "tandoor_token_unreadable",
            Self::InvalidReference => "tandoor_invalid_reference",
            Self::AlreadyImported => "tandoor_already_imported",
            Self::Unimportable => "tandoor_unimportable",
            Self::NotLinked => "tandoor_not_linked",
            Self::NoUpdate => "tandoor_no_update",
            Self::InvalidUrl => "tandoor_invalid_url",
            Self::InvalidToken => "tandoor_invalid_token",
            Self::InvalidHost => "tandoor_invalid_host",
            Self::PrivateHost => "tandoor_private_host",
            Self::Unauthorized => "tandoor_unauthorized",
            Self::NotFound => "tandoor_not_found",
            Self::Redirected => "tandoor_redirected",
            Self::Unreachable => "tandoor_unreachable",
            Self::InvalidResponse => "tandoor_invalid_response",
            Self::Database(_) => "tandoor_storage",
        }
    }
}

impl From<StatusCode> for Error {
    fn from(status: StatusCode) -> Self {
        Self::Database(status)
    }
}

impl IntoResponse for Error {
    fn into_response(self) -> Response {
        (
            self.status(),
            Json(serde_json::json!({"code": self.code(), "message": self.message()})),
        )
            .into_response()
    }
}

/// Never includes the token, sealed or otherwise.
#[derive(Serialize)]
struct Status {
    available: bool,
    connected: bool,
    base_url: Option<String>,
    watch: bool,
    checked_at: Option<String>,
    check_error: String,
}

fn status_of(saved: Option<TandoorConnection>) -> Status {
    Status {
        available: token::available(),
        connected: saved.is_some(),
        watch: saved.as_ref().is_some_and(|c| c.watch),
        checked_at: saved.as_ref().and_then(|c| c.checked_at.clone()),
        check_error: saved
            .as_ref()
            .map(|c| c.check_error.clone())
            .unwrap_or_default(),
        base_url: saved.map(|c| c.base_url),
    }
}

async fn saved_connection(state: Owner) -> Result<Option<TandoorConnection>, Error> {
    Ok(state.db(|conn, user| store::connection(conn, user)).await?)
}

async fn status(state: Owner) -> Result<Json<Status>, Error> {
    Ok(Json(status_of(saved_connection(state).await?)))
}

#[derive(Deserialize)]
struct ConnectionInput {
    base_url: String,
    /// Omitted to keep the saved token, e.g. when only the address changes.
    #[serde(default)]
    token: Option<String>,
    #[serde(default)]
    watch: bool,
}

fn valid_token(token: &str) -> Result<&str, Error> {
    let token = token.trim();
    if token.is_empty() || token.len() > 256 || !token.bytes().all(|b| b.is_ascii_graphic()) {
        return Err(Error::InvalidToken);
    }
    Ok(token)
}

/// A cheap authenticated request that every Tandoor version serves.
async fn verify(api: &impl Api) -> Result<(), Error> {
    let page = api.get("api/recipe/?page_size=1").await?;
    if page.is_object() {
        Ok(())
    } else {
        Err(Error::InvalidResponse)
    }
}

async fn connect(state: Owner, Json(input): Json<ConnectionInput>) -> Result<Json<Status>, Error> {
    if !token::available() {
        return Err(Error::Unavailable);
    }
    let base = client::base_url(&input.base_url)?;
    let user = state.user_id.clone();
    let secret = match input.token.as_deref().filter(|t| !t.trim().is_empty()) {
        Some(secret) => valid_token(secret)?.to_owned(),
        None => saved_connection(state.clone())
            .await?
            .and_then(|saved| token::open(&user, &saved.sealed_token))
            .ok_or(Error::InvalidToken)?,
    };
    verify(&new_client(state.clone(), base.clone(), secret.clone()).await?).await?;
    let sealed = token::seal(&user, &secret).ok_or(Error::Unavailable)?;
    let base_url = base.to_string();
    state
        .clone()
        .db(move |conn, user| store::save_connection(conn, user, &base_url, &sealed, input.watch))
        .await?;
    status(state).await
}

async fn disconnect(state: Owner) -> Result<StatusCode, Error> {
    let found = state
        .db(|conn, user| store::remove_connection(conn, user))
        .await?;
    Ok(crate::request_context::no_content_or_not_found(found)?)
}

/// A client for `base`, allowed private addresses only for hosts listed by
/// an administrator or in the server environment.
async fn new_client(state: Owner, base: Url, secret: String) -> Result<Client, Error> {
    let stored = state.db(|conn, _| store::private_hosts(conn)).await?;
    let allow_private = base.host_str().is_some_and(|host| {
        client::host_allowed(host, client::environment_hosts())
            || client::host_allowed(host, &stored)
    });
    Ok(Client::new(base, secret, allow_private))
}

#[derive(Serialize)]
struct PrivateHosts {
    /// Editable by administrators.
    hosts: Vec<String>,
    /// From TRACKER_TANDOOR_PRIVATE_HOSTS; read-only here.
    environment: Vec<String>,
}

/// Routes under /api/v1/admin/ require an administrator session.
async fn private_hosts(state: Owner) -> Result<Json<PrivateHosts>, Error> {
    Ok(Json(PrivateHosts {
        hosts: state.db(|conn, _| store::private_hosts(conn)).await?,
        environment: client::environment_hosts().to_vec(),
    }))
}

#[derive(Deserialize)]
struct PrivateHostsInput {
    hosts: Vec<String>,
}

async fn set_private_hosts(
    state: Owner,
    Json(input): Json<PrivateHostsInput>,
) -> Result<Json<PrivateHosts>, Error> {
    let mut hosts = input
        .hosts
        .iter()
        .filter(|raw| !raw.trim().is_empty())
        .map(|raw| client::valid_host(raw).ok_or(Error::InvalidHost))
        .collect::<Result<Vec<_>, _>>()?;
    hosts.sort();
    hosts.dedup();
    if hosts.len() > 50 {
        return Err(Error::InvalidHost);
    }
    state
        .clone()
        .db(move |conn, _| store::replace_private_hosts(conn, &hosts))
        .await?;
    private_hosts(state).await
}

/// The signed-in user's client and base URL.
async fn client_for(state: Owner) -> Result<(Client, Url), Error> {
    let saved = saved_connection(state.clone())
        .await?
        .ok_or(Error::NotConnected)?;
    let secret = token::open(&state.user_id, &saved.sealed_token).ok_or(if token::available() {
        Error::TokenUnreadable
    } else {
        Error::Unavailable
    })?;
    let base = client::base_url(&saved.base_url)?;
    Ok((new_client(state, base.clone(), secret).await?, base))
}

/// A positive recipe ID, or a `/recipe/<id>` link (including Tandoor 1's
/// `/view/recipe/<id>`) on the connected Tandoor's origin.
fn recipe_id(reference: &str, base: &Url) -> Result<i64, Error> {
    let reference = reference.trim();
    let id = match reference.parse::<i64>() {
        Ok(id) => Some(id),
        Err(_) => {
            let url = Url::parse(reference).map_err(|_| Error::InvalidReference)?;
            if url.origin() != base.origin() {
                return Err(Error::InvalidReference);
            }
            let target = format!("{}#{}", url.path(), url.fragment().unwrap_or(""));
            regex::Regex::new(r"/recipe/(\d+)")
                .unwrap()
                .captures(&target)
                .and_then(|found| found[1].parse().ok())
        }
    };
    id.filter(|id| *id > 0).ok_or(Error::InvalidReference)
}

pub(crate) async fn fetch_recipe(api: &impl Api, id: i64) -> Result<Recipe, Error> {
    let value = api.get(&format!("api/recipe/{id}/")).await?;
    let recipe: Recipe = serde_json::from_value(value).map_err(|_| Error::InvalidResponse)?;
    if recipe.id != id {
        return Err(Error::InvalidResponse);
    }
    Ok(recipe)
}

/// Saved with the recipe to create its link; trusted only as the user's own
/// claim about their recipe, like any other import provenance.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub(crate) struct LinkInput {
    pub(crate) recipe_id: i64,
    pub(crate) fingerprint: String,
}

impl LinkInput {
    pub(crate) fn valid(&self) -> bool {
        self.recipe_id > 0
            && self.fingerprint.len() == 64
            && self
                .fingerprint
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    }
}

#[derive(Serialize)]
struct ImportProposal {
    #[serde(flatten)]
    proposal: Proposal,
    tandoor: LinkInput,
    url: String,
}

/// A reviewed-proposal for a Tandoor recipe that is not yet in the Library.
async fn import_with(
    state: Owner,
    api: &impl Api,
    id: i64,
    url: String,
) -> Result<ImportProposal, Error> {
    let linked = state
        .clone()
        .db(move |conn, user| store::linked_recipe(conn, user, id))
        .await?;
    if linked.is_some() {
        return Err(Error::AlreadyImported);
    }
    let recipe = fetch_recipe(api, id).await?;
    let proposal = recipe_import::match_recipe(state, recipe.proposal())
        .await
        .map_err(proposal_error)?;
    Ok(ImportProposal {
        proposal,
        tandoor: LinkInput {
            recipe_id: id,
            fingerprint: recipe.fingerprint(),
        },
        url,
    })
}

/// Proposal validation rejects recipes with no or too many ingredients.
fn proposal_error(status: StatusCode) -> Error {
    match status {
        StatusCode::BAD_GATEWAY => Error::Unimportable,
        status => Error::Database(status),
    }
}

#[derive(Deserialize)]
struct ImportRequest {
    recipe: String,
}

async fn import(
    state: Owner,
    Json(request): Json<ImportRequest>,
) -> Result<Json<ImportProposal>, Error> {
    let (client, base) = client_for(state.clone()).await?;
    let id = recipe_id(&request.recipe, &base)?;
    let url = match Url::parse(request.recipe.trim()) {
        Ok(url) => url.to_string(),
        Err(_) => base
            .join(&format!("recipe/{id}"))
            .map_err(|_| Error::InvalidUrl)?
            .to_string(),
    };
    Ok(Json(import_with(state, &client, id, url).await?))
}

#[derive(Deserialize)]
struct SearchRequest {
    #[serde(default)]
    query: String,
}

#[derive(Deserialize)]
struct Page {
    results: Vec<Summary>,
    /// The next page's URL; absent or null on the last page.
    #[serde(default)]
    next: Option<serde_json::Value>,
}

#[derive(Deserialize)]
struct Summary {
    id: i64,
    name: String,
}

#[derive(Serialize, Debug, PartialEq)]
struct Found {
    id: i64,
    name: String,
    /// The Library recipe already imported from it, if any.
    linked_food_id: Option<String>,
}

async fn search_with(
    state: Owner,
    api: &impl Api,
    base: &Url,
    query: &str,
) -> Result<Vec<Found>, Error> {
    let mut url = base.join("api/recipe/").map_err(|_| Error::InvalidUrl)?;
    url.query_pairs_mut()
        .append_pair("page_size", "25")
        .append_pair("query", &query.trim().chars().take(200).collect::<String>());
    let path = format!("api/recipe/?{}", url.query().unwrap_or_default());
    let page: Page =
        serde_json::from_value(api.get(&path).await?).map_err(|_| Error::InvalidResponse)?;
    Ok(state
        .db(move |conn, user| {
            page.results
                .into_iter()
                .map(|summary| {
                    Ok(Found {
                        linked_food_id: store::linked_recipe(conn, user, summary.id)?
                            .map(|(food_id, _)| food_id),
                        id: summary.id,
                        name: summary.name,
                    })
                })
                .collect::<tracker_db::rusqlite::Result<Vec<_>>>()
        })
        .await?)
}

/// Pages of 100 listed; larger libraries are queued in part, without
/// dropping queued entries that were not reached.
const MAX_PAGES: usize = 50;

/// Every Tandoor recipe's ID and name, and whether the listing is complete.
async fn list_all(api: &impl Api) -> Result<(Vec<(i64, String)>, bool), Error> {
    let mut found = Vec::new();
    for page in 1..=MAX_PAGES {
        let listed: Page = serde_json::from_value(
            api.get(&format!("api/recipe/?page_size=100&page={page}"))
                .await?,
        )
        .map_err(|_| Error::InvalidResponse)?;
        let last = listed.results.is_empty() || listed.next.is_none_or(|next| next.is_null());
        found.extend(
            listed
                .results
                .into_iter()
                .filter(|summary| summary.id > 0)
                .map(|summary| (summary.id, summary.name.trim().chars().take(200).collect())),
        );
        if last {
            return Ok((found, true));
        }
    }
    Ok((found, false))
}

#[derive(Serialize, Debug, PartialEq)]
struct ImportQueue {
    queued: Vec<store::QueuedImport>,
    skipped: i64,
    /// Set by a bulk import: recipes listed in Tandoor, and whether all were.
    #[serde(skip_serializing_if = "Option::is_none")]
    found: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    complete: Option<bool>,
}

fn import_queue(
    conn: &tracker_db::rusqlite::Connection,
    user: &str,
) -> tracker_db::rusqlite::Result<ImportQueue> {
    Ok(ImportQueue {
        queued: store::queued_imports(conn, user)?,
        skipped: store::skipped_imports(conn, user)?,
        found: None,
        complete: None,
    })
}

/// Queue every Tandoor recipe not yet in the Library for one-by-one review.
/// Nothing is fetched in detail or saved until each recipe is reviewed.
async fn bulk_import_with(state: Owner, api: &impl Api) -> Result<ImportQueue, Error> {
    let (found, complete) = list_all(api).await?;
    let listed = found.len();
    Ok(state
        .db(move |conn, user| {
            store::queue_imports(conn, user, &found, complete)?;
            Ok(ImportQueue {
                found: Some(listed),
                complete: Some(complete),
                ..import_queue(conn, user)?
            })
        })
        .await?)
}

async fn bulk_import(state: Owner) -> Result<Json<ImportQueue>, Error> {
    let (client, _) = client_for(state.clone()).await?;
    Ok(Json(bulk_import_with(state, &client).await?))
}

async fn imports(state: Owner) -> Result<Json<ImportQueue>, Error> {
    Ok(Json(state.db(|conn, user| import_queue(conn, user)).await?))
}

async fn skip_import(
    state: Owner,
    axum::extract::Path(tandoor_id): axum::extract::Path<i64>,
) -> Result<StatusCode, Error> {
    let found = state
        .db(move |conn, user| store::skip_import(conn, user, tandoor_id))
        .await?;
    Ok(crate::request_context::no_content_or_not_found(found)?)
}

async fn requeue_skipped(state: Owner) -> Result<Json<ImportQueue>, Error> {
    Ok(Json(
        state
            .db(|conn, user| {
                store::requeue_skipped(conn, user)?;
                import_queue(conn, user)
            })
            .await?,
    ))
}

async fn search(
    state: Owner,
    Query(request): Query<SearchRequest>,
) -> Result<Json<Vec<Found>>, Error> {
    let (client, base) = client_for(state.clone()).await?;
    Ok(Json(
        search_with(state, &client, &base, &request.query).await?,
    ))
}

async fn links(state: Owner) -> Result<Json<Vec<store::Link>>, Error> {
    Ok(Json(state.db(|conn, user| store::links(conn, user)).await?))
}

/// Check now, whether or not the daily watcher is enabled.
async fn check_now(state: Owner) -> Result<Json<Vec<store::Link>>, Error> {
    watch::check(state.clone()).await?;
    links(state).await
}

#[derive(Deserialize)]
struct WatchInput {
    watch: bool,
}

async fn set_watch(state: Owner, Json(input): Json<WatchInput>) -> Result<Json<Status>, Error> {
    let found = state
        .clone()
        .db(move |conn, user| store::set_watch(conn, user, input.watch))
        .await?;
    if !found {
        return Err(Error::NotConnected);
    }
    status(state).await
}

pub(crate) fn route() -> Router<AppState> {
    Router::new()
        .route(
            "/api/v1/tandoor/connection",
            get(status).put(connect).delete(disconnect),
        )
        .route("/api/v1/tandoor/watch", axum::routing::put(set_watch))
        .route("/api/v1/tandoor/recipes", get(search))
        .route("/api/v1/tandoor/import", post(import))
        .route("/api/v1/tandoor/links", get(links))
        .route("/api/v1/tandoor/check", post(check_now))
        .route("/api/v1/tandoor/pull", post(pull))
        .route("/api/v1/tandoor/bulk-import", post(bulk_import))
        .route("/api/v1/tandoor/imports", get(imports))
        .route("/api/v1/tandoor/imports/requeue", post(requeue_skipped))
        .route(
            "/api/v1/tandoor/imports/{tandoor_id}/skip",
            post(skip_import),
        )
        .route(
            "/api/v1/admin/tandoor/private-hosts",
            get(private_hosts).put(set_private_hosts),
        )
        .route(
            "/api/v1/tandoor/updates/{id}",
            get(pending_update).delete(dismiss_update),
        )
}

#[derive(Deserialize)]
struct PullInput {
    food_ids: Vec<String>,
    /// Whether approving each update should also revise past diary entries.
    #[serde(default)]
    revise_history: bool,
}

async fn pull(state: Owner, Json(input): Json<PullInput>) -> Result<Json<Vec<store::Link>>, Error> {
    if input.food_ids.is_empty() || input.food_ids.len() > 50 {
        return Err(Error::NotLinked);
    }
    let (client, _) = client_for(state.clone()).await?;
    update::pull_with(
        state.clone(),
        &client,
        &input.food_ids,
        input.revise_history,
    )
    .await?;
    links(state).await
}

#[derive(Serialize)]
struct UpdateDetail {
    id: String,
    food_id: String,
    revise_history: bool,
    proposal: serde_json::Value,
}

async fn pending_update(
    state: Owner,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> Result<Json<UpdateDetail>, Error> {
    let update = state
        .db(move |conn, user| store::pending_update(conn, user, &id))
        .await?
        .ok_or(Error::NoUpdate)?;
    Ok(Json(UpdateDetail {
        proposal: serde_json::from_str(&update.proposal).map_err(|_| Error::InvalidResponse)?,
        id: update.id,
        food_id: update.food_id,
        revise_history: update.revise_history,
    }))
}

/// Acknowledge the pulled version without changing the recipe; its warning
/// returns only when Tandoor changes again.
async fn dismiss_update(
    state: Owner,
    axum::extract::Path(id): axum::extract::Path<String>,
) -> Result<StatusCode, Error> {
    let accepted = state
        .db(move |conn, user| {
            let Some(update) = store::pending_update(conn, user, &id)? else {
                return Ok(false);
            };
            store::accept_update(conn, user, &id, &update.food_id)
        })
        .await?;
    if accepted {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(Error::NoUpdate)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::{Body, to_bytes};
    use axum::http::Request;
    use std::sync::Arc;
    use tower::ServiceExt;

    /// Recorded Tandoor responses by request path.
    pub(crate) struct Recorded(pub(crate) Vec<(&'static str, Result<serde_json::Value, Error>)>);

    impl Api for Recorded {
        async fn get(&self, path: &str) -> Result<serde_json::Value, Error> {
            self.0
                .iter()
                .find(|(recorded, _)| *recorded == path)
                .map(|(_, response)| response.clone())
                .unwrap_or(Err(Error::NotFound))
        }
    }

    #[tokio::test]
    async fn verification_needs_an_authorized_json_page() {
        let page = serde_json::json!({"count": 0, "results": []});
        assert!(
            verify(&Recorded(vec![("api/recipe/?page_size=1", Ok(page))]))
                .await
                .is_ok()
        );
        assert_eq!(
            verify(&Recorded(vec![(
                "api/recipe/?page_size=1",
                Err(Error::Unauthorized)
            )]))
            .await,
            Err(Error::Unauthorized)
        );
        assert_eq!(
            verify(&Recorded(vec![(
                "api/recipe/?page_size=1",
                Ok(serde_json::json!([]))
            )]))
            .await,
            Err(Error::InvalidResponse)
        );
    }

    fn owner(database: std::path::PathBuf) -> Owner {
        Owner {
            database: Arc::new(database),
            user_id: "user".into(),
        }
    }

    #[test]
    fn recipe_references_are_ids_or_links_on_the_connected_origin() {
        let base = client::base_url("https://r.example/tandoor").unwrap();
        assert_eq!(recipe_id(" 42 ", &base), Ok(42));
        assert_eq!(
            recipe_id("https://r.example/tandoor/recipe/42", &base),
            Ok(42)
        );
        assert_eq!(recipe_id("https://r.example/view/recipe/7/", &base), Ok(7));
        for reference in [
            "0",
            "https://other.example/recipe/42",
            "https://r.example/search?q=soup",
            "soup",
        ] {
            assert_eq!(
                recipe_id(reference, &base),
                Err(Error::InvalidReference),
                "{reference}"
            );
        }
    }

    #[tokio::test]
    async fn import_ranks_the_usda_food_first_and_refuses_linked_recipes() {
        use tracker_core::food::FoodSource;
        use tracker_db::foods;
        let (_dir, database, conn) = crate::fixtures::database(&["user"]);
        let usda = foods::insert_food(
            &conn,
            &foods::NewFood {
                source: FoodSource::Usda,
                source_id: Some("2258586".into()),
                name: "Carrots, raw".into(),
                brand: None,
                aliases: None,
                nutrients: vec![("energy", 41.0)],
                portions: vec![],
                barcodes: vec![],
            },
        )
        .unwrap()
        .unwrap();
        tracker_db::test_support::catalogue_food(&conn, "Carrot", &[("energy", 40.0)]);
        let api = Recorded(vec![("api/recipe/42/", Ok(recipe::tests::soup()))]);
        let url = "https://r.example/recipe/42".to_string();
        let proposal = import_with(owner(database.clone()), &api, 42, url.clone())
            .await
            .unwrap();
        let json = serde_json::to_value(&proposal).unwrap();
        assert_eq!(json["name"], "Carrot soup");
        assert_eq!(json["url"], url);
        assert_eq!(json["tandoor"]["recipe_id"], 42);
        assert_eq!(
            json["tandoor"]["fingerprint"],
            recipe::tests::soup_fingerprint()
        );
        assert_eq!(json["ingredients"][0]["matches"][0]["id"], usda);
        assert_eq!(json["ingredients"][0]["grams"], 500.0);
        assert_eq!(json["ingredients"][1]["measure"]["unit"], "tbsp");
        assert_eq!(
            import_with(owner(database.clone()), &api, 7, url.clone())
                .await
                .err(),
            Some(Error::NotFound)
        );
        conn.execute(
            "INSERT INTO foods(id,source,name,user_id) VALUES ('soup','recipe','Soup','user')",
            [],
        )
        .unwrap();
        assert!(
            store::link(
                &conn,
                "user",
                "soup",
                42,
                &recipe::tests::soup_fingerprint()
            )
            .unwrap()
        );
        assert_eq!(
            import_with(owner(database), &api, 42, url).await.err(),
            Some(Error::AlreadyImported)
        );
    }

    #[tokio::test]
    async fn search_lists_tandoor_recipes_with_their_library_links() {
        let (_dir, database, conn) = crate::fixtures::database(&["user"]);
        conn.execute(
            "INSERT INTO foods(id,source,name,user_id) VALUES ('soup','recipe','Soup','user')",
            [],
        )
        .unwrap();
        store::link(&conn, "user", "soup", 42, &"a".repeat(64)).unwrap();
        let page = serde_json::json!({"count": 2, "results": [
            {"id": 42, "name": "Carrot soup"}, {"id": 43, "name": "Carrot cake"}]});
        let api = Recorded(vec![("api/recipe/?page_size=25&query=carrot+s", Ok(page))]);
        let base = client::base_url("https://r.example").unwrap();
        let found = search_with(owner(database), &api, &base, " carrot s ")
            .await
            .unwrap();
        assert_eq!(
            found,
            [
                Found {
                    id: 42,
                    name: "Carrot soup".into(),
                    linked_food_id: Some("soup".into())
                },
                Found {
                    id: 43,
                    name: "Carrot cake".into(),
                    linked_food_id: None
                },
            ]
        );
    }

    #[tokio::test]
    async fn saving_an_imported_recipe_links_it_and_rejects_malformed_links() {
        let (_dir, database, conn) = crate::fixtures::database(&["user"]);
        let carrot = tracker_db::test_support::catalogue_food(&conn, "Carrot", &[("energy", 40.0)]);
        let router = crate::request_context::fixture_app(owner(database));
        let save = |fingerprint: String| {
            let body = serde_json::json!({"name": "Carrot soup", "cooked_grams": 500.0,
                "servings": 4.0, "tandoor": {"recipe_id": 42, "fingerprint": fingerprint},
                "import_source": {"kind": "url", "url": "https://r.example/recipe/42"},
                "ingredients": [{"food_id": carrot, "portion_id": "1g", "quantity": 500.0}]});
            router.clone().oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/v1/recipes")
                    .header("content-type", "application/json")
                    .body(Body::from(body.to_string()))
                    .unwrap(),
            )
        };
        let response = save("not hex".into()).await.unwrap();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        let response = save("b".repeat(64)).await.unwrap();
        assert_eq!(response.status(), StatusCode::CREATED);
        let created: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 10_000).await.unwrap()).unwrap();
        assert_eq!(
            store::linked_recipe(&conn, "user", 42).unwrap(),
            Some((created["id"].as_str().unwrap().into(), "Carrot soup".into()))
        );
    }

    #[tokio::test]
    async fn approving_or_dismissing_a_pulled_update_accepts_its_version() {
        let (_dir, database, mut conn) = crate::fixtures::database(&["user"]);
        let carrot = tracker_db::test_support::catalogue_food(&conn, "Carrot", &[("energy", 40.0)]);
        let ingredients = [tracker_db::recipes::RecipeIngredient {
            food_id: &carrot,
            portion_id: "1g",
            quantity: 500.0,
            source: None,
        }];
        let recipe = tracker_db::recipes::create(
            &mut conn,
            &tracker_db::recipes::RecipeInput::new("user", "Soup", 500.0, 4.0, &ingredients),
        )
        .unwrap();
        store::link(&conn, "user", &recipe, 42, &"0".repeat(64)).unwrap();
        let pending = |fingerprint: &str| {
            store::save_update(&conn, "user", &recipe, fingerprint, "{}", false)
                .unwrap()
                .unwrap()
        };
        let router = crate::request_context::fixture_app(owner(database));
        let send = |method: &str, uri: String, body: serde_json::Value| {
            router.clone().oneshot(
                Request::builder()
                    .method(method)
                    .uri(uri)
                    .header("content-type", "application/json")
                    .body(Body::from(body.to_string()))
                    .unwrap(),
            )
        };
        let update = pending(&"1".repeat(64));
        let edit = serde_json::json!({"name": "Soup", "cooked_grams": 600.0, "servings": 4.0,
            "revise_history": false, "tandoor_update_id": update,
            "ingredients": [{"food_id": carrot, "portion_id": "1g", "quantity": 600.0}]});
        let response = send("PUT", format!("/api/v1/recipes/{recipe}"), edit)
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::NO_CONTENT);
        let link = &store::links(&conn, "user").unwrap()[0];
        assert_eq!(link.fingerprint, "1".repeat(64));
        assert_eq!(link.pending_update, None);
        let update = pending(&"2".repeat(64));
        let path = format!("/api/v1/tandoor/updates/{update}");
        let response = send("GET", path.clone(), serde_json::Value::Null)
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let response = send("DELETE", path.clone(), serde_json::Value::Null)
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::NO_CONTENT);
        assert_eq!(
            store::links(&conn, "user").unwrap()[0].fingerprint,
            "2".repeat(64)
        );
        let response = send("GET", path, serde_json::Value::Null).await.unwrap();
        assert_eq!(response.status(), StatusCode::NOT_FOUND);
        let detail = tracker_db::recipes::get(&conn, "user", &recipe)
            .unwrap()
            .unwrap();
        assert_eq!(detail.cooked_grams, 600.0);
    }

    #[tokio::test]
    async fn unreadable_saved_tokens_ask_the_user_to_enter_them_again() {
        let (_dir, database, conn) = crate::fixtures::database(&["user", "other"]);
        let sealed_for_other = token::seal("other", "tda_secret").unwrap();
        store::save_connection(
            &conn,
            "user",
            "https://r.example/",
            &sealed_for_other,
            false,
        )
        .unwrap();
        assert_eq!(
            client_for(owner(database)).await.err(),
            Some(Error::TokenUnreadable)
        );
    }

    #[tokio::test]
    async fn bulk_import_queues_every_page_except_linked_recipes() {
        let (_dir, database, conn) = crate::fixtures::database(&["user"]);
        store::save_connection(&conn, "user", "https://r.example/", "sealed", false).unwrap();
        conn.execute(
            "INSERT INTO foods(id,source,name,user_id) VALUES ('soup','recipe','Soup','user')",
            [],
        )
        .unwrap();
        store::link(&conn, "user", "soup", 42, &"a".repeat(64)).unwrap();
        let api = Recorded(vec![
            (
                "api/recipe/?page_size=100&page=1",
                Ok(
                    serde_json::json!({"count": 3, "next": "https://r.example/api/recipe/?page=2",
                    "results": [{"id": 42, "name": "Carrot soup"}, {"id": 43, "name": "Stew"}]}),
                ),
            ),
            (
                "api/recipe/?page_size=100&page=2",
                Ok(serde_json::json!({"count": 3, "next": null,
                    "results": [{"id": 44, "name": " Bread "}]})),
            ),
        ]);
        let queue = bulk_import_with(owner(database), &api).await.unwrap();
        assert_eq!(queue.found, Some(3));
        assert_eq!(queue.complete, Some(true));
        assert_eq!(
            queue.queued,
            [
                store::QueuedImport {
                    tandoor_id: 44,
                    name: "Bread".into()
                },
                store::QueuedImport {
                    tandoor_id: 43,
                    name: "Stew".into()
                },
            ]
        );
        assert_eq!(queue.skipped, 0);
    }

    #[tokio::test]
    async fn administrators_replace_the_private_host_list_with_bare_host_names() {
        let (_dir, database_path, conn) = crate::fixtures::database(&["user"]);
        let router = crate::request_context::fixture_app(owner(database_path.clone()));
        let send = |method: &str, body: serde_json::Value| {
            router.clone().oneshot(
                Request::builder()
                    .method(method)
                    .uri("/api/v1/admin/tandoor/private-hosts")
                    .header("content-type", "application/json")
                    .body(Body::from(body.to_string()))
                    .unwrap(),
            )
        };
        let response = send(
            "PUT",
            serde_json::json!({"hosts": [" Recipes.Example.com ", "", "tandoor.lan", "recipes.example.com"]}),
        )
        .await
        .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let body: serde_json::Value =
            serde_json::from_slice(&to_bytes(response.into_body(), 10_000).await.unwrap()).unwrap();
        assert_eq!(
            body["hosts"],
            serde_json::json!(["recipes.example.com", "tandoor.lan"])
        );
        assert!(body["environment"].is_array());
        let response = send(
            "PUT",
            serde_json::json!({"hosts": ["https://recipes.example.com"]}),
        )
        .await
        .unwrap();
        assert_eq!(response.status(), StatusCode::BAD_REQUEST);
        assert_eq!(
            store::private_hosts(&conn).unwrap(),
            ["recipes.example.com", "tandoor.lan"]
        );
        let allowed = |url: &str| {
            let owner = owner(database_path.clone());
            let base = client::base_url(url).unwrap();
            async move {
                new_client(owner, base, String::new())
                    .await
                    .unwrap()
                    .allows_private()
            }
        };
        assert!(allowed("https://Tandoor.LAN:8443/tandoor").await);
        assert!(!allowed("https://other.lan").await);
    }

    #[test]
    fn tokens_are_single_visible_words() {
        assert_eq!(valid_token(" tda_abc "), Ok("tda_abc"));
        for token in ["", "tda abc", &"x".repeat(257)] {
            assert_eq!(valid_token(token), Err(Error::InvalidToken));
        }
    }

    async fn request(
        router: &axum::Router,
        method: &str,
        body: serde_json::Value,
    ) -> (StatusCode, serde_json::Value) {
        let response = router
            .clone()
            .oneshot(
                Request::builder()
                    .method(method)
                    .uri("/api/v1/tandoor/connection")
                    .header("content-type", "application/json")
                    .body(Body::from(body.to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        let status = response.status();
        let bytes = to_bytes(response.into_body(), 10_000).await.unwrap();
        (status, serde_json::from_slice(&bytes).unwrap_or_default())
    }

    #[tokio::test]
    async fn connection_status_never_returns_the_token_and_rejects_bad_input_offline() {
        let (_dir, database, conn) = crate::fixtures::database(&["user"]);
        let sealed = token::seal("user", "tda_secret").unwrap();
        store::save_connection(&conn, "user", "https://recipes.example/", &sealed, true).unwrap();
        drop(conn);
        let router = crate::request_context::fixture_app(Owner {
            database: Arc::new(database),
            user_id: "user".into(),
        });
        let (status, body) = request(&router, "GET", serde_json::Value::Null).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(body["connected"], true);
        assert_eq!(body["watch"], true);
        assert_eq!(body["base_url"], "https://recipes.example/");
        assert!(!body.to_string().contains("tda_secret"));
        assert!(!body.to_string().contains(&sealed));
        let (status, body) = request(
            &router,
            "PUT",
            serde_json::json!({"base_url": "http://recipes.example", "token": "tda_x"}),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body["code"], "tandoor_invalid_url");
        let (status, body) = request(
            &router,
            "PUT",
            serde_json::json!({"base_url": "https://recipes.example", "token": "bad token"}),
        )
        .await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert_eq!(body["code"], "tandoor_invalid_token");
        let (status, _) = request(&router, "DELETE", serde_json::Value::Null).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        let (_, body) = request(&router, "GET", serde_json::Value::Null).await;
        assert_eq!(body["connected"], false);
        assert_eq!(body["available"], true);
    }
}
