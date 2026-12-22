//! Reading cards from photos and webcam frames.

use crate::card::Envelope;
use crate::studio::decode_limited;
use crate::{Error, Result};
use idh_smc::{EccLevel, LumaView, Point, decode_photo};
use std::path::PathBuf;

/// A card found in a photo. The record is still sealed.
#[derive(Debug, Clone)]
pub struct Found {
    /// The parsed envelope.
    pub envelope: Envelope,
    /// The envelope's bytes, exactly as read from the code.
    pub envelope_bytes: Vec<u8>,
    /// The code's corners in the photo.
    pub corners: [Point; 4],
    /// The code's version.
    pub version: u8,
    /// The code's error-correction level.
    pub ecc: EccLevel,
    /// Symbols the error correction repaired.
    pub corrected: usize,
    /// Symbols that were unreadable and restored.
    pub erasures: usize,
}

/// What a batch scan found.
#[derive(Debug, Clone, Default)]
pub struct ScanSummary {
    /// Photos read.
    pub photos: usize,
    /// Cards found.
    pub found: Vec<Found>,
    /// The photo each found card came from, in the same order as `found`.
    pub found_from: Vec<String>,
    /// Photos or codes that failed, with the reason: (photo name, reason).
    pub failures: Vec<(String, String)>,
}

/// Every code in a PNG or JPEG photo: a [`Found`] card, or why a code isn't
/// one (for example a code from another app).
///
/// # Errors
///
/// [`Error::InvalidInput`] if the bytes aren't a supported image or the image
/// is too large.
pub fn decode_photo_bytes(bytes: &[u8]) -> Result<Vec<std::result::Result<Found, String>>> {
    let gray = decode_limited(bytes)?.0.to_luma8();
    let view = LumaView::new(gray.width(), gray.height(), gray.as_raw())?;
    let detections = decode_photo(&view)?;
    Ok(detections
        .into_iter()
        .map(|d| {
            let payload = d.decoded.payload;
            match Envelope::parse(&payload) {
                Ok(envelope) => Ok(Found {
                    envelope,
                    envelope_bytes: payload,
                    corners: d.corners,
                    version: d.decoded.version.number(),
                    ecc: d.decoded.ecc,
                    corrected: d.decoded.corrected_symbols,
                    erasures: d.decoded.erasures,
                }),
                Err(Error::NotACard) => Err("not an IDH Relief card".into()),
                Err(e) => Err(e.to_string()),
            }
        })
        .collect())
}

fn scan_one(name: &str, bytes: &[u8]) -> ScanSummary {
    let mut s = ScanSummary {
        photos: 1,
        ..ScanSummary::default()
    };
    match decode_photo_bytes(bytes) {
        Ok(results) if results.is_empty() => {
            s.failures.push((name.into(), "no code found".into()));
        }
        Ok(results) => {
            for r in results {
                match r {
                    Ok(found) => {
                        s.found.push(found);
                        s.found_from.push(name.into());
                    }
                    Err(why) => s.failures.push((name.into(), why)),
                }
            }
        }
        Err(e) => s.failures.push((name.into(), e.to_string())),
    }
    s
}

/// Runs `scan` on every item, in parallel when the `parallel` feature is on,
/// and joins the summaries in the items' order.
fn scan_all<T: Sync>(items: &[T], scan: impl Fn(&T) -> ScanSummary + Sync) -> ScanSummary {
    #[cfg(feature = "parallel")]
    let parts: Vec<ScanSummary> = {
        use rayon::prelude::*;
        items.par_iter().map(&scan).collect()
    };
    #[cfg(not(feature = "parallel"))]
    let parts: Vec<ScanSummary> = items.iter().map(scan).collect();
    let mut all = ScanSummary::default();
    for s in parts {
        all.photos += s.photos;
        all.found.extend(s.found);
        all.found_from.extend(s.found_from);
        all.failures.extend(s.failures);
    }
    all
}

/// Scans photos in memory, given as (name, bytes), in parallel when the
/// `parallel` feature is on.
#[must_use]
pub fn scan_photos<B: AsRef<[u8]> + Sync>(photos: &[(String, B)]) -> ScanSummary {
    scan_all(photos, |(name, bytes)| scan_one(name, bytes.as_ref()))
}

/// Scans photos from disk, in parallel when the `parallel` feature is on.
#[must_use]
pub fn scan_files(paths: &[PathBuf]) -> ScanSummary {
    scan_all(paths, |p| {
        let name = p.file_name().map_or_else(
            || p.display().to_string(),
            |n| n.to_string_lossy().into_owned(),
        );
        match std::fs::read(p) {
            Ok(bytes) => scan_one(&name, &bytes),
            Err(e) => ScanSummary {
                photos: 1,
                failures: vec![(name, e.to_string())],
                ..ScanSummary::default()
            },
        }
    })
}
