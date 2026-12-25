# IDH Relief Cards

Phase 1 of the IDH Relief offline disaster-response suite.

Relief teams, field clinics and shelters make encrypted, print-ready cards that carry structured records (identity, medical, triage, household) and one exact, lossless image, and read them back offline from a photo or a webcam, even when the card is tilted, badly lit or partly damaged. The cards are matrix codes from the [`idh-smc`](https://github.com/YASSINE-azmi/IDH-SMC) crate.

![The Cards tab with a new person card](docs/images/cards.png)

- **Offline:** one laptop, a local web interface on `127.0.0.1`, no network use.
- **Private:** every card is sealed to the operation's public key. The private key stays on the laptop, protected by a passphrase, and nothing personal is written to disk in plaintext.
- **Exact:** the stored image comes back bit for bit, or the card is reported as unreadable.
- **Testable:** a built-in lab shows how much tilt, blur, noise or dirt a code survives.

## Install

**Windows (64-bit):** download the zip file from the [latest release](https://github.com/YASSINE-azmi/IDH-Relief/releases/latest), extract it, open PowerShell in that folder and use `.\idh-relief.exe` in place of `idh-relief` below. The program isn't code-signed, so Windows may show a warning the first time.

**From source, on Windows, Linux or macOS:** you need [Rust](https://rustup.rs) 1.85 or newer.

```sh
git clone https://github.com/YASSINE-azmi/IDH-Relief
cd IDH-Relief
cargo install --locked --path .
```

## Quick start

```sh
idh-relief serve --operation my-operation
```

1. The browser opens. On **Operation**, enter the name and issuer and select **Save**, then choose a passphrase and create the keys. The passphrase can't be recovered.
2. On **Cards**, fill in a person or household card, make it, and download the PDF. Print it at 100 %.
3. On **Scan**, upload a photo of the printed card or hold it in front of the webcam. Unlock the keys to read it.

The [user guide](docs/USER_GUIDE.md) covers printing, photographing, several laptops, the lab and the command line.

## Known limits

- **Everything personal is encrypted.** A responder without an unlocked laptop can read only what is printed (the triage color band, short id, card type and issuer), never a name or other medical detail, until the card is scanned at a station or clinic that holds the private key.
- **Cards aren't signed yet.** Anyone with the public key can make a valid-looking card. The scanned-card list flags two different cards with the same id and issue time, but a forged card with a later time is shown as a newer version, without a warning. Sender signatures are planned for v0.2.0, and the card format has room for them.
- **The webcam suits Standard cards** and a camera with autofocus. Read Full cards from photos.
- **A card is as current as its issue time, and can't be updated.** When the facts change, make a new card and destroy the old one: the new card gets its own id, and the list shows both without linking them.
- **The printed issuer supports Western European letters only** (such as é, ñ and ü). Others, such as Turkish ş, Polish ł or non-Latin scripts, print as question marks; the sealed record keeps them.
- **Phones can't connect to the app.** Take the photo with the phone and copy it to the laptop.
- **Paper tests are few so far:** one printed set, photographed with one phone. Everything else was measured on simulated photos (tilt, blur, noise, uneven light, dirt, JPEG). Scan one printed card before relying on a batch.

## Security notes

- Records are sealed with X25519 and XSalsa20-Poly1305 (`crypto_box` sealed boxes). The private key file is encrypted with the passphrase (`age`, scrypt).
- The server accepts requests only for `127.0.0.1` or `localhost`, and every API call needs a random key made at each start.
- While the keys are unlocked, anyone at the laptop can read the cards: lock them when you step away.
- Scanned cards are stored sealed, along with the scan time and the photo's file name.
- The code has had no independent security audit.

## Roadmap

**v0.2.0, IDH Relief Aerial** (planned): single-sheet banner codes on roofs and tents, drone-photo geolocation and an offline rescue map. The field cards are the data layer it builds on.

## Documentation

- [`docs/USER_GUIDE.md`](docs/USER_GUIDE.md) — how to use the app
- [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) — how the app is organized
- [`docs/DECISIONS.md`](docs/DECISIONS.md) — engineering decisions
- [`CONTRIBUTING.md`](CONTRIBUTING.md) — how to build, test and contribute

## Credits

- **Development:** [Yassine Azmi](https://github.com/YASSINE-azmi), developer of this app
- **Research:** [Mouaad Idoufkir](https://www.linkedin.com/in/mouaad-z4/), author of the paper *Deterministic High-Density Spatial Matrix Coding: A Paradigm Shift in Offline Visual Data Storage and Physical-to-Digital Asset Preservation* ([research post on LinkedIn](https://lnkd.in/p/eUtDNQvK)), which the `idh-smc` code format in this app is based on

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE) or <http://www.apache.org/licenses/LICENSE-2.0>)
- MIT license ([LICENSE-MIT](LICENSE-MIT) or <http://opensource.org/licenses/MIT>)

at your option.

### Contribution

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in the work by you, as defined in the Apache-2.0 license, shall be dual licensed as above, without any additional terms or conditions.
