# Architecture

One package, `idh-relief`: all logic in the library (`src/lib.rs`), a thin binary (`src/main.rs`).

| Module | Role | Status |
|---|---|---|
| `error` | `Error` and `Result` | done |
| `cli` | command-line arguments (`serve`, `keygen`, `make-card`, `scan`, `read`, `lab`) | done |
| `operation` | the operation folder and its `operation.json` (written atomically) | done |
| `crypto` | sealed boxes (X25519 + XSalsa20-Poly1305, 48 bytes of overhead) via `crypto_box` | done |
| `keys` | the keypair; `private.key` is the secret key encrypted with the passphrase (age, scrypt); public key export and import | done |
| `card` | person and household records (`postcard`), the `IDHR` envelope with a reserved signature slot, tiers, short ids, image auto-fit and card building | done |
| `pdf` | one-page print PDFs: the code as its module grid at 0.55–0.65 mm, short id, type, issuer, triage band | done |
| `studio` | making a card end to end, and decoding uploaded images within size limits | done |
| `scan` | reading cards from photos (in parallel) and webcam frames | done |
| `store` | the scanned-card list: sealed files, merge rules, damaged-file reports | done |
| `lab` | robustness trials: encode, simulate a damaged photo, decode, compare bit for bit; sweeps over one damage value | done |
| `server` | `axum` on `127.0.0.1`: Host-header allow-list, per-launch token on `/api/*`, security headers, embedded web assets; endpoints for the operation, keys, cards, scanning and the lab | done |

## Storage

An *operation folder* holds one deployment: `operation.json` (name, issuer label, public key), `private.key` (passphrase-encrypted), `cards/` (sealed scanned cards) and `issued/` (ids and issue times of cards made here, nothing personal).

## Local server

`serve` binds `127.0.0.1:<port>` and prints a launch URL whose fragment carries a random per-launch token (32 bytes, base64url). The page keeps the token for the tab and sends it as `X-Relief-Token` on every `/api/*` call; downloads go through `fetch`, so they carry it too. Every request must name this server in its `Host` header (which blocks DNS rebinding). Responses carry no CORS headers and a strict Content Security Policy. Slow key work (scrypt) runs on blocking threads. The unlocked secret key lives only in memory and is dropped on lock or exit.

## Cards

A card's code holds the envelope `IDHR · version · kind · tier · flags · signer id · sealed record · [signature]`. The record is serialized with `postcard` and sealed to the operation's public key. Building a card fits the image into the room the tier leaves (Standard: RGB 64 → 56 → 48 px up to version 65 at ECC Medium; Full: up to version 80 at ECC Quartile, medical images in grayscale 96 → 80 → 64 px), and suggests the Full tier when a Standard portrait doesn't fit at 48 px. PDFs are kept in memory for the session; `issued/index.json` lists ids, kinds, tiers and times only.

## Scanning

Photos and webcam frames go to the server as image files, are decoded within the same size limits as card images, and every IDH Relief card found is stored as its sealed envelope in `cards/`, named by the envelope's SHA-256. The list is read and merged in memory after unlock: the newest version of a card is current and older ones are its history; two different cards with the same id and issue time, or household positions more than 100 m apart, are shown as conflicts.

## Lab

The lab never encrypts or stores anything; it is for test data. One trial encodes the input, runs `idh_smc::simulate::photograph` with the chosen damage, decodes the photo, and calls the result bit-exact only when the SHA-256 of the output equals the input's. A sweep runs as a background job (at most 500 trials in total, in parallel) that the page polls and can cancel. The JSON shapes and the page modules in `web/shared/` are the ones of the `idh-smc` browser demo; `tests/data/lab_report_wasm.json` is a report from that demo, and a test compares the app's report with it.
