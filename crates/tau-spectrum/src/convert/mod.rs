//! Converters (D-036), written from the public format descriptions. Each takes a whole file and returns a new one;
//! the original is the caller's and is never changed.

mod csw;
mod pzx;
mod scl;
pub mod tzx;

use crate::{Result, require};

/// Largest file a converter reads, and the largest it writes.
pub const MAX_INPUT: usize = 32 * 1024 * 1024;
pub const MAX_OUTPUT: usize = 64 * 1024 * 1024;

/// How much of the original survives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fidelity {
    /// Everything the machine would see.
    Lossless,
    /// Something is left behind.
    Lossy,
    /// Reconstructed by judgement; it may not load.
    NeedsReview,
}

impl Fidelity {
    pub fn name(self) -> &'static str {
        match self {
            Self::Lossless => "lossless",
            Self::Lossy => "lossy",
            Self::NeedsReview => "needs_review",
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Converter {
    pub id: &'static str,
    /// Lower-case extensions.
    pub from: &'static str,
    pub to: &'static str,
    pub fidelity: Fidelity,
    /// Used unless the user turns it off.
    pub default_on: bool,
    pub summary: &'static str,
    run: fn(&[u8]) -> Result<Vec<u8>>,
}

pub const CONVERTERS: &[Converter] = &[
    Converter {
        id: "pzx-tzx",
        from: "pzx",
        to: "tzx",
        fidelity: Fidelity::Lossless,
        default_on: true,
        summary: "PZX tapes become TZX, which the core can start.",
        run: pzx::to_tzx,
    },
    Converter {
        id: "csw-tzx",
        from: "csw",
        to: "tzx",
        fidelity: Fidelity::Lossless,
        default_on: true,
        summary: "CSW recordings become TZX with the same pulse timings.",
        run: csw::to_tzx,
    },
    Converter {
        id: "scl-trd",
        from: "scl",
        to: "trd",
        fidelity: Fidelity::Lossless,
        default_on: true,
        summary: "SCL disks become TRD. The core cannot start disks from its library yet.",
        run: scl::to_trd,
    },
];

pub fn converter(id: &str) -> Option<&'static Converter> {
    CONVERTERS.iter().find(|c| c.id == id)
}

impl Converter {
    pub fn convert(&self, input: &[u8]) -> Result<Vec<u8>> {
        require(
            !input.is_empty() && input.len() <= MAX_INPUT,
            "file too large to convert",
        )?;
        let output = (self.run)(input)?;
        require(
            output.len() <= MAX_OUTPUT,
            "the converted file would be too large",
        )?;
        Ok(output)
    }
}

/// Bounds-checked reading of little-endian fields.
pub(crate) struct Reader<'a> {
    data: &'a [u8],
}

impl<'a> Reader<'a> {
    pub(crate) fn new(data: &'a [u8]) -> Self {
        Self { data }
    }

    pub(crate) fn len(&self) -> usize {
        self.data.len()
    }

    pub(crate) fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        require(n <= self.data.len(), "the file ends too soon")?;
        let (head, tail) = self.data.split_at(n);
        self.data = tail;
        Ok(head)
    }

    pub(crate) fn u8(&mut self) -> Result<u8> {
        Ok(self.take(1)?[0])
    }

    pub(crate) fn u16(&mut self) -> Result<u16> {
        let b = self.take(2)?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }

    pub(crate) fn u32(&mut self) -> Result<u32> {
        let b = self.take(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }
}
