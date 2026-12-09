//! Loading screens found in tapes and snapshots.

use tau_spectrum::screen::{SCREEN_BYTES, find, render, tile};

/// Top half drawn in bright red ink on blue paper.
fn picture() -> Vec<u8> {
    let mut screen = vec![0; SCREEN_BYTES];
    screen[..2048].fill(0xff);
    screen[6144..].fill(0x40 | 1 << 3 | 2);
    screen
}

fn block(flag: u8, payload: &[u8]) -> Vec<u8> {
    let mut out = vec![flag];
    out.extend_from_slice(payload);
    out.push(out.iter().fold(0, |x, b| x ^ b));
    out
}

fn tap(blocks: &[Vec<u8>]) -> Vec<u8> {
    blocks
        .iter()
        .flat_map(|b| [(b.len() as u16).to_le_bytes().to_vec(), b.clone()].concat())
        .collect()
}

fn header(length: u16, start: u16) -> Vec<u8> {
    let mut out = vec![3];
    out.extend_from_slice(b"screen    ");
    for v in [length, start, 32768] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    block(0, &out)
}

#[test]
fn tapes_give_up_their_screen() {
    let screen = picture();
    let basic = block(0xff, &[1; 100]);
    let plain = tap(&[basic.clone(), block(0xff, &screen)]);
    assert_eq!(find(&plain, "tap"), Some(screen.clone()));
    // A longer block counts only when a header says it lands on the screen.
    let mut long = screen.clone();
    long.extend([9; 500]);
    let announced = tap(&[header(7412, 16384), block(0xff, &long)]);
    assert_eq!(find(&announced, "tap"), Some(screen.clone()));
    assert_eq!(
        find(&tap(&[header(7412, 32768), block(0xff, &long)]), "tap"),
        None
    );
    assert_eq!(find(&tap(std::slice::from_ref(&basic)), "tap"), None);
    // A loader that fills the whole memory in one block starts with the screen.
    let mut memory = screen.clone();
    memory.resize(49_152, 7);
    assert_eq!(
        find(&tap(&[basic, block(0xff, &memory)]), "tap"),
        Some(screen.clone())
    );

    let mut tzx = b"ZXTape!\x1a\x01\x14\x30\x01x\x10\0\0".to_vec();
    let data = block(0xff, &screen);
    tzx.extend((data.len() as u16).to_le_bytes());
    tzx.extend(&data);
    assert_eq!(find(&tzx, "tzx"), Some(screen));
}

#[test]
fn snapshots_hold_the_screen_in_memory() {
    let screen = picture();
    let mut sna = vec![0; 49_179];
    sna[27..27 + SCREEN_BYTES].copy_from_slice(&screen);
    assert_eq!(find(&sna, "sna"), Some(screen.clone()));

    // Version 3 with a packed page: the whole screen as runs, then the rest of the page.
    let mut z80 = vec![0; 86];
    z80[30] = 54;
    let mut page = Vec::new();
    for (value, mut count) in [(0xffu8, 2048usize), (0, 4096), (0x4a, 768), (0, 9472)] {
        while count > 0 {
            let run = count.min(255);
            page.extend([0xed, 0xed, run as u8, value]);
            count -= run;
        }
    }
    z80.extend((page.len() as u16).to_le_bytes());
    z80.push(8);
    z80.extend(page);
    assert_eq!(find(&z80, "z80"), Some(screen.clone()));

    let mut old = vec![0; 30];
    old[6] = 1;
    old.extend(&screen);
    assert_eq!(find(&old, "z80"), Some(screen));
    for cut in [0, 20, 31, 90] {
        let _ = find(&z80[..cut], "z80");
    }
}

#[test]
fn the_picture_is_drawn_as_the_machine_shows_it() {
    let rgb = render(&picture()).unwrap();
    assert_eq!(&rgb[..3], [255, 0, 0]);
    assert_eq!(&rgb[rgb.len() - 3..], [0, 0, 255]);
    // The first band holds the top third; its second stored line is the ninth row of the first character row.
    let mut one = vec![0; SCREEN_BYTES];
    one[256..256 + 32 * 8].fill(0xff);
    one[6144..].fill(0x07);
    let rgb = render(&one).unwrap();
    assert_eq!(rgb[256 * 3], 215);
    assert_eq!(rgb[0], 0);
    assert_eq!(render(&vec![0; SCREEN_BYTES]), None);
    let made = tile(&picture(), "scr").unwrap();
    assert_eq!((made.width, made.height), (80, 60));
}
