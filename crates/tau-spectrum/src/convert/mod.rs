//! Converters (D-036), written from the public format descriptions. Each takes a whole file and returns a new one;
//! the original is the caller's and is never changed.

mod csw;
mod flatten;
mod pzx;
mod scl;
mod snapshot;
pub mod tzx;
mod wav;

pub(crate) use flatten::data_blocks as tzx_data;

use crate::{Result, require};

/// Largest file a converter reads, and the largest it writes.
pub const MAX_INPUT: usize = 64 * 1024 * 1024;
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
    run: fn(&[u8]) -> Result<Option<Converted>>,
}

/// What a converter made of one file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Converted {
    pub bytes: Vec<u8>,
    pub extension: &'static str,
    /// How much of this file survived, which may be less than the converter usually keeps.
    pub fidelity: Fidelity,
}

fn made(bytes: Vec<u8>, extension: &'static str, fidelity: Fidelity) -> Result<Option<Converted>> {
    Ok(Some(Converted {
        bytes,
        extension,
        fidelity,
    }))
}

pub const CONVERTERS: &[Converter] = &[
    Converter {
        id: "tzx-flatten",
        from: "tzx",
        to: "tzx",
        fidelity: Fidelity::Lossless,
        default_on: true,
        summary: "Tapes the core's player would trip over are rewritten so it can play them.",
        run: |input| match flatten::flatten(input)? {
            Some((bytes, fidelity)) => made(bytes, "tzx", fidelity),
            None => Ok(None),
        },
    },
    Converter {
        id: "pzx-tzx",
        from: "pzx",
        to: "tzx",
        fidelity: Fidelity::Lossless,
        default_on: true,
        summary: "PZX tapes become TZX, which the core can start.",
        run: |input| made(pzx::to_tzx(input)?, "tzx", Fidelity::Lossless),
    },
    Converter {
        id: "csw-tzx",
        from: "csw",
        to: "tzx",
        fidelity: Fidelity::Lossless,
        default_on: true,
        summary: "CSW recordings become TZX with the same pulse timings.",
        run: |input| made(csw::to_tzx(input)?, "tzx", Fidelity::Lossless),
    },
    Converter {
        id: "scl-trd",
        from: "scl",
        to: "trd",
        fidelity: Fidelity::Lossless,
        default_on: true,
        summary: "SCL disks become TRD. The core cannot start disks from its library yet.",
        run: |input| made(scl::to_trd(input)?, "trd", Fidelity::Lossless),
    },
    Converter {
        id: "szx-z80",
        from: "szx",
        to: "z80",
        fidelity: Fidelity::Lossy,
        default_on: true,
        summary: "SZX snapshots become Z80. Some machine state is left behind.",
        run: |input| made(snapshot::szx_to_z80(input)?, "z80", Fidelity::Lossy),
    },
    Converter {
        id: "rzx-z80",
        from: "rzx",
        to: "z80",
        fidelity: Fidelity::Lossy,
        default_on: true,
        summary: "RZX replays keep the snapshot they start from. The replay itself is left behind.",
        run: |input| {
            let (bytes, extension) = snapshot::from_rzx(input)?;
            made(bytes, extension, Fidelity::Lossy)
        },
    },
    Converter {
        id: "wav-tzx",
        from: "wav",
        to: "tzx",
        fidelity: Fidelity::NeedsReview,
        default_on: true,
        summary: "WAV recordings of tapes become TZX. This is a best guess that may not load.",
        run: |input| made(wav::to_tzx(input)?, "tzx", Fidelity::NeedsReview),
    },
];

pub fn converter(id: &str) -> Option<&'static Converter> {
    CONVERTERS.iter().find(|c| c.id == id)
}

impl Converter {
    /// `None` when this file needs no conversion.
    pub fn convert(&self, input: &[u8]) -> Result<Option<Converted>> {
        require(
            !input.is_empty() && input.len() <= MAX_INPUT,
            "file too large to convert",
        )?;
        let Some(output) = (self.run)(input)? else {
            return Ok(None);
        };
        require(
            output.bytes.len() <= MAX_OUTPUT,
            "the converted file would be too large",
        )?;
        Ok(Some(output))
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

    pub(crate) fn rest(&self) -> &'a [u8] {
        self.data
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
