//! The local web server: binds `127.0.0.1` only and guards every request.

mod assets;
mod cards_api;
mod keys_api;
mod lab_api;
mod list_api;
mod scan_api;
mod security;

use crate::keys::UnlockedKeys;
use crate::operation::Operation;
use crate::{Error, Result};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use base64::Engine;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// Shared server state.
#[derive(Debug, Clone)]
pub struct AppState {
    op: Arc<Mutex<Operation>>,
    keys: Arc<Mutex<Option<UnlockedKeys>>>,
    pdfs: Arc<Mutex<HashMap<String, Vec<u8>>>>,
    jobs: Arc<Mutex<lab_api::Jobs>>,
    token: String,
    port: u16,
}

impl AppState {
    /// State for an operation served on `port`, with the per-launch `token`
    /// every `/api/*` call must send in the `X-Relief-Token` header.
    #[must_use]
    pub fn new(op: Operation, token: String, port: u16) -> Self {
        Self {
            op: Arc::new(Mutex::new(op)),
            keys: Arc::new(Mutex::new(None)),
            pdfs: Arc::new(Mutex::new(HashMap::new())),
            jobs: Arc::default(),
            token,
            port,
        }
    }

    /// The operation, locked, with its settings as they are on disk now:
    /// `keygen` in another terminal may have added keys, and saving older
    /// settings would erase them.
    fn operation(&self) -> Result<MutexGuard<'_, Operation>> {
        let mut op = lock(&self.op);
        *op = Operation::open(&op.root)?;
        Ok(op)
    }
}

/// The app's routes, behind the host and token checks.
pub fn router(state: AppState) -> Router {
    Router::new()
        .route("/api/health", get(health))
        .route(
            "/api/operation",
            get(keys_api::status).post(keys_api::update_operation),
        )
        .route("/api/keys/create", post(keys_api::create))
        .route("/api/keys/unlock", post(keys_api::unlock))
        .route("/api/keys/lock", post(keys_api::lock_keys))
        .route("/api/keys/public", get(keys_api::public))
        .route("/api/keys/import", post(keys_api::import))
        .route(
            "/api/cards",
            get(list_api::list)
                .post(cards_api::create)
                .layer(axum::extract::DefaultBodyLimit::max(16 << 20)),
        )
        .route("/api/cards/clear", post(list_api::clear))
        .route("/api/cards/{file}", get(cards_api::pdf))
        .route(
            "/api/scan/photos",
            post(scan_api::photos).layer(axum::extract::DefaultBodyLimit::max(64 << 20)),
        )
        .route(
            "/api/scan/frame",
            post(scan_api::frame).layer(axum::extract::DefaultBodyLimit::max(8 << 20)),
        )
        .nest(
            "/api/lab",
            Router::new()
                .route("/encode", post(lab_api::encode))
                .route("/run", post(lab_api::run))
                .route("/sweep", post(lab_api::start_sweep))
                .route(
                    "/sweep/{id}",
                    get(lab_api::sweep_status).delete(lab_api::delete_sweep),
                )
                .layer(axum::extract::DefaultBodyLimit::max(16 << 20)),
        )
        .fallback(assets::serve)
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            security::guard,
        ))
        .with_state(state)
}

/// Locks a mutex; a panic in another request never wedges the server.
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl IntoResponse for Error {
    fn into_response(self) -> Response {
        let status = match &self {
            Self::BadPassphrase => StatusCode::UNAUTHORIZED,
            Self::Locked => StatusCode::LOCKED,
            Self::NotFound(_) => StatusCode::NOT_FOUND,
            Self::InvalidInput(_) | Self::NotACard | Self::Codec(_) => StatusCode::BAD_REQUEST,
            Self::Io(_) | Self::Crypto(_) => StatusCode::INTERNAL_SERVER_ERROR,
        };
        (
            status,
            Json(serde_json::json!({ "error": self.to_string() })),
        )
            .into_response()
    }
}

async fn health() -> Json<serde_json::Value> {
    Json(serde_json::json!({ "ok": true }))
}

/// A fresh random token: 32 bytes, base64url.
///
/// # Errors
///
/// [`Error::Crypto`] if the system's random source fails.
pub fn new_token() -> Result<String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|_| Error::Crypto("no random source"))?;
    Ok(base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes))
}

/// Serves `op` on `127.0.0.1:port` until the process stops, printing the
/// launch URL (which carries the token) and opening it in the browser unless
/// `open_browser` is false.
///
/// # Errors
///
/// [`Error::InvalidInput`] if the port is in use, [`Error::Io`] if it can't be
/// bound for another reason, or [`Error::Crypto`] if no token
/// can be made.
pub async fn serve(op: Operation, port: u16, open_browser: bool) -> Result<()> {
    let token = new_token()?;
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", port))
        .await
        .map_err(|e| match e.kind() {
            std::io::ErrorKind::AddrInUse => Error::InvalidInput(format!(
                "port {port} is in use; is IDH Relief already running? Otherwise choose another with --port"
            )),
            _ => e.into(),
        })?;
    let url = format!("http://127.0.0.1:{port}/#token={token}");
    println!("IDH Relief is running at {url}");
    println!("Press Ctrl+C to stop.");
    if open_browser {
        open_url(&url);
    }
    axum::serve(listener, router(AppState::new(op, token, port))).await?;
    Ok(())
}

/// Best effort: the URL is printed anyway.
fn open_url(url: &str) {
    let mut cmd = if cfg!(target_os = "windows") {
        let mut c = std::process::Command::new("rundll32");
        c.args(["url.dll,FileProtocolHandler", url]);
        c
    } else if cfg!(target_os = "macos") {
        let mut c = std::process::Command::new("open");
        c.arg(url);
        c
    } else {
        let mut c = std::process::Command::new("xdg-open");
        c.arg(url);
        c
    };
    let _ = cmd.spawn();
}
