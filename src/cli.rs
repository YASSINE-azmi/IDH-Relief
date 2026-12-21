//! Command-line arguments.

use clap::{Parser, Subcommand};
use std::path::PathBuf;

/// IDH Relief Cards: encrypted field cards, printed and read back offline.
#[derive(Debug, Parser)]
#[command(version, about)]
pub struct Args {
    /// What to do; with none, starts the local web interface.
    #[command(subcommand)]
    pub command: Option<Command>,
}

/// The subcommands.
#[derive(Debug, Subcommand)]
pub enum Command {
    /// Start the local web interface (the default).
    Serve {
        /// Operation folder.
        #[arg(long, default_value = ".")]
        operation: PathBuf,
        /// Port on 127.0.0.1.
        #[arg(long, default_value_t = 7878)]
        port: u16,
        /// Don't open the browser.
        #[arg(long)]
        no_browser: bool,
    },
    /// Create the operation's keypair, protected by a passphrase.
    Keygen {
        /// Operation folder.
        #[arg(long, default_value = ".")]
        operation: PathBuf,
    },
    /// Make a print-ready card PDF from a record.
    MakeCard {
        /// Operation folder.
        #[arg(long, default_value = ".")]
        operation: PathBuf,
        /// Record JSON file.
        #[arg(long)]
        record: PathBuf,
        /// Optional image (portrait or medical).
        #[arg(long)]
        image: Option<PathBuf>,
        /// Card tier: standard or full.
        #[arg(long, default_value = "standard")]
        tier: String,
        /// Output PDF.
        #[arg(long)]
        out: PathBuf,
    },
    /// Scan photos of cards into the scanned-card list.
    Scan {
        /// Operation folder.
        #[arg(long, default_value = ".")]
        operation: PathBuf,
        /// Photos to scan.
        #[arg(required = true)]
        photos: Vec<PathBuf>,
    },
    /// Read one card from a photo and print it as JSON.
    Read {
        /// Operation folder.
        #[arg(long, default_value = ".")]
        operation: PathBuf,
        /// The photo.
        photo: PathBuf,
    },
    /// Run a robustness lab trial from a parameters file.
    Lab {
        /// Lab parameters JSON file.
        params: PathBuf,
    },
}
