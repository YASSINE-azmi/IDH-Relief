//! Scanning endpoints: photo uploads and webcam frames.

use super::AppState;
use crate::scan::{Found, ScanSummary, scan_bytes};
use crate::{Error, Result};
use axum::Json;
use axum::body::Bytes;
use axum::extract::multipart::MultipartError;
use axum::extract::{Multipart, State};
use axum::response::{IntoResponse, Response};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

/// A found card as JSON. The record is sealed, so only the envelope's
/// public fields appear.
pub(super) fn found_json(f: &Found) -> Value {
    json!({
        "kind": f.envelope.kind,
        "tier": f.envelope.tier,
        "signed": f.envelope.is_signed(),
        "version": f.version,
        "ecc": format!("{:?}", f.ecc),
        "corrected": f.corrected,
        "erasures": f.erasures,
        "envelope_sha256": Sha256::digest(&f.envelope_bytes).iter().map(|b| format!("{b:02x}")).collect::<String>(),
    })
}

fn summary_json(s: &ScanSummary, ms: u128) -> Value {
    json!({
        "photos": s.photos,
        "found": s.found.iter().map(found_json).collect::<Vec<_>>(),
        "failures": s.failures.iter().map(|(photo, reason)| json!({ "photo": photo, "reason": reason })).collect::<Vec<_>>(),
        "ms": ms,
    })
}

async fn scan_blocking(photos: Vec<(String, Bytes)>) -> Result<(ScanSummary, u128)> {
    tokio::task::spawn_blocking(move || {
        let t = std::time::Instant::now();
        let mut summary = ScanSummary::default();
        for (name, bytes) in &photos {
            scan_bytes(name, bytes, &mut summary);
        }
        (summary, t.elapsed().as_millis())
    })
    .await
    .map_err(|_| Error::Io(std::io::Error::other("scanning failed")))
}

pub(super) async fn frame(State(_s): State<AppState>, body: Bytes) -> Result<Json<Value>> {
    let (summary, ms) = scan_blocking(vec![("webcam frame".into(), body)]).await?;
    Ok(Json(summary_json(&summary, ms)))
}

/// A failed upload keeps its own status, so an upload over the size limit is
/// a 413, not a 400.
fn upload_error(e: &MultipartError) -> Response {
    (
        e.status(),
        Json(json!({ "error": format!("upload: {}", e.body_text()) })),
    )
        .into_response()
}

pub(super) async fn photos(
    State(_s): State<AppState>,
    mut form: Multipart,
) -> std::result::Result<Json<Value>, Response> {
    let mut photos = Vec::new();
    while let Some(field) = form.next_field().await.map_err(|e| upload_error(&e))? {
        let name = field.file_name().unwrap_or("photo").to_owned();
        let bytes = field.bytes().await.map_err(|e| upload_error(&e))?;
        photos.push((name, bytes));
    }
    if photos.is_empty() {
        return Err(Error::InvalidInput("no photos in the upload".into()).into_response());
    }
    let (summary, ms) = scan_blocking(photos)
        .await
        .map_err(IntoResponse::into_response)?;
    Ok(Json(summary_json(&summary, ms)))
}
