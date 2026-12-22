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
