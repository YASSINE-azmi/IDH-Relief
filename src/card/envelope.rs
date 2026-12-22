//! The bytes stored in a card's code:
//!
//! ```text
//! "IDHR" · version (1) · kind · tier · flags · signer key id (8) · sealed record · [signature (64)]
//! ```
//!
//! Flag bit 0 marks a signature (reserved: this version never writes one and
//! doesn't verify it); the other bits must be zero.

use super::{CardKind, Tier};
use crate::{Error, Result};

const MAGIC: &[u8; 4] = b"IDHR";
const VERSION: u8 = 1;
const FLAG_SIGNED: u8 = 1;

/// Bytes before the sealed record.
pub const HEADER_LEN: usize = 16;
/// Bytes of a signature, when flag bit 0 is set.
pub const SIGNATURE_LEN: usize = 64;

/// A card's envelope around its sealed record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Envelope {
    /// Person or household.
    pub kind: CardKind,
    /// Standard or Full.
    pub tier: Tier,
    /// Bit 0: signed. Other bits must be zero.
    pub flags: u8,
    /// Id of the signing key; zero when unsigned.
    pub signer: [u8; 8],
    /// The record, sealed to the operation's public key.
    pub sealed: Vec<u8>,
    /// The signature over everything before it, when flag bit 0 is set.
    pub signature: Option<[u8; 64]>,
}

impl Envelope {
    /// Whether the card says it is signed. Signatures aren't verified yet,
    /// so a signed card is shown as "signed — signature not verified".
    #[must_use]
    pub fn is_signed(&self) -> bool {
        self.flags & FLAG_SIGNED != 0
    }

    /// The bytes to encode in the card's code.
    #[must_use]
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(HEADER_LEN + self.sealed.len() + SIGNATURE_LEN);
        out.extend_from_slice(MAGIC);
        out.extend([VERSION, self.kind as u8, self.tier as u8, self.flags]);
        out.extend_from_slice(&self.signer);
        out.extend_from_slice(&self.sealed);
        if let (true, Some(sig)) = (self.is_signed(), &self.signature) {
            out.extend_from_slice(sig);
        }
        out
    }

    /// Parses a code's payload.
    ///
    /// # Errors
    ///
    /// [`Error::NotACard`] if the payload isn't an IDH Relief card;
    /// [`Error::InvalidInput`] for an unknown envelope version, kind, tier or
    /// flag bit, or a truncated card.
    pub fn parse(b: &[u8]) -> Result<Self> {
        if b.len() < HEADER_LEN || &b[..4] != MAGIC {
            return Err(Error::NotACard);
        }
        if b[4] != VERSION {
            return Err(Error::InvalidInput(format!(
                "card format version {} is not supported",
                b[4]
            )));
        }
        let kind = match b[5] {
            1 => CardKind::Person,
            2 => CardKind::Household,
            k => return Err(Error::InvalidInput(format!("unknown card kind {k}"))),
        };
        let tier = match b[6] {
            1 => Tier::Standard,
            2 => Tier::Full,
            t => return Err(Error::InvalidInput(format!("unknown card tier {t}"))),
        };
        let flags = b[7];
        if flags & !FLAG_SIGNED != 0 {
            return Err(Error::InvalidInput(format!(
                "unknown card flags {flags:#04x}"
            )));
        }
        let mut signer = [0; 8];
        signer.copy_from_slice(&b[8..16]);
        let rest = &b[HEADER_LEN..];
        let (sealed, signature) = if flags & FLAG_SIGNED != 0 {
            let split = rest
                .len()
                .checked_sub(SIGNATURE_LEN)
                .ok_or_else(|| Error::InvalidInput("signed card is truncated".into()))?;
            let mut sig = [0; SIGNATURE_LEN];
            sig.copy_from_slice(&rest[split..]);
            (rest[..split].to_vec(), Some(sig))
        } else {
            (rest.to_vec(), None)
        };
        Ok(Self {
            kind,
            tier,
            flags,
            signer,
            sealed,
            signature,
        })
    }
}
