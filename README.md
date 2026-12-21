# IDH Relief

An offline disaster-response suite built on the [`idh-smc`](https://github.com/YASSINE-azmi/IDH-SMC) matrix-code crate.

**Phase 1 — v0.1.0: IDH Relief Cards** (in development). Relief teams, field clinics and shelters create encrypted, print-ready cards — identity, medical, triage and household — that carry structured records and one exact lossless image (a portrait or a medical image), and read them back offline from a photo or a webcam, even when the card is tilted, badly lit or partly damaged.

**Phase 2 — v0.2.0: IDH Relief Aerial** (planned): single-sheet banner codes on roofs and tents, drone-photo geolocation and an offline rescue map. The field cards are the data layer Phase 2 builds on.

- **Offline:** one laptop, a local web interface on `127.0.0.1`, no network use.
- **Private:** every card is sealed to the operation's public key; the private key stays on the laptop, protected by a passphrase; nothing personal is written to disk in plaintext.

## Documentation

- [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) — how the app is organized
- [`docs/DECISIONS.md`](docs/DECISIONS.md) — engineering decisions
- [`CONTRIBUTING.md`](CONTRIBUTING.md) — how to build, test and contribute

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE) or <http://www.apache.org/licenses/LICENSE-2.0>)
- MIT license ([LICENSE-MIT](LICENSE-MIT) or <http://opensource.org/licenses/MIT>)

at your option.

### Contribution

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in the work by you, as defined in the Apache-2.0 license, shall be dual licensed as above, without any additional terms or conditions.
