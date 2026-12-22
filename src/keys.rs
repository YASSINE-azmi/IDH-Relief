//! The operation's keypair: the secret key lives in `private.key`, encrypted
//! with a passphrase (age, scrypt), and is unlocked once per session.

use crate::crypto::{self, PublicKey, SecretKey};
use crate::operation::{Operation, write_atomic};
use crate::{Error, Result};
use age::secrecy::SecretString;
use std::path::Path;

const PRIVATE_FILE: &str = "private.key";
const PUBLIC_HEADER: &str = "IDH Relief public key";

/// The unlocked keypair, held in memory only.
#[derive(Debug)]
pub struct UnlockedKeys {
    /// The public key.
    pub public: PublicKey,
    secret: SecretKey,
}

impl UnlockedKeys {
    /// Opens a sealed card.
    ///
    /// # Errors
    ///
    /// [`Error::Crypto`] if it wasn't sealed to this key or was changed.
    pub fn open(&self, sealed: &[u8]) -> Result<Vec<u8>> {
        crypto::open(&self.secret, sealed)
    }
}

/// Whether `op` has a private key file.
#[must_use]
pub fn has_private_key(op: &Operation) -> bool {
    op.root.join(PRIVATE_FILE).exists()
}

/// Shortest passphrase accepted for new keys.
pub const MIN_PASSPHRASE: usize = 8;

fn passphrase(text: &str) -> Result<SecretString> {
    if text.is_empty() {
        return Err(Error::InvalidInput("the passphrase is empty".into()));
    }
    Ok(SecretString::from(text.to_owned()))
}

/// Creates the operation's keypair, writes `private.key` encrypted with
/// `passphrase`, and stores the public key in the operation's settings.
///
/// # Errors
///
/// [`Error::InvalidInput`] if keys already exist (they are never replaced:
/// that would make every card sealed to them unreadable) or the passphrase is
/// shorter than [`MIN_PASSPHRASE`] characters; [`Error::Io`] if the files can't be written.
pub fn create_keys(op: &mut Operation, passphrase_text: &str) -> Result<PublicKey> {
    check_no_keys(op)?;
    install(op, &generate(passphrase_text)?)
}

/// A new keypair that isn't part of an operation yet.
pub(crate) struct NewKeys {
    public: PublicKey,
    /// The contents of `private.key`.
    encrypted: Vec<u8>,
}

/// Refuses an operation that already has keys.
pub(crate) fn check_no_keys(op: &Operation) -> Result<()> {
    if has_private_key(op) {
        return Err(Error::InvalidInput(
            "this operation already has keys".into(),
        ));
    }
    if op.settings.public_key_b64.is_some() {
        return Err(Error::InvalidInput(
            "this operation uses an imported public key; it can't also have its own keys".into(),
        ));
    }
    Ok(())
}

/// The slow part of [`create_keys`] (scrypt takes about a second); writes nothing.
pub(crate) fn generate(passphrase_text: &str) -> Result<NewKeys> {
    if passphrase_text.chars().count() < MIN_PASSPHRASE {
        return Err(Error::InvalidInput(format!(
            "the passphrase needs at least {MIN_PASSPHRASE} characters"
        )));
    }
    let pass = passphrase(passphrase_text)?;
    let (public, secret) = crypto::generate();
    let recipient = age::scrypt::Recipient::new(pass);
    let encrypted = age::encrypt(&recipient, &secret.0.to_bytes())
        .map_err(|_| Error::Crypto("cannot encrypt the private key"))?;
    Ok(NewKeys { public, encrypted })
}

/// Checks again and writes the files. Callers that share `op` hold its lock
/// here, so two creations at once can't mix their files.
pub(crate) fn install(op: &mut Operation, new: &NewKeys) -> Result<PublicKey> {
    op.reload()?;
    check_no_keys(op)?;
    // Private key first: after a power cut between the two, unlocking restores
    // the public key, but a public key alone would make cards nobody can read.
    let private = op.root.join(PRIVATE_FILE);
    write_new(&private, &new.encrypted)?;
    op.settings.public_key_b64 = Some(new.public.to_b64());
    if let Err(e) = op.save() {
        op.settings.public_key_b64 = None;
        let _ = std::fs::remove_file(private); // nothing is sealed to it yet
        return Err(e);
    }
    Ok(new.public.clone())
}

/// Writes `data` whole to `path`, and refuses if the file exists: another
/// process may have made its key since the check.
fn write_new(path: &Path, data: &[u8]) -> Result<()> {
    let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
    write_atomic(&tmp, data)?;
    let exists = |e: &std::io::Error| e.kind() == std::io::ErrorKind::AlreadyExists;
    let written = match std::fs::hard_link(&tmp, path) {
        Err(e) if !exists(&e) => claim_and_rename(&tmp, path),
        linked => linked,
    };
    let _ = std::fs::remove_file(&tmp);
    written.map_err(|e| {
        if exists(&e) {
            Error::InvalidInput("this operation already has a private key".into())
        } else {
            e.into()
        }
    })
}

/// For drives without links (USB sticks with FAT or exFAT): creates `path`,
/// which fails if it exists, then renames `tmp` over the empty file.
fn claim_and_rename(tmp: &Path, path: &Path) -> std::io::Result<()> {
    drop(std::fs::File::create_new(path)?);
    std::fs::rename(tmp, path).inspect_err(|_| {
        let _ = std::fs::remove_file(path);
    })
}

