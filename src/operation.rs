//! The operation folder: one deployment's settings, keys and cards.
//!
//! ```text
//! operation.json   name, issuer label, public key, creation time
//! private.key      the secret key, encrypted with the passphrase
//! cards/           sealed scanned cards
//! issued/          ids and issue times of cards made here (nothing personal)
//! ```

use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

const SETTINGS_FILE: &str = "operation.json";
const ISSUED_FILE: &str = "issued/index.json";

/// A card made here: ids and times only, nothing personal.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IssuedEntry {
    /// The id printed on the card.
    pub short_id: String,
    /// The card's 64-bit id.
    pub card_id: u64,
    /// Person or household.
    pub kind: crate::card::CardKind,
    /// Standard or Full.
    pub tier: crate::card::Tier,
    /// When it was made, in Unix seconds.
    pub issued_unix: i64,
}

/// Settings stored in `operation.json`. None of them is personal data.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    /// The operation's name, such as "Flood response 2026".
    pub name: String,
    /// Printed on every card made here: the team, clinic or shelter.
    pub issuer: String,
    /// The public key cards are sealed to, base64, once keys exist.
    pub public_key_b64: Option<String>,
    /// When the operation was created, in Unix seconds.
    pub created_unix: i64,
}

/// An operation folder on disk.
#[derive(Debug, Clone)]
pub struct Operation {
    /// The folder.
    pub root: PathBuf,
    /// Its settings.
    pub settings: Settings,
}

impl Operation {
    /// Creates an operation in `root` (made if missing), with its `cards/` and
    /// `issued/` folders.
    ///
    /// # Errors
    ///
    /// [`Error::InvalidInput`] if `root` already holds an operation, or
    /// [`Error::Io`] if the folder can't be written.
    pub fn create(root: &Path, name: &str, issuer: &str) -> Result<Self> {
        if root.join(SETTINGS_FILE).exists() {
            return Err(Error::InvalidInput(format!(
                "{} already holds an operation",
                root.display()
            )));
        }
        std::fs::create_dir_all(root.join("cards"))?;
        std::fs::create_dir_all(root.join("issued"))?;
        let created_unix = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs().try_into().unwrap_or(i64::MAX));
        let op = Self {
            root: root.to_path_buf(),
            settings: Settings {
                name: name.into(),
                issuer: issuer.into(),
                public_key_b64: None,
                created_unix,
            },
        };
        op.save()?;
        Ok(op)
    }

    /// Opens the operation in `root`.
    ///
    /// # Errors
    ///
    /// [`Error::NotFound`] if `root` holds no operation, [`Error::InvalidInput`]
    /// if `operation.json` can't be parsed, or [`Error::Io`].
    pub fn open(root: &Path) -> Result<Self> {
        let path = root.join(SETTINGS_FILE);
        let text = match std::fs::read_to_string(&path) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Err(Error::NotFound(format!(
                    "no operation in {}",
                    root.display()
                )));
            }
            Err(e) => return Err(e.into()),
        };
        let settings = serde_json::from_str(&text)
            .map_err(|e| Error::InvalidInput(format!("{}: {e}", path.display())))?;
        Ok(Self {
            root: root.to_path_buf(),
            settings,
        })
    }

    /// Reads the settings from disk again. Call it before changing and saving
    /// them: the app and a command may be open on the same folder, and saving
    /// an old copy would undo what the other one saved.
    pub(crate) fn reload(&mut self) -> Result<()> {
        *self = Self::open(&self.root)?;
        Ok(())
    }

    /// Writes `operation.json`. The file is replaced in one step, so a crash
    /// never leaves half a file.
    ///
    /// # Errors
    ///
    /// [`Error::Io`] if the file can't be written.
    pub fn save(&self) -> Result<()> {
        let json = serde_json::to_string_pretty(&self.settings)
            .map_err(|e| Error::InvalidInput(e.to_string()))?;
        write_atomic(&self.root.join(SETTINGS_FILE), json.as_bytes())
    }
}

impl Operation {
    /// The cards made here.
    ///
    /// # Errors
    ///
    /// [`Error::InvalidInput`] if the index is damaged, or [`Error::Io`].
    pub fn issued(&self) -> Result<Vec<IssuedEntry>> {
        match std::fs::read_to_string(self.root.join(ISSUED_FILE)) {
            Ok(t) => serde_json::from_str(&t)
                .map_err(|e| Error::InvalidInput(format!("issued/index.json: {e}"))),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
            Err(e) => Err(e.into()),
        }
    }

    /// Adds a card to `issued/index.json`.
    ///
    /// # Errors
    ///
    /// As [`Operation::issued`], or [`Error::Io`] if the index can't be written.
    pub fn record_issued(&self, entry: IssuedEntry) -> Result<()> {
        // Two cards made at once must not both read the old index.
        // shortcut: covers this process only, so `make-card` beside the app could
        // lose an entry; use a file lock once the Rust minimum has `File::lock` (1.89).
        static INDEX: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let _guard = INDEX
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut all = self.issued()?;
        all.push(entry);
        let json =
            serde_json::to_string_pretty(&all).map_err(|e| Error::InvalidInput(e.to_string()))?;
        std::fs::create_dir_all(self.root.join("issued"))?;
        write_atomic(&self.root.join(ISSUED_FILE), json.as_bytes())
    }
}

/// Writes `data` to a temporary file beside `path`, then renames it over `path`.
pub(crate) fn write_atomic(path: &Path, data: &[u8]) -> Result<()> {
    use std::io::Write;
    let tmp = path.with_extension("tmp");
    let mut f = std::fs::File::create(&tmp)?;
    f.write_all(data)?;
    // On disk before the rename, so a power cut leaves the old file or the new one.
    f.sync_all()?;
    drop(f);
    std::fs::rename(&tmp, path)?;
    Ok(())
}
