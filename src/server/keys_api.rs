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
fn status_json(s: &AppState) -> Value {
    let op = lock(&s.op);
    json!({
        "name": op.settings.name,
        "issuer": op.settings.issuer,
        "public_key": op.settings.public_key_b64,
        "has_private_key": keys::has_private_key(&op),
        "unlocked": lock(&s.keys).is_some(),
    })
}

/// Runs slow key work (scrypt takes about a second) off the async threads.
async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Result<T> + Send + 'static) -> Result<T> {
    tokio::task::spawn_blocking(f)
        .await
        .map_err(|_| Error::Crypto("key operation failed"))?
}

pub(super) async fn status(State(s): State<AppState>) -> Json<Value> {
    Json(status_json(&s))
}

pub(super) async fn update_operation(
    State(s): State<AppState>,
    Json(u): Json<OperationUpdate>,
) -> Result<Json<Value>> {
    if u.name.trim().is_empty() {
        return Err(Error::InvalidInput("the operation needs a name".into()));
    }
    {
        let mut op = lock(&s.op);
        op.settings.name = u.name.trim().to_owned();
        op.settings.issuer = u.issuer.trim().to_owned();
        op.save()?;
    }
    Ok(Json(status_json(&s)))
}

pub(super) async fn create(
    State(s): State<AppState>,
    Json(p): Json<Passphrase>,
) -> Result<Json<Value>> {
    // Work on a copy so scrypt (about a second) doesn't hold the lock.
    let mut copy = lock(&s.op).clone();
    let pk = blocking(move || keys::create_keys(&mut copy, &p.passphrase)).await?;
    {
        let mut op = lock(&s.op);
        op.settings.public_key_b64 = Some(pk.to_b64());
        op.save()?;
    }
    Ok(Json(json!({ "public_key": pk.to_b64() })))
}

pub(super) async fn unlock(
    State(s): State<AppState>,
    Json(p): Json<Passphrase>,
) -> Result<Json<Value>> {
    let copy = lock(&s.op).clone();
    let unlocked = blocking(move || keys::unlock(&copy, &p.passphrase)).await?;
    *lock(&s.keys) = Some(unlocked);
    Ok(Json(status_json(&s)))
}

pub(super) async fn lock_keys(State(s): State<AppState>) -> Json<Value> {
    *lock(&s.keys) = None;
    Json(status_json(&s))
}

pub(super) async fn public(State(s): State<AppState>) -> Result<String> {
    let pk = keys::public_key(&lock(&s.op))?
        .ok_or_else(|| Error::NotFound("no public key yet".into()))?;
    Ok(keys::public_file_text(&pk))
}

pub(super) async fn import(State(s): State<AppState>, text: String) -> Result<Json<Value>> {
    keys::import_public_text(&mut lock(&s.op), &text)?;
    Ok(Json(status_json(&s)))
}
