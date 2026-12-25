//! Tauri commands for the core marketplace. Thin: every judgement is in `tau_core` (catalog, release choice, zip vetting,
//! installed-vs-catalog verdicts) and every request in `tau_net::marketplace`. Nothing here writes to a card: a vetted
//! download is installed through the existing plan/confirm/execute commands (`plan_package_install`).

use crate::host_cmds::HostState;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};
use tau_core::{
    ErrorCode, TauError,
    core_facts::{self, CompareRow, CoreFacts, FactState},
    core_package::{self, Limits, Vetted},
    core_update::{self, CoreStatus},
};
use tau_engine::bit_ai::{BitConfig, BitMessage, BitProviderKind, BitRole};
use tau_host::secrets::SecretStore;
use tau_net::marketplace::{self, ArtKind, CatalogResult, CoreDownloaded, Http, Source};
use tauri::Manager;

/// Most manually added GitHub cores looked up in one update check (GitHub allows 60 unauthenticated lookups an hour).
const MANUAL_LIMIT: usize = 8;

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn cache(app: &tauri::AppHandle) -> Result<std::path::PathBuf, TauError> {
    app.path().app_cache_dir().map_err(|e| TauError { code: ErrorCode::Io, message: e.to_string() })
}

/// The openFPGA Library plus the other sources, one card per core id (see `catalog::merge_sources`; the user's default marketplace
/// wins unless another lists a strictly newer version). A source that cannot be reached leaves a note, never an empty page.
pub(crate) fn full_catalog(app: &tauri::AppHandle, force: bool) -> Result<CatalogResult, TauError> {
    let dir = cache(app)?;
    let mut result = marketplace::fetch_catalog(&Http, &dir, now(), force)?;
    let mut cores = std::mem::take(&mut result.catalog.cores);
    match tau_net::tau_source::cores_cached(&dir.join("tau-source"), &crate::manifest_cache(app)?, force) {
        Ok((tau, offline)) => {
            cores.extend(tau);
            if offline {
                result.notes.push("Tau Alpha: showing its saved list (offline).".into());
            }
        }
        Err(e) => result.notes.push(format!("Tau Alpha could not be listed: {}", e.message)),
    }
    let default = crate::read_prefs(app).map(|p| p.marketplace_default_source).unwrap_or_default();
    let mut merged = tau_core::catalog::merge_sources(cores, if default.is_empty() { tau_core::catalog::LIBRARY_SOURCE } else { &default });
    match marketplace::fetch_gamebub_catalog(&Http, &dir, now(), force) {
        Ok(gb) => {
            if matches!(gb.source, Source::Offline(_)) {
                result.notes.push("Game Bub Directory: showing its saved list (offline).".into());
            }
            merged.extend(gb.catalog.cores);
        }
        Err(e) => result.notes.push(format!("Game Bub Directory could not be listed: {}", e.message)),
    }
    result.catalog.cores = merged;
    Ok(result)
}

/// The whole catalog (about 330 cores; the page filters and sorts it locally). Cached; `force` is the Refresh button.
#[tauri::command(async)]
pub fn marketplace_catalog(app: tauri::AppHandle, force: bool) -> Result<CatalogResult, TauError> {
    full_catalog(&app, force)
}

/// Star ratings and player counts for the Marketplace. Asked for on its own after the list, so a slow service never holds the list up.
#[tauri::command(async)]
pub fn marketplace_popularity(app: tauri::AppHandle, force: bool) -> Result<marketplace::PopularityResult, TauError> {
    Ok(marketplace::fetch_popularity(&Http, &cache(&app)?, now(), force))
}

