use idh_relief::card::{CardKind, Envelope, HouseholdRecord, PersonRecord, Record, Tier};
use idh_relief::crypto;
use idh_relief::keys::{UnlockedKeys, create_keys, unlock};
use idh_relief::operation::Operation;
use idh_relief::scan::Found;
use idh_relief::store::{CardStore, Conflict, Source};

fn setup() -> (tempfile::TempDir, Operation, UnlockedKeys) {
    let dir = tempfile::tempdir().unwrap();
    let mut op = Operation::create(dir.path(), "T", "I").unwrap();
    create_keys(&mut op, "correct horse").unwrap();
    let keys = unlock(&op, "correct horse").unwrap();
    (dir, op, keys)
}

fn found(keys: &UnlockedKeys, record: &Record) -> Found {
    let envelope = Envelope {
        kind: record.kind(),
        tier: Tier::Standard,
        flags: 0,
        signer: [0; 8],
        sealed: crypto::seal(&keys.public, &record.to_bytes()),
        signature: None,
    };
    Found {
        envelope_bytes: envelope.to_bytes(),
        envelope,
        corners: [idh_smc::Point { x: 0.0, y: 0.0 }; 4],
        version: 10,
        ecc: idh_smc::EccLevel::Medium,
        corrected: 0,
        erasures: 0,
    }
}

fn person(id: u64, issued: u32, name: &str) -> Record {
    Record::Person(PersonRecord {
        card_id: id,
        issued_min: issued,
        name: name.into(),
        ..PersonRecord::default()
    })
}

fn household(id: u64, issued: u32, gps: (f64, f64)) -> Record {
    Record::Household(HouseholdRecord {
        card_id: id,
        issued_min: issued,
        gps: Some(gps),
        ..HouseholdRecord::default()
    })
}

#[test]
fn same_card_scanned_three_times_is_one_entry() {
    let (_d, op, keys) = setup();
    let store = CardStore::new(&op);
    let f = found(&keys, &person(1, 100, "Amina"));
    store.add(&f, Source::Photo("a.jpg".into())).unwrap();
    store.add(&f, Source::Webcam).unwrap();
    store.add(&f, Source::Photo("b.jpg".into())).unwrap();
    let view = store.view(&keys).unwrap();
    assert_eq!(view.cards.len(), 1);
    assert_eq!(view.cards[0].sightings.len(), 3);
    assert!(view.cards[0].history.is_empty());
    assert_eq!(view.cards[0].kind, CardKind::Person);
    assert_eq!(std::fs::read_dir(op.root.join("cards")).unwrap().count(), 1);
}

#[test]
fn newer_issue_time_wins() {
    let (_d, op, keys) = setup();
    let store = CardStore::new(&op);
    store
        .add(&found(&keys, &person(1, 200, "New name")), Source::Webcam)
        .unwrap();
    store
        .add(&found(&keys, &person(1, 100, "Old name")), Source::Webcam)
        .unwrap();
    let view = store.view(&keys).unwrap();
    assert_eq!(view.cards.len(), 1);
    assert_eq!(view.cards[0].current, person(1, 200, "New name"));
    assert_eq!(view.cards[0].history, [person(1, 100, "Old name")]);
    assert!(view.cards[0].conflicts.is_empty());
}

#[test]
fn resealed_identical_card_is_a_duplicate_sighting() {
    let (_d, op, keys) = setup();
    let store = CardStore::new(&op);
    // Sealing is randomized: the same record sealed twice gives different bytes.
    store
        .add(&found(&keys, &person(1, 100, "A")), Source::Webcam)
        .unwrap();
    store
        .add(&found(&keys, &person(1, 100, "A")), Source::Webcam)
        .unwrap();
    let view = store.view(&keys).unwrap();
    assert_eq!(view.cards.len(), 1);
    assert_eq!(view.cards[0].sightings.len(), 2);
    assert!(view.cards[0].conflicts.is_empty());
}

#[test]
fn same_id_same_time_different_content_is_duplicate_conflict() {
    let (_d, op, keys) = setup();
    let store = CardStore::new(&op);
    store
        .add(&found(&keys, &person(1, 100, "A")), Source::Webcam)
        .unwrap();
    store
        .add(&found(&keys, &person(1, 100, "B")), Source::Webcam)
        .unwrap();
    let view = store.view(&keys).unwrap();
    assert_eq!(view.cards.len(), 1);
    assert_eq!(view.cards[0].conflicts, vec![Conflict::DuplicateId]);
    assert_eq!(view.cards[0].history.len(), 1, "both versions are kept");
    // A newer version doesn't hide the conflict between the older two.
    store
        .add(&found(&keys, &person(1, 200, "C")), Source::Webcam)
        .unwrap();
    let view = store.view(&keys).unwrap();
    assert_eq!(view.cards[0].current, person(1, 200, "C"));
    assert_eq!(view.cards[0].conflicts, vec![Conflict::DuplicateId]);
}

