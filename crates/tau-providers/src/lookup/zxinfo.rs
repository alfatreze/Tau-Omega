//! ZXInfo's file check. There is no published description of the API, so this follows the answer built by its server
//! source (`thomasheckmann/zxinfo-api-v3`, `routes/md5hash.js`) and takes nothing for granted beyond a title.

use serde_json::Value;
use tau_engine::variants::GameFacts;

pub(super) fn request(sha512: &str) -> String {
    format!(
        "https://api.zxinfo.dk/v3/filecheck/{}",
        sha512.to_ascii_lowercase()
    )
}

fn text(v: &Value) -> Option<String> {
    v.as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
}

fn model(machine: &str) -> Option<String> {
    let m = machine.to_ascii_lowercase();
    let (small, large) = (m.contains("48k") || m.contains("16k"), m.contains("128"));
    if m.contains("pentagon") {
        Some("pentagon".into())
    } else if large && !small {
        Some("128k".into())
    } else if small && !large {
        Some("48k".into())
    } else {
        // Runs on either, or a machine Omega does not know: leave the choice as it was.
        None
    }
}

pub(super) fn parse(status: u16, body: &[u8]) -> Result<Option<GameFacts>, String> {
    match status {
        200 => {}
        404 => return Ok(None),
        429 => return Err("ZXInfo is limiting requests. Try again later.".into()),
        other => return Err(format!("ZXInfo answered with an error ({other}).")),
    }
    let answer: Value =
        serde_json::from_slice(body).map_err(|_| "ZXInfo sent an answer Omega cannot read.")?;
    let title = text(&answer["title"]).ok_or("ZXInfo sent an answer without a title.")?;
    let publishers: Vec<String> = answer["publishers"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| text(&p["name"]))
        .take(2)
        .collect();
    Ok(Some(GameFacts {
        title,
        year: answer["originalYearOfRelease"]
            .as_u64()
            .and_then(|y| u16::try_from(y).ok())
            .filter(|y| (1975..=2100).contains(y)),
        publisher: (!publishers.is_empty()).then(|| publishers.join(" / ")),
        genre: text(&answer["genre"]),
        model: text(&answer["machineType"]).as_deref().and_then(model),
    }))
}
