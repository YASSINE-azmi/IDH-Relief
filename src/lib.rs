//! IDH Relief Cards, Phase 1 of the IDH Relief suite: relief teams, field
//! clinics and shelters make encrypted, print-ready cards that carry
//! structured records and one exact image, and read them back offline from a
//! photo or a webcam.
//!
//! The cards are matrix codes from the [`idh_smc`] crate. Everything runs on
//! one laptop: a local web interface on `127.0.0.1`, no network use, and no
//! personal data written to disk in plaintext.
#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod card;
pub mod cli;
pub mod crypto;
mod error;
pub mod keys;
pub mod lab;
pub mod operation;
pub mod pdf;
pub mod scan;
pub mod server;
pub mod store;
pub mod studio;

pub use error::{Error, Result};

/// Runs one command.
///
/// # Errors
///
/// Whatever the command fails with; see [`Error`].
pub fn run(args: cli::Args) -> Result<()> {
    match args.command {
        None => serve(".".as_ref(), 7878, true),
        Some(cli::Command::Serve {
            operation,
            port,
            no_browser,
        }) => serve(&operation, port, !no_browser),
        Some(cli::Command::Keygen { operation }) => keygen(&operation),
        Some(cli::Command::MakeCard {
            operation,
            record,
            image,
            tier,
            out,
        }) => make_card_cmd(&operation, &record, image.as_deref(), &tier, &out),
        Some(cli::Command::Scan { operation, photos }) => scan_cmd(&operation, &photos),
        Some(cli::Command::Read { operation, photo }) => read_cmd(&operation, &photo),
        Some(cli::Command::Lab { params }) => lab_cmd(&params),
    }
}

/// Opens the operation in `folder`, creating it there if it doesn't exist,
/// and serves it until the process stops.
fn serve(folder: &std::path::Path, port: u16, open_browser: bool) -> Result<()> {
    let op = open_or_create(folder)?;
    tokio::runtime::Runtime::new()?.block_on(server::serve(op, port, open_browser))
}

/// The passphrase from `IDH_RELIEF_PASSPHRASE`, or the first line of stdin
/// after printing `prompt`.
fn read_passphrase(prompt: &str) -> Result<String> {
    if let Ok(p) = std::env::var("IDH_RELIEF_PASSPHRASE") {
        return Ok(p);
    }
    eprintln!("{prompt} (typed text is shown):");
    let mut line = String::new();
    std::io::stdin().read_line(&mut line)?;
    Ok(line.trim_end_matches(['\r', '\n']).to_owned())
}

/// Creates the operation's keys, reading the passphrase from the
/// `IDH_RELIEF_PASSPHRASE` environment variable or the first line of stdin.
fn keygen(folder: &std::path::Path) -> Result<()> {
    let mut op = open_or_create(folder)?;
    let passphrase = read_passphrase(
        "Passphrase for the private key, at least 8 characters; it can't be recovered if lost",
    )?;
    let pk = keys::create_keys(&mut op, &passphrase)?;
    println!("Keys created. Public key: {}", pk.to_b64());
    Ok(())
}

/// Makes a card PDF from a record JSON file (`{"Person": {...}}` or
/// `{"Household": {...}}`) and an optional image.
fn make_card_cmd(
    folder: &std::path::Path,
    record: &std::path::Path,
    image: Option<&std::path::Path>,
    tier: &str,
    out: &std::path::Path,
) -> Result<()> {
    let op = operation::Operation::open(folder)?;
    let record: card::Record = serde_json::from_str(&std::fs::read_to_string(record)?)
        .map_err(|e| Error::InvalidInput(format!("{}: {e}", record.display())))?;
    let tier = match tier {
        "standard" => card::Tier::Standard,
        "full" => card::Tier::Full,
        other => {
            return Err(Error::InvalidInput(format!(
                "unknown tier {other}; use standard or full"
            )));
        }
    };
    let image = image
        .map(|p| studio::load_image(&std::fs::read(p)?))
        .transpose()?;
    // The CLI stores portraits; medical images go through the web interface.
    let kind = card::ImageKind::Portrait;
    let made = studio::make_card(&op, record, image.as_ref().map(|i| (i, kind)), tier)?;
    std::fs::write(out, &made.pdf)?;
    let r = &made.result;
    println!(
        "{} → {} (version {}{})",
        r.card.short_id,
        out.display(),
        r.card.version,
        r.image_side
            .map_or(String::new(), |s| format!(", image {s}×{s} px"))
    );
    if let Some(s) = r.suggestion {
        println!("The image didn't fit: {s:?}");
    }
    Ok(())
}

