//! Asking online providers about a file. This code builds the request and reads the answer; `tau-net` makes the call,
//! within the hosts the plugin's manifest names.

use tau_engine::variants::GameFacts;

mod zxinfo;

/// The address to ask about the file with this SHA-512, if the provider exists.
pub fn request(provider_id: &str, sha512: &str) -> Option<String> {
    (sha512.len() == 128 && sha512.bytes().all(|b| b.is_ascii_hexdigit()))
        .then(|| match provider_id {
            "zxinfo" => Some(zxinfo::request(sha512)),
            _ => None,
        })
        .flatten()
}

/// What the answer says. `None` means the provider does not know the file.
pub fn parse(provider_id: &str, status: u16, body: &[u8]) -> Result<Option<GameFacts>, String> {
    match provider_id {
        "zxinfo" => zxinfo::parse(status, body),
        _ => Err("unknown provider".into()),
    }
}
