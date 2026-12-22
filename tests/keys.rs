use idh_relief::Error;
use idh_relief::crypto;
use idh_relief::keys::{create_keys, export_public, import_public, unlock};
use idh_relief::operation::Operation;

fn op() -> (tempfile::TempDir, Operation) {
    let dir = tempfile::tempdir().unwrap();
    let op = Operation::create(dir.path(), "Test", "Clinic 3").unwrap();
    (dir, op)
}

#[test]
fn create_unlock_round_trip() {
    let (_d, mut op) = op();
    let pk = create_keys(&mut op, "correct horse").unwrap();
    assert_eq!(
        Operation::open(&op.root).unwrap().settings.public_key_b64,
        Some(pk.to_b64())
    );
    let keys = unlock(&op, "correct horse").unwrap();
    assert_eq!(keys.public, pk);
    assert_eq!(keys.open(&crypto::seal(&pk, b"card")).unwrap(), b"card");
    assert!(
        create_keys(&mut op, "again").is_err(),
        "keys are never replaced"
    );
}

#[test]
fn wrong_passphrase_is_bad_passphrase() {
    let (_d, mut op) = op();
    create_keys(&mut op, "correct horse").unwrap();
    assert!(matches!(
        unlock(&op, "wrong horse"),
        Err(Error::BadPassphrase)
    ));
    assert!(matches!(unlock(&op, ""), Err(Error::InvalidInput(_))));
}

#[test]
fn unlock_without_keys_is_not_found() {
    let (_d, op) = op();
    assert!(matches!(unlock(&op, "anything"), Err(Error::NotFound(_))));
}

#[test]
fn private_key_file_has_no_raw_secret() {
    let (_d, mut op) = op();
    create_keys(&mut op, "correct horse").unwrap();
    let file = std::fs::read(op.root.join("private.key")).unwrap();
    assert!(file.starts_with(b"age-encryption.org/v1"));
    // The public key's bytes are derived from the secret; neither raw form appears.
    let pk_text = op.settings.public_key_b64.clone().unwrap();
    assert!(!String::from_utf8_lossy(&file).contains(&pk_text));
}

#[test]
fn import_export_public_round_trip() {
    let (_d, mut issuer) = op();
    let pk = create_keys(&mut issuer, "password1").unwrap();
    let file = issuer.root.join("idh-relief-public.key");
    export_public(&issuer, &file).unwrap();

    let (_d2, mut other) = op();
    import_public(&mut other, &file).unwrap();
    assert_eq!(other.settings.public_key_b64, Some(pk.to_b64()));
    assert!(
        matches!(unlock(&other, "password1"), Err(Error::NotFound(_))),
        "no private key copied"
    );
    assert!(
        create_keys(&mut other, "password1").is_err(),
        "imported key isn't replaced"
    );

    let bad = other.root.join("bad.key");
    std::fs::write(&bad, "hello\nAAAA\n").unwrap();
    assert!(import_public(&mut other, &bad).is_err());
}

/// `keygen` waits for the passphrase; what the app saves meanwhile must stay.
#[test]
fn create_keys_keeps_settings_saved_meanwhile() {
    let (_d, mut waiting) = op();
    let mut app = Operation::open(&waiting.root).unwrap();
    app.settings.issuer = "Clinic 9".into();
    app.save().unwrap();
    let pk = create_keys(&mut waiting, "correct horse").unwrap();
    let saved = Operation::open(&waiting.root).unwrap().settings;
    assert_eq!(saved.issuer, "Clinic 9");
    assert_eq!(saved.public_key_b64, Some(pk.to_b64()));
}

#[test]
fn create_keys_keeps_a_public_key_imported_meanwhile() {
    let (_d, mut main) = op();
    create_keys(&mut main, "correct horse").unwrap();
    let file = main.root.join("public.key");
    export_public(&main, &file).unwrap();

    let (_d2, mut waiting) = op();
    let mut app = Operation::open(&waiting.root).unwrap();
    import_public(&mut app, &file).unwrap();
    assert!(create_keys(&mut waiting, "correct horse").is_err());
    let saved = Operation::open(&waiting.root).unwrap().settings;
    assert_eq!(saved.public_key_b64, main.settings.public_key_b64);
    assert!(!waiting.root.join("private.key").exists());
}
