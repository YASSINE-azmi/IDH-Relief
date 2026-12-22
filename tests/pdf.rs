use idh_relief::card::{Group, PersonRecord, Record, Tier, Triage, TriageCategory, build_card};
use idh_relief::crypto;
use idh_relief::pdf::{PageSize, PrintMeta, card_pdf, page_for};

#[test]
fn page_rule() {
    let (p, m) = page_for(50);
    assert_eq!(p, PageSize::A5);
    assert!(m >= 0.55);
    assert_eq!(page_for(65).0, PageSize::A4);
    let (p, m) = page_for(80);
    assert_eq!(p, PageSize::A4);
    assert!((0.55..=0.56).contains(&m), "{m}");
    for v in 1..=80 {
        let (_, m) = page_for(v);
        assert!((0.55..=0.65).contains(&m), "version {v}: {m} mm");
    }
}

fn person() -> Record {
    Record::Person(PersonRecord {
        card_id: 5,
        name: "Amina Haddad".into(),
        group: Group::Adult,
        note: "Lives near the blue mosque".into(),
        triage: Some(Triage {
            category: TriageCategory::Immediate,
            at_min: 1,
            note: String::new(),
        }),
        ..PersonRecord::default()
    })
}

fn meta() -> PrintMeta {
    PrintMeta {
        kind_label: "Person card".into(),
        issuer: "Clinic (3)".into(),
        triage: Some(TriageCategory::Immediate),
    }
}

#[test]
fn v80_pdf_is_a4() {
    let (pk, _) = crypto::generate();
    let mut rec = person();
    if let Record::Person(p) = &mut rec {
        p.note = "z".repeat(7900);
    }
    let card = build_card(rec, None, Tier::Full, &pk).unwrap().card;
    assert_eq!(card.version, 80);
    let pdf = card_pdf(&card, &meta()).unwrap();
    let text = String::from_utf8_lossy(&pdf);
    assert!(text.starts_with("%PDF-1.4"));
    assert!(text.contains("/MediaBox [0 0 595.28 841.89]"));
    assert!(text.trim_end().ends_with("%%EOF"));
}

#[test]
fn pdf_has_no_names() {
    let (pk, _) = crypto::generate();
    let card = build_card(person(), None, Tier::Standard, &pk)
        .unwrap()
        .card;
    let pdf = card_pdf(&card, &meta()).unwrap();
    let text = String::from_utf8_lossy(&pdf);
    for secret in ["Amina", "Haddad", "blue mosque"] {
        assert!(!text.contains(secret), "{secret} printed");
    }
    assert!(text.contains(&card.short_id));
    assert!(text.contains("Clinic \\(3\\)"));
    assert!(text.contains("IMMEDIATE"));
}
