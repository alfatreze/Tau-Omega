//! Builds or updates the static core-facts feed (`core-facts.json`) that the app can read instead of extracting
//! every release zip itself. It runs the same extractor as the app (`tau_core::core_facts::extract_from_zip`), and
//! only downloads a release whose `download_url` is not in the existing feed.
//!
//! ```text
//! core_facts_feed --output core-facts.json [--input core-facts.json] [--catalog cores.json]
//!                 [--cache-dir DIR] [--limit N] [--core ID]...
//! ```

use std::{
    fs,
    path::{Path, PathBuf},
    process::ExitCode,
    time::{SystemTime, UNIX_EPOCH},
};
use tau_core::catalog::{self, Catalog};
use tau_net::marketplace::{self, Http, StaticFactsFeed};

const USAGE: &str = "usage: core_facts_feed --output <core-facts.json> [--input <core-facts.json>] \
[--catalog <cores.json>] [--cache-dir <dir>] [--limit <N>] [--core <core_id>]...";

#[derive(Debug, Default)]
struct Args {
    input: Option<PathBuf>,
    output: PathBuf,
    catalog: Option<PathBuf>,
    cache_dir: Option<PathBuf>,
    limit: Option<usize>,
    cores: Vec<String>,
}

fn parse_args(mut args: impl Iterator<Item = String>) -> Result<Args, String> {
    let mut out = Args::default();
    let mut output = None;
    while let Some(flag) = args.next() {
        let mut value = |name: &str| args.next().ok_or_else(|| format!("{name} needs a value"));
        match flag.as_str() {
            "--input" => out.input = Some(value("--input")?.into()),
            "--output" => output = Some(PathBuf::from(value("--output")?)),
            "--catalog" => out.catalog = Some(value("--catalog")?.into()),
            "--cache-dir" => out.cache_dir = Some(value("--cache-dir")?.into()),
            "--limit" => {
                let n = value("--limit")?;
                out.limit = Some(
                    n.parse()
                        .map_err(|_| format!("--limit {n} is not a number"))?,
                );
            }
            "--core" => out.cores.push(value("--core")?),
            "-h" | "--help" => return Err(String::new()),
            other => return Err(format!("unknown argument {other}")),
        }
    }
    out.output = output.ok_or("--output is required")?;
    Ok(out)
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// `YYYY-MM-DDTHH:MM:SSZ` for unix seconds (proleptic Gregorian; days-to-civil from H. Hinnant).
fn iso_utc(secs: u64) -> String {
    let (days, rem) = ((secs / 86_400) as i64, secs % 86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rem / 3600,
        rem % 3600 / 60,
        rem % 60
    )
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    let tmp = path.with_extension(format!("json.tmp.{}", std::process::id()));
    fs::write(&tmp, bytes).map_err(|e| format!("{}: {e}", tmp.display()))?;
    fs::rename(&tmp, path).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("{}: {e}", path.display())
    })
}

fn run(args: Args) -> Result<(), String> {
    let cache_dir = args
        .cache_dir
        .clone()
        .unwrap_or_else(|| std::env::temp_dir().join("tau-core-facts-feed"));
    let now = now_secs();

    let catalog: Catalog = match &args.catalog {
        Some(path) => {
            let cores = fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
            // Platform names only decorate the catalog list; the facts do not use them.
            catalog::parse(&cores, br#"{"data":[]}"#).map_err(|e| e.message)?
        }
        None => {
            marketplace::fetch_catalog(&Http, &cache_dir, now, true)
                .map_err(|e| e.message)?
                .catalog
        }
    };

    // A missing or unreadable input is a first run, not an error.
    let existing = args
        .input
        .as_ref()
        .and_then(|p| fs::read(p).ok())
        .and_then(|b| marketplace::parse_static_facts_feed_document(&b).ok());
    let known = existing
        .as_ref()
        .map(|f| f.entries.clone())
        .unwrap_or_default();

    let (entries, stats) = marketplace::build_static_facts_feed(
        &Http,
        &cache_dir,
        &catalog,
        &known,
        &args.cores,
        args.limit,
        &mut |line| eprintln!("{line}"),
    );
    eprintln!(
        "core facts feed: {} entries ({} reused, {} extracted, {} failed)",
        entries.len(),
        stats.reused,
        stats.extracted,
        stats.failed
    );

    // Unchanged entries keep the old timestamp, so a quiet day produces a byte-identical file.
    let generated_at = match &existing {
        Some(old) if old.entries == entries && !old.generated_at.is_empty() => {
            old.generated_at.clone()
        }
        _ => iso_utc(now),
    };
    let feed = StaticFactsFeed::new(generated_at, entries);
    write_atomic(&args.output, &feed.to_json().map_err(|e| e.message)?)?;
    eprintln!("wrote {}", args.output.display());
    Ok(())
}

fn main() -> ExitCode {
    let args = match parse_args(std::env::args().skip(1)) {
        Ok(a) => a,
        Err(msg) => {
            if !msg.is_empty() {
                eprintln!("error: {msg}");
            }
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    match run(args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(msg) => {
            eprintln!("error: {msg}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(list: &[&str]) -> Result<Args, String> {
        parse_args(list.iter().map(|s| s.to_string()))
    }

    #[test]
    fn flags_are_parsed_and_output_is_required() {
        let a = parse(&[
            "--output", "o.json", "--input", "i.json", "--limit", "3", "--core", "a.B", "--core",
            "c.D",
        ])
        .unwrap();
        assert_eq!(a.output, PathBuf::from("o.json"));
        assert_eq!(a.input, Some(PathBuf::from("i.json")));
        assert_eq!(a.limit, Some(3));
        assert_eq!(a.cores, vec!["a.B", "c.D"]);
        assert!(parse(&["--input", "i.json"]).is_err());
        assert!(parse(&["--output"]).is_err());
        assert!(parse(&["--output", "o", "--limit", "x"]).is_err());
        assert!(parse(&["--output", "o", "--bogus"]).is_err());
    }

    #[test]
    fn timestamps_are_utc_iso() {
        assert_eq!(iso_utc(0), "1970-01-01T00:00:00Z");
        assert_eq!(iso_utc(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!(iso_utc(1_796_800_000), "2026-12-09T07:06:40Z");
    }
}
