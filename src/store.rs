//! The scanned-card list: cards stay sealed on disk (`cards/`), one file per
//! distinct envelope, and are opened and merged in memory after unlock.
//!
//! Merge rules: only cards that decrypt and parse are merged; others are
//! listed as unreadable. Cards are grouped by kind and id; the newest issue
//! time is current and older versions are history. The same id and issue time
//! with different content is a duplicate-id conflict (both kept). Positions
//! more than 100 m apart are a location conflict. Every scan adds a sighting.

use crate::card::{CardKind, Envelope, Record, short_id};
use crate::keys::UnlockedKeys;
use crate::operation::{Operation, write_atomic};
use crate::scan::Found;
use crate::{Error, Result};
use base64::Engine;
use base64::engine::general_purpose::STANDARD as B64;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::PathBuf;

/// Positions further apart than this are a location conflict.
const LOCATION_CONFLICT_M: f64 = 100.0;

/// Where a scan came from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Source {
    /// An uploaded photo, by file name.
    Photo(String),
    /// The webcam.
    Webcam,
}

/// One time a card was scanned.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sighting {
    /// When, in Unix seconds.
    pub at_unix: i64,
    /// From where.
    pub source: Source,
}

/// A problem found while merging a card's versions.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub enum Conflict {
    /// Two different cards share an id and an issue time.
    DuplicateId,
    /// Versions of a household card are this far apart.
    Location {
        /// The largest distance between two versions, in meters.
        meters: f64,
    },
}

/// A card in the list, opened.
#[derive(Debug, Clone, Serialize)]
pub struct Entry {
    /// Person or household.
    pub kind: CardKind,
    /// The card's id.
    pub card_id: u64,
    /// The printed id.
    pub short_id: String,
    /// The newest version.
    pub current: Record,
    /// Older versions kept.
    pub history: usize,
    /// Every scan of every version, oldest first.
    pub sightings: Vec<Sighting>,
    /// Problems to look at.
    pub conflicts: Vec<Conflict>,
}

/// A scanned card that could not be opened.
#[derive(Debug, Clone, Serialize)]
pub struct Unreadable {
    /// Where it was first scanned.
    pub source: Source,
    /// Why it can't be read.
    pub reason: String,
    /// When it was first scanned, in Unix seconds.
    pub at_unix: i64,
}

/// The opened list.
#[derive(Debug, Clone, Default, Serialize)]
pub struct View {
    /// Merged cards, newest issue first.
    pub cards: Vec<Entry>,
    /// Cards that decoded but don't open with this operation's key, or were
    /// changed.
    pub unreadable: Vec<Unreadable>,
}

/// One version of a card: the record and its sightings.
type Version = (Record, Vec<Sighting>);

/// One stored envelope: sealed bytes and when they were seen.
#[derive(Debug, Serialize, Deserialize)]
struct Stored {
    envelope_b64: String,
    sightings: Vec<Sighting>,
}

/// The `cards/` folder of an operation.
#[derive(Debug, Clone)]
pub struct CardStore {
    dir: PathBuf,
}

fn now_unix() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs().try_into().unwrap_or(i64::MAX))
}

/// Great-circle distance in meters.
fn distance_m(a: (f64, f64), b: (f64, f64)) -> f64 {
    let (la1, lo1, la2, lo2) = (
        a.0.to_radians(),
        a.1.to_radians(),
        b.0.to_radians(),
        b.1.to_radians(),
    );
    let h = ((la2 - la1) / 2.0).sin().powi(2)
        + la1.cos() * la2.cos() * ((lo2 - lo1) / 2.0).sin().powi(2);
    2.0 * 6_371_000.0 * h.sqrt().asin()
}

impl CardStore {
    /// The store of `op`.
    #[must_use]
    pub fn new(op: &Operation) -> Self {
        Self {
            dir: op.root.join("cards"),
        }
    }

