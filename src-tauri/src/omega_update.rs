//! Updating Tau Omega itself (`tauri-plugin-updater`). Separate from `updates.rs`, which checks for new *Tau core* releases.
//!
//! Three release channels (Settings > Tau Omega updates): **Stable** (published tagged releases), **Experimental** (rolling builds from
//! every commit to `main` such as `0.9.0-experimental.42`; reads only the rolling `experimental-channel` feed so it tracks `main`
//! continuously without silently jumping to Stable) and **Dev** (local test builds such as `0.9.0-dev.3`, installed by hand: no feed, no offers).
//! Choosing a different channel from the running build's offers a switch to that channel's newest build even when its version is lower.
//!
//! What leaves the machine: one GET of `latest.json` (plus `changelog.json` when opening Update history) from this repository's GitHub releases,
//! and, only when the user presses Update, the signed installer bundle it names. The bundle is verified against the public key in
//! `tauri.conf.json` before it is installed; an unsigned or tampered download is refused. Nothing is ever downloaded or installed without the user's click.

use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};
use tau_core::{ErrorCode, TauError};

/// True while an update is being installed; `begin_card_write` refuses to start a card write then.
pub static UPDATING: AtomicBool = AtomicBool::new(false);
use tauri_plugin_updater::UpdaterExt;

pub const STABLE_FEED: &str = "https://github.com/alfatreze/Tau-Omega/releases/latest/download/latest.json";
pub const EXPERIMENTAL_FEED: &str = "https://github.com/alfatreze/Tau-Omega/releases/download/experimental-channel/latest.json";
pub const EXPERIMENTAL_CHANGELOG_URL: &str = tau_net::OMEGA_CHANGELOG_FEED_URL;
pub const GITHUB_RELEASES_URL: &str = "https://github.com/alfatreze/Tau-Omega/releases";

