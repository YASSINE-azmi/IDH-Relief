//! Sealed boxes: anyone with the public key can seal a card; only the secret
//! key opens it (X25519 + XSalsa20-Poly1305, libsodium-compatible).

use crate::{Error, Result};
use base64::Engine;
use base64::engine::general_purpose::STANDARD as B64;
use crypto_box::aead::OsRng;
use std::fmt;

/// Bytes a sealed box adds: the ephemeral public key (32) and the tag (16).
pub const SEAL_OVERHEAD: usize = 48;

/// A public key that cards are sealed to.
#[derive(Clone, PartialEq, Eq)]
pub struct PublicKey(pub(crate) crypto_box::PublicKey);

/// The secret key that opens sealed cards. Its bytes are never printed and
/// are wiped from memory when it is dropped.
pub struct SecretKey(pub(crate) crypto_box::SecretKey);

impl PublicKey {
    /// The key as base64.
    #[must_use]
    pub fn to_b64(&self) -> String {
        B64.encode(self.0.as_bytes())
    }

    /// Parses a base64 key.
    ///
    /// # Errors
    ///
    /// [`Error::InvalidInput`] if the text isn't 32 bytes of base64.
    pub fn from_b64(text: &str) -> Result<Self> {
        let bytes = B64
            .decode(text.trim())
            .map_err(|_| Error::InvalidInput("public key is not base64".into()))?;
        let bytes: [u8; 32] = bytes
            .try_into()
            .map_err(|_| Error::InvalidInput("public key must be 32 bytes".into()))?;
        Ok(Self(crypto_box::PublicKey::from_bytes(bytes)))
    }
}

impl fmt::Debug for PublicKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "PublicKey({})", self.to_b64())
    }
}

impl fmt::Debug for SecretKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SecretKey(..)")
    }
}

impl SecretKey {
    /// The public key that belongs to this secret key.
    #[must_use]
    pub fn public_key(&self) -> PublicKey {
        PublicKey(self.0.public_key())
    }
}

/// Makes a new keypair from the system's random source.
#[must_use]
pub fn generate() -> (PublicKey, SecretKey) {
    let sk = crypto_box::SecretKey::generate(&mut OsRng);
    (PublicKey(sk.public_key()), SecretKey(sk))
}

/// Seals `plaintext` to `pk`; the result is [`SEAL_OVERHEAD`] bytes longer.
#[must_use]
pub fn seal(pk: &PublicKey, plaintext: &[u8]) -> Vec<u8> {
    pk.0.seal(&mut OsRng, plaintext)
        // Encryption only fails for messages over 2^64 bytes.
        .unwrap_or_else(|_| unreachable!("sealing a message cannot fail"))
}

/// Opens a sealed box.
///
/// # Errors
///
/// [`Error::Crypto`] (`"cannot decrypt"`) for the wrong key or tampered data.
pub fn open(sk: &SecretKey, sealed: &[u8]) -> Result<Vec<u8>> {
    sk.0.unseal(sealed)
        .map_err(|_| Error::Crypto("cannot decrypt"))
}

/// The SHA-256 of `data`, in lowercase hex.
pub(crate) fn sha256_hex(data: &[u8]) -> String {
    use sha2::Digest;
    sha2::Sha256::digest(data)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seal_open_round_trip() {
        let (pk, sk) = generate();
        let sealed = seal(&pk, "Amina, 34, O+ — مرحبا 👋".as_bytes());
        assert_eq!(
            open(&sk, &sealed).unwrap(),
            "Amina, 34, O+ — مرحبا 👋".as_bytes()
        );
    }

    #[test]
    fn overhead_is_48() {
        let (pk, _) = generate();
        assert_eq!(seal(&pk, &[7; 100]).len(), 100 + SEAL_OVERHEAD);
    }

    #[test]
    fn wrong_key_fails() {
        let (pk, _) = generate();
        let (_, other) = generate();
        assert!(matches!(
            open(&other, &seal(&pk, b"x")),
            Err(Error::Crypto(_))
        ));
    }

    #[test]
    fn tampered_fails() {
        let (pk, sk) = generate();
        let mut sealed = seal(&pk, b"household 12");
        let last = sealed.len() - 1;
        sealed[last] ^= 1;
        assert!(open(&sk, &sealed).is_err());
        assert!(open(&sk, &sealed[..10]).is_err());
    }

    #[test]
    fn keys_print_without_secrets() {
        let (pk, sk) = generate();
        assert_eq!(format!("{sk:?}"), "SecretKey(..)");
        assert_eq!(PublicKey::from_b64(&pk.to_b64()).unwrap(), pk);
        assert!(PublicKey::from_b64("AAAA").is_err());
    }
}
