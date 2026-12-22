use idh_relief::card::{
    CardImage, CardKind, Envelope, Group, HouseholdRecord, ImageKind, Member, Needs, PersonRecord,
    Record, Tier, Triage, TriageCategory, short_id,
};
use idh_relief::crypto;
use proptest::prelude::*;

fn person(name: &str, note: &str) -> PersonRecord {
    PersonRecord {
        card_id: 0x1234_5678_9abc_def0,
        issued_min: 512_345,
        issuer: "Clinic 3".into(),
        name: name.into(),
        age: Some(71),
        birth_year: None,
        group: Group::Elderly,
        sex: Some("F".into()),
        blood_type: Some("O+".into()),
        allergies: "penicillin".into(),
        conditions: "diabetes".into(),
        medications: "insulin".into(),
        triage: Some(Triage {
            category: TriageCategory::Delayed,
            at_min: 512_300,
            note: "leg".into(),
        }),
        household_id: Some(42),
        relative_phone: "+212 600 000 000".into(),
        note: note.into(),
        image: None,
    }
}

fn group() -> impl Strategy<Value = Group> {
    prop_oneof![Just(Group::Adult), Just(Group::Child), Just(Group::Elderly)]
}

fn person_strategy() -> impl Strategy<Value = PersonRecord> {
    (
        any::<u64>(),
        any::<u32>(),
        "\\PC{0,20}",
        "\\PC{0,30}",
        proptest::option::of(any::<u8>()),
        group(),
        "\\PC{0,40}",
        proptest::option::of(proptest::collection::vec(any::<u8>(), 0..64)),
    )
        .prop_map(
            |(id, min, issuer, name, age, group, note, image)| PersonRecord {
                card_id: id,
                issued_min: min,
                issuer,
                name,
                age,
                birth_year: None,
                group,
                sex: None,
                blood_type: None,
                allergies: String::new(),
                conditions: String::new(),
                medications: String::new(),
                triage: None,
                household_id: None,
                relative_phone: String::new(),
                note,
                image: image.map(|packed| CardImage {
                    kind: ImageKind::Portrait,
                    packed,
                }),
            },
        )
}

fn household_strategy() -> impl Strategy<Value = HouseholdRecord> {
    (
        any::<u64>(),
        "\\PC{0,30}",
        proptest::option::of((-90.0f64..90.0, -180.0f64..180.0)),
        proptest::collection::vec(
            ("\\PC{0,20}", proptest::option::of(any::<u8>()), group()),
            0..6,
        ),
        any::<[u8; 3]>(),
        any::<u16>(),
    )
        .prop_map(|(id, hint, gps, members, injured, needs)| HouseholdRecord {
            card_id: id,
            issued_min: 7,
            issuer: "Shelter 7".into(),
            location_hint: hint,
            gps,
            members: members
                .into_iter()
                .map(|(name, age, group)| Member {
                    name,
                    age,
                    group,
                    person_id: None,
                })
                .collect(),
            injured,
            trapped: 1,
            needs: Needs(needs & 0x3ff),
            contact_phone: String::new(),
            note: String::new(),
            image: None,
        })
}

proptest! {
    #[test]
    fn record_round_trip(p in person_strategy(), h in household_strategy()) {
        for r in [Record::Person(p), Record::Household(h)] {
            let back = Record::from_bytes(&r.to_bytes()).unwrap();
            prop_assert_eq!(back, r);
        }
    }
}

#[test]
fn record_accessors() {
    let r = Record::Person(person("A", ""));
    assert_eq!(
        (r.kind(), r.card_id(), r.issued_min()),
        (CardKind::Person, 0x1234_5678_9abc_def0, 512_345)
    );
    assert!(Record::from_bytes(b"\xff\xff\xff").is_err());
}