#[derive(Serialize)]
pub struct OmegaUpdate {
    pub current: String,
    pub version: String,
    pub notes: Option<String>,
    pub date: Option<String>,
    /// The channel the check followed: `stable` or `experimental`.
    pub channel: String,
    /// True when the offer is a switch to another channel's build (it may have a lower version than the running one).
    pub switch: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OmegaBuildInfo {
    pub version: String,
    pub channel: String,
    pub is_experimental: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ExperimentalSections {
    #[serde(default)]
    pub added: Vec<String>,
    #[serde(default)]
    pub changed: Vec<String>,
    #[serde(default)]
    pub fixed: Vec<String>,
    #[serde(default)]
    pub other: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExperimentalChangelogEntry {
    pub version: String,
    pub date: String,
    #[serde(default)]
    pub since_stable: String,
    #[serde(default)]
    pub compare_url: String,
    #[serde(default)]
    pub sections: ExperimentalSections,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StableChangelogEntry {
    pub version: String,
    #[serde(default)]
    pub date: String,
    #[serde(default)]
    pub summary: String,
    #[serde(default)]
    pub url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OmegaChangelog {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    #[serde(default)]
    pub experimental: Option<ExperimentalChangelogEntry>,
    #[serde(default)]
    pub stable: Vec<StableChangelogEntry>,
    #[serde(default = "default_releases_url")]
    pub releases_url: String,
}

fn default_schema_version() -> u32 {
    1
}

fn default_releases_url() -> String {
    GITHUB_RELEASES_URL.to_string()
}

fn err(message: impl Into<String>) -> TauError {
    TauError { code: ErrorCode::Io, message: message.into() }
}

fn explain(error: &tauri_plugin_updater::Error) -> String {
    let text = error.to_string();
    if text.contains("404") || text.contains("Could not fetch") {
        "No Tau Omega update information was found on GitHub yet (there may be no release with an updater file).".into()
    } else if text.to_lowercase().contains("network") || text.contains("error sending request") {
        "Could not reach GitHub. Check the connection and try again.".into()
    } else {
        format!("The Tau Omega update check failed: {text}")
    }
}

/// The channel a version string belongs to: no pre-release part is Stable, `-experimental` (or legacy `-preview`) is Experimental,
/// anything else (`-dev.3`, `-alpha.1`) is Dev.
pub fn channel_of_version(version: &str) -> &'static str {
    let v = version.trim_start_matches('v');
    if !v.contains('-') {
        "stable"
    } else if v.contains("-experimental") || v.contains("-preview") {
        "experimental"
    } else {
        "dev"
    }
}

/// The channel a setting (`auto`, `stable`, `experimental`, legacy `preview`, `dev`) means for the running version: `auto` follows the build.
pub fn effective_channel(setting: &str, current: &str) -> &'static str {
    match setting {
        "stable" => "stable",
        "experimental" | "preview" => "experimental",
        "dev" => "dev",
        _ => channel_of_version(current),
    }
}

/// The channel the notice at start-up follows. Stable and the other builds share their settings, so Stable chosen in a Stable release
/// must not have an Experimental or Dev build offer Stable by itself: there the notice follows the build. Settings still offers the switch.
pub fn notice_channel(setting: &str, current: &str) -> &'static str {
    match effective_channel(setting, current) {
        "stable" => channel_of_version(current),
        other => other,
    }
}

/// The feeds a channel reads, in order. Experimental reads only `[EXPERIMENTAL_FEED]` so it stays on `main` builds until switched explicitly.
/// Dev has none: its builds are installed by hand.
pub fn feeds(channel: &str) -> Vec<&'static str> {
    match channel {
        "experimental" | "preview" => vec![EXPERIMENTAL_FEED],
        "stable" => vec![STABLE_FEED],
        _ => vec![],
    }
}

/// Orders two version strings like semver: the numbers first, a pre-release (`-alpha.3`) before the release it leads to, and pre-release parts one
/// by one (numbers by value, and before words).
pub fn cmp_versions(a: &str, b: &str) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    let split = |v: &str| {
        let v = v.trim_start_matches('v');
        let v = v.split('+').next().unwrap_or(v);
        match v.split_once('-') {
            Some((core, pre)) => (core.to_string(), Some(pre.to_string())),
            None => (v.to_string(), None),
        }
    };
    let (ac, ap) = split(a);
    let (bc, bp) = split(b);
    let nums = |c: &str| c.split('.').map(|n| n.parse::<u64>().unwrap_or(0)).collect::<Vec<_>>();
    match nums(&ac).cmp(&nums(&bc)) {
        Ordering::Equal => {}
        other => return other,
    }
    match (ap, bp) {
        (None, None) => Ordering::Equal,
        (None, Some(_)) => Ordering::Greater,
        (Some(_), None) => Ordering::Less,
        (Some(x), Some(y)) => {
            let (xs, ys): (Vec<_>, Vec<_>) = (x.split('.').collect(), y.split('.').collect());
            for (p, q) in xs.iter().zip(&ys) {
                let ord = match (p.parse::<u64>(), q.parse::<u64>()) {
                    (Ok(m), Ok(n)) => m.cmp(&n),
                    (Ok(_), Err(_)) => Ordering::Less,
                    (Err(_), Ok(_)) => Ordering::Greater,
                    (Err(_), Err(_)) => p.cmp(q),
                };
                if ord != Ordering::Equal {
                    return ord;
                }
            }
            xs.len().cmp(&ys.len())
        }
    }
}

