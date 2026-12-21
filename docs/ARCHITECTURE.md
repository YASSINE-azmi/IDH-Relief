# Architecture

One package, `idh-relief`: all logic in the library (`src/lib.rs`), a thin binary (`src/main.rs`).

| Module | Role | Status |
|---|---|---|
| `error` | `Error` and `Result` | done |
| `cli` | command-line arguments (`serve`, `keygen`, `make-card`, `scan`, `read`, `lab`) | done (commands are stubs) |

## Storage

An *operation folder* holds one deployment: `operation.json` (name, issuer label, public key), `private.key` (passphrase-encrypted), `cards/` (sealed scanned cards) and `issued/` (ids and issue times of cards made here, nothing personal).
