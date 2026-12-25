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

## D4 — Card PDFs written directly, the code embedded as its module grid (2026-12-22)

**Decision:** card PDFs are written by a small built-in writer (one page, uncompressed, the standard Helvetica font) instead of a PDF library. The code is embedded as an image with one pixel per module, which the PDF scales to the chosen module size (0.55–0.65 mm) with interpolation off. Before the PDF is written, the embedded pixels are read back and must decode to the card's payload.

**Rationale:** a scaled module grid prints every module as a sharp square at any printer resolution, and keeps a version 80 card to about 120 KB where a 600 dpi bitmap would be about 20 MB. The page needs only an image, a few lines of text and a color band, which a few dozen lines produce, and the uncompressed output lets the tests confirm that no personal data is printed.

## D5 — Uploaded images are decoded with size limits (2026-12-22)

**Decision:** uploaded portraits and medical images are decoded with limits of 8,192 pixels per side (enough for 50-megapixel phone photos of 8,160 pixels, and small enough that decoding and fitting stay well under 1 GB) and 512 MB for the decoder; larger files are refused with a clear error. The card endpoint accepts request bodies up to 17 MB, which fits a 12 MB image in base64.

**Rationale:** phone photos are large, but a crafted file could claim enormous dimensions and exhaust memory while decoding; the limits admit every real photo and stop that.

## D6 — Scanned cards stay sealed; sightings keep the photo's file name (2026-12-22)

**Decision:** each scanned card is stored in `cards/` as its sealed envelope, named by the envelope's SHA-256, with its sightings (time and source). The merge rules run in memory after unlock. A sighting records the uploaded photo's file name, but never the photo.

**Rationale:** the stored file holds nothing readable without the private key, and the same envelope scanned again only adds a sighting. File names from cameras (`IMG_0042.jpg`) help find the original photo; rename photos whose names describe a person before scanning them.

## D7 — v0.1.0 keeps the path dependency on `idh-smc` (2026-12-22)

**Decision:** `idh-smc` isn't on crates.io yet, so the app keeps depending on it by path, and is built with both repositories cloned side by side. When `idh-smc` 0.1 is published, the dependency becomes `idh-smc = { version = "0.1", features = ["simulate"] }` and the extra checkout in CI goes away (D1).

**Rationale:** the crate's first release waits for tests on photos of real prints. The app shouldn't pin an unpublished version, and a copy of the crate inside this repository would drift from the original.

## D8 — `idh-smc` from crates.io (2026-12-25)

**Decision:** the app depends on `idh-smc = "0.1"` from crates.io, and CI checks out this repository only. This replaces D1 and D7.

**Rationale:** the crate's first release passed its tests on photos of real prints, which is what D7 waited for.
