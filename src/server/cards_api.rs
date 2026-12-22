//! Card studio endpoints.

use super::{AppState, lock};
use crate::card::{ImageKind, Record, Suggestion, Tier};
use crate::studio::{load_image, make_card};
use crate::{Error, Result};
use axum::Json;
use axum::extract::{Path, State};
use axum::http::header;
use axum::response::{IntoResponse, Response};
use base64::Engine;
use base64::engine::general_purpose::STANDARD as B64;
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize)]
pub(super) struct CardRequest {
    record: Record,
    tier: Tier,
    #[serde(default)]
    image_b64: Option<String>,
    #[serde(default)]
    image_kind: Option<ImageKind>,
}

pub(super) async fn create(
    State(s): State<AppState>,
    Json(req): Json<CardRequest>,
) -> Result<Json<Value>> {
    let op = s.operation()?.clone();
    // Fitting and encoding take up to a second for large cards.
    let made = tokio::task::spawn_blocking(move || {
        let image = req
            .image_b64
            .map(|b| {
                B64.decode(b)
                    .map_err(|_| Error::InvalidInput("image is not base64".into()))
            })
            .transpose()?
            .map(|bytes| load_image(&bytes))
            .transpose()?;
        let kind = req.image_kind.unwrap_or(ImageKind::Portrait);
        make_card(&op, req.record, image.as_ref().map(|i| (i, kind)), req.tier)
    })
    .await
    .map_err(|_| Error::Io(std::io::Error::other("card building failed")))??;

    let card = &made.result.card;
    let preview = card.matrix.render(&idh_smc::RenderOptions {
        module_px: 2,
        ..Default::default()
    });
    let mut png = Vec::new();
    image::codecs::png::PngEncoder::new(&mut png)
        .write_image(
            &preview.data,
            preview.width,
            preview.height,
            image::ExtendedColorType::L8,
        )
        .map_err(|e| Error::InvalidInput(format!("preview: {e}")))?;
    let body = json!({
        "short_id": card.short_id,
        "version": card.version,
        "tier": card.tier,
        "image_side": made.result.image_side,
        "suggestion": made.result.suggestion.map(|s| match s {
            Suggestion::UseFullTier => "use_full_tier",
            Suggestion::NoImage => "no_image",
        }),
        "preview_png_b64": B64.encode(&png),
    });
    // PDFs hold no personal data, and are kept for this session only.
    lock(&s.pdfs).insert(card.short_id.clone(), made.pdf);
    Ok(Json(body))
}

pub(super) async fn pdf(State(s): State<AppState>, Path(file): Path<String>) -> Result<Response> {
    let id = file.strip_suffix(".pdf").unwrap_or(&file);
    let pdf = lock(&s.pdfs)
        .get(id)
        .cloned()
        .ok_or_else(|| Error::NotFound(format!("no card {id} in this session")))?;
    Ok((
        [
            (header::CONTENT_TYPE, "application/pdf".to_owned()),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"{id}.pdf\""),
            ),
        ],
        pdf,
    )
        .into_response())
}

use image::ImageEncoder as _;
