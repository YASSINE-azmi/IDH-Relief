//! Cards: the records they carry, the `IDHR` envelope around the sealed
//! record, and the short id printed on each card.

mod build;
mod envelope;
mod fit;
mod record;

pub use build::{BuiltCard, StudioResult, Suggestion, build_card};
pub use envelope::{Envelope, HEADER_LEN, SIGNATURE_LEN};
pub use fit::{FittedImage, fit_image};
pub use record::{
    CardImage, Group, HouseholdRecord, ImageKind, Member, Needs, PersonRecord, Record, Triage,
    TriageCategory,
};

use idh_smc::EccLevel;
use serde::{Deserialize, Serialize};

/// What a card describes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum CardKind {
    /// One person: identity, medical and optional triage.
    Person = 1,
    /// A household: members, injuries and needs.
    Household = 2,
}

/// How large a card may grow.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Tier {
    /// Up to version 65 at ECC Medium: records and a 48–64 px portrait.
    Standard = 1,
    /// Up to version 80 at ECC Quartile: a medical image, or a portrait that
    /// doesn't fit Standard.
    Full = 2,
}

impl Tier {
    /// The largest code version this tier uses.
    #[must_use]
    pub fn max_version(self) -> u8 {
        match self {
            Self::Standard => 65,
            Self::Full => 80,
        }
    }

    /// The error-correction level this tier uses.
    #[must_use]
    pub fn ecc(self) -> EccLevel {
        match self {
            Self::Standard => EccLevel::Medium,
            Self::Full => EccLevel::Quartile,
        }
    }
}

/// Unix time of 2026-01-01 00:00 UTC, the epoch of card times.
const CARD_EPOCH_UNIX: u64 = 1_767_225_600;

/// Now, in minutes since 2026-01-01 UTC (the unit of card times).
#[must_use]
pub fn now_min() -> u32 {
    let unix = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    u32::try_from(unix.saturating_sub(CARD_EPOCH_UNIX) / 60).unwrap_or(u32::MAX)
}

/// A fresh random card id.
///
/// # Errors
///
/// [`crate::Error::Crypto`] if the system's random source fails.
pub fn new_card_id() -> crate::Result<u64> {
    let mut b = [0u8; 8];
    getrandom::fill(&mut b).map_err(|_| crate::Error::Crypto("no random source"))?;
    Ok(u64::from_le_bytes(b))
}

impl Record {
    /// Stamps a new record for issuing: a fresh id, the current time and the
    /// operation's issuer label.
    ///
    /// # Errors
    ///
    /// As [`new_card_id`].
    pub fn stamp(&mut self, issuer: &str) -> crate::Result<()> {
        let (id, now) = (new_card_id()?, now_min());
        match self {
            Self::Person(p) => {
                (p.card_id, p.issued_min, p.issuer) = (id, now, issuer.into());
                if let Some(t) = p.triage.as_mut().filter(|t| t.at_min == 0) {
                    t.at_min = now;
                }
            }
            Self::Household(h) => (h.card_id, h.issued_min, h.issuer) = (id, now, issuer.into()),
        }
        Ok(())
    }

    /// The triage category, for the printed color band.
    #[must_use]
    pub fn triage(&self) -> Option<TriageCategory> {
        match self {
            Self::Person(p) => p.triage.as_ref().map(|t| t.category),
            Self::Household(_) => None,
        }
    }
}

const CROCKFORD: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

/// The id printed on a card: `P-` or `H-` and the 64-bit id in Crockford
/// base32, 13 characters grouped 4-4-5.
///
/// ```
/// use idh_relief::card::{CardKind, short_id};
/// assert_eq!(short_id(CardKind::Person, 0), "P-0000-0000-00000");
/// ```
#[must_use]
pub fn short_id(kind: CardKind, id: u64) -> String {
    // 13 groups of 5 bits cover 65 bits; the first holds the id's top 4 bits.
    let chars: Vec<char> = (0..13u32)
        .map(|i| char::from(CROCKFORD[((id >> (60 - 5 * i)) & 31) as usize]))
        .collect();
    let s: String = chars.iter().collect();
    let prefix = match kind {
        CardKind::Person => 'P',
        CardKind::Household => 'H',
    };
    format!("{prefix}-{}-{}-{}", &s[..4], &s[4..8], &s[8..])
}
