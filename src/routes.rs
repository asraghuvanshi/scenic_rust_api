use std::any::Any;
use std::time::Duration;

use axum::{
    Router,
    extract::{DefaultBodyLimit, Request},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{delete, get, post, put},
};
use tower_http::{
    catch_panic::CatchPanicLayer, cors::CorsLayer, services::ServeDir, trace::TraceLayer,
};

use crate::error::{AppError, ErrorCode};
use crate::handlers::{account, auth, email_verification, health, interests, meta, onboarding, password, posts, profile_photos, profiles, safety};
use crate::services::storage::PUBLIC_PREFIX;
use crate::state::AppState;

const MAX_BODY_BYTES: usize = 64 * 1024;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);
/// Photo uploads from a phone on a slow network need longer.
const UPLOAD_TIMEOUT: Duration = Duration::from_secs(90);

pub fn create_router(state: AppState) -> Router {
    let api_routes = Router::new()
        .route("/auth/signup", post(auth::signup))
        .route("/auth/login", post(auth::login))
        .route("/auth/refresh", post(auth::refresh))
        .route("/auth/logout", post(auth::logout))
        .route("/auth/me", get(auth::me))
        .route("/auth/email/send-otp", post(email_verification::send_otp))
        .route("/auth/email/verify-otp", post(email_verification::verify_otp))
        .route("/auth/password/forgot", post(password::forgot))
        .route("/auth/password/resend-otp", post(password::forgot))
        .route("/auth/password/verify-otp", post(password::verify_otp))
        .route("/auth/password/reset", post(password::reset))
        // Settings
        .route("/account/password", post(account::change_password))
        .route("/account/delete", post(account::delete_account))
        .route("/support", post(account::contact_support))
        .route("/signup/profile", put(onboarding::save_profile))
        .route("/meta/professions", get(meta::professions))
        .route("/meta/options", get(meta::options))
        // Location, suggestions, profiles
        .route("/profile", get(onboarding::editable_profile).put(onboarding::save_profile))
        .route("/profile/location", put(profiles::update_location))
        .route("/suggestions", get(profiles::suggestions))
        .route("/profiles/me", get(profiles::my_profile))
        .route(
            "/profiles/me/photos",
            get(profile_photos::list)
                .post(profile_photos::add)
                .layer(DefaultBodyLimit::max(profile_photos::MAX_UPLOAD_BYTES)),
        )
        .route("/profiles/me/photos/order", put(profile_photos::reorder))
        .route("/profiles/me/photos/{photo_id}", delete(profile_photos::remove))
        .route("/profiles/{user_id}", get(profiles::profile))
        // Interests
        .route("/interests", post(interests::send))
        .route("/interests/received", get(interests::received))
        .route("/interests/sent", get(interests::sent))
        .route("/interests/connected", get(interests::connected))
        .route("/interests/{interest_id}", delete(interests::withdraw))
        .route("/interests/{interest_id}/accept", post(interests::accept))
        .route("/interests/{interest_id}/decline", post(interests::decline))
        // Safety
        .route("/blocks", get(safety::blocked).post(safety::block))
        .route("/blocks/{user_id}", delete(safety::unblock))
        .route("/reports", post(safety::report))
        // Home feed
        .route(
            "/posts",
            get(posts::feed)
                .post(posts::create_post)
                .layer(DefaultBodyLimit::max(posts::MAX_UPLOAD_BYTES)),
        )
        .route(
            "/posts/{post_id}",
            get(posts::get_post)
                .patch(posts::edit_post)
                .delete(posts::delete_post)
                .layer(DefaultBodyLimit::max(posts::MAX_UPLOAD_BYTES)),
        )
        .route("/posts/{post_id}/like", put(posts::like).delete(posts::unlike))
        .route("/posts/{post_id}/comments", get(posts::comments).post(posts::add_comment))
        .route("/posts/{post_id}/comments/{comment_id}", delete(posts::delete_comment));

    let mut router = Router::new().route("/health", get(health::health_check));
    if let Some(root) = state.storage.local_root() {
        router = router.nest_service(PUBLIC_PREFIX, ServeDir::new(root));
    }

    router
        .nest("/api", api_routes)
        .fallback(not_found)
        .method_not_allowed_fallback(method_not_allowed)
        .layer(DefaultBodyLimit::max(MAX_BODY_BYTES))
        .layer(middleware::from_fn(timeout))
        .layer(CatchPanicLayer::custom(panic_response))
        .layer(TraceLayer::new_for_http())
        // TODO: restrict to the frontend's domain before production.
        .layer(CorsLayer::permissive())
        .with_state(state)
}

async fn not_found() -> AppError {
    AppError::new(ErrorCode::NotFound, "This endpoint does not exist")
}

async fn method_not_allowed() -> AppError {
    AppError::new(ErrorCode::MethodNotAllowed, "This method is not allowed on this endpoint")
}

async fn timeout(request: Request, next: Next) -> Response {
    let path = request.uri().path();
    let is_upload = match request.method().as_str() {
        "POST" => matches!(path, "/api/posts" | "/api/profiles/me/photos"),
        "PATCH" => path.starts_with("/api/posts/"),
        _ => false,
    };
    let limit = if is_upload { UPLOAD_TIMEOUT } else { REQUEST_TIMEOUT };
    match tokio::time::timeout(limit, next.run(request)).await {
        Ok(response) => response,
        Err(_) => AppError::new(
            ErrorCode::RequestTimeout,
            "The request took too long, please try again",
        )
        .into_response(),
    }
}

fn panic_response(panic: Box<dyn Any + Send + 'static>) -> Response {
    let detail = panic
        .downcast_ref::<String>()
        .map(String::as_str)
        .or_else(|| panic.downcast_ref::<&str>().copied())
        .unwrap_or("unknown panic");
    AppError::internal(format!("Handler panicked: {detail}")).into_response()
}
