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
    /// The other versions, newest first.
    pub history: Vec<Record>,
    /// Every scan of every version, oldest first.
    pub sightings: Vec<Sighting>,
    /// Problems to look at.
    pub conflicts: Vec<Conflict>,
}

/// A scanned card that could not be opened.
#[derive(Debug, Clone, Serialize)]
pub struct Unreadable {
    /// Where it was first scanned, or the stored file's name if the file is
    /// damaged.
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

impl Stored {
    /// Stands in for a damaged file, so it is listed as unreadable under its
    /// file name instead of hiding the whole list.
    fn damaged(path: &std::path::Path) -> Self {
        let modified = std::fs::metadata(path).and_then(|m| m.modified());
        Self {
            envelope_b64: "!".into(), // not base64, so it can't open
            sightings: vec![Sighting {
                at_unix: modified.map_or(0, unix),
                source: Source::Photo(
                    path.file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned(),
                ),
            }],
        }
    }
}

/// The `cards/` folder of an operation.
#[derive(Debug, Clone)]
pub struct CardStore {
    dir: PathBuf,
}

fn unix(t: std::time::SystemTime) -> i64 {
    t.duration_since(std::time::UNIX_EPOCH)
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
    2.0 * 6_371_000.0 * h.sqrt().min(1.0).asin() // rounding can pass 1 for opposite points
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
    /// sighting; if its file was damaged, this repairs it.
    ///
    /// # Errors
    ///
    /// [`Error::Io`] if the file can't be read or written.
    pub fn add(&self, found: &Found, source: Source) -> Result<()> {
        std::fs::create_dir_all(&self.dir)?;
        let hash = crate::crypto::sha256_hex(&found.envelope_bytes);
        let path = self.dir.join(format!("{hash}.json"));
        // One writer at a time, so two scans of the same card can't drop a sighting.
        static WRITE: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let _guard = WRITE
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let existing: Option<Stored> = match std::fs::read(&path) {
            Ok(bytes) => serde_json::from_slice(&bytes).ok(),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(e.into()),
        };
        let mut stored = Stored {
            envelope_b64: B64.encode(&found.envelope_bytes),
            sightings: existing.map_or_else(Vec::new, |s| s.sightings),
        };
        stored.sightings.push(Sighting {
            at_unix: unix(std::time::SystemTime::now()),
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
        let mut paths = entries
            .map(|e| Ok(e?.path()))
            .collect::<Result<Vec<PathBuf>>>()?;
        paths.retain(|p| p.extension().is_some_and(|x| x == "json"));
        paths.sort(); // the same order on every file system
        paths
            .iter()
            .map(|path| {
                let bytes = std::fs::read(path)?;
                Ok(serde_json::from_slice(&bytes).unwrap_or_else(|_| Stored::damaged(path)))
            })
            .collect()
    }

    /// Opens every card with `keys` and merges them by the rules above.
    ///
    /// # Errors
    ///
    /// [`Error::Io`] if the folder or a file in it can't be read.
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
            let mut conflicts = Vec::new();
            // Distinct records in issue-time order, so a tie anywhere is a conflict.
            if merged
                .windows(2)
                .any(|w| w[0].0.issued_min() == w[1].0.issued_min())
            {
                conflicts.push(Conflict::DuplicateId);
            }
            let positions: Vec<(f64, f64)> = merged
                .iter()
                .filter_map(|(r, _)| match r {
                    Record::Household(h) => h
                        .gps
                        .filter(|(lat, lon)| lat.is_finite() && lon.is_finite()),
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
            let mut records = merged.into_iter().map(|(r, _)| r);
            let Some(current) = records.next() else {
                continue; // a group always has a version
            };
            view.cards.push(Entry {
                kind: current.kind(),
                card_id: current.card_id(),
                short_id: short_id(current.kind(), current.card_id()),
                history: records.collect(),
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

#[cfg(test)]
mod tests {
    #[test]
    fn opposite_points_have_a_distance() {
        let d = super::distance_m((80.87, -118.01), (-80.87, 61.99));
        assert!((d - 20_015_087.0).abs() < 1_000.0, "{d}");
    }
}