/// The icon (36x36) or the platform banner (521x165) of one catalog core as a PNG data URL, or `None` when the library has no
/// picture for it. Cached for a week and revalidated, so a picture is downloaded again only when the library changes it.
#[tauri::command(async)]
pub fn marketplace_art(app: tauri::AppHandle, core_id: String, kind: ArtKind) -> Result<Option<String>, TauError> {
    use base64::{Engine as _, engine::general_purpose::STANDARD};
    let dir = cache(&app)?;
    if tau_core::tau_source::is_source_core(&core_id) {
        // The Tau Alpha source: the picture the package itself ships, else the publisher's GitHub profile picture (icon only).
        let banner = matches!(kind, ArtKind::Banner);
        let bytes = match tau_net::tau_source::art(&dir.join("tau-source"), banner) {
            Some(png) => Some((png, "image/png")),
            None if !banner => marketplace::fetch_avatar(&Http, &dir, tau_core::tau_source::OWNER, now())?.map(|b| {
                let mime = if b.starts_with(&[0xFF, 0xD8]) { "image/jpeg" } else { "image/png" };
                (b, mime)
            }),
            None => None,
        };
        use base64::{Engine as _, engine::general_purpose::STANDARD};
        return Ok(bytes.map(|(b, mime)| format!("data:{mime};base64,{}", STANDARD.encode(b))));
    }
    let catalog = marketplace::fetch_catalog(&Http, &dir, now(), false)?.catalog;
    let Some(core) = catalog.find(&core_id) else {
        // Game Bub cores have no pre-rendered icons on cores.gamebub.net.
        return Ok(None);
    };
    Ok(marketplace::fetch_art(&Http, &dir, core, kind, now(), false)?.map(|png| format!("data:image/png;base64,{}", STANDARD.encode(png))))
}

/// The catalog's repository address for a core: `https://github.com/<owner>/<name>`, only when both parts are plain names.
fn repo_address(core: &tau_core::catalog::CatalogCore) -> Option<(String, String, String)> {
    let plain = |s: &str| !s.is_empty() && s.len() <= 100 && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
    let (o, n) = (&core.repository.owner, &core.repository.name);
    (plain(o) && plain(n)).then(|| (o.clone(), n.clone(), format!("https://github.com/{o}/{n}")))
}

/// What GitHub says about a core's repository (description, licence, download counts), for the details sheet. Cached for an hour.
#[tauri::command(async)]
pub fn marketplace_repo_details(app: tauri::AppHandle, core_id: String, force: bool) -> Result<marketplace::RepoDetails, TauError> {
    let dir = cache(&app)?;
    let catalog = full_catalog(&app, false)?.catalog;
    let core = catalog.find(&core_id).ok_or_else(|| TauError { code: ErrorCode::NotFound, message: format!("{core_id} is not in the catalog.") })?;
    let (owner, name, _) = repo_address(core).ok_or_else(|| TauError { code: ErrorCode::InvalidPathReference, message: "This core has no GitHub repository Omega can look up.".into() })?;
    marketplace::fetch_repo_details(&Http, &dir, &owner, &name, now(), force)
}

#[derive(Serialize)]
pub struct GalleryItem {
    pub alt: String,
    /// The picture as a `data:` address (checked to really be a PNG, JPEG, GIF or WebP).
    pub src: String,
}

/// The pictures a core's README shows on GitHub, for the gallery strip and lightbox in the details sheet. Best effort: no README, no
/// pictures or no connection is an empty list, never an error on the screen.
#[tauri::command(async)]
pub fn marketplace_gallery(app: tauri::AppHandle, core_id: String, force: bool) -> Result<Vec<GalleryItem>, TauError> {
    use base64::{Engine as _, engine::general_purpose::STANDARD};
    let dir = cache(&app)?;
    let catalog = full_catalog(&app, false)?.catalog;
    let core = catalog.find(&core_id).ok_or_else(|| TauError { code: ErrorCode::NotFound, message: format!("{core_id} is not in the catalog.") })?;
    let Some((owner, name, _)) = repo_address(core) else { return Ok(Vec::new()) };
    Ok(marketplace::fetch_gallery(&Http, &dir, &owner, &name, now(), force)
        .unwrap_or_default()
        .into_iter()
        .map(|p| GalleryItem { alt: p.alt, src: format!("data:{};base64,{}", p.mime, STANDARD.encode(p.bytes)) })
        .collect())
}

