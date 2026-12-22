//! The scanned-card list.

use super::{AppState, lock};
use crate::card::{CardKind, Record, short_id};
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

/// One version of a card. The image travels as a PNG, not as its compressed
/// bytes, and links to other cards as short ids (64-bit numbers lose digits
/// in JavaScript).
fn version_json(r: &Record) -> Value {
    let mut record = serde_json::to_value(r).unwrap_or(Value::Null);
    for body in record
        .as_object_mut()
        .into_iter()
        .flat_map(|o| o.values_mut())
    {
        if let Some(fields) = body.as_object_mut() {
            fields.remove("image");
        }
    }
    match r {
        Record::Person(p) => {
            record["Person"]["household_id"] =
                json!(p.household_id.map(|id| short_id(CardKind::Household, id)));
        }
        Record::Household(h) => {
            for (i, m) in h.members.iter().enumerate() {
                record["Household"]["members"][i]["person_id"] =
                    json!(m.person_id.map(|id| short_id(CardKind::Person, id)));
            }
        }
    }
    json!({ "record": record, "image_png_b64": image_png(r) })
}

fn entry_json(e: &Entry) -> Value {
    let current = version_json(&e.current);
    json!({
        "kind": e.kind,
        "card_id": e.card_id.to_string(),
        "short_id": e.short_id,
        "record": current["record"],
        "image_png_b64": current["image_png_b64"],
        "history": e.history.iter().map(version_json).collect::<Vec<_>>(),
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