/// Unlocks the private key with `passphrase`.
///
/// # Errors
///
/// [`Error::NotFound`] if the operation has no private key,
/// [`Error::BadPassphrase`] if the passphrase is wrong, or [`Error::Crypto`]
/// if the key file is damaged or doesn't match the operation's public key.
/// Settings without a public key accept any private key, so an operation whose
/// settings were lost can still be read.
pub fn unlock(op: &Operation, passphrase_text: &str) -> Result<UnlockedKeys> {
    let encrypted = match std::fs::read(op.root.join(PRIVATE_FILE)) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Err(Error::NotFound(
                "this operation has no private key yet".into(),
            ));
        }
        Err(e) => return Err(e.into()),
    };
    let identity = age::scrypt::Identity::new(passphrase(passphrase_text)?);
    let bytes = age::decrypt(&identity, &encrypted).map_err(|e| match e {
        age::DecryptError::DecryptionFailed | age::DecryptError::NoMatchingKeys => {
            Error::BadPassphrase
        }
        _ => Error::Crypto("the private key file is damaged"),
    })?;
    let bytes: [u8; 32] = bytes
        .try_into()
        .map_err(|_| Error::Crypto("the private key file is damaged"))?;
    let secret = SecretKey(crypto_box::SecretKey::from_bytes(bytes));
    let public = secret.public_key();
    let expected = op.settings.public_key_b64.as_deref();
    if expected.is_some_and(|k| k != public.to_b64()) {
        return Err(Error::Crypto(
            "the private key does not match this operation",
        ));
    }
    Ok(UnlockedKeys { public, secret })
}

/// The operation's public key, if it has one.
///
/// # Errors
///
/// [`Error::InvalidInput`] if the stored key is malformed.
pub fn public_key(op: &Operation) -> Result<Option<PublicKey>> {
    op.settings
        .public_key_b64
        .as_deref()
        .map(PublicKey::from_b64)
        .transpose()
}

/// Writes the public key file (a header line and the base64 key), for
/// copying to other card-issuing laptops.
///
/// # Errors
///
/// [`Error::NotFound`] if the operation has no key yet, or [`Error::Io`].
pub fn export_public(op: &Operation, to: &Path) -> Result<()> {
    let pk = public_key(op)?.ok_or_else(|| Error::NotFound("no public key yet".into()))?;
    std::fs::write(to, public_file_text(&pk))?;
    Ok(())
}

/// The contents of a public key file.
#[must_use]
pub fn public_file_text(pk: &PublicKey) -> String {
    format!("{PUBLIC_HEADER}\n{}\n", pk.to_b64())
}

/// Reads a public key file and makes this operation seal cards to it.
///
/// # Errors
///
/// [`Error::InvalidInput`] if the file isn't a public key file, or if this
/// operation has its own private key with a different public key; [`Error::Io`].
pub fn import_public(op: &mut Operation, from: &Path) -> Result<()> {
    import_public_text(op, &std::fs::read_to_string(from)?)
}

/// As [`import_public`], from the file's text.
///
/// # Errors
///
/// As [`import_public`].
pub fn import_public_text(op: &mut Operation, text: &str) -> Result<()> {
    let mut lines = text.lines();
    if lines.next().map(str::trim) != Some(PUBLIC_HEADER) {
        return Err(Error::InvalidInput(
            "not an IDH Relief public key file".into(),
        ));
    }
    let pk = PublicKey::from_b64(lines.next().unwrap_or_default())?;
    op.reload()?;
    if has_private_key(op) && op.settings.public_key_b64.as_deref() != Some(pk.to_b64().as_str()) {
        return Err(Error::InvalidInput(
            "this operation has its own keys; importing another public key would orphan them"
                .into(),
        ));
    }
    op.settings.public_key_b64 = Some(pk.to_b64());
    op.save()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_file_holds_no_raw_secret() {
        let dir = tempfile::tempdir().unwrap();
        let mut op = Operation::create(dir.path(), "T", "I").unwrap();
        create_keys(&mut op, "correct horse").unwrap();
        let secret = unlock(&op, "correct horse").unwrap().secret.0.to_bytes();
        let file = std::fs::read(op.root.join(PRIVATE_FILE)).unwrap();
        assert!(!file.windows(32).any(|w| w == secret));
    }

    #[test]
    fn short_passphrase_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let mut op = Operation::create(dir.path(), "T", "I").unwrap();
        assert!(matches!(
            create_keys(&mut op, "short"),
            Err(Error::InvalidInput(_))
        ));
        assert!(!has_private_key(&op) && op.settings.public_key_b64.is_none());
    }

    #[test]
    fn write_new_never_replaces_a_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(PRIVATE_FILE);
        write_new(&path, b"first").unwrap();
        assert!(write_new(&path, b"second").is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"first");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);

        let tmp = dir.path().join("new.tmp");
        std::fs::write(&tmp, b"third").unwrap();
        assert!(claim_and_rename(&tmp, &path).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"first");
        let other = dir.path().join("other.age");
        claim_and_rename(&tmp, &other).unwrap();
        assert_eq!(std::fs::read(&other).unwrap(), b"third");
    }
}