/// Opens a core's GitHub page in the computer's browser. The address is built here from the catalog entry (never taken from the screen),
/// and only plain repository names are accepted, so nothing but `https://github.com/<owner>/<name>` is ever opened.
#[tauri::command(async)]
pub fn marketplace_open_repo(app: tauri::AppHandle, core_id: String) -> Result<(), TauError> {
    let catalog = full_catalog(&app, false)?.catalog;
    let core = catalog.find(&core_id).ok_or_else(|| TauError { code: ErrorCode::NotFound, message: format!("{core_id} is not in the catalog.") })?;
    let (_, _, url) = repo_address(core).ok_or_else(|| TauError { code: ErrorCode::InvalidPathReference, message: "This core has no GitHub repository Omega can open.".into() })?;
    #[cfg(target_os = "macos")]
    let mut cmd = std::process::Command::new("open");
    #[cfg(target_os = "windows")]
    let mut cmd = { let mut c = std::process::Command::new("cmd"); c.args(["/C", "start", ""]); c };
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let mut cmd = std::process::Command::new("xdg-open");
    cmd.arg(&url).spawn().map(|_| ()).map_err(|e| TauError { code: ErrorCode::Io, message: format!("Could not open the browser: {e}") })
}

#[derive(Serialize)]
pub struct CoreUpdates {
    pub rows: Vec<CoreStatus>,
    pub source: Source,
    pub fetched: u64,
}

/// Each core on the card against the catalog. Reads the card, never writes it.
#[tauri::command(async)]
pub fn marketplace_core_updates(app: tauri::AppHandle, card: String, force: bool) -> Result<CoreUpdates, TauError> {
    let cat = full_catalog(&app, force)?;
    let card_path = Path::new(&card);
    if tau_core::device::detect_card(card_path).device == Some(tau_core::device::DeviceKind::GameBub) {
        let rows = tau_core::gamebub::check_updates(card_path, &cat.catalog);
        return Ok(CoreUpdates { rows, source: cat.source, fetched: cat.fetched });
    }
    let inspected = tau_core::inspect_card(card_path)?;
    let mut rows = core_update::check(&inspected.cores, &cat.catalog);
    // Cores added manually from a GitHub repository that the Library does not list: their repository's newest release (one request each, at most
    // MANUAL_LIMIT per check; a failure leaves that core "not in the Library"). The source record is Omega's own, never read from the card.
    let reg = tau_core::manual_registry::load(&app.path().app_data_dir().map_err(|e| TauError { code: ErrorCode::Io, message: e.to_string() })?.join("manual_cores.json"));
    let mut found = Vec::new();
    for e in reg.github().take(MANUAL_LIMIT) {
        let unknown = rows.iter().any(|r| r.id.eq_ignore_ascii_case(&e.core_id) && r.status == core_update::Status::NotInCatalog);
        if !unknown {
            continue;
        }
        if let Ok(releases) = tau_net::github_source::list_releases(&Http, &e.owner, &e.repo, now())
            && let Some(r) = releases.iter().find(|r| !r.prerelease).or(releases.first())
        {
            found.push(core_update::ManualRelease {
                core_id: e.core_id.clone(),
                version: r.tag.clone(),
                date: r.published.clone(),
                url: format!("https://github.com/{}/{}/releases/tag/{}", e.owner, e.repo, r.tag),
            });
        }
    }
    core_update::apply_manual(&mut rows, &found);
    Ok(CoreUpdates { rows, source: cat.source, fetched: cat.fetched })
}

#[derive(Serialize)]
pub struct MarketplaceDownload {
    pub download: CoreDownloaded,
    pub vetted: Vetted,
}

