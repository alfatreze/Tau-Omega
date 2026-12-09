//! SCL (a list of TR-DOS files) to TRD (a double-sided, 80-track disk image).

use super::Reader;
use crate::{Result, require};

const SECTOR: usize = 256;
const TRACK_SECTORS: usize = 16;
const TRACKS: usize = 160;
const DISK: usize = TRACKS * TRACK_SECTORS * SECTOR;
const MAX_FILES: usize = 128;
/// The first track holds the catalogue.
const DATA_SECTORS: usize = (TRACKS - 1) * TRACK_SECTORS;
const INFO: usize = 8 * SECTOR;

pub(super) fn to_trd(input: &[u8]) -> Result<Vec<u8>> {
    require(input.len() > 13, "the file ends too soon")?;
    let (body, sum) = input.split_at(input.len() - 4);
    let sum = u32::from_le_bytes([sum[0], sum[1], sum[2], sum[3]]);
    let counted = body.iter().fold(0u32, |a, &b| a.wrapping_add(u32::from(b)));
    require(counted == sum, "SCL checksum mismatch")?;
    let mut file = Reader::new(body);
    require(file.take(8)? == b"SINCLAIR", "not an SCL file")?;
    let count = usize::from(file.u8()?);
    require(count <= MAX_FILES, "too many files for one disk")?;
    let headers = file.take(count * 14)?;
    let mut disk = vec![0; DISK];
    // The next free sector, counted from the start of the disk.
    let mut next = TRACK_SECTORS;
    for (i, header) in headers.chunks(14).enumerate() {
        let sectors = usize::from(header[13]);
        require(
            next - TRACK_SECTORS + sectors <= DATA_SECTORS,
            "the files do not fit on one disk",
        )?;
        let entry = &mut disk[i * 16..(i + 1) * 16];
        entry[..14].copy_from_slice(header);
        entry[14] = (next % TRACK_SECTORS) as u8;
        entry[15] = (next / TRACK_SECTORS) as u8;
        disk[next * SECTOR..(next + sectors) * SECTOR]
            .copy_from_slice(file.take(sectors * SECTOR)?);
        next += sectors;
    }
    require(file.len() == 0, "data after the last file")?;
    let free = DATA_SECTORS - (next - TRACK_SECTORS);
    let info = &mut disk[INFO..INFO + SECTOR];
    info[0xe1] = (next % TRACK_SECTORS) as u8;
    info[0xe2] = (next / TRACK_SECTORS) as u8;
    info[0xe3] = 0x16;
    info[0xe4] = count as u8;
    info[0xe5..0xe7].copy_from_slice(&(free as u16).to_le_bytes());
    info[0xe7] = 0x10;
    info[0xea..0xf3].fill(b' ');
    info[0xf5..0xfd].fill(b' ');
    Ok(disk)
}