#[test]
fn scanning_again_repairs_a_damaged_file() {
    let (_d, op, keys) = setup();
    let store = CardStore::new(&op);
    let f = found(&keys, &person(1, 100, "A"));
    store.add(&f, Source::Webcam).unwrap();
    for entry in std::fs::read_dir(op.root.join("cards")).unwrap() {
        std::fs::write(entry.unwrap().path(), "{").unwrap();
    }
    store.add(&f, Source::Photo("again.jpg".into())).unwrap();
    let view = store.view(&keys).unwrap();
    assert!(view.unreadable.is_empty());
    assert_eq!(view.cards[0].current, person(1, 100, "A"));
    assert_eq!(view.cards[0].sightings.len(), 1);
}

#[test]
fn damaged_file_is_unreadable_and_hides_nothing_else() {
    let (_d, op, keys) = setup();
    let store = CardStore::new(&op);
    store
        .add(&found(&keys, &person(1, 100, "A")), Source::Webcam)
        .unwrap();
    std::fs::write(op.root.join("cards/00.json"), b"{\"envelope\xff").unwrap();
    let view = store.view(&keys).unwrap();
    assert_eq!(view.cards.len(), 1);
    assert_eq!(view.unreadable.len(), 1);
    assert_eq!(view.unreadable[0].source, Source::Photo("00.json".into()));
    assert!(view.unreadable[0].reason.contains("damaged card file"));
}

#[test]
fn gps_150m_apart_is_location_conflict() {
    let (_d, op, keys) = setup();
    let store = CardStore::new(&op);
    // 0.00135° of latitude is about 150 m.
    store
        .add(
            &found(&keys, &household(7, 100, (33.5, -7.6))),
            Source::Webcam,
        )
        .unwrap();
    store
        .add(
            &found(&keys, &household(7, 200, (33.50135, -7.6))),
            Source::Webcam,
        )
        .unwrap();
    let view = store.view(&keys).unwrap();
    match view.cards[0].conflicts.as_slice() {
        [Conflict::Location { meters }] => assert!((140.0..160.0).contains(meters), "{meters}"),
        other => panic!("{other:?}"),
    }
    // 50 m apart: no conflict.
    store
        .add(
            &found(&keys, &household(8, 100, (33.5, -7.6))),
            Source::Webcam,
        )
        .unwrap();
    store
        .add(
            &found(&keys, &household(8, 200, (33.50045, -7.6))),
            Source::Webcam,
        )
        .unwrap();
    let view = store.view(&keys).unwrap();
    let h8 = view.cards.iter().find(|e| e.card_id == 8).unwrap();
    assert!(h8.conflicts.is_empty());
    // A position that isn't a number says nothing about distance.
    for (issued, lat) in [(100, 33.5), (200, f64::NAN)] {
        store
            .add(
                &found(&keys, &household(9, issued, (lat, -7.6))),
                Source::Webcam,
            )
            .unwrap();
    }
    let view = store.view(&keys).unwrap();
    let h9 = view.cards.iter().find(|e| e.card_id == 9).unwrap();
    assert!(h9.conflicts.is_empty());
}

#[test]
fn tampered_card_is_unreadable_not_merged() {
    let (_d, op, keys) = setup();
    let store = CardStore::new(&op);
    let mut f = found(&keys, &person(1, 100, "A"));
    let last = f.envelope.sealed.len() - 1;
    f.envelope.sealed[last] ^= 1;
    f.envelope_bytes = f.envelope.to_bytes();
    store.add(&f, Source::Photo("bad.jpg".into())).unwrap();
    // Sealed to another operation's key: also unreadable here.
    let (other_pk, _) = crypto::generate();
    let mut g = found(&keys, &person(2, 100, "B"));
    g.envelope.sealed = crypto::seal(&other_pk, &person(2, 100, "B").to_bytes());
    g.envelope_bytes = g.envelope.to_bytes();
    store.add(&g, Source::Webcam).unwrap();
    let view = store.view(&keys).unwrap();
    assert!(view.cards.is_empty());
    assert_eq!(view.unreadable.len(), 2);
    assert!(
        view.unreadable
            .iter()
            .any(|u| u.source == Source::Photo("bad.jpg".into()))
    );
}

#[test]
fn store_files_have_no_plaintext() {
    let (_d, op, keys) = setup();
    let store = CardStore::new(&op);
    store
        .add(
            &found(&keys, &person(1, 100, "Zainab Rahmani")),
            Source::Photo("IMG_0042.jpg".into()),
        )
        .unwrap();
    for entry in std::fs::read_dir(op.root.join("cards")).unwrap() {
        let text = std::fs::read_to_string(entry.unwrap().path()).unwrap();
        assert!(
            !text.contains("Zainab") && !text.contains("Rahmani"),
            "{text}"
        );
    }
}

#[test]
fn clear_removes_every_card() {
    let (_d, op, keys) = setup();
    let store = CardStore::new(&op);
    store
        .add(&found(&keys, &person(1, 100, "A")), Source::Webcam)
        .unwrap();
    store.clear().unwrap();
    assert!(store.view(&keys).unwrap().cards.is_empty());
}
