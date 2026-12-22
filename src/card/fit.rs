//! Image auto-fit: the largest square image that fits a card's budget.

use super::{ImageKind, Tier};
use crate::Result;
use image::imageops::FilterType;
use image::{DynamicImage, RgbImage};
use sha2::{Digest, Sha256};

/// An image fitted to a card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FittedImage {
    /// Side in pixels (the image is square).
    pub side: u32,
    /// Stored as grayscale.
    pub gray: bool,
    /// The compressed image, as stored on the card.
    pub packed: Vec<u8>,
    /// SHA-256 of the stored pixels, hex.
    pub pixels_sha256: String,
}

/// Sizes tried, largest first, and whether they are grayscale. Portraits
/// stop at 48 px: smaller faces aren't recognizable.
fn ladder(kind: ImageKind, tier: Tier) -> (&'static [u32], bool) {
    match (tier, kind) {
        (Tier::Full, ImageKind::Medical) => (&[96, 80, 64], true),
        _ => (&[64, 56, 48], false),
    }
}

/// Center-crops `img` to a square, shrinks it (Lanczos) through the tier's
/// ladder and returns the largest size whose compressed form fits `budget`
/// bytes, or `None` when even the smallest doesn't.
///
/// # Errors
///
/// [`crate::Error::Codec`] if compression fails (it doesn't for valid sizes).
pub fn fit_image(
    img: &RgbImage,
    kind: ImageKind,
    tier: Tier,
    budget: usize,
) -> Result<Option<FittedImage>> {
    if img.width() == 0 || img.height() == 0 {
        return Ok(None);
    }
    let (sides, gray) = ladder(kind, tier);
    let square = {
        let s = img.width().min(img.height()).max(1);
        let (x, y) = ((img.width() - s) / 2, (img.height() - s) / 2);
        DynamicImage::ImageRgb8(image::imageops::crop_imm(img, x, y, s, s).to_image())
    };
    for &side in sides {
        let small = square.resize_exact(side, side, FilterType::Lanczos3);
        let (pixels, packed) = if gray {
            let px = small.to_luma8().into_raw();
            let packed =
                idh_smc::image::compress(&idh_smc::image::ImageView::luma8(side, side, &px)?)?;
            (px, packed)
        } else {
            let px = small.to_rgb8().into_raw();
            let packed =
                idh_smc::image::compress(&idh_smc::image::ImageView::rgb8(side, side, &px)?)?;
            (px, packed)
        };
        if packed.len() <= budget {
            return Ok(Some(FittedImage {
                side,
                gray,
                packed,
                pixels_sha256: Sha256::digest(&pixels)
                    .iter()
                    .map(|b| format!("{b:02x}"))
                    .collect(),
            }));
        }
    }
    Ok(None)
}
