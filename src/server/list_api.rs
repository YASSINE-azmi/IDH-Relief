//! The scanned-card list.

use super::{AppState, lock};
use crate::card::Record;
use crate::store::{CardStore, Entry};
use crate::{Error, Result};
use axum::Json;
use axum::extract::State;
use base64::Engine;
use base64::engine::general_purpose::STANDARD as B64;
use serde_json::{Value, json};

/// The record's image as a PNG, for display.
fn image_png(r: &Record) -> Option<String> {
    let img = idh_smc::image::decompress(&r.image()?.packed).ok()?;
    let color = match img.channels {
        idh_smc::image::Channels::Rgb8 => image::ExtendedColorType::Rgb8,
        idh_smc::image::Channels::Luma8 => image::ExtendedColorType::L8,
    };
    let mut png = Vec::new();
    image::ImageEncoder::write_image(
        image::codecs::png::PngEncoder::new(&mut png),
        &img.data,
        img.width,
        img.height,
        color,
    )
    .ok()?;
    Some(B64.encode(png))
}

fn entry_json(e: &Entry) -> Value {
    let mut record = serde_json::to_value(&e.current).unwrap_or(Value::Null);
    // The image travels as a PNG, not as its compressed bytes.
    for body in record
        .as_object_mut()
        .into_iter()
        .flat_map(|o| o.values_mut())
    {
        if let Some(obj) = body.as_object_mut() {
            obj.remove("image");
        }
    }
    json!({
        "kind": e.kind,
        "card_id": e.card_id.to_string(),
        "short_id": e.short_id,
        "record": record,
        "image_png_b64": image_png(&e.current),
        "history": e.history,
        "sightings": e.sightings,
        "conflicts": e.conflicts,
    })
}

pub(super) async fn list(State(s): State<AppState>) -> Result<Json<Value>> {
    let op = lock(&s.op).clone();
    let keys = lock(&s.keys);
    let keys = keys.as_ref().ok_or(Error::Locked)?;
    let view = CardStore::new(&op).view(keys)?;
    Ok(Json(json!({
        "cards": view.cards.iter().map(entry_json).collect::<Vec<_>>(),
        "unreadable": view.unreadable,
    })))
}

pub(super) async fn clear(State(s): State<AppState>) -> Result<Json<Value>> {
    let op = lock(&s.op).clone();
    CardStore::new(&op).clear()?;
    Ok(Json(json!({ "cleared": true })))
}
