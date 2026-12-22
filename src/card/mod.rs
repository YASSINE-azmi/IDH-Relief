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
    /// Up to version 80 at ECC Quartile: a larger or medical image.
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
    // 13 groups of 5 bits cover 65 bits; the top one holds the id's top bit.
    let chars: Vec<char> = (0..13)
        .map(|i| {
            let shift = 60 - 5 * i;
            let v = if shift >= 0 {
                id >> shift
            } else {
                id << -shift
            };
            char::from(CROCKFORD[(v & 31) as usize])
        })
        .collect();
    let s: String = chars.iter().collect();
    let prefix = match kind {
        CardKind::Person => 'P',
        CardKind::Household => 'H',
    };
    format!("{prefix}-{}-{}-{}", &s[..4], &s[4..8], &s[8..])
}
