# Engineering decisions

Each entry records a choice made while building IDH Relief and the reason for it.

## D1 — Continuous integration needs access to the crate repository (2026-12-21)

**Decision:** CI checks out `YASSINE-azmi/IDH-SMC` next to the app, because the app depends on the crate by path until it is published. While the crate repository is private, that checkout needs a repository secret `IDH_SMC_TOKEN` (a read-only token for the crate repository); without it, CI runs once the crate repository is public.

**Rationale:** a path dependency keeps the app and the crate in step during development without publishing pre-release versions; the checkout disappears when the app depends on the published crate.

## D2 — `serve` makes an operation folder where it starts (2026-12-22)

**Decision:** `idh-relief` with no arguments, or `serve` with a folder that holds no operation, creates the operation there (named after the folder) and says so on the console. `--operation <folder>` picks another folder.

**Rationale:** a field laptop should start working with one command. The folder holds only settings (no personal data) until keys and cards exist, so an accidental folder is harmless and easy to remove.

## D3 — Passphrases have at least 8 characters (2026-12-22)

**Decision:** new keys need a passphrase of at least 8 characters, enforced by the library, so the web interface and `keygen` apply the same rule.

**Rationale:** the passphrase is the only protection of the private key file; a minimum keeps out the shortest guesses without getting in the way of a memorable phrase.
