use idh_relief::card::{
    Envelope, Group, ImageKind, PersonRecord, Record, Suggestion, Tier, build_card,
};
use idh_relief::crypto;
use image::RgbImage;
use sha2::{Digest, Sha256};

/// A deterministic photo-like test image: smooth shading plus a little
/// noise (`noise` = 0 is smooth, 255 is pure noise).
fn picture(side: u32, noise: u32) -> RgbImage {
    let mut seed = 0x9e37_79b9_u32;
    RgbImage::from_fn(side, side, |x, y| {
        let mut px = [0u8; 3];
        for (c, v) in px.iter_mut().enumerate() {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let n = (seed >> 24) * noise / 255;
            let base = (x * 255 / side + y * 128 / side + c as u32 * 40) % 256;
            *v = ((base * (255 - noise) / 255) + n).min(255) as u8;
        }
        image::Rgb(px)
    })
}

fn person(note: &str) -> Record {
    Record::Person(PersonRecord {
        card_id: 77,
        issued_min: 1000,
        issuer: "Clinic 3".into(),
        name: "Amina Haddad".into(),
        age: Some(34),
        birth_year: None,
        group: Group::Adult,
        sex: None,
        blood_type: Some("A-".into()),
        allergies: String::new(),
        conditions: String::new(),
        medications: String::new(),
        triage: None,
        household_id: None,
        relative_phone: String::new(),
        note: note.into(),
        image: None,
    })
}

#[test]
fn standard_portrait_fits_at_48_or_more() {
    let (pk, _) = crypto::generate();
    let r = build_card(
        person(""),
        Some((&picture(256, 40), ImageKind::Portrait)),
        Tier::Standard,
        &pk,
    )
    .unwrap();
    assert!(r.image_side.unwrap() >= 48, "{:?}", r.image_side);
    assert!(r.card.version <= 65);
    assert_eq!(r.suggestion, None);
}

#[test]
fn full_medical_gray_96_fits_v80() {
    let (pk, _) = crypto::generate();
    let r = build_card(
        person(""),
        Some((&picture(300, 20), ImageKind::Medical)),
        Tier::Full,
        &pk,
    )
    .unwrap();
    assert_eq!(r.image_side, Some(96));
    assert!(r.card.version <= 80);
    match r.record.image() {
        Some(img) => {
            let pixels = idh_smc::image::decompress(&img.packed).unwrap();
            assert_eq!(
                pixels.channels,
                idh_smc::image::Channels::Luma8,
                "medical images are gray"
            );
        }
        None => panic!("image missing"),
    }
}

#[test]
fn cramped_standard_suggests_full_tier() {
    let (pk, _) = crypto::generate();
    let note = "x".repeat(3000);
    let r = build_card(
        person(&note),
        Some((&picture(256, 255), ImageKind::Portrait)),
        Tier::Standard,
        &pk,
    )
    .unwrap();
    assert_eq!(r.image_side, None);
    assert_eq!(r.suggestion, Some(Suggestion::UseFullTier));
    assert!(r.record.image().is_none());
}

#[test]
fn built_card_decodes_to_record() {
    let (pk, sk) = crypto::generate();
    let r = build_card(
        person("note"),
        Some((&picture(200, 40), ImageKind::Portrait)),
        Tier::Standard,
        &pk,
    )
    .unwrap();
    let payload = idh_smc::decode_matrix(&r.card.matrix).unwrap().payload;
    let env = Envelope::parse(&payload).unwrap();
    assert_eq!((env.kind, env.tier), (r.card.kind, Tier::Standard));
    let back = Record::from_bytes(&crypto::open(&sk, &env.sealed).unwrap()).unwrap();
    assert_eq!(back, r.record);
    let pixels = idh_smc::image::decompress(&back.image().unwrap().packed).unwrap();
    let sha: String = Sha256::digest(&pixels.data)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    assert_eq!(Some(sha), r.pixels_sha256);
    assert_eq!(r.card.short_id, idh_relief::card::short_id(r.card.kind, 77));
}

#[test]
fn record_too_large_for_the_tier_is_an_error() {
    let (pk, _) = crypto::generate();
    assert!(build_card(person(&"y".repeat(20_000)), None, Tier::Full, &pk).is_err());
}
