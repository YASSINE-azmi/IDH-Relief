//! The app's error type.

use std::fmt;

/// Everything that can go wrong in IDH Relief.
#[derive(Debug)]
pub enum Error {
    /// Reading or writing a file failed.
    Io(std::io::Error),
    /// Encryption or decryption failed; the text says which step.
    Crypto(&'static str),
    /// The private key is locked: unlock it with the passphrase first.
    Locked,
    /// The passphrase does not open the private key.
    BadPassphrase,
    /// Encoding or decoding a matrix code failed.
    Codec(idh_smc::Error),
    /// The input is invalid; the text explains why.
    InvalidInput(String),
    /// Something the request names does not exist.
    NotFound(String),
    /// The code decoded, but it is not an IDH Relief card.
    NotACard,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "file error: {e}"),
            Self::Crypto(what) => write!(f, "crypto error: {what}"),
            Self::Locked => f.write_str("the private key is locked"),
            Self::BadPassphrase => f.write_str("bad passphrase"),
            Self::Codec(e) => write!(f, "code error: {e}"),
            Self::InvalidInput(why) => write!(f, "invalid input: {why}"),
            Self::NotFound(what) => write!(f, "not found: {what}"),
            Self::NotACard => f.write_str("not an IDH Relief card"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(e) => Some(e),
            Self::Codec(e) => Some(e),
            _ => None,
        }
    }
}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}

impl From<idh_smc::Error> for Error {
    fn from(e: idh_smc::Error) -> Self {
        Self::Codec(e)
    }
}

/// A result with the app's [`Error`].
pub type Result<T> = std::result::Result<T, Error>;
