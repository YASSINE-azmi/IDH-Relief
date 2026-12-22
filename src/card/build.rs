//! Building a card: fit the image, seal the record, encode the envelope.

use super::fit::fit_image;
use super::{CardImage, CardKind, Envelope, HEADER_LEN, ImageKind, Record, Tier, short_id};
use crate::crypto::{self, PublicKey, SEAL_OVERHEAD};
use crate::{Error, Result};
use idh_smc::{Encoder, Matrix, Version};
use image::RgbImage;

/// Bytes an image adds to a record beyond its compressed data (the option
/// tag, the kind and the length prefix).
const IMAGE_FIELD_OVERHEAD: usize = 6;

/// A finished card's code.
#[derive(Debug, Clone)]
pub struct BuiltCard {
    /// The code.
    pub matrix: Matrix,
    /// Its version.
    pub version: u8,
    /// The tier it was built for.
    pub tier: Tier,
    /// Person or household.
    pub kind: CardKind,
    /// The id printed on the card.
    pub short_id: String,
}

/// What to suggest when the image didn't fit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Suggestion {
    /// The Full tier has room for the image.
    UseFullTier,
    /// Even the Full tier has no room: make the card without an image.
    NoImage,
}

/// The result of building a card.
#[derive(Debug, Clone)]
pub struct StudioResult {
    /// The card.
    pub card: BuiltCard,
    /// The record as sealed on the card (with the fitted image, if any).
    pub record: Record,
    /// Side of the stored image in pixels, if one fit.
    pub image_side: Option<u32>,
    /// SHA-256 of the stored image's pixels, if one fit.
    pub pixels_sha256: Option<String>,
    /// Set when an image was given but didn't fit.
    pub suggestion: Option<Suggestion>,
}

/// Builds a card for `record`, fitting `image` into the room the tier leaves
/// and sealing the record to `pk`. The encoder picks the smallest version up
/// to the tier's maximum.
///
/// An image that doesn't fit is left out, with a [`Suggestion`]; the card is
/// still made.
///
/// # Errors
///
/// [`Error::InvalidInput`] if the record alone is too large for the tier.
pub fn build_card(
    mut record: Record,
    image: Option<(&RgbImage, ImageKind)>,
    tier: Tier,
    pk: &PublicKey,
) -> Result<StudioResult> {
    set_image(&mut record, None);
    let max = Version::new(tier.max_version())?;
    let capacity = Encoder::capacity(tier.ecc(), max);
    let fixed = HEADER_LEN + SEAL_OVERHEAD + record.to_bytes().len();
    let budget = capacity.saturating_sub(fixed + IMAGE_FIELD_OVERHEAD);

    let (mut image_side, mut pixels_sha256, mut suggestion) = (None, None, None);
    if let Some((img, kind)) = image {
        match fit_image(img, kind, tier, budget)? {
            Some(fitted) => {
                image_side = Some(fitted.side);
                pixels_sha256 = Some(fitted.pixels_sha256);
                set_image(
                    &mut record,
                    Some(CardImage {
                        kind,
                        packed: fitted.packed,
                    }),
                );
            }
            None => {
                suggestion = Some(match tier {
                    Tier::Standard => Suggestion::UseFullTier,
                    Tier::Full => Suggestion::NoImage,
                });
            }
        }
    }

    let kind = record.kind();
    let envelope = Envelope {
        kind,
        tier,
        flags: 0,
        signer: [0; 8],
        sealed: crypto::seal(pk, &record.to_bytes()),
        signature: None,
    };
    let matrix = Encoder::new()
        .ecc(tier.ecc())
        .max_version(max)
        .encode_bytes(&envelope.to_bytes())
        .map_err(|e| match e {
            idh_smc::Error::PayloadTooLarge { needed, available } => Error::InvalidInput(format!(
                "the record needs {needed} bytes; this tier holds {available}. Shorten the notes."
            )),
            other => other.into(),
        })?;
    Ok(StudioResult {
        card: BuiltCard {
            version: matrix.version().number(),
            matrix,
            tier,
            kind,
            short_id: short_id(kind, record.card_id()),
        },
        record,
        image_side,
        pixels_sha256,
        suggestion,
    })
}

fn set_image(record: &mut Record, image: Option<CardImage>) {
    match record {
        Record::Person(p) => p.image = image,
        Record::Household(h) => h.image = image,
    }
}
