# Changelog

All notable changes to this project are documented here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project uses [Semantic Versioning](https://semver.org/).

## [Unreleased]

## [0.1.1] - 2026-12-25

### Added

- A Windows program to download, so Rust is only needed to build from source.

### Changed

- The app uses `idh-smc` 0.1 from crates.io, whose decoder follows bent paper to the edge of the code. One repository is enough to build it.

### Fixed

- Cards printed on slightly bent paper, and slightly blurred photos, are read more often.

## [0.1.0] - 2026-12-22

### Added

- Operations: one folder per deployment, with a passphrase-protected keypair, and public key export and import for laptops that only issue cards.
- Person and household cards, sealed to the operation's public key, with one lossless portrait or medical image.
- Print-ready PDFs (A5 or A4) with the code, a short id, the issuer and a triage color band; no personal data in readable form.
- Scanning from photos and the webcam, and a scanned-card list that stays sealed on disk and flags different cards with the same id and issue time.
- A robustness lab with simulated damage and sweeps.
- A local web interface on `127.0.0.1`, and the commands `serve`, `keygen`, `make-card`, `scan`, `read` and `lab`.
