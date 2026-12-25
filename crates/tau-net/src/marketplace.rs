//! Network side of the core marketplace: the openFPGA Library catalog, the GitHub release of one catalog core, and
//! the verified download of its zip. What leaves the machine: one GET of the public catalog, one GET of the release
//! of a core the user opened (or of an installed core when updates are checked), and the zip only when the user
//! asks. No identifier, card name or path is sent.
//!
//! Everything goes through the [`Transport`] trait so caching, ETags, rate limits and verification are tested
//! without a network. The judgement (which asset, is the zip safe) lives in `tau_core`.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    time::Duration,
};
use tau_core::{
    ErrorCode, TauError,
    catalog::{self, CATALOG_URL, Catalog, CatalogCore, PLATFORMS_URL},
    catalog_release::{self, CoreRelease},
    core_facts::CoreFacts,
    github_release,
    popularity::{self, PLAYERS_URL, Popularity, SCORES_URL},
    repo_info::{self, Downloads, RepoInfo},
};

/// The v3 core list is about 4.5 MB (all releases of 333 cores); the platform list is small.
const CATALOG_LIMIT: u64 = 16 * 1024 * 1024;
const PLATFORMS_LIMIT: u64 = 1024 * 1024;
const POPULARITY_LIMIT: u64 = 2 * 1024 * 1024;
const DIGEST_LIMIT: u64 = 2 * 1024 * 1024;
const ART_LIMIT: u64 = 200 * 1024;
/// The catalog changes a few times a day; do not ask more often than this unless the user presses Refresh.
pub const CATALOG_TTL: u64 = 6 * 3600;
/// A checksum lookup is repeated at most once an hour per release (GitHub allows 60 unauthenticated requests an hour).
pub const RELEASE_TTL: u64 = 3600;
/// Art on the library site is static: ask again after a week (with the ETag, so an unchanged picture costs no download).
pub const ART_TTL: u64 = 7 * 24 * 3600;

fn err(code: ErrorCode, message: impl Into<String>) -> TauError {
    TauError {
        code,
        message: message.into(),
    }
}

#[derive(Debug, Clone, Default)]
pub struct Response {
    pub status: u16,
    pub etag: Option<String>,
    /// `x-ratelimit-remaining` / `x-ratelimit-reset` (unix seconds), when GitHub sent them.
    pub rate_remaining: Option<u64>,
    pub rate_reset: Option<u64>,
    pub body: Vec<u8>,
}

pub trait Transport {
    /// One GET (conditional when `if_none_match` is given), body capped at `limit`. Never fails on an HTTP status:
    /// the status is returned for the caller to judge; only transport failures are errors.
    fn get(&self, url: &str, if_none_match: Option<&str>, limit: u64)
    -> Result<Response, TauError>;
    /// GET streamed into `dest` (which the caller owns), capped at `limit`; returns the status, the byte count and
    /// the SHA-256 (lowercase hex) of what was written.
    fn download(&self, url: &str, limit: u64, dest: &Path) -> Result<(u16, u64, String), TauError>;
}

/// The real transport. Only the hosts the marketplace needs are ever contacted.
pub struct Http;

fn host_allowed(url: &str) -> bool {
    url.starts_with("https://openfpga-library.github.io/analogue-pocket/")
        || url.starts_with("https://cores.gamebub.net/")
        || url.starts_with(popularity::API_BASE)
        || url.starts_with("https://api.github.com/repos/")
        || url.starts_with("https://github.com/")
        || url.starts_with("https://raw.githubusercontent.com/")
        || url.starts_with("https://user-images.githubusercontent.com/")
}

fn explain(error: &ureq::Error) -> String {
    match error {
        ureq::Error::Timeout(_) => {
            "The server did not answer in time. Check the connection and try again.".into()
        }
        ureq::Error::Io(_) | ureq::Error::HostNotFound | ureq::Error::ConnectionFailed => {
            "Could not reach the server. Are you offline?".into()
        }
        other => format!("The request failed: {other}"),
    }
}

fn agent(secs: u64) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(8)))
        .timeout_global(Some(Duration::from_secs(secs)))
        .http_status_as_error(false)
        .user_agent(concat!("Tau-Omega/", env!("CARGO_PKG_VERSION")))
        .build()
        .into()
}

fn header_u64(r: &ureq::http::Response<ureq::Body>, name: &str) -> Option<u64> {
    r.headers().get(name)?.to_str().ok()?.parse().ok()
}

impl Transport for Http {
    fn get(
        &self,
        url: &str,
        if_none_match: Option<&str>,
        limit: u64,
    ) -> Result<Response, TauError> {
        if !host_allowed(url) {
            return Err(err(
                ErrorCode::InvalidPathReference,
                "Omega only contacts the openFPGA Library and GitHub.",
            ));
        }
        let mut req = agent(30)
            .get(url)
            .header("Accept", "application/vnd.github+json, application/json");
        if let Some(tag) = if_none_match {
            req = req.header("If-None-Match", tag);
        }
        let mut r = req.call().map_err(|e| err(ErrorCode::Io, explain(&e)))?;
        let (status, etag) = (
            r.status().as_u16(),
            r.headers()
                .get("etag")
                .and_then(|v| v.to_str().ok())
                .map(str::to_string),
        );
        let (rate_remaining, rate_reset) = (
            header_u64(&r, "x-ratelimit-remaining"),
            header_u64(&r, "x-ratelimit-reset"),
        );
        let body = if status == 304 {
            Vec::new()
        } else {
            r.body_mut()
                .with_config()
                .limit(limit)
                .read_to_vec()
                .map_err(|e| err(ErrorCode::Io, explain(&e)))?
        };
        Ok(Response {
            status,
            etag,
            rate_remaining,
            rate_reset,
            body,
        })
    }

    fn download(&self, url: &str, limit: u64, dest: &Path) -> Result<(u16, u64, String), TauError> {
        if !host_allowed(url) {
            return Err(err(
                ErrorCode::InvalidPathReference,
                "Omega only contacts the openFPGA Library and GitHub.",
            ));
        }
        let mut r = agent(600)
            .get(url)
            .call()
            .map_err(|e| err(ErrorCode::Io, explain(&e)))?;
        let status = r.status().as_u16();
        if status != 200 {
            return Ok((status, 0, String::new()));
        }
        let mut reader = r.body_mut().with_config().limit(limit).reader();
        let mut file = fs::File::create(dest)?;
        let (mut hash, mut total, mut buf) = (Sha256::new(), 0u64, vec![0u8; 64 * 1024]);
        loop {
            let n = reader
                .read(&mut buf)
                .map_err(|e| err(ErrorCode::Io, format!("The download was interrupted: {e}")))?;
            if n == 0 {
                break;
            }
            hash.update(&buf[..n]);
            file.write_all(&buf[..n])?;
            total += n as u64;
        }
        file.sync_all()?;
        Ok((status, total, format!("{:x}", hash.finalize())))
    }
}

// ---- cache -----------------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Meta {
    etag: Option<String>,
    fetched: u64,
}

fn root(cache: &Path) -> PathBuf {
    cache.join("marketplace")
}

fn read_cached(path: &Path) -> Option<(Vec<u8>, Meta)> {
    let body = fs::read(path).ok()?;
    let meta = serde_json::from_slice(&fs::read(path.with_extension("meta")).ok()?).ok()?;
    Some((body, meta))
}

