use axum::{
    Json,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use krillion_storage::StorageError;
use serde_json::json;

pub type Result<T> = std::result::Result<T, ApiError>;

pub struct ApiError(pub StatusCode, pub &'static str, pub &'static str);

pub const INVALID: ApiError = ApiError(
    StatusCode::BAD_REQUEST,
    "INVALID_REQUEST",
    "Check the request fields and JSON content type.",
);
pub const UNAUTHORIZED: ApiError = ApiError(
    StatusCode::UNAUTHORIZED,
    "UNAUTHORIZED",
    "Sign in again to play.",
);
pub const FORBIDDEN: ApiError = ApiError(
    StatusCode::FORBIDDEN,
    "FORBIDDEN",
    "This dive is only available to members of the configured server.",
);
pub const NOT_FOUND: ApiError = ApiError(StatusCode::NOT_FOUND, "NOT_FOUND", "No such endpoint.");
pub const DISCORD_UNAVAILABLE: ApiError = ApiError(
    StatusCode::BAD_GATEWAY,
    "DISCORD_UNAVAILABLE",
    "Discord authentication is temporarily unavailable.",
);

impl From<StorageError> for ApiError {
    fn from(error: StorageError) -> Self {
        match error {
            StorageError::DailyUnavailable => Self(
                StatusCode::SERVICE_UNAVAILABLE,
                "DAILY_UNAVAILABLE",
                "No dive has been published for today.",
            ),
            StorageError::AttemptNotFound => Self(
                StatusCode::NOT_FOUND,
                "ATTEMPT_NOT_FOUND",
                "Dive not found.",
            ),
            StorageError::RoundConflict => Self(
                StatusCode::CONFLICT,
                "ROUND_CONFLICT",
                "Refresh this dive to see the current round.",
            ),
            error => {
                eprintln!("storage error: {error}");
                Self(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "INTERNAL_ERROR",
                    "Could not load this dive.",
                )
            }
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (
            self.0,
            Json(json!({"error": {"code": self.1, "message": self.2}})),
        )
            .into_response()
    }
}
