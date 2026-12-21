//! The local web server: binds `127.0.0.1` only and guards every request.

mod assets;
mod security;

use crate::operation::Operation;
use crate::{Error, Result};
use axum::routing::get;
use axum::{Json, Router};
use base64::Engine;
use std::sync::{Arc, Mutex};

/// Shared server state.
#[derive(Debug, Clone)]
pub struct AppState {
    op: Arc<Mutex<Operation>>,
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
            token,
            port,
        }
    }

    /// The operation being served.
    #[must_use]
    pub fn operation(&self) -> Arc<Mutex<Operation>> {
        Arc::clone(&self.op)
    }
}

/// The app's routes, behind the host and token checks.
pub fn router(state: AppState) -> Router {
    Router::new()
        .route("/api/health", get(health))
        .fallback(assets::serve)
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            security::guard,
        ))
        .with_state(state)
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
/// [`Error::Io`] if the port can't be bound, or [`Error::Crypto`] if no token
/// can be made.
pub async fn serve(op: Operation, port: u16, open_browser: bool) -> Result<()> {
    let token = new_token()?;
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", port)).await?;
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
