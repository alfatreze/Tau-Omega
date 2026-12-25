//! How liked and how used the openFPGA cores are: star ratings and player counts from the public "openFPGA cores API"
//! (<https://github.com/mattpannella/openfpga-cores>), the service pupdate and Pocket Sync show too. Pure: the host fetches the two
//! lists. Omega only reads them; it sends no rating and nothing about what the user plays (D-053).

use crate::{ErrorCode, TauError};
use serde_json::Value;
use std::collections::BTreeMap;

pub const API_BASE: &str = "https://openfpga-cores.mattpannella.workers.dev/";
/// Average rating and star counts per core.
pub const SCORES_URL: &str = "https://openfpga-cores.mattpannella.workers.dev/ratings/scores";
/// People who used a core in the past 90 days, per core.
pub const PLAYERS_URL: &str = "https://openfpga-cores.mattpannella.workers.dev/usage/cores";

/// How many average votes a core is taken to have before its own count (see [`Popularity::rank`]).
const PRIOR_VOTES: f64 = 5.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Popularity {
    /// How many people rated the core; 0 when nobody did.
    pub ratings: u32,
    /// The plain average in tenths of a star (46 is 4.6); 0 when nobody rated it.
    pub rating_tenths: u32,
    /// For sorting by rating (higher is better, 0 is unrated): the average drawn towards the average of all votes, by the weight of
    /// [`PRIOR_VOTES`]. Most cores have one to three votes, and one vote of five stars must not come before fifty of 4.8.
    pub rank: u32,
    /// People whose latest core for its platform is this one, in the past 90 days.
    pub players: u32,
    /// Their part of all such people on the platform, in percent.
    pub share_percent: u32,
}

fn entries(bytes: &[u8], what: &str) -> Result<serde_json::Map<String, Value>, TauError> {
    let mut v: Value = serde_json::from_slice(bytes).map_err(|e| {
        TauError::e(
            ErrorCode::Json,
            format!("the {what} are not valid JSON: {e}"),
        )
    })?;
    match v.get_mut("data").map(Value::take) {
        Some(Value::Object(map)) => Ok(map),
        _ => Err(TauError::e(
            ErrorCode::Json,
            format!("the {what} have no list of cores"),
        )),
    }
}

fn small(v: Option<&Value>) -> u32 {
    v.and_then(Value::as_u64)
        .and_then(|n| u32::try_from(n).ok())
        .unwrap_or(0)
}

/// Votes and stars per core (lowercase id) from the scores list. A core without a usable count is left out.
pub fn parse_scores(bytes: &[u8]) -> Result<BTreeMap<String, (u32, u32)>, TauError> {
    Ok(entries(bytes, "ratings")?
        .into_iter()
        .filter_map(|(id, v)| {
            let counts = v.pointer("/questions/rating")?;
            let (mut votes, mut stars) = (0u32, 0u32);
            for star in 1..=5u32 {
                let n = small(counts.get(star.to_string()));
                votes = votes.saturating_add(n);
                stars = stars.saturating_add(n.saturating_mul(star));
            }
            (votes > 0).then(|| (id.to_lowercase(), (votes, stars)))
        })
        .collect())
}

/// Players and their share in percent per core (lowercase id) from the usage list.
pub fn parse_players(bytes: &[u8]) -> Result<BTreeMap<String, (u32, u32)>, TauError> {
    Ok(entries(bytes, "player counts")?
        .into_iter()
        .filter_map(|(id, v)| {
            let players = small(v.get("players"));
            let share = v.get("share").and_then(Value::as_f64).unwrap_or(0.0);
            let percent = (share.clamp(0.0, 1.0) * 100.0).round() as u32;
            (players > 0).then(|| (id.to_lowercase(), (players, percent)))
        })
        .collect())
}

/// The two lists as one, by lowercase core id. Either may be missing.
pub fn combine(
    scores: &BTreeMap<String, (u32, u32)>,
    players: &BTreeMap<String, (u32, u32)>,
) -> BTreeMap<String, Popularity> {
    let mut out: BTreeMap<String, Popularity> = BTreeMap::new();
    let (votes, stars) = scores.values().fold((0u64, 0u64), |(v, s), (n, t)| {
        (v + u64::from(*n), s + u64::from(*t))
    });
    let mean = if votes == 0 {
        0.0
    } else {
        stars as f64 / votes as f64
    };
    for (id, (n, t)) in scores {
        let (n_f, t_f) = (f64::from(*n), f64::from(*t));
        let p = out.entry(id.clone()).or_default();
        p.ratings = *n;
        p.rating_tenths = (t_f / n_f * 10.0).round() as u32;
        p.rank = ((t_f + PRIOR_VOTES * mean) / (n_f + PRIOR_VOTES) * 1000.0).round() as u32;
    }
    for (id, (n, share)) in players {
        let p = out.entry(id.clone()).or_default();
        p.players = *n;
        p.share_percent = *share;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    // The shape of the service's own documentation (openapi.yaml), with made-up numbers.
    const SCORES: &[u8] = br#"{"data":{
        "agg23.SNES":{"n":20,"score":4.8,"questions":{"rating":{"1":0,"2":0,"3":0,"4":4,"5":16,"total":20}}},
        "one.Vote":{"n":1,"score":5,"questions":{"rating":{"1":0,"2":0,"3":0,"4":0,"5":1,"total":1}}},
        "low.Core":{"n":4,"score":1,"questions":{"rating":{"1":4,"2":0,"3":0,"4":0,"5":0,"total":4}}},
        "none.Yet":{"n":0,"score":null,"questions":{"rating":{"1":0}}},
        "odd.Entry":{"n":3,"new":true}}}"#;
    const PLAYERS: &[u8] = br#"{"data":{
        "agg23.SNES":{"platform_id":"snes","players":385,"share":0.764},
        "alfatreze.Tau Gallery":{"platform_id":"tau_gallery","players":14,"share":1},
        "bad.Count":{"platform_id":"x","players":-3,"share":7}}}"#;

    fn both() -> BTreeMap<String, Popularity> {
        combine(
            &parse_scores(SCORES).unwrap(),
            &parse_players(PLAYERS).unwrap(),
        )
    }

    #[test]
    fn ratings_and_players_are_joined_by_core_whatever_the_case() {
        let p = both()["agg23.snes"];
        assert_eq!(
            (p.ratings, p.rating_tenths, p.players, p.share_percent),
            (20, 48, 385, 76)
        );
        let g = both()["alfatreze.tau gallery"];
        assert_eq!(
            (g.ratings, g.rank, g.players, g.share_percent),
            (0, 0, 14, 100)
        );
    }

    #[test]
    fn one_vote_of_five_stars_does_not_come_first() {
        let all = both();
        assert_eq!(all["one.vote"].rating_tenths, 50);
        assert!(all["agg23.snes"].rank > all["one.vote"].rank);
        assert!(all["one.vote"].rank > all["low.core"].rank && all["low.core"].rank > 0);
    }

    #[test]
    fn unrated_and_unusable_entries_are_left_out_and_never_fail_the_list() {
        let all = both();
        for id in ["none.yet", "odd.entry", "bad.count"] {
            assert!(!all.contains_key(id), "{id}");
        }
        assert!(parse_scores(b"<html>").is_err() && parse_players(br#"{"data":[]}"#).is_err());
        assert!(combine(&BTreeMap::new(), &BTreeMap::new()).is_empty());
    }
}
