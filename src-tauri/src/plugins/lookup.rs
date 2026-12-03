//! Asking a plugin's online providers about its files (D-039). Nothing is asked unless the user presses for it, only
//! fingerprints leave the computer, and answers are remembered so a file is asked about once.

use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
    time::Duration,
};

use tau_engine::{
    identity,
    library_source::{LibrarySourceKind, VaultItemRecord},
    plugin::ProviderManifest,
    variants::{self, GameFacts, LookupReport, PluginLibrary},
};
use tau_host::HostStore;
use tau_providers::lookup;

use super::{IDENTIFY_LIMIT, failed};
use crate::{ErrorCode, TauError};

/// Files asked about in one round, so the screen can show progress and be stopped.
const ROUND: usize = 10;
/// Files of one game tried before giving up on it.
const FILES_PER_GAME: usize = 3;

pub(super) fn provider(plugin_id: &str, provider_id: &str) -> Result<ProviderManifest, TauError> {
    tau_modules::plugins()
        .into_iter()
        .find(|p| p.id == plugin_id)
        .and_then(|p| p.providers.into_iter().find(|p| p.id == provider_id))
        .ok_or_else(|| TauError {
            code: ErrorCode::NotFound,
            message: format!("{plugin_id} has no provider {provider_id}"),
        })
}

/// Names games from what the turned-on providers have said. Earlier providers win.
pub(super) fn overlay(
    store: &HostStore,
    plugin_id: &str,
    providers: &[String],
    library: &mut PluginLibrary,
) -> Result<(), TauError> {
    for provider_id in providers.iter().rev() {
        let facts: BTreeMap<String, GameFacts> = store
            .plugin_facts_load(plugin_id, provider_id)
            .map_err(failed)?
            .into_iter()
            .filter_map(|(sha, json)| Some((sha, serde_json::from_str(&json?).ok()?)))
            .collect();
        variants::apply_facts(library, &facts);
    }
    Ok(())
}

/// One round: asks about one file each of up to [`ROUND`] games that have no answer yet.
pub(super) fn round(
    store: &HostStore,
    plugin_id: &str,
    platform: &str,
    provider_id: &str,
    ask: impl Fn(&str) -> Result<(u16, Vec<u8>), String>,
) -> Result<LookupReport, TauError> {
    let library = store.plugin_library_load(plugin_id).map_err(failed)?;
    let known = store
        .plugin_facts_load(plugin_id, provider_id)
        .map_err(failed)?;
    let sources: BTreeMap<String, String> = store
        .library_source_list()
        .map_err(failed)?
        .into_iter()
        .filter(|s| s.kind == LibrarySourceKind::LocalVault)
        .map(|s| (s.id, s.location))
        .collect();
    let items: Vec<VaultItemRecord> = store
        .vault_list_items(Some(platform), None)
        .map_err(failed)?;
    // The user's own files only: a converted copy means nothing to anyone else.
    let made: BTreeSet<&str> = library
        .conversions
        .iter()
        .map(|c| c.output_sha256.as_str())
        .collect();
    let mut due = Vec::new();
    for game in &library.games {
        let files = || {
            library
                .releases
                .iter()
                .filter(|r| r.game_id == game.game_id && !made.contains(r.sha256.as_str()))
        };
        let answered = files().any(|r| matches!(known.get(&r.sha256), Some(Some(_))));
        let tried = files().filter(|r| known.contains_key(&r.sha256)).count();
        if answered || tried >= FILES_PER_GAME {
            continue;
        }
        let next = files().find_map(|r| {
            if known.contains_key(&r.sha256) {
                return None;
            }
            let here = items.iter().any(|i| {
                i.source_id == r.source_id
                    && i.rel_path == r.rel_path
                    && i.raw_sha256.as_deref() == Some(r.sha256.as_str())
            });
            let path = Path::new(sources.get(&r.source_id)?).join(&r.rel_path);
            let readable =
                fs::symlink_metadata(&path).is_ok_and(|m| m.is_file() && m.len() <= IDENTIFY_LIMIT);
            (here && readable).then(|| (r.sha256.clone(), path))
        });
        due.extend(next);
    }
    let mut report = LookupReport {
        remaining: due.len() as u32,
        ..LookupReport::default()
    };
    for (sha256, path) in due.into_iter().take(ROUND) {
        let Ok(bytes) = fs::read(&path) else { continue };
        if identity::compute_identity(&bytes, None).raw_sha256 != sha256 {
            continue;
        }
        let url = lookup::request(provider_id, &identity::sha512_hex(&bytes))
            .ok_or_else(|| failed("unknown provider"))?;
        let answer = ask(&url).and_then(|(status, body)| lookup::parse(provider_id, status, &body));
        match answer {
            Ok(facts) => {
                let json = facts
                    .as_ref()
                    .map(serde_json::to_string)
                    .transpose()
                    .map_err(failed)?;
                store
                    .plugin_facts_save(plugin_id, provider_id, &sha256, json.as_deref())
                    .map_err(failed)?;
                report.asked += 1;
                report.found += u32::from(facts.is_some());
                report.remaining -= 1;
            }
            Err(problem) => {
                report.problem = Some(problem);
                break;
            }
        }
    }
    Ok(report)
}

pub(super) fn online(
    manifest: &ProviderManifest,
) -> impl Fn(&str) -> Result<(u16, Vec<u8>), String> + '_ {
    let interval = Duration::from_millis(manifest.min_interval_ms.into());
    move |url| tau_net::lookup::get(url, &manifest.hosts, interval)
}
