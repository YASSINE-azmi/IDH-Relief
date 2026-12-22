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
#[serde(deny_unknown_fields)]
pub struct Triage {
    /// The category.
    pub category: TriageCategory,
    /// When it was assessed, in minutes since 2026-01-01 UTC. Issuing a card
    /// sets a zero to the issue time.
    #[serde(default)]
    pub at_min: u32,
    /// A short note.
    #[serde(default)]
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
#[serde(default, deny_unknown_fields)] // a misspelled `allergies` must not vanish
pub struct PersonRecord {
    /// Random 64-bit card id.
    pub card_id: u64,
    /// When the card was issued, in minutes since 2026-01-01 UTC.
    pub issued_min: u32,
    /// The issuing team, clinic or shelter.
    pub issuer: String,
    /// Full name.
    pub name: String,
    /// Age in years, if known.
    pub age: Option<u8>,
    /// Year of birth, if known instead of the age.
    pub birth_year: Option<u16>,
    /// Age group.
    pub group: Group,
    /// Sex, if recorded.
    pub sex: Option<String>,
    /// Blood type, such as `O+`.
    pub blood_type: Option<String>,
    /// Allergies, as short text.
    pub allergies: String,
    /// Medical conditions, as short text.
    pub conditions: String,
    /// Current medications, as short text.
    pub medications: String,
    /// Triage assessment, if one was made.
    pub triage: Option<Triage>,
    /// The household card's id, if the person belongs to one.
    pub household_id: Option<u64>,
    /// A relative's phone number.
    pub relative_phone: String,
    /// A short free-text note.
    pub note: String,
    /// At most one image: a portrait or a medical image.
    pub image: Option<CardImage>,
}

/// A household's needs, one bit each.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Needs(pub u16);

impl Needs {
    /// Drinking water.
    pub const WATER: u16 = 1 << 0;
    /// Food.
    pub const FOOD: u16 = 1 << 1;
    /// Medicine.
    pub const MEDICINE: u16 = 1 << 2;
    /// Insulin.
    pub const INSULIN: u16 = 1 << 3;
    /// Dialysis.
    pub const DIALYSIS: u16 = 1 << 4;
    /// Oxygen.
    pub const OXYGEN: u16 = 1 << 5;
    /// Baby supplies.
    pub const BABY: u16 = 1 << 6;
    /// Shelter.
    pub const SHELTER: u16 = 1 << 7;
    /// A mobility aid.
    pub const MOBILITY: u16 = 1 << 8;
    /// Something else (see the note).
    pub const OTHER: u16 = 1 << 9;
}

/// A household member (members carry no photos).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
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
#[serde(default, deny_unknown_fields)]
pub struct HouseholdRecord {
    /// Random 64-bit card id.
    pub card_id: u64,
    /// When the card was issued, in minutes since 2026-01-01 UTC.
    pub issued_min: u32,
    /// The issuing team, clinic or shelter.
    pub issuer: String,
    /// Where the household is, in words (block, street, landmark).
    pub location_hint: String,
    /// Position as (latitude, longitude) in degrees, if known.
    pub gps: Option<(f64, f64)>,
    /// The people in the household.
    pub members: Vec<Member>,
    /// Injured people: [minor, serious, critical].
    pub injured: [u8; 3],
    /// People trapped.
    pub trapped: u8,
    /// What the household needs.
    pub needs: Needs,
    /// A contact phone number.
    pub contact_phone: String,
    /// A short free-text note.
    pub note: String,
    /// At most one image, such as a group photo.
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
