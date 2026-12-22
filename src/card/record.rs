//! The records sealed inside cards.

use super::CardKind;
use crate::{Error, Result};
use serde::{Deserialize, Serialize};

/// Age group.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Group {
    /// An adult.
    #[default]
    Adult,
    /// A child.
    Child,
    /// An elderly person.
    Elderly,
}

/// START triage category.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TriageCategory {
    /// Red: needs care now.
    Immediate,
    /// Yellow: care can wait.
    Delayed,
    /// Green: walking wounded.
    Minor,
    /// Black: not expected to survive with the care available.
    Expectant,
}

/// A triage assessment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Triage {
    /// The category.
    pub category: TriageCategory,
    /// When it was assessed, in minutes since 2026-01-01 UTC.
    pub at_min: u32,
    /// A short note.
    pub note: String,
}

/// What a card's image shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ImageKind {
    /// A face, for recognition.
    Portrait,
    /// A medical image, such as an X-ray.
    Medical,
}

/// An image stored on a card, compressed losslessly with
/// [`idh_smc::image::compress`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardImage {
    /// What it shows.
    pub kind: ImageKind,
    /// The compressed image.
    pub packed: Vec<u8>,
}

/// A person card's record.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
#[allow(missing_docs)] // field names say what they hold; times are minutes since 2026-01-01 UTC
pub struct PersonRecord {
    pub card_id: u64,
    pub issued_min: u32,
    pub issuer: String,
    pub name: String,
    pub age: Option<u8>,
    pub birth_year: Option<u16>,
    pub group: Group,
    pub sex: Option<String>,
    pub blood_type: Option<String>,
    pub allergies: String,
    pub conditions: String,
    pub medications: String,
    pub triage: Option<Triage>,
    pub household_id: Option<u64>,
    pub relative_phone: String,
    pub note: String,
    pub image: Option<CardImage>,
}

/// A household's needs, one bit each.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Needs(pub u16);

#[allow(missing_docs)] // one flag per need
impl Needs {
    pub const WATER: u16 = 1 << 0;
    pub const FOOD: u16 = 1 << 1;
    pub const MEDICINE: u16 = 1 << 2;
    pub const INSULIN: u16 = 1 << 3;
    pub const DIALYSIS: u16 = 1 << 4;
    pub const OXYGEN: u16 = 1 << 5;
    pub const BABY: u16 = 1 << 6;
    pub const SHELTER: u16 = 1 << 7;
    pub const MOBILITY: u16 = 1 << 8;
    pub const OTHER: u16 = 1 << 9;
}

/// A household member (members carry no photos).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Member {
    /// Name.
    pub name: String,
    /// Age in years, if known.
    pub age: Option<u8>,
    /// Age group.
    pub group: Group,
    /// The member's own person card, if they have one.
    pub person_id: Option<u64>,
}

/// A household card's record.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
#[allow(missing_docs)] // field names say what they hold; `injured` is [minor, serious, critical]
pub struct HouseholdRecord {
    pub card_id: u64,
    pub issued_min: u32,
    pub issuer: String,
    pub location_hint: String,
    pub gps: Option<(f64, f64)>,
    pub members: Vec<Member>,
    pub injured: [u8; 3],
    pub trapped: u8,
    pub needs: Needs,
    pub contact_phone: String,
    pub note: String,
    pub image: Option<CardImage>,
}

/// Either kind of record.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Record {
    /// A person card.
    Person(PersonRecord),
    /// A household card.
    Household(HouseholdRecord),
}

impl Record {
    /// The card kind.
    #[must_use]
    pub fn kind(&self) -> CardKind {
        match self {
            Self::Person(_) => CardKind::Person,
            Self::Household(_) => CardKind::Household,
        }
    }

    /// The card's random 64-bit id.
    #[must_use]
    pub fn card_id(&self) -> u64 {
        match self {
            Self::Person(p) => p.card_id,
            Self::Household(h) => h.card_id,
        }
    }

    /// When the card was issued, in minutes since 2026-01-01 UTC.
    #[must_use]
    pub fn issued_min(&self) -> u32 {
        match self {
            Self::Person(p) => p.issued_min,
            Self::Household(h) => h.issued_min,
        }
    }

    /// The record's image, if any.
    #[must_use]
    pub fn image(&self) -> Option<&CardImage> {
        match self {
            Self::Person(p) => p.image.as_ref(),
            Self::Household(h) => h.image.as_ref(),
        }
    }

    /// The compact binary form that gets sealed (`postcard`).
    #[must_use]
    pub fn to_bytes(&self) -> Vec<u8> {
        postcard::to_stdvec(self).unwrap_or_else(|_| unreachable!("records always serialize"))
    }

    /// Parses [`Record::to_bytes`] output.
    ///
    /// # Errors
    ///
    /// [`Error::InvalidInput`] if the bytes aren't a record.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self> {
        postcard::from_bytes(bytes)
            .map_err(|e| Error::InvalidInput(format!("not a card record: {e}")))
    }
}