    /// Adds a scanned card. Scanning the same envelope again only adds a
    /// sighting.
    ///
    /// # Errors
    ///
    /// [`Error::Io`] if the file can't be written, or [`Error::InvalidInput`]
    /// if an existing file is damaged.
    pub fn add(&self, found: &Found, source: Source) -> Result<()> {
        std::fs::create_dir_all(&self.dir)?;
        let hash: String = Sha256::digest(&found.envelope_bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        let path = self.dir.join(format!("{hash}.json"));
        // One writer at a time, so two scans of the same card can't drop a sighting.
        static WRITE: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let _guard = WRITE
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut stored = match std::fs::read_to_string(&path) {
            Ok(t) => serde_json::from_str(&t)
                .map_err(|e| Error::InvalidInput(format!("{}: {e}", path.display())))?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Stored {
                envelope_b64: B64.encode(&found.envelope_bytes),
                sightings: Vec::new(),
            },
            Err(e) => return Err(e.into()),
        };
        stored.sightings.push(Sighting {
            at_unix: now_unix(),
            source,
        });
        let json =
            serde_json::to_string(&stored).map_err(|e| Error::InvalidInput(e.to_string()))?;
        write_atomic(&path, json.as_bytes())
    }

    fn load(&self) -> Result<Vec<Stored>> {
        let entries = match std::fs::read_dir(&self.dir) {
            Ok(e) => e,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(e.into()),
        };
        let mut out = Vec::new();
        for entry in entries {
            let path = entry?.path();
            if path.extension().is_some_and(|x| x == "json") {
                let text = std::fs::read_to_string(&path)?;
                out.push(
                    serde_json::from_str(&text)
                        .map_err(|e| Error::InvalidInput(format!("{}: {e}", path.display())))?,
                );
            }
        }
        Ok(out)
    }

    /// Opens every card with `keys` and merges them by the rules above.
    ///
    /// # Errors
    ///
    /// [`Error::Io`] or [`Error::InvalidInput`] if the folder can't be read.
    pub fn view(&self, keys: &UnlockedKeys) -> Result<View> {
        let mut view = View::default();
        // (kind, id) → versions: (record, sightings)
        let mut groups: std::collections::BTreeMap<(u8, u64), Vec<Version>> = Default::default();
        for stored in self.load()? {
            let first = stored.sightings.first().cloned().unwrap_or(Sighting {
                at_unix: 0,
                source: Source::Webcam,
            });
            let opened = B64
                .decode(&stored.envelope_b64)
                .map_err(|_| Error::InvalidInput("damaged card file".into()))
                .and_then(|b| Envelope::parse(&b))
                .and_then(|env| keys.open(&env.sealed).map(|plain| (env, plain)))
                .and_then(|(env, plain)| {
                    let r = Record::from_bytes(&plain)?;
                    if r.kind() == env.kind {
                        Ok(r)
                    } else {
                        Err(Error::InvalidInput("kind mismatch".into()))
                    }
                });
            match opened {
                Ok(record) => groups
                    .entry((record.kind() as u8, record.card_id()))
                    .or_default()
                    .push((record, stored.sightings)),
                Err(e) => view.unreadable.push(Unreadable {
                    source: first.source,
                    reason: match e {
                        Error::Crypto(_) => {
                            "can't be opened with this operation's key, or was changed".into()
                        }
                        other => other.to_string(),
                    },
                    at_unix: first.at_unix,
                }),
            }
        }

        for (_, mut versions) in groups {
            // Identical records sealed separately are one version.
            let mut merged: Vec<Version> = Vec::new();
            for (record, sightings) in versions.drain(..) {
                match merged.iter_mut().find(|(r, _)| *r == record) {
                    Some((_, s)) => s.extend(sightings),
                    None => merged.push((record, sightings)),
                }
            }
            merged.sort_by_key(|(r, _)| std::cmp::Reverse(r.issued_min()));
            let newest = merged[0].0.issued_min();
            let mut conflicts = Vec::new();
            if merged
                .iter()
                .filter(|(r, _)| r.issued_min() == newest)
                .count()
                > 1
            {
                conflicts.push(Conflict::DuplicateId);
            }
            let positions: Vec<(f64, f64)> = merged
                .iter()
                .filter_map(|(r, _)| match r {
                    Record::Household(h) => h.gps,
                    Record::Person(_) => None,
                })
                .collect();
            let far = positions
                .iter()
                .enumerate()
                .flat_map(|(i, a)| positions[i + 1..].iter().map(move |b| distance_m(*a, *b)))
                .fold(0.0_f64, f64::max);
            if far > LOCATION_CONFLICT_M {
                conflicts.push(Conflict::Location { meters: far });
            }
            let mut sightings: Vec<Sighting> = merged.iter().flat_map(|(_, s)| s.clone()).collect();
            sightings.sort_by_key(|s| s.at_unix);
            let current = merged[0].0.clone();
            view.cards.push(Entry {
                kind: current.kind(),
                card_id: current.card_id(),
                short_id: short_id(current.kind(), current.card_id()),
                history: merged.len() - 1,
                current,
                sightings,
                conflicts,
            });
        }
        view.cards
            .sort_by_key(|e| std::cmp::Reverse(e.current.issued_min()));
        Ok(view)
    }

    /// Deletes every stored card. This can't be undone.
    ///
    /// # Errors
    ///
    /// [`Error::Io`] if a file can't be removed.
    pub fn clear(&self) -> Result<()> {
        match std::fs::read_dir(&self.dir) {
            Ok(entries) => {
                for entry in entries {
                    let path = entry?.path();
                    if path.extension().is_some_and(|x| x == "json") {
                        std::fs::remove_file(path)?;
                    }
                }
                Ok(())
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e.into()),
        }
    }
}