/// Downloads the core's newest release zip (or the `version` asked for, from the catalog's history) into the app cache (size and published checksum checked), then vets it. A zip
/// that fails vetting is deleted and reported. Pass `path` to `plan_package_install` to review the install.
#[tauri::command(async)]
pub fn marketplace_download(app: tauri::AppHandle, core_id: String, version: Option<String>) -> Result<MarketplaceDownload, TauError> {
    let dir = cache(&app)?;
    if tau_core::tau_source::is_source_core(&core_id) {
        // The Tau Alpha source: its own release checksums and manifest, then the same vetting and review as any core.
        let download = tau_net::tau_source::download_core(&core_id, version.as_deref(), dir.join("marketplace").join("tau-downloads"), &crate::manifest_cache(&app)?)?;
        return match core_package::vet_zip(Path::new(&download.path), &core_id, Limits::default()) {
            Ok(vetted) => Ok(MarketplaceDownload { download, vetted }),
            Err(e) => {
                let _ = std::fs::remove_file(&download.path);
                Err(TauError { code: e.code, message: format!("The download was refused: {}", e.message) })
            }
        };
    }
    let catalog = marketplace::fetch_catalog(&Http, &dir, now(), false)?.catalog;
    let core = catalog.find(&core_id).ok_or_else(|| TauError { code: ErrorCode::NotFound, message: format!("{core_id} is not in the catalog.") })?;
    let release = marketplace::resolve_release(&Http, &dir, core, version.as_deref(), now(), true)?.release;
    let limits = Limits::default();
    let download = marketplace::download_core(&Http, core, &release, &dir.join("marketplace").join("downloads"), limits.max_zip_bytes)?;
    match core_package::vet_zip(Path::new(&download.path), &core.id, limits) {
        Ok(vetted) => Ok(MarketplaceDownload { download, vetted }),
        Err(e) => {
            let _ = std::fs::remove_file(&download.path);
            Err(TauError { code: e.code, message: format!("The download was refused: {}", e.message) })
        }
    }
}

