//! Custom request extractors.
//!
//! An extractor is anything a handler takes as an argument to read part of the
//! request, like `State(..)` or `Json(..)`.

use axum::extract::FromRequest;

use crate::error::AppError;

/// Same as `axum::Json`, but when the body is not valid JSON, is missing a
/// field, or has an unknown choice, the error goes through `AppError`.
///
/// The client then always gets our JSON error format:
/// `{ "error": "..." }`
/// instead of the plain text Axum sends by default. Mobile apps can then parse
/// every error the same way.
///
/// Usage in a handler is identical to `Json`:
/// `AppJson(body): AppJson<SignupRequest>`
///
/// How it works: `derive(FromRequest)` generates the extractor code for us.
/// - `via(axum::Json)`: do the actual parsing with Axum's normal `Json`.
/// - `rejection(AppError)`: if parsing fails, convert the error into
///   `AppError` (using `From<JsonRejection> for AppError` in error.rs).
#[derive(FromRequest)]
#[from_request(via(axum::Json), rejection(AppError))]
pub struct AppJson<T>(pub T);
