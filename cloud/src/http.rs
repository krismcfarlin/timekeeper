use crate::{
    auth::Verifier,
    protocol::Upload,
    service::{self, Store},
    Error, Result,
};
use axum::{
    body::{to_bytes, Body},
    extract::State,
    http::{header, Request, StatusCode},
    response::{IntoResponse, Response},
    routing::any,
    Json, Router,
};
use std::sync::Arc;

pub struct App {
    pub verifier: Arc<dyn Verifier>,
    pub store: Arc<dyn Store>,
}

pub const MAX_HTTP_BYTES: usize = 1536 * 1024;

impl IntoResponse for Error {
    fn into_response(self) -> Response {
        let status = match self {
            Self::Invalid => StatusCode::BAD_REQUEST,
            Self::Unauthorized => StatusCode::UNAUTHORIZED,
            Self::Conflict => StatusCode::CONFLICT,
            Self::TooLarge => StatusCode::PAYLOAD_TOO_LARGE,
            Self::Unavailable => StatusCode::SERVICE_UNAVAILABLE,
        };
        let mut response =
            (status, Json(serde_json::json!({"error":self.to_string()}))).into_response();
        if self == Self::Unauthorized {
            response
                .headers_mut()
                .insert(header::WWW_AUTHENTICATE, "Bearer".parse().unwrap());
        }
        if self == Self::Unavailable {
            response
                .headers_mut()
                .insert(header::RETRY_AFTER, "5".parse().unwrap());
        }
        response
    }
}

async fn handle(State(state): State<Arc<App>>, request: Request<Body>) -> Response {
    let mut response = match authorized(&state, request).await {
        Ok(response) => response,
        Err(error) => error.into_response(),
    };
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, "no-store".parse().unwrap());
    response
}

async fn authorized(state: &App, request: Request<Body>) -> Result<Response> {
    let token = request
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .filter(|s| !s.is_empty())
        .ok_or(Error::Unauthorized)?;
    let owner = state.verifier.verify(token).await?;
    match request.method().as_str() {
        "GET" => {
            let value = match state.store.read(&owner).await? {
                Some(stored) => {
                    serde_json::json!({"version":stored.receipt.version,"operation_id":stored.receipt.operation_id,"envelope":stored.envelope})
                }
                None => serde_json::json!({"version":0,"operation_id":null,"envelope":null}),
            };
            Ok(Json(value).into_response())
        }
        "POST" => {
            let bytes = to_bytes(request.into_body(), MAX_HTTP_BYTES)
                .await
                .map_err(|_| Error::TooLarge)?;
            let upload: Upload = serde_json::from_slice(&bytes).map_err(|_| Error::Invalid)?;
            Ok(Json(service::upload(state.store.as_ref(), &owner, upload).await?).into_response())
        }
        _ => Ok((
            StatusCode::METHOD_NOT_ALLOWED,
            [(header::ALLOW, "GET, POST")],
        )
            .into_response()),
    }
}

pub fn router(state: Arc<App>) -> Router {
    Router::new().route("/sync", any(handle)).with_state(state)
}

pub async fn lambda_response(
    app: Router,
    request: lambda_http::Request,
) -> std::result::Result<lambda_http::Response<lambda_http::Body>, lambda_http::Error> {
    use tower::ServiceExt;
    let (parts, body) = request.into_parts();
    let body = match body {
        lambda_http::Body::Empty => Body::empty(),
        lambda_http::Body::Text(text) => Body::from(text),
        lambda_http::Body::Binary(bytes) => Body::from(bytes),
        _ => return Err("Unsupported Lambda request body".into()),
    };
    let response = app.oneshot(Request::from_parts(parts, body)).await?;
    let (parts, body) = response.into_parts();
    let bytes = to_bytes(body, MAX_HTTP_BYTES).await?;
    Ok(lambda_http::Response::from_parts(
        parts,
        lambda_http::Body::Binary(bytes.to_vec()),
    ))
}
