//! SpectrumDeck's library files (D-038): `index.bin` (games and releases) and `artwork.bin` (covers), version 1.1.
//! The layout follows SpectrumDeck's `tools/catalog.py`; the bytes are checked against its synthetic fixtures.
//! Reading is defensive: anything this crate does not fully understand is refused, never guessed.

pub mod artwork;
pub mod backend;
pub mod catalog;
pub mod controls;
pub mod convert;
pub mod cover;
pub mod curated;
pub mod ids;
pub mod publish;
pub mod screen;

pub use backend::SpectrumLibrary;

use std::fmt;

/// Why bytes could not be read, or a library could not be written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error(pub String);

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

pub type Result<T> = std::result::Result<T, Error>;

pub(crate) fn require(condition: bool, message: &str) -> Result<()> {
    if condition {
        Ok(())
    } else {
        Err(Error(message.into()))
    }
}

/// Largest file the device reader accepts.
pub const MAX_BYTES: usize = 64 * 1024 * 1024;

pub(crate) fn u16_at(data: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([data[at], data[at + 1]])
}

pub(crate) fn u32_at(data: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([data[at], data[at + 1], data[at + 2], data[at + 3]])
}

pub(crate) fn put16(out: &mut Vec<u8>, v: u16) {
    out.extend_from_slice(&v.to_le_bytes());
}

pub(crate) fn put32(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_le_bytes());
}
