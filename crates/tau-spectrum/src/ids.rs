//! Game identifiers (D-038). The core files saved controls under them, so Omega preserves any existing ID on
//! merge and derives new ones using SpectrumDeck's `sd-catalog-contract.v1.json` UUIDv5 namespace.

/// SpectrumDeck's published UUIDv5 namespace (`sd-catalog-contract.v1.json`),
/// `7f3b9a20-4c18-5d42-9c10-500000000001`.
pub const NAMESPACE: [u8; 16] = [
    0x7f, 0x3b, 0x9a, 0x20, 0x4c, 0x18, 0x5d, 0x42, 0x9c, 0x10, 0x50, 0x00, 0x00, 0x00, 0x00, 0x01,
];

/// The identifier for a game first seen as the file with this SHA-256 (lower-case hex).
pub fn game_id(original_sha256: &str) -> [u8; 16] {
    uuid_v5(&NAMESPACE, original_sha256.to_ascii_lowercase().as_bytes())
}

/// Deterministic game identifier derived from a canonical game title using SpectrumDeck's UUIDv5 namespace.
pub fn game_id_for_title(base_title: &str) -> [u8; 16] {
    uuid_v5(&NAMESPACE, base_title.trim().as_bytes())
}

fn uuid_v5(namespace: &[u8; 16], name: &[u8]) -> [u8; 16] {
    let mut input = namespace.to_vec();
    input.extend_from_slice(name);
    let digest = sha1(&input);
    let mut id = [0; 16];
    id.copy_from_slice(&digest[..16]);
    id[6] = (id[6] & 0x0f) | 0x50;
    id[8] = (id[8] & 0x3f) | 0x80;
    id
}

/// SHA-1, only for the name-based identifiers above.
fn sha1(data: &[u8]) -> [u8; 20] {
    let mut h: [u32; 5] = [
        0x6745_2301,
        0xefcd_ab89,
        0x98ba_dcfe,
        0x1032_5476,
        0xc3d2_e1f0,
    ];
    let mut message = data.to_vec();
    message.push(0x80);
    while message.len() % 64 != 56 {
        message.push(0);
    }
    message.extend_from_slice(&(data.len() as u64 * 8).to_be_bytes());
    for block in message.as_chunks::<64>().0 {
        let mut w = [0u32; 80];
        for (word, bytes) in w.iter_mut().zip(block.as_chunks::<4>().0) {
            *word = u32::from_be_bytes(*bytes);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let [mut a, mut b, mut c, mut d, mut e] = h;
        for (i, &word) in w.iter().enumerate() {
            let (f, k) = match i {
                0..20 => ((b & c) | (!b & d), 0x5a82_7999),
                20..40 => (b ^ c ^ d, 0x6ed9_eba1),
                40..60 => ((b & c) | (b & d) | (c & d), 0x8f1b_bcdc),
                _ => (b ^ c ^ d, 0xca62_c1d6),
            };
            let next = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(word);
            [a, b, c, d, e] = [next, a, b.rotate_left(30), c, d];
        }
        for (sum, v) in h.iter_mut().zip([a, b, c, d, e]) {
            *sum = sum.wrapping_add(v);
        }
    }
    let mut out = [0; 20];
    for (chunk, v) in out.as_chunks_mut::<4>().0.iter_mut().zip(h) {
        *chunk = v.to_be_bytes();
    }
    out
}

/// `xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx`.
pub fn format_id(id: &[u8; 16]) -> String {
    let mut out = String::with_capacity(36);
    for (i, byte) in id.iter().enumerate() {
        if matches!(i, 4 | 6 | 8 | 10) {
            out.push('-');
        }
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

pub fn parse_id(text: &str) -> Option<[u8; 16]> {
    let hex: Vec<u8> = text.bytes().filter(|&b| b != b'-').collect();
    if hex.len() != 32 || !hex.iter().all(u8::is_ascii_hexdigit) {
        return None;
    }
    let digit = |b: u8| (b as char).to_digit(16).unwrap_or(0) as u8;
    Some(std::array::from_fn(|i| {
        digit(hex[2 * i]) << 4 | digit(hex[2 * i + 1])
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn derives_the_same_ids_as_python() {
        // `uuid.uuid5` in Python, for SpectrumDeck's contracted namespace and for the standard DNS one.
        assert_eq!(
            format_id(&game_id(&"A".repeat(64))),
            "caedbb06-e182-56b1-b0a2-c31f9924a42c"
        );
        let dns = parse_id("6ba7b810-9dad-11d1-80b4-00c04fd430c8").unwrap();
        assert_eq!(
            format_id(&uuid_v5(&dns, b"python.org")),
            "886313e1-3b8a-5372-9b90-0c9aee199e5d"
        );
        // A name long enough to need a second block.
        assert_eq!(sha1(&[b'a'; 64])[..4], [0x00, 0x98, 0xba, 0x82]);
    }

    #[test]
    fn ids_round_trip() {
        let id = game_id("00");
        assert_eq!(parse_id(&format_id(&id)), Some(id));
        assert_eq!(parse_id("nope"), None);
        // Matches Python uuid.uuid5(NAMESPACE, "Dynamite Dan").
        assert_eq!(
            format_id(&game_id_for_title("Dynamite Dan")),
            format_id(&uuid_v5(&NAMESPACE, b"Dynamite Dan"))
        );
    }
}