/// The newest update across the channel's feeds (`None` when this build is the newest). On the channel the build already follows, only a higher version
/// counts. When the user chose another channel, the newest build of that channel is offered if it is not the running one, whatever its version (a switch).
/// A feed that cannot be read is skipped as long as another answers; with none answering the first error is returned.
async fn newest(app: &tauri::AppHandle, channel: &str, current: &str) -> Result<Option<(tauri_plugin_updater::Update, bool)>, TauError> {
    let feeds = feeds(channel);
    if feeds.is_empty() {
        return Err(err("Development builds are updated by hand. Choose Experimental or Stable above to follow releases."));
    }
    let switch = channel_of_version(current) != channel;
    let mut best: Option<tauri_plugin_updater::Update> = None;
    let mut first_error: Option<String> = None;
    let mut answered = false;
    for feed in feeds {
        let url = tauri::Url::parse(feed).map_err(|e| err(e.to_string()))?;
        let builder = app.updater_builder().endpoints(vec![url]).map(|b| {
            b.version_comparator(move |running, remote| if switch { remote.version != running } else { remote.version > running })
        });
        let updater = match builder.and_then(|b| b.build()) {
            Ok(u) => u,
            Err(e) => {
                first_error.get_or_insert(explain(&e));
                continue;
            }
        };
        match updater.check().await {
            Ok(found) => {
                answered = true;
                if let Some(u) = found
                    && best.as_ref().is_none_or(|b| cmp_versions(&u.version, &b.version) == std::cmp::Ordering::Greater)
                {
                    best = Some(u);
                }
            }
            Err(e) => {
                first_error.get_or_insert(explain(&e));
            }
        }
    }
    if answered { Ok(best.map(|u| (u, switch))) } else { Err(err(first_error.unwrap_or_else(|| "No update feed answered.".into()))) }
}

fn channel_of(app: &tauri::AppHandle, notice: Option<bool>) -> (String, String) {
    let setting = crate::read_prefs(app).map(|p| p.omega_channel).unwrap_or_else(|_| "auto".into());
    let current = app.package_info().version.to_string();
    let channel = if notice == Some(true) { notice_channel(&setting, &current) } else { effective_channel(&setting, &current) };
    (channel.to_string(), current)
}

/// Reports the running Tau Omega version and whether it is an Experimental build so the UI can show an indicator badge.
#[tauri::command]
pub fn omega_build_info(app: tauri::AppHandle) -> OmegaBuildInfo {
    let version = app.package_info().version.to_string();
    let channel = channel_of_version(&version).to_string();
    let is_experimental = channel == "experimental";
    OmegaBuildInfo {
        version,
        channel,
        is_experimental,
    }
}

/// Fetches the public Experimental & Stable release history (`changelog.json`) from GitHub.
#[tauri::command(async)]
pub fn omega_changelog() -> Result<OmegaChangelog, TauError> {
    let bytes = tau_net::fetch_omega_changelog(EXPERIMENTAL_CHANGELOG_URL)?;
    let mut parsed: OmegaChangelog = serde_json::from_slice(&bytes).map_err(|e| TauError {
        code: ErrorCode::Json,
        message: format!("Could not read the update history: {e}"),
    })?;
    if parsed.releases_url.is_empty() {
        parsed.releases_url = GITHUB_RELEASES_URL.to_string();
    }
    Ok(parsed)
}

/// Looks for a newer Tau Omega on the chosen channel. `None` means this one is current. Downloads nothing. `notice` is for the message at
/// start-up (`notice_channel`).
#[tauri::command]
pub async fn omega_update_check(app: tauri::AppHandle, notice: Option<bool>) -> Result<Option<OmegaUpdate>, TauError> {
    let (channel, current) = channel_of(&app, notice);
    if notice == Some(true) && feeds(&channel).is_empty() {
        return Ok(None);
    }
    let found = newest(&app, &channel, &current).await?;
    Ok(found.map(|(u, switch)| OmegaUpdate { current: u.current_version.to_string(), version: u.version.clone(), notes: u.body.clone(), date: u.date.map(|d| d.to_string()), channel: channel.clone(), switch }))
}

/// Downloads the update found by a fresh check, verifies its signature, installs it and restarts Tau Omega.
/// Refused while a card write is running (the app would be killed halfway through it). `notice` as in the check, so that what was shown is installed.
#[tauri::command]
pub async fn omega_update_install(app: tauri::AppHandle, notice: Option<bool>) -> Result<(), TauError> {
    // Refuse while a card write runs, and stop one starting during the install (the guard cannot be held across an await).
    drop(crate::card_write_guard().map_err(|_| err("A card write is running. Wait for it to finish before updating Tau Omega."))?);
    UPDATING.store(true, Ordering::SeqCst);
    let result = install(&app, notice).await;
    UPDATING.store(false, Ordering::SeqCst);
    result
}

