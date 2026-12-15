//! `POST /api/v1/auth/login` (T027, FR-001).

use axum::Json;
use axum::Router;
use axum::extract::State;
use axum::extract::rejection::JsonRejection;
use axum::routing::post;

use crate::api::dto::{LoginRequest, LoginResponse, UserDto, validation_from_json_rejection};
use crate::auth::{jwt, password};
use crate::db::users;
use crate::error::ApiError;
use crate::state::AppState;

/// Auth routes, mounted under `/api/v1`.
pub fn routes() -> Router<AppState> {
    Router::new().route("/auth/login", post(login))
}

/// Exchange credentials for a bearer token.
///
/// An unknown username and a wrong password both return the identical
/// `401 INVALID_CREDENTIALS`, so the response never reveals which accounts exist.
async fn login(
    State(state): State<AppState>,
    payload: Result<Json<LoginRequest>, JsonRejection>,
) -> Result<Json<LoginResponse>, ApiError> {
    let Json(request) = payload.map_err(validation_from_json_rejection)?;
    request.validate()?;

    let Some(credentials) = users::find_by_username(&state.pool, &request.username).await? else {
        return Err(ApiError::InvalidCredentials);
    };

    // A malformed stored hash is an operator problem, not a bad password; still answer 401 so
    // the client learns nothing.
    let matches =
        password::verify_password(&credentials.password_hash, &request.password).unwrap_or(false);

    if !matches {
        return Err(ApiError::InvalidCredentials);
    }

    let (token, expires_at) = jwt::issue_token(
        credentials.id,
        credentials.role,
        &state.jwt_secret,
        state.token_ttl,
    )?;

    Ok(Json(LoginResponse {
        token,
        expires_at,
        user: UserDto {
            id: credentials.id,
            username: credentials.username,
            display_name: credentials.display_name,
            role: credentials.role,
            created_at: credentials.created_at,
        },
    }))
}