#[derive(Serialize)]
pub struct CompareResponse {
    pub cores: Vec<CoreFacts>,
    pub rows: Vec<CompareRow>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompareSummary {
    pub text: String,
    pub provider: String,
    pub cached: bool,
}

pub(crate) fn compare_cores_inner(
    app: &tauri::AppHandle,
    core_ids: Vec<String>,
    force: bool,
) -> Result<CompareResponse, TauError> {
    let mut normalized: Vec<String> = Vec::new();
    let mut seen = BTreeSet::new();
    for raw in core_ids {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        if seen.insert(trimmed.to_ascii_lowercase()) {
            normalized.push(trimmed.to_string());
        }
    }
    if !(2..=4).contains(&normalized.len()) {
        return Err(TauError {
            code: ErrorCode::InvalidPathReference,
            message: "Select between 2 and 4 distinct cores to compare.".into(),
        });
    }

    let dir = cache(app)?;
    let catalog = full_catalog(app, false)?.catalog;
    let mut targets = Vec::with_capacity(normalized.len());
    for id in &normalized {
        let core = catalog.find(id).ok_or_else(|| TauError {
            code: ErrorCode::NotFound,
            message: format!("{id} is not in the catalog."),
        })?;
        targets.push(core);
    }

    // The optional static feed makes a first comparison instant; unconfigured, offline or missing a core, it is
    // simply `None`/skipped and the zips are extracted locally.
    let feed = marketplace::load_static_facts_feed(&Http, &dir, None, 6 * 3600, now(), force);

    let results: Vec<Result<CoreFacts, TauError>> = std::thread::scope(|s| {
        let handles: Vec<_> = targets
            .iter()
            .map(|core| {
                let dir_ref = dir.as_path();
                let feed_ref = feed.as_ref();
                s.spawn(move || {
                    marketplace::fetch_or_load_core_facts(&Http, dir_ref, core, feed_ref, force)
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|h| {
                h.join().unwrap_or_else(|_| {
                    Err(TauError {
                        code: ErrorCode::Io,
                        message: "Core comparison worker panicked unexpectedly.".into(),
                    })
                })
            })
            .collect()
    });

    let mut cores = Vec::with_capacity(results.len());
    for res in results {
        cores.push(res?);
    }
    let rows = core_facts::compare_rows(&cores);
    Ok(CompareResponse { cores, rows })
}

/// Extracts and compares deterministic release-zip capability facts across 2 to 4 catalog cores
/// in parallel, caching zip downloads and extracted facts keyed by `download_url`.
#[tauri::command(async)]
pub fn marketplace_compare_cores(
    app: tauri::AppHandle,
    core_ids: Vec<String>,
    force: Option<bool>,
) -> Result<CompareResponse, TauError> {
    compare_cores_inner(&app, core_ids, force.unwrap_or(false))
}

fn bit_keychain_account(provider: BitProviderKind) -> String {
    let suffix = match provider {
        BitProviderKind::Openai => "openai",
        BitProviderKind::Anthropic => "anthropic",
        BitProviderKind::Gemini => "gemini",
        BitProviderKind::Ollama => "ollama",
        BitProviderKind::OpenaiCompatible => "openai_compatible",
        BitProviderKind::Offline => "offline",
    };
    format!("bit_ai:{suffix}")
}

fn load_bit_config(state: &HostState) -> BitConfig {
    let mut cfg = state
        .store
        .kv_get("bit_ai", "config")
        .ok()
        .flatten()
        .and_then(|json| serde_json::from_str::<BitConfig>(&json).ok())
        .unwrap_or_default();
    cfg.normalize();
    cfg
}

fn write_summary_atomic(path: &Path, summary: &CompareSummary) {
    let Ok(bytes) = serde_json::to_vec_pretty(summary) else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let tmp = path.with_extension(format!("json.tmp.{}", std::process::id()));
    if std::fs::write(&tmp, &bytes).is_ok() && std::fs::rename(&tmp, path).is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
}

fn short_core_label(c: &CoreFacts) -> String {
    if !c.author.is_empty() {
        format!("{} ({})", c.core_id, c.version)
    } else if !c.version.is_empty() {
        format!("{} ({})", c.display_name, c.version)
    } else {
        c.core_id.clone()
    }
}

pub(crate) fn synthesize_offline_summary(response: &CompareResponse) -> String {
    let cores = &response.cores;
    let differing: Vec<&CompareRow> = response.rows.iter().filter(|r| r.differs).collect();
    if cores.is_empty() {
        return "No cores selected to compare.".into();
    }
    if differing.is_empty() {
        return format!(
            "• All {} cores match across every inspected specification (release activity, firmware, BIOS, RTC, display modes, and menu options).",
            cores.len()
        );
    }

    let mut bullets: Vec<String> = Vec::new();

    // 1. Maintenance & recency takeaway
    let newest = cores.iter().max_by(|a, b| {
        a.last_release
            .cmp(&b.last_release)
            .then_with(|| a.releases_last_12m.cmp(&b.releases_last_12m))
    });
    let oldest = cores.iter().min_by(|a, b| a.last_release.cmp(&b.last_release));
    if let (Some(new_c), Some(old_c)) = (newest, oldest)
        && (new_c.last_release != old_c.last_release
            || new_c.releases_last_12m != old_c.releases_last_12m)
    {
        let mut msg = format!(
            "• Most recent: {} (updated {}",
            short_core_label(new_c),
            if new_c.last_release.is_empty() {
                "unknown"
            } else {
                &new_c.last_release
            }
        );
        if new_c.releases_last_12m > 0 {
            msg.push_str(&format!(", {} release(s) in last 12m", new_c.releases_last_12m));
        }
        msg.push(')');
        if !old_c.last_release.is_empty() && old_c.core_id != new_c.core_id {
            msg.push_str(&format!(
                " vs {} ({}).",
                old_c.core_id, old_c.last_release
            ));
        } else {
            msg.push('.');
        }
        bullets.push(msg);
    }

    // 2. Extra features: menu options, RTC, display modes
    let mut feature_notes: Vec<String> = Vec::new();
    let max_menu = cores.iter().max_by_key(|c| c.menu_features.len());
    let min_menu = cores.iter().min_by_key(|c| c.menu_features.len());
    if let (Some(hi), Some(lo)) = (max_menu, min_menu)
        && hi.menu_features.len() > lo.menu_features.len()
    {
        let sample: Vec<&str> = hi.menu_features.iter().take(4).map(String::as_str).collect();
        feature_notes.push(format!(
            "{} offers the richest core menu ({} options: {})",
            hi.core_id,
            hi.menu_features.len(),
            sample.join(", ")
        ));
    }
    let rtc_yes: Vec<&str> = cores
        .iter()
        .filter(|c| c.rtc.state == FactState::Yes)
        .map(|c| c.core_id.as_str())
        .collect();
    if !rtc_yes.is_empty() && rtc_yes.len() < cores.len() {
        feature_notes.push(format!("RTC support verified in {}", rtc_yes.join(", ")));
    }
    if differing.iter().any(|r| r.id == "display_modes") {
        let mode_parts: Vec<String> = cores
            .iter()
            .filter(|c| c.display_modes.state != FactState::NotStated)
            .map(|c| format!("{}: {}", c.core_id, c.display_modes.detail))
            .collect();
        if !mode_parts.is_empty() {
            feature_notes.push(format!("display modes vary ({})", mode_parts.join("; ")));
        }
    }
    if !feature_notes.is_empty() {
        bullets.push(format!("• Features & options: {}.", feature_notes.join("; ")));
    }

    // 3. Setup, BIOS, licensing & hardware tradeoffs
    let mut tradeoffs: Vec<String> = Vec::new();
    if differing.iter().any(|r| r.id == "bios") {
        let easy: Vec<&str> = cores
            .iter()
            .filter(|c| matches!(c.bios.state, FactState::No | FactState::Partial))
            .map(|c| c.core_id.as_str())
            .collect();
        let req: Vec<&str> = cores
            .iter()
            .filter(|c| c.bios.state == FactState::Yes)
            .map(|c| c.core_id.as_str())
            .collect();
        if !easy.is_empty() && !req.is_empty() {
            tradeoffs.push(format!(
                "BIOS is optional/unneeded on {} whereas {} require(s) one",
                easy.join(", "),
                req.join(", ")
            ));
        }
    }
    if differing.iter().any(|r| r.id == "license") {
        let free: Vec<&str> = cores
            .iter()
            .filter(|c| !c.requires_license)
            .map(|c| c.core_id.as_str())
            .collect();
        let paid: Vec<&str> = cores
            .iter()
            .filter(|c| c.requires_license)
            .map(|c| c.core_id.as_str())
            .collect();
        if !free.is_empty() && !paid.is_empty() {
            tradeoffs.push(format!(
                "{} free to use vs {} requiring a license key",
                free.join(", "),
                paid.join(", ")
            ));
        }
    }
    if differing.iter().any(|r| r.id == "save_states") {
        let yes: Vec<&str> = cores
            .iter()
            .filter(|c| c.save_states.state == FactState::Yes)
            .map(|c| c.core_id.as_str())
            .collect();
        if !yes.is_empty() {
            tradeoffs.push(format!("save states supported by {}", yes.join(", ")));
        }
    }
    if differing.iter().any(|r| r.id == "open_source") {
        let oss: Vec<&str> = cores
            .iter()
            .filter(|c| c.open_source.state == FactState::Yes)
            .map(|c| c.core_id.as_str())
            .collect();
        if !oss.is_empty() {
            tradeoffs.push(format!("open-source license shipped in {}", oss.join(", ")));
        }
    }
    if !tradeoffs.is_empty() {
        bullets.push(format!("• Setup & tradeoffs: {}.", tradeoffs.join("; ")));
    }

    if bullets.is_empty() {
        let labels: Vec<&str> = differing.iter().map(|r| r.label.as_str()).collect();
        bullets.push(format!(
            "• Key differences across {} cores: {}.",
            cores.len(),
            labels.join(", ")
        ));
    }

    bullets.join("\n")
}

fn build_compare_ai_prompt(response: &CompareResponse) -> (String, String) {
    let sys_prompt = concat!(
        "You are Bit, Tau Omega's concise FPGA core advisor. ",
        "Given ONLY the verified comparison rows and quoted release-tag README excerpts below, ",
        "answer 'Which one should I pick?' in exactly 3 crisp bullet points (plain English, no hype). ",
        "Never invent facts not present in the table or quotes. ",
        "Return a valid JSON object of the form {\"summary\": \"• ...\\n• ...\\n• ...\"}.",
    )
    .to_string();

    let mut body = String::from("Cores being compared:\n");
    for c in &response.cores {
        body.push_str(&format!(
            "- {} (author: {}, version: {}, release: {}, extracted_from_zip: {})\n",
            c.core_id, c.author, c.version, c.last_release, c.extracted_from_zip
        ));
    }
    body.push_str("\nComparison table:\n");
    for row in &response.rows {
        let tag = if row.differs { "[DIFFERS]" } else { "[SAME]" };
        let vals: Vec<String> = response
            .cores
            .iter()
            .zip(row.values.iter())
            .map(|(c, v)| format!("{}={} ({})", c.core_id, v.detail, v.source))
            .collect();
        body.push_str(&format!("{} {}: {}\n", tag, row.label, vals.join(" | ")));
    }
    let has_quotes = response.cores.iter().any(|c| !c.readme_quotes.is_empty());
    if has_quotes {
        body.push_str("\nQuoted release-tag README excerpts:\n");
        for c in &response.cores {
            for q in &c.readme_quotes {
                body.push_str(&format!(
                    "- {} [{} | {}]: \"{}\"\n",
                    c.core_id, q.topic, q.source, q.text
                ));
            }
        }
    }
    (sys_prompt, body)
}

fn parse_ai_summary_reply(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let unwrapped = trimmed
        .strip_prefix("```json")
        .or_else(|| trimmed.strip_prefix("```"))
        .map(|s| s.trim_end_matches("```").trim())
        .unwrap_or(trimmed);

    if let Ok(val) = serde_json::from_str::<serde_json::Value>(unwrapped) {
        if let Some(s) = val.get("summary").and_then(serde_json::Value::as_str) {
            let clean = s.trim();
            if !clean.is_empty() {
                return Some(clean.to_string());
            }
        }
        if let Some(arr) = val
            .get("bullets")
            .or_else(|| val.get("summary"))
            .and_then(serde_json::Value::as_array)
        {
            let lines: Vec<String> = arr
                .iter()
                .filter_map(serde_json::Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|s| {
                    if s.starts_with('•') || s.starts_with('-') || s.starts_with('*') {
                        s.to_string()
                    } else {
                        format!("• {s}")
                    }
                })
                .collect();
            if !lines.is_empty() {
                return Some(lines.join("\n"));
            }
        }
    }

    Some(unwrapped.to_string())
}

/// Produces a cached plain-English "Which one should I pick?" takeaway for 2 to 4 compared cores.
/// Uses deterministic local synthesis when Bit is set to Offline, or calls the configured Bit AI
/// provider grounded strictly in the verified comparison rows and README quotes (falling back to
/// deterministic synthesis if the provider fails).
#[tauri::command(async)]
pub fn marketplace_compare_summarize(
    app: tauri::AppHandle,
    state: tauri::State<'_, HostState>,
    core_ids: Vec<String>,
) -> Result<CompareSummary, TauError> {
    let response = compare_cores_inner(&app, core_ids, false)?;
    let dir = cache(&app)?;
    let cache_key = core_facts::compare_cache_key(&response.cores);
    let summary_file = dir
        .join("compare-summaries")
        .join(format!("{}.json", &cache_key[..24]));

    let mut bit_cfg = load_bit_config(&state);
    if bit_cfg.host_to_agree().is_some() {
        bit_cfg.active_provider = BitProviderKind::Offline;
    }
    let active_profile = bit_cfg.active_profile();
    let target_provider = if bit_cfg.active_provider == BitProviderKind::Offline {
        "offline".to_string()
    } else {
        format!(
            "{}:{}",
            active_profile.provider.display_name(),
            active_profile.model
        )
    };

    if let Ok(bytes) = std::fs::read(&summary_file)
        && let Ok(mut cached) = serde_json::from_slice::<CompareSummary>(&bytes)
        && cached.provider == target_provider
        && !cached.text.trim().is_empty()
    {
        cached.cached = true;
        return Ok(cached);
    }

    if bit_cfg.active_provider == BitProviderKind::Offline {
        let summary = CompareSummary {
            text: synthesize_offline_summary(&response),
            provider: target_provider,
            cached: false,
        };
        write_summary_atomic(&summary_file, &summary);
        return Ok(summary);
    }

    let api_key = state
        .secrets
        .get_secret(&bit_keychain_account(bit_cfg.active_provider))
        .ok()
        .flatten();
    let (sys_prompt, user_prompt) = build_compare_ai_prompt(&response);
    let history = [BitMessage {
        role: BitRole::User,
        content: user_prompt,
    }];

    match tau_net::bit_ai::chat_completion(
        &active_profile,
        api_key.as_deref(),
        &sys_prompt,
        &history,
    ) {
        Ok(raw) => {
            if let Some(text) = parse_ai_summary_reply(&raw) {
                let summary = CompareSummary {
                    text,
                    provider: target_provider,
                    cached: false,
                };
                write_summary_atomic(&summary_file, &summary);
                return Ok(summary);
            }
            Ok(CompareSummary {
                text: synthesize_offline_summary(&response),
                provider: "offline (fallback)".to_string(),
                cached: false,
            })
        }
        Err(_) => Ok(CompareSummary {
            text: synthesize_offline_summary(&response),
            provider: "offline (fallback)".to_string(),
            cached: false,
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tau_core::core_facts::FactValue;

    fn sample_facts(
        id: &str,
        date: &str,
        releases_12m: u32,
        bios_state: FactState,
        rtc_state: FactState,
        menu: &[&str],
    ) -> CoreFacts {
        CoreFacts {
            core_id: id.into(),
            display_name: "Game Boy Advance".into(),
            author: id.split('.').next().unwrap_or_default().into(),
            version: "1.0.0".into(),
            download_url: format!("https://github.com/a/b/releases/download/v1/{id}.zip"),
            facts_hash: "abc".into(),
            last_release: date.into(),
            releases_last_12m: releases_12m,
            min_firmware: "1.1".into(),
            requires_license: false,
            license_filename: String::new(),
            save_states: FactValue {
                state: FactState::Yes,
                detail: "Supported".into(),
                source: "core.json".into(),
            },
            dock: FactValue {
                state: FactState::Yes,
                detail: "Supported".into(),
                source: "core.json".into(),
            },
            link_port: FactValue {
                state: FactState::Yes,
                detail: "Supported".into(),
                source: "core.json".into(),
            },
            bios: FactValue {
                state: bios_state,
                detail: if bios_state == FactState::Partial {
                    "Optional (gba_bios.bin)".into()
                } else {
                    "Required (gba_bios.bin)".into()
                },
                source: "data.json".into(),
            },
            rtc: FactValue {
                state: rtc_state,
                detail: if rtc_state == FactState::Yes {
                    "Supported (RTC)".into()
                } else {
                    "None".into()
                },
                source: "data.json".into(),
            },
            display_modes: FactValue {
                state: FactState::Yes,
                detail: "8 modes".into(),
                source: "video.json".into(),
            },
            open_source: FactValue {
                state: FactState::Yes,
                detail: "GPL-3.0".into(),
                source: "zip (LICENSE)".into(),
            },
            menu_features: menu.iter().map(|s| (*s).to_string()).collect(),
            readme_quotes: Vec::new(),
            extracted_from_zip: true,
            release_tag: "v1".into(),
        }
    }

    #[test]
    fn offline_summary_highlights_key_differences() {
        let a = sample_facts(
            "mincer_ray.GBA",
            "2026-11-01",
            3,
            FactState::Partial,
            FactState::Yes,
            &["Fast Forward", "Turbo", "Modify Colors"],
        );
        let b = sample_facts(
            "Spiritualized.GBA",
            "2022-09-03",
            0,
            FactState::Yes,
            FactState::No,
            &["HQ Audio"],
        );
        let rows = core_facts::compare_rows(&[a.clone(), b.clone()]);
        let text = synthesize_offline_summary(&CompareResponse {
            cores: vec![a, b],
            rows,
        });
        assert!(text.contains("mincer_ray.GBA"), "{text}");
        assert!(text.contains("Fast Forward"), "{text}");
        assert!(text.contains("RTC"), "{text}");
        assert!(text.contains("BIOS"), "{text}");
    }

    #[test]
    fn parses_json_and_plain_ai_summaries() {
        assert_eq!(
            parse_ai_summary_reply(r#"{"summary":"• Pick A for RTC.\n• Pick B for simplicity."}"#)
                .as_deref(),
            Some("• Pick A for RTC.\n• Pick B for simplicity.")
        );
        assert_eq!(
            parse_ai_summary_reply("```json\n{\"bullets\":[\"Pick A\",\"Pick B\"]}\n```")
                .as_deref(),
            Some("• Pick A\n• Pick B")
        );
        assert_eq!(
            parse_ai_summary_reply("• Plain markdown response").as_deref(),
            Some("• Plain markdown response")
        );
    }
}