async fn install(app: &tauri::AppHandle, notice: Option<bool>) -> Result<(), TauError> {
    let (channel, current) = channel_of(app, notice);
    let Some((update, _)) = newest(app, &channel, &current).await? else {
        return Err(err("Tau Omega is already up to date."));
    };
    update.download_and_install(|_, _| {}, || {}).await.map_err(|e| err(format!("The update could not be installed: {e}")))?;
    app.restart();
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cmp::Ordering::{Equal, Greater, Less};

    #[test]
    fn versions_order_like_semver() {
        assert_eq!(cmp_versions("0.5.0", "0.5.0"), Equal);
        assert_eq!(cmp_versions("0.5.1", "0.5.0"), Greater);
        assert_eq!(cmp_versions("0.10.0", "0.9.9"), Greater, "numbers by value, not text");
        assert_eq!(cmp_versions("0.5.0-alpha.24", "0.5.0"), Less, "a pre-release comes before its release");
        assert_eq!(cmp_versions("0.9.0-experimental.99", "0.9.0"), Less, "experimental precedes its release");
        assert_eq!(cmp_versions("0.5.1-alpha.1", "0.5.0"), Greater, "and after the release before it");
        assert_eq!(cmp_versions("0.9.0-experimental.10", "0.9.0-experimental.9"), Greater, "experimental numbers by value");
        assert_eq!(cmp_versions("0.5.1-alpha.3", "0.5.1-beta.1"), Less, "words in order");
        assert_eq!(cmp_versions("v0.5.1", "0.5.1+build7"), Equal, "a leading v and build metadata do not count");
        assert_eq!(cmp_versions("0.5.1-alpha", "0.5.1-alpha.1"), Less, "a shorter pre-release comes first");
    }

    #[test]
    fn a_version_belongs_to_the_channel_its_name_says() {
        assert_eq!(channel_of_version("0.9.0"), "stable");
        assert_eq!(channel_of_version("v0.9.0-experimental.42"), "experimental");
        assert_eq!(channel_of_version("v0.5.1-preview.2"), "experimental", "legacy preview alias maps cleanly");
        assert_eq!(channel_of_version("0.9.0-dev.3"), "dev");
        assert_eq!(channel_of_version("0.5.0-alpha.24"), "dev");
    }

    #[test]
    fn auto_follows_the_build_and_a_chosen_channel_is_kept() {
        assert_eq!(effective_channel("auto", "0.9.0"), "stable");
        assert_eq!(effective_channel("auto", "0.9.0-experimental.42"), "experimental");
        assert_eq!(effective_channel("auto", "0.5.1-preview.2"), "experimental");
        assert_eq!(effective_channel("auto", "0.9.0-dev.2"), "dev");
        assert_eq!(effective_channel("stable", "0.9.0-dev.2"), "stable");
        assert_eq!(effective_channel("experimental", "0.9.0"), "experimental");
        assert_eq!(effective_channel("preview", "0.9.0"), "experimental", "legacy preview preference migrates to experimental");
        assert_eq!(effective_channel("nonsense", "0.9.0"), "stable");
    }

    #[test]
    fn the_notice_never_offers_stable_to_another_build() {
        assert_eq!(notice_channel("stable", "0.7.0-dev.2"), "dev");
        assert_eq!(notice_channel("stable", "0.7.0-experimental.42"), "experimental");
        assert_eq!(notice_channel("stable", "0.6.8"), "stable");
        assert_eq!(notice_channel("auto", "0.6.8"), "stable");
        assert_eq!(notice_channel("experimental", "0.6.8"), "experimental", "asked for in Settings");
        assert_eq!(notice_channel("experimental", "0.7.0-dev.2"), "experimental");
        assert_eq!(effective_channel("stable", "0.7.0-dev.2"), "stable", "Settings still offers the switch");
    }

    #[test]
    fn experimental_reads_only_experimental_feed_and_keeps_preview_alias() {
        assert_eq!(feeds("stable"), vec![STABLE_FEED]);
        assert_eq!(feeds("experimental"), vec![EXPERIMENTAL_FEED]);
        assert_eq!(feeds("preview"), vec![EXPERIMENTAL_FEED]);
        assert!(feeds("dev").is_empty());
    }
}
