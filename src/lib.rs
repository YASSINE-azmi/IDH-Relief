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

pub mod cli;
mod error;

pub use error::{Error, Result};

/// Runs one command.
///
/// # Errors
///
/// Whatever the command fails with; see [`Error`].
pub fn run(args: cli::Args) -> Result<()> {
    match args.command {
        None | Some(cli::Command::Serve { .. }) => Err(not_yet()),
        Some(
            cli::Command::Keygen { .. }
            | cli::Command::MakeCard { .. }
            | cli::Command::Scan { .. }
            | cli::Command::Read { .. }
            | cli::Command::Lab { .. },
        ) => Err(not_yet()),
    }
}

fn not_yet() -> Error {
    Error::InvalidInput("not implemented yet".into())
}
