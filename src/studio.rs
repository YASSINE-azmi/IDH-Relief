//! Making a card end to end: stamp the record, build the code, print the
//! PDF and note the card in the issued index.

use crate::card::{CardKind, ImageKind, Record, StudioResult, Tier, build_card};
use crate::operation::{IssuedEntry, Operation};
use crate::pdf::{PrintMeta, card_pdf};
use crate::{Error, Result, keys};
use image::RgbImage;

/// Largest uploaded image side, in pixels.
pub const MAX_IMAGE_SIDE: u32 = 8_192;
/// Most memory an uploaded image may need while decoding.
const MAX_IMAGE_ALLOC: u64 = 512 * 1024 * 1024;

/// A card made for printing.
#[derive(Debug, Clone)]
pub struct MadeCard {
    /// The card and the record as sealed.
    pub result: StudioResult,
    /// The print-ready PDF.
    pub pdf: Vec<u8>,
}

/// Decodes an uploaded PNG or JPEG, refusing images so large that decoding
/// them would exhaust memory.
///
/// # Errors
///
/// [`Error::InvalidInput`] if the bytes aren't a supported image or the
/// image is too large.
pub fn load_image(bytes: &[u8]) -> Result<RgbImage> {
    Ok(decode_limited(bytes)?.to_rgb8())
}

/// Decodes a PNG or JPEG within the size limits of [`load_image`].
pub(crate) fn decode_limited(bytes: &[u8]) -> Result<image::DynamicImage> {
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| Error::InvalidInput(format!("image: {e}")))?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_IMAGE_SIDE);
    limits.max_image_height = Some(MAX_IMAGE_SIDE);
    limits.max_alloc = Some(MAX_IMAGE_ALLOC);
    reader.limits(limits);
    reader
        .decode()
        .map_err(|e| Error::InvalidInput(format!("image: {e}")))
}

/// Makes a card in `op`: stamps the record with a new id, the time and the
/// issuer label, seals it to the operation's public key, builds the code,
/// prints the PDF and records the card in `issued/index.json`.
///
/// # Errors
///
/// [`Error::InvalidInput`] if the operation has no public key yet, or the
/// record is too large for the tier; [`Error::Io`] if the index can't be
/// written.
pub fn make_card(
    op: &Operation,
    mut record: Record,
    image: Option<(&RgbImage, ImageKind)>,
    tier: Tier,
) -> Result<MadeCard> {
    let pk = keys::public_key(op)?.ok_or_else(|| {
        Error::InvalidInput("create keys or import the public key before making cards".into())
    })?;
    record.stamp(&op.settings.issuer)?;
    let triage = record.triage();
    let result = build_card(record, image, tier, &pk)?;
    let meta = PrintMeta {
        kind_label: match result.card.kind {
            CardKind::Person => "Person card".into(),
            CardKind::Household => "Household card".into(),
        },
        issuer: op.settings.issuer.clone(),
        triage,
    };
    let pdf = card_pdf(&result.card, &meta)?;
    op.record_issued(IssuedEntry {
        short_id: result.card.short_id.clone(),
        card_id: result.record.card_id(),
        kind: result.card.kind,
        tier,
        issued_unix: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs().try_into().unwrap_or(i64::MAX)),
    })?;
    Ok(MadeCard { result, pdf })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn crc32(data: &[u8]) -> u32 {
        let mut c = !0u32;
        for &b in data {
            c ^= u32::from(b);
            for _ in 0..8 {
                c = if c & 1 == 1 {
                    (c >> 1) ^ 0xEDB8_8320
                } else {
                    c >> 1
                };
            }
        }
        !c
    }

    /// A PNG whose header claims `w × h` pixels, with no pixel data.
    fn png_claiming(w: u32, h: u32) -> Vec<u8> {
        let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
        let mut ihdr = b"IHDR".to_vec();
        ihdr.extend(w.to_be_bytes());
        ihdr.extend(h.to_be_bytes());
        ihdr.extend([8, 2, 0, 0, 0]);
        out.extend(13u32.to_be_bytes());
        out.extend(&ihdr);
        out.extend(crc32(&ihdr).to_be_bytes());
        out.extend(0u32.to_be_bytes());
        out.extend(b"IEND");
        out.extend(crc32(b"IEND").to_be_bytes());
        out
    }

    #[test]
    fn huge_claimed_image_is_refused() {
        let err = load_image(&png_claiming(50_000, 50_000)).unwrap_err();
        assert!(matches!(err, Error::InvalidInput(_)), "{err}");
        assert!(load_image(b"not an image").is_err());
    }
}