/// Scans photos into the operation's scanned-card list and prints a summary.
fn scan_cmd(folder: &std::path::Path, photos: &[std::path::PathBuf]) -> Result<()> {
    let op = operation::Operation::open(folder)?;
    let summary = scan::scan_files(photos);
    let store = store::CardStore::new(&op);
    for (found, photo) in summary.found.iter().zip(&summary.found_from) {
        store.add(found, store::Source::Photo(photo.clone()))?;
    }
    println!(
        "{} photo(s): {} card(s) found, {} failure(s)",
        summary.photos,
        summary.found.len(),
        summary.failures.len()
    );
    for f in &summary.found {
        println!(
            "  {:?} card, {:?} tier, version {}",
            f.envelope.kind, f.envelope.tier, f.version
        );
    }
    for (photo, why) in &summary.failures {
        println!("  {photo}: {why}");
    }
    Ok(())
}

/// Reads the first card in a photo, unlocks the keys and prints the record
/// as JSON, with the size of its image instead of the image (to the terminal
/// only; nothing is written to disk).
fn read_cmd(folder: &std::path::Path, photo: &std::path::Path) -> Result<()> {
    let op = operation::Operation::open(folder)?;
    let mut why = "no code found".to_owned();
    let found = scan::decode_photo_bytes(&std::fs::read(photo)?)?
        .into_iter()
        .find_map(|r| r.map_err(|e| why = e).ok())
        .ok_or_else(|| {
            Error::NotFound(format!("an IDH Relief card in {}: {why}", photo.display()))
        })?;
    let unlocked = keys::unlock(&op, &read_passphrase("Passphrase")?)?;
    let record = card::Record::from_bytes(&unlocked.open(&found.envelope.sealed)?)?;
    let mut json = serde_json::to_value(&record).map_err(|e| Error::InvalidInput(e.to_string()))?;
    if let Some(image) = record.image() {
        let body = match record {
            card::Record::Person(_) => "Person",
            card::Record::Household(_) => "Household",
        };
        json[body]["image"]["packed"] = format!("{} bytes", image.packed.len()).into();
    }
    println!("{json:#}");
    Ok(())
}

/// Runs one lab trial and prints its report as JSON.
fn lab_cmd(params: &std::path::Path) -> Result<()> {
    let p: lab::LabParams = serde_json::from_str(&std::fs::read_to_string(params)?)
        .map_err(|e| Error::InvalidInput(format!("{}: {e}", params.display())))?;
    let json = serde_json::to_string_pretty(&lab::run(&p)?)
        .map_err(|e| Error::InvalidInput(e.to_string()))?;
    println!("{json}");
    Ok(())
}

fn open_or_create(folder: &std::path::Path) -> Result<operation::Operation> {
    match operation::Operation::open(folder) {
        Err(Error::NotFound(_)) => {
            std::fs::create_dir_all(folder)?; // a missing folder has no full path to name it by
            let name = std::fs::canonicalize(folder)
                .ok()
                .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
                .unwrap_or_else(|| "Operation".into());
            let op = operation::Operation::create(folder, &name, "")?;
            eprintln!("Created a new operation in {}", folder.display());
            Ok(op)
        }
        other => other,
    }
}