#[test]
fn envelope_round_trip() {
    let e = Envelope {
        kind: CardKind::Household,
        tier: Tier::Full,
        flags: 0,
        signer: [0; 8],
        sealed: vec![9; 100],
        signature: None,
    };
    let bytes = e.to_bytes();
    assert_eq!(&bytes[..4], b"IDHR");
    assert_eq!(bytes.len(), 16 + 100);
    assert_eq!(Envelope::parse(&bytes).unwrap(), e);
    assert!(matches!(
        Envelope::parse(b"QR-CODE PAYLOAD XYZ"),
        Err(idh_relief::Error::NotACard)
    ));
    assert!(Envelope::parse(&bytes[..10]).is_err());
}

#[test]
fn unknown_flag_bits_rejected() {
    let mut bytes = Envelope {
        kind: CardKind::Person,
        tier: Tier::Standard,
        flags: 0,
        signer: [0; 8],
        sealed: vec![1; 60],
        signature: None,
    }
    .to_bytes();
    for bit in 1..8 {
        bytes[7] = 1 << bit;
        assert!(Envelope::parse(&bytes).is_err(), "bit {bit}");
    }
    bytes[7] = 0;
    bytes[4] = 2;
    assert!(Envelope::parse(&bytes).is_err(), "unknown version");
}

#[test]
fn signature_flag_accepted_and_unverified() {
    let e = Envelope {
        kind: CardKind::Person,
        tier: Tier::Standard,
        flags: 1,
        signer: [7; 8],
        sealed: vec![1; 60],
        signature: Some([5; 64]),
    };
    let back = Envelope::parse(&e.to_bytes()).unwrap();
    assert_eq!(back, e);
    assert!(back.is_signed());
}

#[test]
fn short_id_known_value() {
    assert_eq!(short_id(CardKind::Person, 0), "P-0000-0000-00000");
    assert_eq!(short_id(CardKind::Household, u64::MAX), "H-FZZZ-ZZZZ-ZZZZZ");
    assert_eq!(short_id(CardKind::Person, 31), "P-0000-0000-0000Z");
}

#[test]
fn tiers() {
    assert_eq!(
        (Tier::Standard.max_version(), Tier::Full.max_version()),
        (65, 80)
    );
    assert_eq!(Tier::Standard.ecc(), idh_smc::EccLevel::Medium);
    assert_eq!(Tier::Full.ecc(), idh_smc::EccLevel::Quartile);
}

#[test]
fn utf8_record_survives_full_chain() {
    use idh_smc::simulate::{Distortion, photograph};
    use idh_smc::{Encoder, LumaView, decode_photo};

    let record = Record::Person(person("فاطمة الزهراء", "Hélène 👵🏽"));
    let (pk, sk) = crypto::generate();
    let envelope = Envelope {
        kind: CardKind::Person,
        tier: Tier::Standard,
        flags: 0,
        signer: [0; 8],
        sealed: crypto::seal(&pk, &record.to_bytes()),
        signature: None,
    };
    let code = Encoder::new()
        .ecc(Tier::Standard.ecc())
        .encode_bytes(&envelope.to_bytes())
        .unwrap();
    let d = Distortion {
        tilt_deg: 20.0,
        ..Distortion::default()
    };
    let photo = photograph(&code, &d, 3);
    let found =
        decode_photo(&LumaView::new(photo.width, photo.height, &photo.gray).unwrap()).unwrap();
    assert_eq!(found.len(), 1);
    let parsed = Envelope::parse(&found[0].decoded.payload).unwrap();
    let opened = crypto::open(&sk, &parsed.sealed).unwrap();
    assert_eq!(Record::from_bytes(&opened).unwrap(), record);
}

/// Record files written by hand: everything but the triage category can be
/// left out, and a misspelled field is an error, not a missing allergy.
#[test]
fn record_files_may_leave_fields_out_but_not_misspell_them() {
    let parse = serde_json::from_str::<Record>;
    assert!(parse(r#"{"Person":{"name":"A","triage":{"category":"Immediate"}}}"#).is_ok());
    assert!(parse(r#"{"Household":{"members":[{"name":"Ali"}]}}"#).is_ok());
    let typo = parse(r#"{"Person":{"name":"A","alergies":"penicillin"}}"#).unwrap_err();
    assert!(typo.to_string().contains("alergies"), "{typo}");
}
