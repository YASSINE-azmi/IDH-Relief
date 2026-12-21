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
