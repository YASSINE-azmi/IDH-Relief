# Architecture

One package, `idh-relief`: all logic in the library (`src/lib.rs`), a thin binary (`src/main.rs`).

| Module | Role | Status |
|---|---|---|
| `error` | `Error` and `Result` | done |
| `cli` | command-line arguments (`serve`, `keygen`, `make-card`, `scan`, `read`, `lab`) | `serve` and `keygen` done; the rest are stubs |
| `operation` | the operation folder and its `operation.json` (written atomically) | done |
| `crypto` | sealed boxes (X25519 + XSalsa20-Poly1305, 48 bytes of overhead) via `crypto_box` | done |
| `keys` | the keypair; `private.key` is the secret key encrypted with the passphrase (age, scrypt); public key export and import | done |
| `server` | `axum` on `127.0.0.1`: Host-header allow-list, per-launch token on `/api/*`, security headers, embedded web assets, operation and key endpoints | done |

## Storage

An *operation folder* holds one deployment: `operation.json` (name, issuer label, public key), `private.key` (passphrase-encrypted), `cards/` (sealed scanned cards) and `issued/` (ids and issue times of cards made here, nothing personal).

## Local server

`serve` binds `127.0.0.1:<port>` and prints a launch URL whose fragment carries a random per-launch token (32 bytes, base64url). The page keeps the token for the tab and sends it as `X-Relief-Token` on every `/api/*` call; downloads go through `fetch`, so they carry it too. Every request must name this server in its `Host` header (which blocks DNS rebinding). Responses carry no CORS headers and a strict Content Security Policy. Slow key work (scrypt) runs on blocking threads. The unlocked secret key lives only in memory and is dropped on lock or exit.
