//! Operation settings and key endpoints.

use super::{AppState, lock};
use crate::keys;
use crate::{Error, Result};
use axum::Json;
use axum::extract::State;
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize)]
pub(super) struct Passphrase {
    passphrase: String,
}

#[derive(Deserialize)]
pub(super) struct OperationUpdate {
    name: String,
    issuer: String,
}

/// The operation's settings and key state. Contains nothing secret.
fn status_json(s: &AppState) -> Result<Json<Value>> {
    let op = s.operation()?;
    Ok(Json(json!({
        "name": op.settings.name,
        "issuer": op.settings.issuer,
        "public_key": op.settings.public_key_b64,
        "has_private_key": keys::has_private_key(&op),
        "unlocked": lock(&s.keys).is_some(),
    })))
}

/// Runs slow key work (scrypt takes about a second) off the async threads.
async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Result<T> + Send + 'static) -> Result<T> {
    tokio::task::spawn_blocking(f)
        .await
        .map_err(|_| Error::Crypto("key operation failed"))?
}

pub(super) async fn status(State(s): State<AppState>) -> Result<Json<Value>> {
    status_json(&s)
}

pub(super) async fn update_operation(
    State(s): State<AppState>,
    Json(u): Json<OperationUpdate>,
) -> Result<Json<Value>> {
    if u.name.trim().is_empty() {
        return Err(Error::InvalidInput("the operation needs a name".into()));
    }
    {
        let mut op = s.operation()?;
        op.settings.name = u.name.trim().to_owned();
        op.settings.issuer = u.issuer.trim().to_owned();
        op.save()?;
    }
    status_json(&s)
}

pub(super) async fn create(
    State(s): State<AppState>,
    Json(p): Json<Passphrase>,
) -> Result<Json<Value>> {
    keys::check_no_keys(&*s.operation()?)?;
    // Not under the lock, because scrypt takes about a second.
    let new = blocking(move || keys::generate(&p.passphrase)).await?;
    let pk = keys::install(&mut *s.operation()?, &new)?;
    Ok(Json(json!({ "public_key": pk.to_b64() })))
}

pub(super) async fn unlock(
    State(s): State<AppState>,
    Json(p): Json<Passphrase>,
) -> Result<Json<Value>> {
    let copy = s.operation()?.clone();
    let unlocked = blocking(move || keys::unlock(&copy, &p.passphrase)).await?;
    {
        let mut op = s.operation()?;
        if op.settings.public_key_b64.is_none() {
            op.settings.public_key_b64 = Some(unlocked.public.to_b64());
            op.save()?;
        }
    }
    *lock(&s.keys) = Some(unlocked);
    status_json(&s)
}

pub(super) async fn lock_keys(State(s): State<AppState>) -> Result<Json<Value>> {
    *lock(&s.keys) = None;
    status_json(&s)
}

pub(super) async fn public(State(s): State<AppState>) -> Result<String> {
    let pk = keys::public_key(&*s.operation()?)?
        .ok_or_else(|| Error::NotFound("no public key yet".into()))?;
    Ok(keys::public_file_text(&pk))
}

pub(super) async fn import(State(s): State<AppState>, text: String) -> Result<Json<Value>> {
    keys::import_public_text(&mut *s.operation()?, &text)?;
    status_json(&s)
}
