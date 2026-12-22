use std::process::Command;

#[test]
fn help_lists_all_subcommands() {
    let out = Command::new(env!("CARGO_BIN_EXE_idh-relief"))
        .arg("--help")
        .output()
        .expect("binary runs");
    assert!(out.status.success());
    let help = String::from_utf8_lossy(&out.stdout);
    for sub in ["serve", "keygen", "make-card", "scan", "read", "lab"] {
        assert!(help.contains(sub), "--help is missing {sub}:\n{help}");
    }
}

#[test]
fn keygen_creates_keys_from_env_passphrase() {
    let dir = tempfile::tempdir().unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_idh-relief"))
        .args(["keygen", "--operation"])
        .arg(dir.path())
        .env("IDH_RELIEF_PASSPHRASE", "correct horse")
        .output()
        .expect("binary runs");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(dir.path().join("private.key").exists());
    let op = idh_relief::operation::Operation::open(dir.path()).unwrap();
    assert!(idh_relief::keys::unlock(&op, "correct horse").is_ok());
    assert!(String::from_utf8_lossy(&out.stdout).contains(&op.settings.public_key_b64.unwrap()));
}

#[test]
fn make_card_writes_pdf() {
    let dir = tempfile::tempdir().unwrap();
    let bin = env!("CARGO_BIN_EXE_idh-relief");
    let ok = Command::new(bin)
        .args(["keygen", "--operation"])
        .arg(dir.path())
        .env("IDH_RELIEF_PASSPHRASE", "correct horse")
        .status()
        .unwrap();
    assert!(ok.success());
    let record = dir.path().join("record.json");
    std::fs::write(
        &record,
        r#"{"Household":{"location_hint":"Block C","members":[{"name":"Omar","group":"Child"}],"needs":5}}"#,
    )
    .unwrap();
    let out_pdf = dir.path().join("card.pdf");
    let out = Command::new(bin)
        .args(["make-card", "--operation"])
        .arg(dir.path())
        .arg("--record")
        .arg(&record)
        .arg("--out")
        .arg(&out_pdf)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(std::fs::read(&out_pdf).unwrap().starts_with(b"%PDF"));
    assert!(String::from_utf8_lossy(&out.stdout).contains("H-"));
}

#[test]
fn read_prints_the_record_after_unlock() {
    let dir = tempfile::tempdir().unwrap();
    let bin = env!("CARGO_BIN_EXE_idh-relief");
    let run = |args: &[&str]| {
        Command::new(bin)
            .args(args)
            .env("IDH_RELIEF_PASSPHRASE", "correct horse")
            .output()
            .unwrap()
    };
    let op = dir.path().to_str().unwrap();
    assert!(run(&["keygen", "--operation", op]).status.success());
    let operation = idh_relief::operation::Operation::open(dir.path()).unwrap();
    let pk = idh_relief::keys::public_key(&operation).unwrap().unwrap();
    let record = idh_relief::card::Record::Person(idh_relief::card::PersonRecord {
        card_id: 1,
        name: "Yusuf".into(),
        ..Default::default()
    });
    let face = image::RgbImage::from_pixel(64, 64, image::Rgb([90, 120, 60]));
    let card = idh_relief::card::build_card(
        record,
        Some((&face, idh_relief::card::ImageKind::Portrait)),
        idh_relief::card::Tier::Standard,
        &pk,
    )
    .unwrap()
    .card;
    let pic = card.matrix.render(&idh_smc::RenderOptions::default());
    let photo = dir.path().join("card.png");
    image::GrayImage::from_raw(pic.width, pic.height, pic.data)
        .unwrap()
        .save(&photo)
        .unwrap();
    let out = run(&["read", "--operation", op, photo.to_str().unwrap()]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let printed: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(printed["Person"]["name"], "Yusuf");
    // The image's size, not thousands of lines of its bytes.
    let packed = printed["Person"]["image"]["packed"].as_str().unwrap();
    assert!(packed.ends_with(" bytes"), "{packed}");
    let out = run(&["scan", "--operation", op, photo.to_str().unwrap()]);
    assert!(String::from_utf8_lossy(&out.stdout).contains("1 card(s) found"));
}

#[test]
fn lab_prints_report() {
    let dir = tempfile::tempdir().unwrap();
    let params = dir.path().join("lab.json");
    std::fs::write(
        &params,
        r#"{"input":{"bytes_b64":"aGVsbG8="},"version":null,"ecc":"H","distortion":{"tilt_deg":20},"seed":3}"#,
    )
    .unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_idh-relief"))
        .arg("lab")
        .arg(&params)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let report: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(report["bit_exact"], true);
    assert_eq!(report["ecc"], "H");
}

#[test]
fn new_operation_is_named_after_its_folder() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("flood-2026");
    let ok = Command::new(env!("CARGO_BIN_EXE_idh-relief"))
        .args(["keygen", "--operation"])
        .arg(&folder)
        .env("IDH_RELIEF_PASSPHRASE", "correct horse")
        .status()
        .unwrap();
    assert!(ok.success());
    let op = idh_relief::operation::Operation::open(&folder).unwrap();
    assert_eq!(op.settings.name, "flood-2026");
}