fn write_cached(path: &Path, body: &[u8], meta: &Meta) -> Result<(), TauError> {
    fs::create_dir_all(path.parent().unwrap_or(Path::new(".")))?;
    fs::write(path, body)?;
    fs::write(
        path.with_extension("meta"),
        serde_json::to_vec(meta).unwrap_or_default(),
    )?;
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Source {
    /// Fresh from the network.
    Network,
    /// The server said nothing changed.
    NotModified,
    /// Inside the time-to-live: no request made.
    Cache,
    /// The request failed; this is the cached copy, with the reason.
    Offline(String),
}

struct Fetched {
    body: Vec<u8>,
    source: Source,
    fetched: u64,
}

/// Plain words for GitHub's limit, with the reset time as minutes from `now`.
pub(crate) fn limit_message(reset: Option<u64>, now: u64) -> String {
    match reset {
        Some(r) if r > now => format!(
            "GitHub allows 60 lookups an hour and that limit was reached. Try again in {} minutes.",
            (r - now).div_ceil(60)
        ),
        _ => "GitHub is limiting lookups from this connection right now. Try again later.".into(),
    }
}

/// One cached GET: served from the saved copy inside `ttl`, revalidated with its ETag after, the saved copy (labelled)
/// when the request fails, and only a body that `valid` accepts ever replaces the saved one. A 404 is `NotFound` and is
/// never hidden behind an old copy; any other failure falls back to the saved copy when there is one.
#[allow(clippy::too_many_arguments)]
fn fetch_cached(
    t: &dyn Transport,
    file: &Path,
    url: &str,
    limit: u64,
    ttl: u64,
    now: u64,
    force: bool,
    valid: &dyn Fn(&[u8]) -> Result<(), String>,
) -> Result<Fetched, TauError> {
    let cached = read_cached(file).filter(|(b, _)| valid(b).is_ok());
    if let Some((body, m)) = &cached
        && !force
        && now.saturating_sub(m.fetched) < ttl
    {
        return Ok(Fetched {
            body: body.clone(),
            source: Source::Cache,
            fetched: m.fetched,
        });
    }
    let etag = cached.as_ref().and_then(|(_, m)| m.etag.clone());
    let fall_back = |why: String, cached: Option<(Vec<u8>, Meta)>| match cached {
        Some((body, m)) => Ok(Fetched {
            body,
            source: Source::Offline(why),
            fetched: m.fetched,
        }),
        None => Err(err(ErrorCode::Io, why)),
    };
    let r = match t.get(url, etag.as_deref(), limit) {
        Ok(r) => r,
        Err(e) => return fall_back(e.message, cached),
    };
    match r.status {
        304 => match cached {
            Some((body, m)) => {
                let _ = write_cached(
                    file,
                    &body,
                    &Meta {
                        etag: m.etag,
                        fetched: now,
                    },
                );
                Ok(Fetched {
                    body,
                    source: Source::NotModified,
                    fetched: now,
                })
            }
            None => Err(err(
                ErrorCode::Io,
                "The server said the file is unchanged, but there is no saved copy.",
            )),
        },
        200 => match valid(&r.body) {
            Ok(()) => {
                write_cached(
                    file,
                    &r.body,
                    &Meta {
                        etag: r.etag,
                        fetched: now,
                    },
                )?;
                Ok(Fetched {
                    body: r.body,
                    source: Source::Network,
                    fetched: now,
                })
            }
            Err(why) => fall_back(format!("The file could not be read: {why}"), cached),
        },
        404 => Err(err(ErrorCode::NotFound, "That file is not on the server.")),
        403 | 429 => fall_back(limit_message(r.rate_reset, now), cached),
        other => fall_back(
            format!("The server answered with an error ({other})."),
            cached,
        ),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CatalogResult {
    pub catalog: Catalog,
    pub source: Source,
    /// Unix seconds of the last successful fetch of the core list.
    pub fetched: u64,
    /// Plain-words notes about other marketplace sources that could not be added to the list (the Library list is still shown).
    #[serde(default)]
    pub notes: Vec<String>,
}

/// The Game Bub Core Directory catalog (`https://cores.gamebub.net/cores.json`, `schema_version: 1`):
/// cached for [`CATALOG_TTL`], revalidated with ETags, and the saved copy when offline.
pub fn fetch_gamebub_catalog(
    t: &dyn Transport,
    cache: &Path,
    now: u64,
    force: bool,
) -> Result<CatalogResult, TauError> {
    let dir = root(cache);
    let f = fetch_cached(
        t,
        &dir.join("gamebub-cores.json"),
        tau_core::gamebub::GAMEBUB_CATALOG_URL,
        CATALOG_LIMIT,
        CATALOG_TTL,
        now,
        force,
        &|b| {
            tau_core::gamebub::parse_catalog(b)
                .map(|_| ())
                .map_err(|e| e.message)
        },
    )?;
    let catalog = tau_core::gamebub::parse_catalog(&f.body)?;
    Ok(CatalogResult {
        catalog,
        source: f.source,
        fetched: f.fetched,
        notes: Vec::new(),
    })
}

/// The catalog (v3 core list plus platform list): cached for [`CATALOG_TTL`], revalidated with ETags, and the saved
/// copies when offline.
pub fn fetch_catalog(
    t: &dyn Transport,
    cache: &Path,
    now: u64,
    force: bool,
) -> Result<CatalogResult, TauError> {
    let dir = root(cache);
    let platforms = fetch_cached(
        t,
        &dir.join("platforms.json"),
        PLATFORMS_URL,
        PLATFORMS_LIMIT,
        CATALOG_TTL,
        now,
        force,
        &|b| {
            serde_json::from_slice::<serde_json::Value>(b)
                .map(|_| ())
                .map_err(|e| e.to_string())
        },
    )?;
    let cores = fetch_cached(
        t,
        &dir.join("cores.json"),
        CATALOG_URL,
        CATALOG_LIMIT,
        CATALOG_TTL,
        now,
        force,
        &|b| {
            catalog::parse(b, &platforms.body)
                .map(|_| ())
                .map_err(|e| e.message)
        },
    )?;
    let catalog = catalog::parse(&cores.body, &platforms.body)?;
    // Either file being a saved copy makes the list a saved copy.
    let source = match (&cores.source, &platforms.source) {
        (Source::Offline(w), _) | (_, Source::Offline(w)) => Source::Offline(w.clone()),
        (s, _) => s.clone(),
    };
    Ok(CatalogResult {
        catalog,
        source,
        fetched: cores.fetched,
        notes: Vec::new(),
    })
}

/// Star ratings and player counts, by lowercase core id.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PopularityResult {
    pub cores: BTreeMap<String, Popularity>,
    /// Whether each list is there (now, or as a saved copy). The page offers a sort order only for a list it has.
    pub has_ratings: bool,
    pub has_players: bool,
    /// Unix seconds of the older of the two lists; 0 when there is none.
    pub fetched: u64,
}

/// The ratings and player counts of the openFPGA cores API: two public lists, cached like the catalog, saved copies when offline. It
/// never fails: a list that cannot be had is left out, because the Marketplace works without it. Nothing about the user is sent.
pub fn fetch_popularity(
    t: &dyn Transport,
    cache: &Path,
    now: u64,
    force: bool,
) -> PopularityResult {
    type List = BTreeMap<String, (u32, u32)>;
    let dir = root(cache);
    let get = |file: &str, url: &str, parse: fn(&[u8]) -> Result<List, TauError>| {
        let valid = |b: &[u8]| parse(b).map(|_| ()).map_err(|e| e.message);
        let f = fetch_cached(
            t,
            &dir.join(file),
            url,
            POPULARITY_LIMIT,
            CATALOG_TTL,
            now,
            force,
            &valid,
        )
        .ok()?;
        Some((parse(&f.body).ok()?, f.fetched))
    };
    let scores = get("ratings.json", SCORES_URL, popularity::parse_scores);
    let players = get("players.json", PLAYERS_URL, popularity::parse_players);
    PopularityResult {
        has_ratings: scores.is_some(),
        has_players: players.is_some(),
        fetched: [&scores, &players]
            .into_iter()
            .flatten()
            .map(|(_, at)| *at)
            .min()
            .unwrap_or(0),
        cores: popularity::combine(
            &scores.map(|s| s.0).unwrap_or_default(),
            &players.map(|p| p.0).unwrap_or_default(),
        ),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReleaseResult {
    pub release: CoreRelease,
    pub source: Source,
    pub fetched: u64,
}

/// The release to install (newest unless `version` is given), straight from the catalog; when `lookup_digest` is true and
/// the address is a GitHub release asset, one best-effort API request adds the size and SHA-256 GitHub publishes for it
/// (cached for [`RELEASE_TTL`]). The lookup failing for any reason (offline, rate limit, no digest) is not an error: the
/// release simply has no checksum and the plan shows the notice.
pub fn resolve_release(
    t: &dyn Transport,
    cache: &Path,
    core: &CatalogCore,
    version: Option<&str>,
    now: u64,
    lookup_digest: bool,
) -> Result<ReleaseResult, TauError> {
    let mut release = catalog_release::release_from_catalog(core, version)?;
    let mut source = Source::Cache;
    let mut fetched = now;
    if lookup_digest && let Some(api) = catalog_release::digest_lookup_url(&release.download.url) {
        let key = format!("{:x}", Sha256::digest(api.as_bytes()));
        let file = root(cache)
            .join("digests")
            .join(format!("{}.json", &key[..24]));
        let name = release.download.name.clone();
        if let Ok(got) = fetch_cached(
            t,
            &file,
            &api,
            DIGEST_LIMIT,
            RELEASE_TTL,
            now,
            false,
            &|b| {
                catalog_release::asset_digest(b, &name)
                    .map(|_| ())
                    .ok_or_else(|| "the release does not list this file".to_string())
            },
        ) && let Some((size, sha)) = catalog_release::asset_digest(&got.body, &name)
        {
            release.download.size = size;
            release.download.sha256 = sha;
            source = got.source;
            fetched = got.fetched;
        }
    }
    Ok(ReleaseResult {
        release,
        source,
        fetched,
    })
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Checksum {
    /// GitHub's published SHA-256 matched the bytes.
    Verified,
    /// No checksum is published for this file: the bytes are what GitHub served, nothing more is known.
    NotPublished,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CoreDownloaded {
    pub path: String,
    pub bytes: u64,
    pub sha256: String,
    pub checksum: Checksum,
}

/// Computes the cached zip path inside `dest_dir` (`<id>.<tag>.zip`) shared by both
/// [`download_core`] and [`fetch_or_load_core_facts`] so comparing a core pre-caches its zip
/// for instant install.
pub fn cached_download_path(dest_dir: &Path, core: &CatalogCore, release: &CoreRelease) -> PathBuf {
    let safe_tag: String = release
        .tag
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '.' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    dest_dir.join(format!(
        "{}.{}.zip",
        core.id.replace(' ', "_"),
        &safe_tag[..safe_tag.len().min(40)]
    ))
}

fn hash_file_sha256(path: &Path) -> Result<(u64, String), TauError> {
    let mut file = fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    let mut total = 0u64;
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        total += n as u64;
    }
    Ok((total, format!("{:x}", hasher.finalize())))
}

/// Downloads the release zip into `dest_dir` (`<id>.<tag>.zip`, written as `.part` first). The address must be one of the
/// two shapes the library uses; when GitHub's size is known it must match; a published digest must match the bytes.
/// If a valid cached zip is already present at the destination path and matches any known size and digest, it is reused
/// without downloading again.
pub fn download_core(
    t: &dyn Transport,
    core: &CatalogCore,
    release: &CoreRelease,
    dest_dir: &Path,
    max_bytes: u64,
) -> Result<CoreDownloaded, TauError> {
    let d = &release.download;
    if catalog_release::parse_download_url(&d.url).is_none() {
        return Err(err(
            ErrorCode::InvalidPathReference,
            "That download address is not one Omega accepts.",
        ));
    }
    if d.size > max_bytes {
        return Err(err(
            ErrorCode::InstallRefused,
            format!(
                "The download is {} MB, over the {} MB limit.",
                d.size >> 20,
                max_bytes >> 20
            ),
        ));
    }
    fs::create_dir_all(dest_dir)?;
    let path = cached_download_path(dest_dir, core, release);
    if path.is_file()
        && let Ok((bytes, sha)) = hash_file_sha256(&path)
        && bytes > 0
        && bytes <= max_bytes
        && (d.size == 0 || bytes == d.size)
    {
        match &d.sha256 {
            Some(want) if *want == sha => {
                return Ok(CoreDownloaded {
                    path: path.to_string_lossy().into_owned(),
                    bytes,
                    sha256: sha,
                    checksum: Checksum::Verified,
                });
            }
            None => {
                return Ok(CoreDownloaded {
                    path: path.to_string_lossy().into_owned(),
                    bytes,
                    sha256: sha,
                    checksum: Checksum::NotPublished,
                });
            }
            Some(_) => {
                // Cached file did not match the published checksum; re-download cleanly.
            }
        }
    }
    let part = path.with_extension("zip.part");
    let (status, bytes, sha) = t.download(&d.url, max_bytes, &part)?;
    let fail = |msg: String| {
        let _ = fs::remove_file(&part);
        Err(err(ErrorCode::Io, msg))
    };
    if status != 200 {
        return fail(match status {
            404 => "That release file is no longer on GitHub.".into(),
            403 | 429 => limit_message(None, 0),
            s => format!("GitHub answered with an error ({s})."),
        });
    }
    if d.size != 0 && bytes != d.size {
        return fail(format!(
            "The download is {bytes} bytes but the release lists {}: it was cut short or changed.",
            d.size
        ));
    }
    let checksum = match &d.sha256 {
        Some(want) if *want != sha => {
            return fail(
                "The download does not match the checksum GitHub publishes for it.".into(),
            );
        }
        Some(_) => Checksum::Verified,
        None => Checksum::NotPublished,
    };
    fs::rename(&part, &path)?;
    Ok(CoreDownloaded {
        path: path.to_string_lossy().into_owned(),
        bytes,
        sha256: sha,
        checksum,
    })
}

fn write_json_atomic(path: &Path, bytes: &[u8]) -> Result<(), TauError> {
    static TMP_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let seq = TMP_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let tmp = path.with_extension(format!("json.tmp.{}.{}", std::process::id(), seq));
    fs::write(&tmp, bytes)?;
    fs::rename(&tmp, path).inspect_err(|_| {
        let _ = fs::remove_file(&tmp);
    })?;
    Ok(())
}

fn release_for_facts(core: &CatalogCore) -> Result<CoreRelease, TauError> {
    if let Ok(rel) = catalog_release::release_from_catalog(core, None) {
        return Ok(rel);
    }
    let addr = catalog_release::parse_download_url(&core.download_url).ok_or_else(|| {
        err(
            ErrorCode::InvalidPathReference,
            "The catalog lists a download address Omega does not recognise as a GitHub zip.",
        )
    })?;
    Ok(CoreRelease {
        tag: addr.reference,
        is_release: addr.is_release,
        version: core.version.clone(),
        published: core.release_date.clone(),
        download: catalog_release::CoreDownload {
            name: addr.file,
            url: core.download_url.clone(),
            size: 0,
            sha256: None,
        },
    })
}

fn fetch_release_readme(transport: &dyn Transport, download_url: &str) -> Option<(String, String)> {
    let (owner, repo, tag) = tau_core::core_facts::parse_github_readme_ref(download_url)?;
    for name in ["README.md", "readme.md"] {
        let url = format!("https://raw.githubusercontent.com/{owner}/{repo}/{tag}/{name}");
        match transport.get(&url, None, README_LIMIT) {
            Ok(resp) if resp.status == 200 && !resp.body.is_empty() => {
                let text = String::from_utf8_lossy(&resp.body).into_owned();
                return Some((text, tag));
            }
            Ok(resp) if resp.status == 404 => continue,
            _ => return None,
        }
    }
    None
}

/// Loads or extracts deterministic [`tau_core::core_facts::CoreFacts`] for `core`, keyed by
/// `core.download_url` inside `<cache_dir>/marketplace/facts/<hash>.json`.
///
/// Order when `!force`:
/// 1. Local disk cache (`facts/<sha256-prefix>.json`)
/// 2. Optional static `feed` (matched by `download_url`, or `(core_id, version)`)
/// 3. Cached or freshly downloaded release zip in `<cache_dir>/marketplace/downloads/` (shared
///    with [`download_core`] so comparing a core pre-caches its zip for instant install), followed
///    by best-effort release-tag `README.md` quote extraction via `raw.githubusercontent.com`.
pub fn fetch_or_load_core_facts(
    transport: &dyn Transport,
    cache_dir: &Path,
    core: &CatalogCore,
    feed: Option<&std::collections::BTreeMap<String, tau_core::core_facts::CoreFacts>>,
    force: bool,
) -> Result<tau_core::core_facts::CoreFacts, TauError> {
    if core.download_url.trim().is_empty() {
        return Ok(tau_core::core_facts::fallback_from_catalog(core));
    }

    let key = format!("{:x}", Sha256::digest(core.download_url.as_bytes()));
    let facts_file = root(cache_dir)
        .join("facts")
        .join(format!("{}.json", &key[..24]));

    if !force {
        if let Ok(bytes) = fs::read(&facts_file)
            && let Ok(cached) = serde_json::from_slice::<tau_core::core_facts::CoreFacts>(&bytes)
            && cached.download_url == core.download_url
        {
            return Ok(cached);
        }
        if let Some(feed_map) = feed {
            let from_feed = feed_map
                .get(&core.download_url)
                .or_else(|| {
                    (!core.version.is_empty())
                        .then(|| format!("{}@{}", core.id, core.version))
                        .and_then(|k| feed_map.get(&k))
                })
                .or_else(|| {
                    (!core.version.is_empty()).then(|| {
                        feed_map.values().find(|f| {
                            f.core_id.eq_ignore_ascii_case(&core.id) && f.version == core.version
                        })
                    })?
                });
            if let Some(found) = from_feed {
                if let Ok(bytes) = serde_json::to_vec(found) {
                    let _ = write_json_atomic(&facts_file, &bytes);
                }
                return Ok(found.clone());
            }
        }
    }

    let release = release_for_facts(core)?;
    let downloads_dir = root(cache_dir).join("downloads");
    let zip_path = cached_download_path(&downloads_dir, core, &release);
    if force {
        let _ = fs::remove_file(&zip_path);
    }
    if !zip_path.is_file() {
        let max_zip = tau_core::core_package::Limits::default().max_zip_bytes;
        download_core(transport, core, &release, &downloads_dir, max_zip)?;
    }

    let mut facts = tau_core::core_facts::extract_from_zip(&zip_path, core)?;
    if let Some((readme_md, tag)) = fetch_release_readme(transport, &core.download_url) {
        tau_core::core_facts::attach_readme_quotes(&mut facts, &readme_md, &tag);
    }
    if let Ok(bytes) = serde_json::to_vec(&facts) {
        let _ = write_json_atomic(&facts_file, &bytes);
    }
    Ok(facts)
}

// ---- static core-facts feed --------------------------------------------------------------------------------------

/// Where the scheduled `core-facts-feed` workflow publishes `core-facts.json`. It is only ever contacted when the user
/// (or a build) opts in by setting [`FACTS_FEED_ENV`]; unset, nothing is requested and comparisons extract locally.
pub const DEFAULT_FACTS_FEED_URL: &str =
    "https://raw.githubusercontent.com/alfatreze/Tau-Omega/main/data/core-facts.json";
/// Environment variable that points the app at a feed (any URL on an allowed host, e.g. `raw.githubusercontent.com`).
pub const FACTS_FEED_ENV: &str = "TAU_CORE_FACTS_FEED_URL";
/// The only feed layout this build understands.
pub const FACTS_FEED_SCHEMA: u32 = 1;
const FACTS_FEED_LIMIT: u64 = 64 * 1024 * 1024;
const FACTS_FEED_FILE: &str = "core-facts-feed.json";

/// The versioned JSON document `core_facts_feed` writes: deterministic facts keyed by release `download_url`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StaticFactsFeed {
    pub schema_version: u32,
    /// UTC, `YYYY-MM-DDTHH:MM:SSZ`.
    #[serde(default)]
    pub generated_at: String,
    #[serde(default)]
    pub entries: BTreeMap<String, CoreFacts>,
}

impl StaticFactsFeed {
    pub fn new(generated_at: impl Into<String>, entries: BTreeMap<String, CoreFacts>) -> Self {
        Self {
            schema_version: FACTS_FEED_SCHEMA,
            generated_at: generated_at.into(),
            entries,
        }
    }

    /// Pretty, key-sorted JSON with a trailing newline, so an unchanged feed is byte-identical run to run.
    pub fn to_json(&self) -> Result<Vec<u8>, TauError> {
        let mut bytes = serde_json::to_vec_pretty(self).map_err(|e| {
            err(
                ErrorCode::Json,
                format!("The facts feed could not be written: {e}"),
            )
        })?;
        bytes.push(b'\n');
        Ok(bytes)
    }
}

/// Parses a whole feed document; only `schema_version == 1` is accepted (empty `entries` is fine).
pub fn parse_static_facts_feed_document(bytes: &[u8]) -> Result<StaticFactsFeed, TauError> {
    #[derive(Deserialize)]
    struct Header {
        schema_version: u32,
    }
    let bad = |e: serde_json::Error| {
        err(
            ErrorCode::Json,
            format!("The core facts feed is not valid: {e}"),
        )
    };
    let header: Header = serde_json::from_slice(bytes).map_err(bad)?;
    if header.schema_version != FACTS_FEED_SCHEMA {
        return Err(err(
            ErrorCode::Json,
            format!(
                "The core facts feed uses schema {}, this app reads schema {FACTS_FEED_SCHEMA}.",
                header.schema_version
            ),
        ));
    }
    serde_json::from_slice(bytes).map_err(bad)
}

/// The feed's `entries`, keyed by `download_url`.
pub fn parse_static_facts_feed(bytes: &[u8]) -> Result<BTreeMap<String, CoreFacts>, TauError> {
    parse_static_facts_feed_document(bytes).map(|f| f.entries)
}

/// The optional static feed for [`fetch_or_load_core_facts`]; `None` means "extract from the zips yourself" and is
/// never an error. The URL is `feed_url`, else [`FACTS_FEED_ENV`]; with neither, only an already-saved copy is used and
/// no request is made. With a URL the saved copy is trusted for `ttl_secs`, then revalidated by ETag; an unreachable
/// server, a 404 or an unreadable body falls back to the saved copy (if valid) rather than failing the comparison.
pub fn load_static_facts_feed(
    transport: &dyn Transport,
    cache_dir: &Path,
    feed_url: Option<&str>,
    ttl_secs: u64,
    now_secs: u64,
    force: bool,
) -> Option<BTreeMap<String, CoreFacts>> {
    let file = root(cache_dir).join(FACTS_FEED_FILE);
    let saved = || {
        fs::read(&file)
            .ok()
            .and_then(|b| parse_static_facts_feed(&b).ok())
    };
    let url = feed_url
        .map(str::to_string)
        .or_else(|| std::env::var(FACTS_FEED_ENV).ok())
        .map(|u| u.trim().to_string())
        .filter(|u| !u.is_empty());
    let Some(url) = url else {
        return saved();
    };
    match fetch_cached(
        transport,
        &file,
        &url,
        FACTS_FEED_LIMIT,
        ttl_secs,
        now_secs,
        force,
        &|b| {
            parse_static_facts_feed(b)
                .map(|_| ())
                .map_err(|e| e.message)
        },
    ) {
        Ok(f) => parse_static_facts_feed(&f.body).ok().or_else(saved),
        Err(_) => saved(),
    }
}

/// What one [`build_static_facts_feed`] run did, per core.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FeedBuildStats {
    pub reused: usize,
    pub extracted: usize,
    pub failed: usize,
}

/// Builds the entries of a feed from `catalog`: a `download_url` already in `existing` is carried forward verbatim
/// (nothing downloaded; curated quotes and `facts_hash` survive), anything else is downloaded, extracted with
/// [`tau_core::core_facts::extract_from_zip`] and given its release-tag README quotes, exactly as the app does. A core
/// that fails is logged through `log` and skipped; it never aborts the run.
///
/// `only` (core ids, case-insensitive) and `limit` narrow the cores looked at; a narrowed run keeps every other
/// existing entry, a full run drops entries whose `download_url` the catalog no longer offers.
pub fn build_static_facts_feed(
    transport: &dyn Transport,
    cache_dir: &Path,
    catalog: &Catalog,
    existing: &BTreeMap<String, CoreFacts>,
    only: &[String],
    limit: Option<usize>,
    log: &mut dyn FnMut(&str),
) -> (BTreeMap<String, CoreFacts>, FeedBuildStats) {
    let narrowed = !only.is_empty() || limit.is_some();
    let mut entries = if narrowed {
        existing.clone()
    } else {
        BTreeMap::new()
    };
    let mut stats = FeedBuildStats::default();
    let wanted = catalog
        .cores
        .iter()
        .filter(|c| !c.download_url.trim().is_empty())
        .filter(|c| only.is_empty() || only.iter().any(|o| o.eq_ignore_ascii_case(&c.id)))
        .take(limit.unwrap_or(usize::MAX));
    for core in wanted {
        if let Some(found) = existing.get(&core.download_url) {
            entries.insert(core.download_url.clone(), found.clone());
            stats.reused += 1;
            log(&format!("reused    {}", core.id));
            continue;
        }
        match fetch_or_load_core_facts(transport, cache_dir, core, None, false) {
            Ok(facts) => {
                entries.insert(core.download_url.clone(), facts);
                stats.extracted += 1;
                log(&format!("extracted {}", core.id));
            }
            Err(e) => {
                stats.failed += 1;
                log(&format!("failed    {}: {}", core.id, e.message));
            }
        }
    }
    (entries, stats)
}

// ---- art -------------------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ArtKind {
    /// The 36x36 core icon.
    Icon,
    /// The 521x165 platform banner.
    Banner,
}

/// A PNG of the expected shape and size, else a reason. The library's art is plain grayscale; anything else is refused
/// rather than handed to the UI.
fn check_png(b: &[u8], kind: ArtKind) -> Result<(), String> {
    if b.len() < 33 || &b[..8] != b"\x89PNG\r\n\x1a\n" || &b[12..16] != b"IHDR" {
        return Err("not a PNG".into());
    }
    let (w, h) = (
        u32::from_be_bytes([b[16], b[17], b[18], b[19]]),
        u32::from_be_bytes([b[20], b[21], b[22], b[23]]),
    );
    let ok = match kind {
        ArtKind::Icon => (w, h) == (36, 36),
        ArtKind::Banner => w <= 640 && h <= 240 && w >= 100,
    };
    ok.then_some(())
        .ok_or_else(|| format!("unexpected picture size {w}x{h}"))
}

/// A GitHub account's profile picture (`https://github.com/<owner>.png`, which GitHub redirects to its own image host), as PNG or
/// JPEG bytes, cached for a week. Only a plain login is accepted (letters, digits, hyphens). `Ok(None)` when there is none.
pub fn fetch_avatar(
    t: &dyn Transport,
    cache: &Path,
    owner: &str,
    now: u64,
) -> Result<Option<Vec<u8>>, TauError> {
    if owner.is_empty()
        || owner.len() > 39
        || !owner.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
    {
        return Ok(None);
    }
    let dir = root(cache).join("art");
    let file = dir.join(format!("avatar-{}.img", owner.to_ascii_lowercase()));
    let url = format!("https://github.com/{owner}.png?size=72");
    let image = |b: &[u8]| {
        if b.starts_with(b"\x89PNG\r\n\x1a\n") || b.starts_with(&[0xFF, 0xD8, 0xFF]) {
            Ok(())
        } else {
            Err("not a PNG or JPEG".to_string())
        }
    };
    match fetch_cached(t, &file, &url, ART_LIMIT, ART_TTL, now, false, &image) {
        Ok(f) => Ok(Some(f.body)),
        Err(e) if e.code == ErrorCode::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// What GitHub says about a core's repository: its description and licence, and how often the release files were downloaded.
/// Two requests (the repository, then its releases), each cached for [`RELEASE_TTL`] so opening a core again within the hour asks
/// nothing (GitHub allows 60 unauthenticated requests an hour). The download counts are best effort: when only the repository
/// answers, the description is still shown. Nothing about the user or the card is sent.
pub fn fetch_repo_details(
    t: &dyn Transport,
    cache: &Path,
    owner: &str,
    repo: &str,
    now: u64,
    force: bool,
) -> Result<RepoDetails, TauError> {
    let plain = |s: &str| {
        !s.is_empty()
            && s.len() <= 100
            && s.chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    };
    if !plain(owner) || !plain(repo) {
        return Err(err(
            ErrorCode::InvalidPathReference,
            "That repository name has characters Omega does not look up.",
        ));
    }
    let dir = root(cache).join("repo");
    let name = format!(
        "{}__{}",
        owner.to_ascii_lowercase(),
        repo.to_ascii_lowercase()
    );
    let info = fetch_cached(
        t,
        &dir.join(format!("{name}.json")),
        &format!("https://api.github.com/repos/{owner}/{repo}"),
        DIGEST_LIMIT,
        RELEASE_TTL,
        now,
        force,
        &|b| repo_info::parse_repo(b).map(|_| ()).map_err(|e| e.message),
    )
    .and_then(|f| repo_info::parse_repo(&f.body).map(|i| (i, f.fetched)));
    let downloads = fetch_cached(
        t,
        &dir.join(format!("{name}-releases.json")),
        &format!(
            "https://api.github.com/repos/{owner}/{repo}/releases?per_page={}",
            repo_info::RELEASES_PER_PAGE
        ),
        DIGEST_LIMIT * 4,
        RELEASE_TTL,
        now,
        force,
        &|b| {
            repo_info::parse_downloads(b)
                .map(|_| ())
                .map_err(|e| e.message)
        },
    )
    .and_then(|f| repo_info::parse_downloads(&f.body).map(|d| (d, f.fetched)));
    match (info, downloads) {
        (Err(e), Err(_)) => Err(e),
        (info, downloads) => Ok(RepoDetails {
            fetched: info
                .as_ref()
                .ok()
                .map(|x| x.1)
                .or_else(|| downloads.as_ref().ok().map(|x| x.1))
                .unwrap_or(now),
            info: info.ok().map(|x| x.0),
            downloads: downloads.ok().map(|x| x.0),
        }),
    }
}

/// Most pictures the details sheet shows for a core.
pub const GALLERY_MAX: usize = 6;
/// One picture of a README may be this large (screenshots are PNGs of a few hundred KB).
const GALLERY_IMAGE_LIMIT: u64 = 1536 * 1024;
const README_LIMIT: u64 = 400 * 1024;

/// A picture from a core's README, checked to really be an image.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GalleryPicture {
    pub alt: String,
    pub mime: &'static str,
    pub bytes: Vec<u8>,
}

/// The pictures a core's README shows (at most [`GALLERY_MAX`]), for the details sheet's gallery. The README is cached for an hour, each
/// picture for a week. Only GitHub's own picture addresses are ever followed (`github_release::readme_pictures`), a file that is not
/// really a PNG, JPEG, GIF or WebP is dropped, and a picture that cannot be fetched is skipped, never an error. `Ok(vec![])` when the
/// repository has no README or shows no pictures.
pub fn fetch_gallery(
    t: &dyn Transport,
    cache: &Path,
    owner: &str,
    repo: &str,
    now: u64,
    force: bool,
) -> Result<Vec<GalleryPicture>, TauError> {
    let plain = |s: &str| {
        !s.is_empty()
            && s.len() <= 100
            && s.chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    };
    if !plain(owner) || !plain(repo) {
        return Err(err(
            ErrorCode::InvalidPathReference,
            "That repository name has characters Omega does not look up.",
        ));
    }
    let dir = root(cache).join("gallery");
    let name = format!(
        "{}__{}",
        owner.to_ascii_lowercase(),
        repo.to_ascii_lowercase()
    );
    let text_ok = |b: &[u8]| {
        if b.is_empty() {
            Err("empty".to_string())
        } else {
            Ok(())
        }
    };
    let mut readme = None;
    for file in ["README.md", "readme.md", "README.markdown"] {
        let url = format!("https://raw.githubusercontent.com/{owner}/{repo}/HEAD/{file}");
        match fetch_cached(
            t,
            &dir.join(format!("{name}.readme")),
            &url,
            README_LIMIT,
            RELEASE_TTL,
            now,
            force,
            &text_ok,
        ) {
            Ok(f) => {
                readme = Some(String::from_utf8_lossy(&f.body).into_owned());
                break;
            }
            Err(e) if e.code == ErrorCode::NotFound => {}
            Err(e) => return Err(e),
        }
    }
    let Some(readme) = readme else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    for pic in github_release::readme_pictures(&readme, owner, repo, GALLERY_MAX) {
        let key = format!("{:x}", Sha256::digest(pic.url.as_bytes()));
        let image = |b: &[u8]| {
            crate::github_source::image_kind(b)
                .map(|_| ())
                .ok_or_else(|| "not a picture".to_string())
        };
        if let Ok(f) = fetch_cached(
            t,
            &dir.join(format!("{name}-{}.img", &key[..16])),
            &pic.url,
            GALLERY_IMAGE_LIMIT,
            ART_TTL,
            now,
            force,
            &image,
        ) && let Some(mime) = crate::github_source::image_kind(&f.body)
        {
            out.push(GalleryPicture {
                alt: pic.alt,
                mime,
                bytes: f.body,
            });
        }
    }
    Ok(out)
}

/// What [`fetch_repo_details`] found: either part may be missing when its request failed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepoDetails {
    pub info: Option<RepoInfo>,
    pub downloads: Option<Downloads>,
    pub fetched: u64,
}

/// The core's icon or its platform's banner (PNG bytes), cached for a week and revalidated with the ETag. `Ok(None)` when
/// the library has no picture for it (a 404 is remembered for the same week so it is not asked again).
pub fn fetch_art(
    t: &dyn Transport,
    cache: &Path,
    core: &CatalogCore,
    kind: ArtKind,
    now: u64,
    force: bool,
) -> Result<Option<Vec<u8>>, TauError> {
    let (url, name) = match kind {
        ArtKind::Icon => (
            core.icon_url(),
            format!("icon-{}", core.id.to_ascii_lowercase()),
        ),
        ArtKind::Banner => (core.banner_url(), format!("banner-{}", core.platform_id)),
    };
    let Some(url) = url else { return Ok(None) };
    let dir = root(cache).join("art");
    let file = dir.join(format!("{name}.png"));
    let missing = dir.join(format!("{name}.none"));
    if !force
        && let Ok(m) = fs::metadata(&missing)
        && m.modified()
            .ok()
            .and_then(|t| t.elapsed().ok())
            .is_some_and(|age| age.as_secs() < ART_TTL)
    {
        return Ok(None);
    }
    match fetch_cached(t, &file, &url, ART_LIMIT, ART_TTL, now, force, &|b| {
        check_png(b, kind)
    }) {
        Ok(f) => Ok(Some(f.body)),
        Err(e) if e.code == ErrorCode::NotFound => {
            fs::create_dir_all(&dir)?;
            fs::write(&missing, b"")?;
            Ok(None)
        }
        Err(e) => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    const CORES: &[u8] = include_bytes!("../../../testdata/openfpga/cores_v3.json");
    const PLATFORMS: &[u8] = include_bytes!("../../../testdata/openfpga/platforms_v3.json");
    const RELEASE: &[u8] = include_bytes!("../../../testdata/openfpga/arduboy_release.json");

    /// Scripted answers, in order; records what was asked.
    #[derive(Default)]
    struct Fake {
        script: RefCell<Vec<Result<Response, TauError>>>,
        asked: RefCell<Vec<(String, Option<String>)>>,
        file: RefCell<Vec<u8>>,
    }

    impl Fake {
        fn push(&self, r: Result<Response, TauError>) -> &Self {
            self.script.borrow_mut().push(r);
            self
        }
    }

    fn ok(status: u16, body: &[u8], etag: Option<&str>) -> Result<Response, TauError> {
        Ok(Response {
            status,
            etag: etag.map(str::to_string),
            body: body.to_vec(),
            ..Response::default()
        })
    }

    impl Transport for Fake {
        fn get(&self, url: &str, inm: Option<&str>, _limit: u64) -> Result<Response, TauError> {
            self.asked
                .borrow_mut()
                .push((url.to_string(), inm.map(str::to_string)));
            self.script.borrow_mut().remove(0)
        }
        fn download(
            &self,
            url: &str,
            _limit: u64,
            dest: &Path,
        ) -> Result<(u16, u64, String), TauError> {
            self.asked.borrow_mut().push((url.to_string(), None));
            let body = self.file.borrow().clone();
            fs::write(dest, &body)?;
            Ok((
                200,
                body.len() as u64,
                format!("{:x}", Sha256::digest(&body)),
            ))
        }
    }

    fn scratch() -> PathBuf {
        static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let d = std::env::temp_dir().join(format!(
            "tau-mkt-{}-{}",
            std::process::id(),
            N.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
        ));
        fs::create_dir_all(&d).unwrap();
        d
    }
    fn arduboy() -> CatalogCore {
        catalog::parse(CORES, PLATFORMS)
            .unwrap()
            .find("agg23.Arduboy")
            .unwrap()
            .clone()
    }
    fn offline() -> Result<Response, TauError> {
        Err(err(
            ErrorCode::Io,
            "Could not reach the server. Are you offline?",
        ))
    }
    /// A tiny valid PNG header of the given size (the checks read only the signature and IHDR).
    fn png(w: u32, h: u32) -> Vec<u8> {
        let mut v = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        v.extend(w.to_be_bytes());
        v.extend(h.to_be_bytes());
        v.extend([8, 0, 0, 0, 0, 0, 0, 0, 0]);
        v
    }

    #[test]
    fn popularity_is_cached_and_a_missing_list_never_fails_the_page() {
        const SCORES: &[u8] =
            br#"{"data":{"a.B":{"n":2,"questions":{"rating":{"4":1,"5":1,"total":2}}}}}"#;
        const PLAYERS: &[u8] = br#"{"data":{"a.B":{"platform_id":"b","players":7,"share":0.5}}}"#;
        let (dir, f) = (scratch(), Fake::default());
        f.push(ok(200, SCORES, None)).push(ok(200, PLAYERS, None));
        let r = fetch_popularity(&f, &dir, 1000, false);
        assert!(r.has_ratings && r.has_players && r.fetched == 1000);
        assert_eq!(
            (r.cores["a.b"].rating_tenths, r.cores["a.b"].players),
            (45, 7)
        );
        // inside the TTL nothing is asked; the two addresses carry nothing about the user
        assert_eq!(fetch_popularity(&f, &dir, 1060, false).cores, r.cores);
        let asked: Vec<String> = f.asked.borrow().iter().map(|a| a.0.clone()).collect();
        assert_eq!(asked, [SCORES_URL, PLAYERS_URL]);
        assert!(asked.iter().all(|u| host_allowed(u)));
        assert!(!host_allowed(
            "https://openfpga-cores.mattpannella.workers.dev.evil.example/"
        ));
        // offline later: the saved copies, with their age
        let later = 1000 + CATALOG_TTL + 1;
        f.push(offline()).push(offline());
        let r = fetch_popularity(&f, &dir, later, false);
        assert!(r.has_ratings && r.has_players && r.fetched == 1000);
        // never fetched, and only one of the lists answers
        let (dir, f) = (scratch(), Fake::default());
        f.push(ok(503, b"{}", None)).push(ok(200, PLAYERS, None));
        let r = fetch_popularity(&f, &dir, 1000, false);
        assert!(!r.has_ratings && r.has_players);
        assert_eq!((r.cores["a.b"].ratings, r.cores["a.b"].players), (0, 7));
        // neither: an empty answer, not an error; a page that is not the list is not kept
        let (dir, f) = (scratch(), Fake::default());
        f.push(ok(200, b"<html>", None)).push(ok(404, b"", None));
        let r = fetch_popularity(&f, &dir, 1000, false);
        assert!(!r.has_ratings && !r.has_players && r.cores.is_empty() && r.fetched == 0);
        assert!(!dir.join("marketplace/ratings.json").exists());
    }

    #[test]
    fn catalog_is_cached_revalidated_and_survives_offline() {
        let (dir, f) = (scratch(), Fake::default());
        f.push(ok(200, PLATFORMS, Some("\"p1\"")))
            .push(ok(200, CORES, Some("\"v1\"")));
        let r = fetch_catalog(&f, &dir, 1000, false).unwrap();
        assert_eq!(
            (r.source.clone(), r.catalog.cores.len()),
            (Source::Network, 44)
        );
        // inside the TTL: no request at all
        assert_eq!(
            fetch_catalog(&f, &dir, 1000 + 60, false).unwrap().source,
            Source::Cache
        );
        assert_eq!(f.asked.borrow().len(), 2);
        // after the TTL: conditional requests with the saved ETags; 304 keeps the copy and renews the age
        f.push(ok(304, b"", None)).push(ok(304, b"", None));
        let r = fetch_catalog(&f, &dir, 1000 + CATALOG_TTL + 1, false).unwrap();
        assert_eq!(r.source, Source::NotModified);
        assert_eq!(f.asked.borrow()[2].1.as_deref(), Some("\"p1\""));
        assert_eq!(f.asked.borrow()[3].1.as_deref(), Some("\"v1\""));
        assert_eq!(
            fetch_catalog(&f, &dir, 1000 + CATALOG_TTL + 100, false)
                .unwrap()
                .source,
            Source::Cache
        );
        // forced refresh while offline: the saved copy, labelled with the reason
        f.push(offline()).push(offline());
        let r = fetch_catalog(&f, &dir, 1000 + CATALOG_TTL + 200, true).unwrap();
        assert!(matches!(&r.source, Source::Offline(why) if why.contains("offline")));
        assert_eq!(r.catalog.cores.len(), 44);
        fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn catalog_offline_without_a_copy_is_an_error_and_garbage_never_replaces_a_good_copy() {
        let (dir, f) = (scratch(), Fake::default());
        f.push(offline());
        assert!(fetch_catalog(&f, &dir, 1, false).is_err());
        f.push(ok(200, PLATFORMS, None)).push(ok(200, CORES, None));
        fetch_catalog(&f, &dir, 10, false).unwrap();
        f.push(ok(200, PLATFORMS, None))
            .push(ok(200, b"<html>captive portal</html>", Some("x")));
        let r = fetch_catalog(&f, &dir, 10 + CATALOG_TTL + 1, false).unwrap();
        assert!(matches!(r.source, Source::Offline(_)));
        assert_eq!(r.catalog.cores.len(), 44);
        f.push(ok(200, PLATFORMS, None)).push(ok(500, b"", None));
        assert!(matches!(
            fetch_catalog(&f, &dir, 10 + CATALOG_TTL + 2, true)
                .unwrap()
                .source,
            Source::Offline(_)
        ));
        fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn the_release_needs_no_request_and_the_checksum_lookup_is_best_effort() {
        let (dir, f, core) = (scratch(), Fake::default(), arduboy());
        // no lookup asked for: nothing is requested
        let r = resolve_release(&f, &dir, &core, None, 5000, false).unwrap();
        assert_eq!(
            (r.release.tag.as_str(), r.release.download.sha256.clone()),
            ("0.9.0", None)
        );
        assert!(f.asked.borrow().is_empty());
        // lookup: the size and (absent) digest of the real release
        f.push(ok(200, RELEASE, Some("\"r1\"")));
        let r = resolve_release(&f, &dir, &core, None, 5000, true).unwrap();
        assert_eq!(
            (
                r.release.download.size,
                r.release.download.sha256.clone(),
                r.source.clone()
            ),
            (257_119, None, Source::Network)
        );
        assert_eq!(
            f.asked.borrow()[0].0,
            "https://api.github.com/repos/agg23/openfpga-arduboy/releases/tags/0.9.0"
        );
        // cached for the hour
        assert_eq!(
            resolve_release(&f, &dir, &core, None, 5100, true)
                .unwrap()
                .source,
            Source::Cache
        );
        assert_eq!(f.asked.borrow().len(), 1);
        // limit hit, offline, 404: still a release, with no checksum
        let dir2 = scratch();
        for answer in [
            Ok(Response {
                status: 403,
                rate_reset: Some(9999),
                ..Response::default()
            }),
            offline(),
            ok(404, b"{}", None),
            ok(200, b"{\"assets\":[]}", None),
        ] {
            f.push(answer);
            let r = resolve_release(&f, &dir2, &core, None, 5000, true).unwrap();
            assert_eq!(
                (r.release.download.size, r.release.download.sha256),
                (0, None)
            );
        }
        fs::remove_dir_all(dir).ok();
        fs::remove_dir_all(dir2).ok();
    }

    #[test]
    fn a_commit_pinned_download_never_asks_github_for_a_checksum() {
        let (dir, f) = (scratch(), Fake::default());
        let mut core = arduboy();
        core.history[0].download_url = "https://raw.githubusercontent.com/o/r/49b4091fb8d71116eb5920a88aae72b910322fa4/Releases/a.zip".into();
        let r = resolve_release(&f, &dir, &core, None, 1, true).unwrap();
        assert!(!r.release.is_release && f.asked.borrow().is_empty());
        fs::remove_dir_all(dir).ok();
    }

    fn release_for(core: &CatalogCore, body: &[u8], sha: Option<String>) -> CoreRelease {
        let mut r = catalog_release::release_from_catalog(core, None).unwrap();
        r.download.size = body.len() as u64;
        r.download.sha256 = sha;
        r
    }

    #[test]
    fn download_verifies_size_and_checksum_and_labels_the_missing_one() {
        let (dir, f, core) = (scratch(), Fake::default(), arduboy());
        let body = b"PK pretend zip".to_vec();
        *f.file.borrow_mut() = body.clone();
        let good = format!("{:x}", Sha256::digest(&body));
        // no checksum published: allowed, labelled
        let d = download_core(&f, &core, &release_for(&core, &body, None), &dir, 1 << 20).unwrap();
        assert_eq!(d.checksum, Checksum::NotPublished);
        assert_eq!(fs::read(&d.path).unwrap(), body);
        assert!(d.path.ends_with("agg23.Arduboy.0.9.0.zip"));
        // size not known yet (catalog only): accepted
        let mut unknown = release_for(&core, &body, None);
        unknown.download.size = 0;
        assert!(download_core(&f, &core, &unknown, &dir, 1 << 20).is_ok());
        // published and matching
        let d = download_core(
            &f,
            &core,
            &release_for(&core, &body, Some(good.clone())),
            &dir,
            1 << 20,
        )
        .unwrap();
        assert_eq!((d.checksum, d.sha256), (Checksum::Verified, good));
        // published and wrong: refused, nothing left behind
        fs::remove_file(&d.path).ok();
        let _ = fs::remove_file(dir.join("agg23.Arduboy.0.9.0.zip"));
        let e = download_core(
            &f,
            &core,
            &release_for(&core, &body, Some("0".repeat(64))),
            &dir,
            1 << 20,
        )
        .unwrap_err();
        assert!(e.message.contains("checksum"));
        assert!(
            fs::read_dir(&dir).unwrap().next().is_none(),
            "no .part or zip left"
        );
        // listed size differs from what arrived
        let mut r = release_for(&core, &body, None);
        r.download.size += 5;
        assert!(
            download_core(&f, &core, &r, &dir, 1 << 20)
                .unwrap_err()
                .message
                .contains("cut short")
        );
        // over the limit, and an address that is not a GitHub zip
        let mut big = release_for(&core, &body, None);
        big.download.size = 5 << 20;
        assert!(download_core(&f, &core, &big, &dir, 3).is_err());
        let mut r = release_for(&core, &body, None);
        r.download.url = "https://evil.example/a.zip".into();
        assert_eq!(
            download_core(&f, &core, &r, &dir, 1 << 20)
                .unwrap_err()
                .code,
            ErrorCode::InvalidPathReference
        );
        fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn repo_details_ask_two_pages_once_an_hour_and_survive_one_failing() {
        let repo =
            br#"{"description":"A gallery","license":{"spdx_id":"MIT"},"stargazers_count":3}"#;
        let rels = br#"[{"tag_name":"0.9.0","assets":[{"download_count":12}]}]"#;
        let dir = scratch();
        let f = Fake::default();
        f.push(ok(200, repo, None)).push(ok(200, rels, None));
        let d = fetch_repo_details(&f, &dir, "alfatreze", "Tau-Gallery", 100, false).unwrap();
        assert_eq!(d.info.unwrap().description, "A gallery");
        assert_eq!(d.downloads.unwrap().total, 12);
        let asked: Vec<_> = f.asked.borrow().iter().map(|a| a.0.clone()).collect();
        assert_eq!(
            asked[0],
            "https://api.github.com/repos/alfatreze/Tau-Gallery"
        );
        assert!(
            asked[1].starts_with(
                "https://api.github.com/repos/alfatreze/Tau-Gallery/releases?per_page="
            )
        );
        // inside the hour: nothing is asked
        let g = Fake::default();
        assert!(
            fetch_repo_details(&g, &dir, "alfatreze", "Tau-Gallery", 200, false)
                .unwrap()
                .downloads
                .is_some()
        );
        assert!(g.asked.borrow().is_empty());
        // only the release list failing still gives the description
        let h = Fake::default();
        h.push(ok(200, repo, None)).push(offline());
        let part = fetch_repo_details(&h, &scratch(), "a", "b", 1, false).unwrap();
        assert!(part.info.is_some() && part.downloads.is_none());
        // both failing is an error; an odd name is refused before any request
        let k = Fake::default();
        k.push(offline()).push(offline());
        assert!(fetch_repo_details(&k, &scratch(), "a", "b", 1, false).is_err());
        let n = Fake::default();
        assert!(
            fetch_repo_details(&n, &scratch(), "a/../b", "c", 1, false).is_err()
                && n.asked.borrow().is_empty()
        );
    }

    #[test]
    fn the_gallery_finds_readme_pictures_skips_bad_ones_and_asks_nothing_twice() {
        let readme = b"![Grid](https://github.com/user-attachments/assets/b3b89f90-f357-4e1a-8b28-e34ed9548dd0)\n![Fake](https://github.com/user-attachments/assets/a42b7f17-764c-431f-91da-00352ed44164)\n![Gone](docs/x.png)";
        let good = png(8, 8);
        let dir = scratch();
        let f = Fake::default();
        f.push(ok(200, readme, None))
            .push(ok(200, &good, None))
            .push(ok(200, b"<html>not a picture</html>", None))
            .push(ok(404, b"", None));
        let g = fetch_gallery(&f, &dir, "alfatreze", "Tau-Gallery", 10, false).unwrap();
        assert_eq!(g.len(), 1);
        assert_eq!((g[0].alt.as_str(), g[0].mime), ("Grid", "image/png"));
        let asked: Vec<_> = f.asked.borrow().iter().map(|a| a.0.clone()).collect();
        assert_eq!(
            asked[0],
            "https://raw.githubusercontent.com/alfatreze/Tau-Gallery/HEAD/README.md"
        );
        // inside the cache time the README and the good picture are not asked again (only the two that failed are retried)
        let again = Fake::default();
        again
            .push(ok(200, b"<html>not a picture</html>", None))
            .push(ok(404, b"", None));
        let g2 = fetch_gallery(&again, &dir, "alfatreze", "Tau-Gallery", 20, false).unwrap();
        assert_eq!(g2.len(), 1);
        let retried: Vec<_> = again.asked.borrow().iter().map(|a| a.0.clone()).collect();
        assert_eq!(retried.len(), 2);
        assert!(
            retried
                .iter()
                .all(|u| !u.ends_with("README.md") && !u.contains("b3b89f90"))
        );
        // no README at all: an empty gallery, not an error
        let none = Fake::default();
        none.push(ok(404, b"", None))
            .push(ok(404, b"", None))
            .push(ok(404, b"", None));
        assert!(
            fetch_gallery(&none, &scratch(), "a", "b", 1, false)
                .unwrap()
                .is_empty()
        );
        // an odd name is refused before any request
        let odd = Fake::default();
        assert!(
            fetch_gallery(&odd, &scratch(), "a/b", "c", 1, false).is_err()
                && odd.asked.borrow().is_empty()
        );
    }

    #[test]
    fn a_github_avatar_is_fetched_once_checked_for_an_image_and_only_for_a_plain_login() {
        let (dir, f) = (scratch(), Fake::default());
        // Not a login: nothing is asked.
        for bad in ["", "../x", "a/b", "name with space", &"a".repeat(40)] {
            assert!(fetch_avatar(&f, &dir, bad, 1).unwrap().is_none(), "{bad:?}");
        }
        assert!(f.asked.borrow().is_empty());
        let jpeg = [0xFF, 0xD8, 0xFF, 0xE0, 1, 2, 3];
        f.push(ok(200, &jpeg, None));
        assert_eq!(
            fetch_avatar(&f, &dir, "alfatreze", 10).unwrap().unwrap(),
            jpeg
        );
        assert_eq!(
            f.asked.borrow()[0].0,
            "https://github.com/alfatreze.png?size=72"
        );
        // inside the week it comes from the cache
        assert!(fetch_avatar(&f, &dir, "alfatreze", 20).unwrap().is_some());
        assert_eq!(f.asked.borrow().len(), 1);
        // something that is not an image is refused
        let g = Fake::default();
        g.push(ok(200, b"<html>", None));
        assert!(fetch_avatar(&g, &scratch(), "someone", 1).is_err());
        fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn art_is_cached_validated_and_a_missing_picture_is_remembered() {
        let (dir, f, core) = (scratch(), Fake::default(), arduboy());
        f.push(ok(200, &png(36, 36), Some("\"a\"")));
        assert_eq!(
            fetch_art(&f, &dir, &core, ArtKind::Icon, 100, false)
                .unwrap()
                .unwrap()
                .len(),
            png(36, 36).len()
        );
        assert_eq!(
            f.asked.borrow()[0].0,
            "https://openfpga-library.github.io/analogue-pocket/assets/images/authors/agg23.Arduboy.png"
        );
        // inside the week: no request
        assert!(
            fetch_art(&f, &dir, &core, ArtKind::Icon, 200, false)
                .unwrap()
                .is_some()
        );
        assert_eq!(f.asked.borrow().len(), 1);
        // after the week: conditional, 304 keeps it
        f.push(ok(304, b"", None));
        assert!(
            fetch_art(&f, &dir, &core, ArtKind::Icon, 100 + ART_TTL + 1, false)
                .unwrap()
                .is_some()
        );
        assert_eq!(f.asked.borrow()[1].1.as_deref(), Some("\"a\""));
        // a banner of the wrong shape, or something that is not a PNG, is refused and nothing is saved
        let (dir2, g) = (scratch(), Fake::default());
        g.push(ok(200, &png(36, 36), None));
        assert!(fetch_art(&g, &dir2, &core, ArtKind::Banner, 1, false).is_err());
        g.push(ok(200, b"<html>", None));
        assert!(fetch_art(&g, &dir2, &core, ArtKind::Icon, 1, false).is_err());
        // a 404 means "no picture", and is not asked again inside the week
        g.push(ok(404, b"", None));
        assert!(
            fetch_art(&g, &dir2, &core, ArtKind::Banner, 1, false)
                .unwrap()
                .is_none()
        );
        let asked = g.asked.borrow().len();
        assert!(
            fetch_art(&g, &dir2, &core, ArtKind::Banner, 2, false)
                .unwrap()
                .is_none()
        );
        assert_eq!(g.asked.borrow().len(), asked);
        // a name that is not a plain file name never reaches the network
        let mut odd = core.clone();
        odd.id = "a.B C".into();
        assert!(
            fetch_art(&g, &dir2, &odd, ArtKind::Icon, 1, false)
                .unwrap()
                .is_none()
        );
        assert_eq!(g.asked.borrow().len(), asked);
        fs::remove_dir_all(dir).ok();
        fs::remove_dir_all(dir2).ok();
    }

    #[test]
    fn only_the_known_hosts_are_ever_contacted() {
        for url in [
            "https://example.com/a",
            "http://api.github.com/repos/x/y/releases/latest",
            "file:///etc/passwd",
            "https://api.github.com/user",
            "https://raw.githubusercontent.evil.com/x",
        ] {
            assert_eq!(
                Http.get(url, None, 10).unwrap_err().code,
                ErrorCode::InvalidPathReference,
                "{url}"
            );
        }
    }

    fn crc32_ieee(data: &[u8]) -> u32 {
        let mut crc = 0xFFFF_FFFFu32;
        for &b in data {
            crc ^= u32::from(b);
            for _ in 0..8 {
                crc = if crc & 1 != 0 {
                    (crc >> 1) ^ 0xEDB8_8320
                } else {
                    crc >> 1
                };
            }
        }
        !crc
    }

    /// Minimal valid uncompressed (STORE) zip builder for unit tests without extra crates.
    fn stored_zip(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut central = Vec::new();
        for &(name, data) in files {
            let offset = out.len() as u32;
            let crc = crc32_ieee(data);
            let len = data.len() as u32;
            let name_bytes = name.as_bytes();
            let name_len = name_bytes.len() as u16;

            // Local file header
            out.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
            out.extend_from_slice(&20u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes()); // store
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&crc.to_le_bytes());
            out.extend_from_slice(&len.to_le_bytes());
            out.extend_from_slice(&len.to_le_bytes());
            out.extend_from_slice(&name_len.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(name_bytes);
            out.extend_from_slice(data);

            // Central directory header
            central.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
            central.extend_from_slice(&20u16.to_le_bytes());
            central.extend_from_slice(&20u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&crc.to_le_bytes());
            central.extend_from_slice(&len.to_le_bytes());
            central.extend_from_slice(&len.to_le_bytes());
            central.extend_from_slice(&name_len.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u32.to_le_bytes());
            central.extend_from_slice(&offset.to_le_bytes());
            central.extend_from_slice(name_bytes);
        }
        let cd_offset = out.len() as u32;
        let cd_size = central.len() as u32;
        let count = files.len() as u16;
        out.extend_from_slice(&central);
        // End of central directory record
        out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&count.to_le_bytes());
        out.extend_from_slice(&count.to_le_bytes());
        out.extend_from_slice(&cd_size.to_le_bytes());
        out.extend_from_slice(&cd_offset.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out
    }

    #[test]
    fn core_facts_downloads_zip_once_caches_by_url_fetches_tagged_readme_and_honors_feed() {
        let dir = scratch();
        let core = arduboy();
        let zip_bytes = stored_zip(&[
            (
                "Cores/agg23.Arduboy/core.json",
                br#"{"core":{"metadata":{"shortname":"Arduboy","author":"agg23","version":"0.9.0","date_release":"2022-09-03"},"framework":{"version_required":"1.1","sleep_supported":false,"dock":{"supported":true},"hardware":{"link_port":false}}}}"#,
            ),
            (
                "Cores/agg23.Arduboy/data.json",
                br#"{"data":{"data_slots":[{"name":"Program","required":true,"extensions":["hex"]}]}}"#,
            ),
            (
                "Cores/agg23.Arduboy/interact.json",
                br#"{"interact":{"variables":[{"name":"Invert Screen","id":1,"type":"check"}]}}"#,
            ),
            (
                "Cores/agg23.Arduboy/video.json",
                br#"{"video":{"scaler_modes":[{"width":128,"height":64,"aspect_w":2,"aspect_h":1,"name":"Native"},{"width":128,"height":64,"aspect_w":2,"aspect_h":1,"name":"LCD"}]}}"#,
            ),
            ("LICENSE", b"MIT License\nPermission is hereby granted, free of charge"),
        ]);

        let f = Fake::default();
        *f.file.borrow_mut() = zip_bytes;
        // README.md returns 404 -> fallback to readme.md at the release tag (NOT HEAD)
        f.push(ok(404, b"", None)).push(ok(
            200,
            b"- Known limitation: save states are not supported on Arduboy yet.",
            None,
        ));

        // (a) First call downloads zip into marketplace/downloads/ and extracts + caches facts.
        let facts = fetch_or_load_core_facts(&f, &dir, &core, None, false).unwrap();
        assert!(facts.extracted_from_zip);
        assert_eq!(facts.release_tag, "0.9.0");
        assert_eq!(facts.menu_features, vec!["Invert Screen"]);
        assert_eq!(facts.open_source.detail, "MIT", "detected license from zip");
        assert_eq!(facts.readme_quotes.len(), 1);
        assert_eq!(facts.readme_quotes[0].source, "README @ 0.9.0");

        let dl_zip = root(&dir).join("downloads").join("agg23.Arduboy.0.9.0.zip");
        assert!(dl_zip.is_file(), "zip cached in marketplace/downloads/");

        // (c) Verify README requests used the release tag `0.9.0`, never `HEAD`.
        let asked: Vec<String> = f.asked.borrow().iter().map(|(u, _)| u.clone()).collect();
        assert_eq!(asked.len(), 3);
        assert_eq!(asked[0], core.download_url);
        assert_eq!(
            asked[1],
            "https://raw.githubusercontent.com/agg23/openfpga-arduboy/0.9.0/README.md"
        );
        assert_eq!(
            asked[2],
            "https://raw.githubusercontent.com/agg23/openfpga-arduboy/0.9.0/readme.md"
        );
        assert!(asked.iter().all(|u| !u.contains("/HEAD/")));

        // (b) Second call hits disk cache with 0 network calls.
        let empty = Fake::default();
        let cached = fetch_or_load_core_facts(&empty, &dir, &core, None, false).unwrap();
        assert_eq!(cached, facts);
        assert!(empty.asked.borrow().is_empty());

        // Subsequent install via download_core also reuses the cached zip with 0 network calls.
        let rel = catalog_release::release_from_catalog(&core, None).unwrap();
        let reused =
            download_core(&empty, &core, &rel, &root(&dir).join("downloads"), 1 << 20).unwrap();
        assert_eq!(PathBuf::from(reused.path), dl_zip);
        assert!(empty.asked.borrow().is_empty());

        // (d) Static feed short-circuits download when present in a fresh cache dir.
        let dir2 = scratch();
        let mut feed = std::collections::BTreeMap::new();
        feed.insert(core.download_url.clone(), facts.clone());
        let no_net = Fake::default();
        let from_feed =
            fetch_or_load_core_facts(&no_net, &dir2, &core, Some(&feed), false).unwrap();
        assert_eq!(from_feed, facts);
        assert!(no_net.asked.borrow().is_empty());

        fs::remove_dir_all(dir).ok();
        fs::remove_dir_all(dir2).ok();
    }

    // ---- static feed ----

    const FEED_URL: &str = "https://raw.githubusercontent.com/owner/feed/main/core-facts.json";

    fn feed_json(core: &CatalogCore, hash: &str) -> Vec<u8> {
        let mut facts = tau_core::core_facts::fallback_from_catalog(core);
        facts.facts_hash = hash.into();
        let mut entries = BTreeMap::new();
        entries.insert(core.download_url.clone(), facts);
        StaticFactsFeed::new("2026-12-09T00:00:00Z", entries)
            .to_json()
            .unwrap()
    }

    #[test]
    fn static_feed_parses_and_rejects_other_schemas() {
        let core = arduboy();
        let parsed = parse_static_facts_feed(&feed_json(&core, "h1")).unwrap();
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[&core.download_url].facts_hash, "h1");

        let empty = br#"{"schema_version":1,"generated_at":"x","entries":{}}"#;
        assert!(parse_static_facts_feed(empty).unwrap().is_empty());
        assert!(
            parse_static_facts_feed(br#"{"schema_version":1}"#)
                .unwrap()
                .is_empty()
        );
        assert!(parse_static_facts_feed(br#"{"schema_version":2,"entries":{}}"#).is_err());
        assert!(parse_static_facts_feed(b"not json").is_err());
        assert!(parse_static_facts_feed(br#"{"entries":{}}"#).is_err());
    }

    #[test]
    fn static_feed_is_fetched_cached_revalidated_and_never_fatal() {
        let (dir, core) = (scratch(), arduboy());
        let body = feed_json(&core, "h1");
        let f = Fake::default();
        f.push(ok(200, &body, Some("\"f1\"")));

        // 200: fetched and saved next to the other marketplace caches.
        let feed = load_static_facts_feed(&f, &dir, Some(FEED_URL), 3600, 1000, false).unwrap();
        assert_eq!(feed[&core.download_url].facts_hash, "h1");
        assert!(root(&dir).join("core-facts-feed.json").is_file());

        // Inside the TTL: no request at all.
        let quiet = Fake::default();
        let cached =
            load_static_facts_feed(&quiet, &dir, Some(FEED_URL), 3600, 2000, false).unwrap();
        assert_eq!(cached, feed);
        assert!(quiet.asked.borrow().is_empty());

        // After the TTL: revalidated with the ETag; 304 keeps the copy and restarts the clock.
        let reval = Fake::default();
        reval.push(ok(304, b"", None));
        let again =
            load_static_facts_feed(&reval, &dir, Some(FEED_URL), 3600, 5000, false).unwrap();
        assert_eq!(again, feed);
        assert_eq!(
            reval.asked.borrow()[0],
            (FEED_URL.to_string(), Some("\"f1\"".to_string()))
        );
        let after_304 = Fake::default();
        assert!(
            load_static_facts_feed(&after_304, &dir, Some(FEED_URL), 3600, 6000, false).is_some()
        );
        assert!(after_304.asked.borrow().is_empty());

        // 404, network error and a garbage body all fall back to the saved copy.
        for bad in [
            ok(404, b"", None),
            offline(),
            ok(200, b"<html>oops</html>", None),
        ] {
            let g = Fake::default();
            g.push(bad);
            let got = load_static_facts_feed(&g, &dir, Some(FEED_URL), 3600, 100_000, false);
            assert_eq!(got.as_ref(), Some(&feed));
        }
        // The garbage never replaced the saved copy.
        let after_bad = Fake::default();
        after_bad.push(ok(304, b"", None));
        assert_eq!(
            load_static_facts_feed(&after_bad, &dir, Some(FEED_URL), 3600, 200_000, true).unwrap(),
            feed
        );

        // Force asks again even inside the TTL and picks up a changed feed.
        let newer = Fake::default();
        newer.push(ok(200, &feed_json(&core, "h2"), Some("\"f2\"")));
        let forced =
            load_static_facts_feed(&newer, &dir, Some(FEED_URL), 3600, 200_001, true).unwrap();
        assert_eq!(forced[&core.download_url].facts_hash, "h2");

        // Nothing saved and the feed unreachable (or 404): None, not an error.
        for bad in [ok(404, b"", None), offline()] {
            let (empty_dir, g) = (scratch(), Fake::default());
            g.push(bad);
            assert!(
                load_static_facts_feed(&g, &empty_dir, Some(FEED_URL), 3600, 1, false).is_none()
            );
            fs::remove_dir_all(empty_dir).ok();
        }
        fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn static_feed_without_a_url_uses_only_a_saved_copy_and_asks_nobody() {
        // `TAU_CORE_FACTS_FEED_URL` is never set by tests; an empty URL counts as unset too.
        let (dir, core) = (scratch(), arduboy());
        let none = Fake::default();
        assert!(load_static_facts_feed(&none, &dir, Some("  "), 3600, 1, false).is_none());
        let saved = root(&dir).join("core-facts-feed.json");
        fs::create_dir_all(saved.parent().unwrap()).unwrap();
        fs::write(&saved, feed_json(&core, "h1")).unwrap();
        let got = load_static_facts_feed(&none, &dir, Some(""), 3600, 1, false).unwrap();
        assert_eq!(got[&core.download_url].facts_hash, "h1");
        assert!(none.asked.borrow().is_empty());
        fs::write(&saved, b"garbage").unwrap();
        assert!(load_static_facts_feed(&none, &dir, Some(""), 3600, 1, false).is_none());
        fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn feed_builder_reuses_known_urls_extracts_new_ones_and_prunes_stale() {
        let all = catalog::parse(CORES, PLATFORMS).unwrap();
        let ardu = arduboy();
        let other = all
            .cores
            .iter()
            .find(|c| c.id != ardu.id && !c.download_url.is_empty())
            .unwrap()
            .clone();
        let small = Catalog {
            cores: vec![ardu.clone(), other.clone()],
        };
        let mut curated = tau_core::core_facts::fallback_from_catalog(&other);
        curated.facts_hash = "curated".into();
        let mut existing = BTreeMap::new();
        existing.insert(other.download_url.clone(), curated.clone());
        existing.insert(
            "https://github.com/gone/core/releases/download/1/x.zip".into(),
            curated.clone(),
        );

        let zip_bytes = stored_zip(&[
            (
                "Cores/agg23.Arduboy/core.json",
                br#"{"core":{"metadata":{"shortname":"Arduboy","author":"agg23","version":"0.9.0","date_release":"2022-09-03"}}}"#,
            ),
            ("LICENSE", b"MIT License\nPermission is hereby granted, free of charge"),
        ]);
        let f = Fake::default();
        *f.file.borrow_mut() = zip_bytes;
        f.push(ok(200, b"- Known limitation: no save states.", None));

        // Narrowed run: stale entry kept; only Arduboy is downloaded.
        let (dir, mut lines) = (scratch(), Vec::<String>::new());
        let only = vec!["AGG23.arduboy".to_string(), other.id.clone()];
        let (entries, stats) =
            build_static_facts_feed(&f, &dir, &small, &existing, &only, None, &mut |l| {
                lines.push(l.into())
            });
        assert_eq!(
            stats,
            FeedBuildStats {
                reused: 1,
                extracted: 1,
                failed: 0
            }
        );
        assert_eq!(entries.len(), 3);
        assert_eq!(
            entries[&other.download_url], curated,
            "carried forward verbatim"
        );
        assert!(entries[&ardu.download_url].extracted_from_zip);
        let asked: Vec<String> = f.asked.borrow().iter().map(|(u, _)| u.clone()).collect();
        assert_eq!(asked[0], ardu.download_url);
        assert!(asked.iter().all(|u| *u != other.download_url));
        assert_eq!(lines.len(), 2);

        // Full run over the updated feed: nothing to download, the stale URL is dropped.
        let quiet = Fake::default();
        let (full, stats) =
            build_static_facts_feed(&quiet, &dir, &small, &entries, &[], None, &mut |_| {});
        assert_eq!(stats.reused, 2);
        assert_eq!(stats.extracted + stats.failed, 0);
        assert_eq!(full.len(), 2);
        assert!(quiet.asked.borrow().is_empty());

        // A failing core is skipped, not fatal.
        let down = Fake::default();
        down.push(ok(200, b"", None));
        *down.file.borrow_mut() = b"not a zip".to_vec();
        let (dir2, mut msgs) = (scratch(), Vec::<String>::new());
        let (got, stats) = build_static_facts_feed(
            &down,
            &dir2,
            &small,
            &BTreeMap::new(),
            std::slice::from_ref(&ardu.id),
            Some(1),
            &mut |l| msgs.push(l.into()),
        );
        assert!(got.is_empty());
        assert_eq!(stats.failed, 1);
        assert!(msgs[0].starts_with("failed"));
        fs::remove_dir_all(dir).ok();
        fs::remove_dir_all(dir2).ok();
    }
}

#[cfg(test)]
mod live {
    use super::*;

    /// Talks to the real library site and GitHub (read-only, one small download): `cargo test -p tau-net -- --ignored live_marketplace --nocapture`.
    #[test]
    #[ignore]
    fn live_marketplace_catalog_art_and_a_verified_download() {
        let dir = std::env::temp_dir().join("tau-marketplace-live");
        let _ = fs::remove_dir_all(&dir);
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs();
        let cat = fetch_catalog(&Http, &dir, now, true).unwrap();
        assert!(cat.catalog.cores.len() > 300, "{}", cat.catalog.cores.len());
        let core = cat.catalog.find("HarpMudd.Berzerk").unwrap();
        for kind in [ArtKind::Icon, ArtKind::Banner] {
            let png = fetch_art(&Http, &dir, core, kind, now, true)
                .unwrap()
                .expect("the library has art for this core");
            println!("{kind:?}: {} bytes", png.len());
        }
        let rel = resolve_release(&Http, &dir, core, Some("1.1.0"), now, true).unwrap();
        assert!(
            rel.release.download.sha256.is_some(),
            "GitHub publishes a digest for this asset"
        );
        let got = download_core(&Http, core, &rel.release, &dir.join("dl"), 8 << 20).unwrap();
        assert_eq!(got.checksum, Checksum::Verified);
        let vetted = tau_core::core_package::vet_zip(
            Path::new(&got.path),
            &core.id,
            tau_core::core_package::Limits::default(),
        )
        .unwrap();
        println!(
            "{} {} vetted, {} files, firmware {}",
            vetted.core_id, vetted.version, vetted.files, vetted.firmware_required
        );
        let _ = fs::remove_dir_all(dir);
    }
}
