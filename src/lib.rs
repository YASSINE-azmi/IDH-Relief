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
pub mod operation;
pub mod pdf;
pub mod server;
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
        Some(cli::Command::Scan { .. } | cli::Command::Read { .. } | cli::Command::Lab { .. }) => {
            Err(not_yet())
        }
    }
}

/// Opens the operation in `folder`, creating it there if it doesn't exist,
/// and serves it until the process stops.
fn serve(folder: &std::path::Path, port: u16, open_browser: bool) -> Result<()> {
    let op = open_or_create(folder)?;
    tokio::runtime::Runtime::new()?.block_on(server::serve(op, port, open_browser))
}

/// Creates the operation's keys, reading the passphrase from the
/// `IDH_RELIEF_PASSPHRASE` environment variable or the first line of stdin.
fn keygen(folder: &std::path::Path) -> Result<()> {
    let mut op = open_or_create(folder)?;
    let passphrase = match std::env::var("IDH_RELIEF_PASSPHRASE") {
        Ok(p) => p,
        Err(_) => {
            eprintln!(
                "Passphrase for the private key, at least 8 characters (typed text is shown; it can't be recovered if lost):"
            );
            let mut line = String::new();
            std::io::stdin().read_line(&mut line)?;
            line.trim_end_matches(['\r', '\n']).to_owned()
        }
    };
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

fn open_or_create(folder: &std::path::Path) -> Result<operation::Operation> {
    match operation::Operation::open(folder) {
        Err(Error::NotFound(_)) => {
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

fn not_yet() -> Error {
    Error::InvalidInput("not implemented yet".into())
}
