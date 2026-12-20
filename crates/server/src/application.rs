//! Route composition; authentication is applied by startup and auth fixtures.
use crate::{
    AppState, ai_debug, ai_key, custom_foods, describe, diary, food_api, food_classifier, goals,
    import, label_scan, library, personal_export, programs, recipe_import, recipes, reporting,
    restore, serving_lookup, sharing, tandoor, user_settings, weigh_ins,
};
use axum::{Router, routing::get};

pub(crate) fn app(state: AppState) -> Router {
    let router = Router::new()
        .merge(reporting::route())
        .merge(goals::route())
        .merge(diary::route())
        .merge(custom_foods::route())
        .merge(recipes::route())
        .merge(user_settings::route())
        .merge(weigh_ins::route())
        .merge(food_api::route())
        .merge(import::route())
        .merge(personal_export::route())
        .merge(programs::route())
        .merge(label_scan::route())
        .merge(ai_debug::route())
        .merge(recipe_import::url_route())
        .merge(recipe_import::photo_route())
        .merge(restore::route())
        .merge(library::route())
        .merge(sharing::route())
        .merge(tandoor::route())
        .route("/api/v1/describe", axum::routing::post(describe::describe))
        .route("/api/v1/ai/keys", get(ai_key::status).post(ai_key::add))
        .route(
            "/api/v1/ai/keys/{id}",
            axum::routing::delete(ai_key::remove),
        )
        .route("/api/v1/ai/selection", axum::routing::put(ai_key::select))
        .route(
            "/api/v1/ai/routing",
            axum::routing::put(ai_key::set_routing),
        )
        .route(
            "/api/v1/foods/classify",
            axum::routing::post(food_classifier::classify),
        )
        .route(
            "/api/v1/foods/serving-lookup",
            axum::routing::post(serving_lookup::lookup),
        );
    let router = router.with_state(state);
    #[cfg(feature = "web")]
    {
        router.fallback(crate::web_assets::frontend)
    }
    #[cfg(not(feature = "web"))]
    {
        router
    }
}

#[cfg(test)]
#[path = "application_tests.rs"]
mod tests;
