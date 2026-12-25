mod app_verbs;
mod core_verbs;
mod market_verbs;
mod net_verbs;
mod write_verbs;
use std::{
    env, fmt, fs,
    path::{Path, PathBuf},
    process::ExitCode,
};
use tau_core::sync::{self, CopyState, SyncPlan};
use tau_core::{
    TauError, Warning, build_index, compare, diagnostics, inspect_card, parse, root_prefix,
    scan_dir, synth, verify,
};

/// A CLI-boundary error: either an argument-parsing mistake (no engine code)
/// or an engine `TauError`, which keeps its stable code. `main` uses the
/// distinction to pick the process exit code, so a script driving this CLI
/// can branch on failure without parsing English text.
enum CliError {
    Usage(String),
    Engine(TauError),
}
impl From<TauError> for CliError {
    fn from(error: TauError) -> Self {
        Self::Engine(error)
    }
}
impl From<String> for CliError {
    fn from(message: String) -> Self {
        Self::Usage(message)
    }
}
impl From<&str> for CliError {
    fn from(message: &str) -> Self {
        Self::Usage(message.into())
    }
}
impl fmt::Display for CliError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Usage(message) => f.write_str(message),
            Self::Engine(error) => write!(f, "{error}"),
        }
    }
}

fn usage() {
    eprintln!(
        "Tau Omega CLI\n\nRead-only: cards, scan, verify, report, compare, diag\nApp parity (all take --json; errors then print an error object (code, message) as JSON on stderr): report-code <png> | screenshots <card> | settings <interact_persist.json> | package-inspect <zip> | package-plan <zip> --card <root> | package-install <zip> --card <root> --confirm <plan-id> --yes | library-health <media-root> | library-refresh-plan <media-root> | covers-plan <media-root> | halcyon-import <apo.txt> --name N | halcyon-show <tau-assets.bin>\nNetwork (one GET of the public release list; nothing is installed): update-check [--card <root>] | update-download <tag> <zip-name>... --out <folder> (verified against the release's checksums)\nCores on a card (read-only): cores <card> | core-detail <card> <id> | core-files <card> <id> | core-settings <card> <id> | core-screens <card> <id>\nAdd files to a core (plan first): core-add-plan <card> <id> <files or folders...> [--to shared|core] [--platform id] [--replace] | core-add <card> <id> <files...> --confirm <plan-id> --yes [--replace --backup-dir <folder outside the card>]\nCore marketplace (openFPGA Library, read-only; nothing is written to a card): catalog [--search words] [--category c] [--license yes|no] [--sort name|newest|played|rated] [--limit n] [--refresh] | catalog-core <id> [--version v] | core-updates <card-root> | core-download <id> --out <folder> [--version v] (downloads the newest release zip, checks size and checksum, vets it; install it with package-plan / package-install)\nChanging things (plan first, then the same command with --confirm <plan-id> --yes; replacing files needs --backup-dir <folder outside the card>): remove-plan|remove <card> --core <id> [--delete-media] | update-plan|update <zip> --card <root> [--allow-downgrade] | update-undo <card-root> --backup <backup-dir> | library-refresh <media-root> | covers <media-root> | changes-plan|changes <media-root> [--request r.json] [--library <dir>] [--add <album>] [--remove <album>] (changes also needs --manifest <journal.json>) | theme-check <theme.json> | theme-show <tau-assets.bin> | assets-plan|assets-install <media-root> [--themes t.json] [--presets p.json]\nMeter presets (tau-presets/ files; the registry is Tau Alpha's meters_schema.json or the lab drop's lab-data.json): meter-presets-show <media-root> --registry R | meter-presets-plan <media-root> --registry R --sets sets.json | meter-presets-install <media-root> --registry R --sets sets.json --confirm <plan-id> --backup-dir <outside the card> --yes\nDiagnostics: tau diag <card-root> [--limit N] [--zip <host-folder>]   (reads Check results, QR/pixel-grid screenshots and core checksums; --zip writes the diagnostics zip to a folder OUTSIDE the card, nothing is uploaded)\nCompare: tau compare <Assets/platform/common> --with <Assets/platform/common>\nCore copy: tau core-copy-plan <source-common> --dest <destination-common>\n           tau core-copy <source-common> --dest <destination-common> --confirm <plan-id> --yes --manifest report.json\nCore move: tau core-move <source-common> --dest <destination-common> --confirm <plan-id> --confirm-delete <plan-id> --backup-dir <host-folder> --yes --manifest report.json\nIndex: tau index <common> --out <file> --yes\nSync: tau plan <sources...> --dest <Assets/platform/common> [--mirror] [--embed-cover] [--no-art-sidecar] [--no-convert] [--replaygain off|add|rebuild] [--convert-mode auto|manual --max-rate 44100|48000 --flac-bits 16|24 --mp3-quality v0..v9|b128..b320 --reduce-playable] [--lame <path>]\n      tau sync <sources...> --dest <Assets/platform/common> --confirm <plan-id> --yes --manifest report.json [same options as plan]\n      mirror additionally needs --confirm-delete <plan-id> --backup-dir <host-folder>.\n\nSync never changes a source. --embed-cover adds a reviewed baseline JPEG to MP3/FLAC destination copies only. Cover files (tau-art/cover_128.pal256.timg, from a folder image or the art embedded in the tracks) are always written per album; --no-art-sidecar turns that off. Files the Pocket cannot play are converted by default (FLAC for lossless, MP3 through your own lame for lossy; --no-convert leaves them out) and missing ReplayGain tags are added to the copies (--replaygain)."
    );
}
fn main() -> ExitCode {
    let mut args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() || matches!(args[0].as_str(), "-h" | "--help") {
        usage();
        return ExitCode::SUCCESS;
    }
    let command = args.remove(0);
    // The same card ledger the app keeps, so repeat runs recognise what was already written.
    if let Some(dir) = tau_core::ledger_host::default_cache_dir() {
        tau_core::ledger_host::init(dir);
    }
    // The same copies of favorites and play counts the app keeps, so either one can finish what the other could not.
    if let Some(dir) = tau_core::user_state::card::default_data_dir() {
        tau_core::user_state::card::register_store(&dir);
    }
    let json = flag(&mut args, "--json");
    // Test option: write the cue index even where a core on the card cannot read it (its library then shows empty).
    if flag(&mut args, "--force-cue-index") {
        tau_core::compat::set_force_cue_index(true);
    }
    let result = match command.as_str() {
        "cards" => cards(&args, json),
        "scan" => scan(&args, json),
        "index" => index(&args, json),
        "verify" => check(&args, json),
        "report" => report(&args, json),
        "diag" => diag(&args, json),
        "report-code" => app_verbs::report_code(&args, json),
        "screenshots" => app_verbs::screenshots(&args, json),
        "settings" => app_verbs::settings(&args, json),
        "package-inspect" => app_verbs::package_inspect(&args, json),
        "package-plan" => app_verbs::package_plan(&args, json),
        "package-install" => app_verbs::package_install(&args, json),
        "library-health" => app_verbs::library_health(&args, json),
        "covers-plan" => app_verbs::covers_plan(&args, json),
        "library-refresh-plan" => app_verbs::library_refresh_plan(&args, json),
        "halcyon-import" => app_verbs::halcyon_import(&args, json),
        "halcyon-show" => app_verbs::halcyon_show(&args, json),
        "update-check" => net_verbs::update_check(&args, json),
        "update-download" => net_verbs::update_download(&args, json),
        "catalog" => market_verbs::catalog(&args, json),
        "cores" => core_verbs::cores(&args, json),
        "core-detail" => core_verbs::core_detail(&args, json),
        "core-files" => core_verbs::core_files(&args, json),
        "core-settings" => core_verbs::core_settings(&args, json),
        "core-screens" => core_verbs::core_screens(&args, json),
        "core-add-plan" => core_verbs::core_add_plan(&args, json),
        "core-add" => core_verbs::core_add(&args, json),
        "core-source" => core_verbs::core_source(&args, json),
        "core-lint" => core_verbs::core_lint(&args, json),
        "core-health" => core_verbs::core_health(&args, json),
        "core-disable" => core_verbs::core_state_verb(&args, json, false),
        "core-enable" => core_verbs::core_state_verb(&args, json, true),
        "cores-disabled" => core_verbs::cores_disabled(&args, json),
        "core-remove-plan" => core_verbs::core_remove_plan(&args, json),
        "core-remove" => core_verbs::core_remove(&args, json),
        "catalog-core" => market_verbs::catalog_core(&args, json),
        "core-updates" => market_verbs::core_updates(&args, json),
        "core-download" => market_verbs::core_download(&args, json),
        "remove-plan" => write_verbs::remove_plan(&args, json),
        "remove" => write_verbs::remove_core(&args, json),
        "update-plan" => write_verbs::update_plan(&args, json),
        "update" => write_verbs::update_core(&args, json),
        "update-undo" => write_verbs::update_undo(&args, json),
        "covers" => write_verbs::covers(&args, json),
        "library-refresh" => write_verbs::library_refresh(&args, json),
        "changes-plan" => write_verbs::changes_plan(&args, json),
        "changes" => write_verbs::changes_apply(&args, json),
        "theme-check" => write_verbs::theme_check(&args, json),
        "theme-show" => write_verbs::theme_show(&args, json),
        "assets-plan" => write_verbs::assets_plan(&args, json),
        "assets-install" => write_verbs::assets_install(&args, json),
        "meter-presets-show" => write_verbs::meter_presets_show(&args, json),
        "meter-presets-plan" => write_verbs::meter_presets_plan(&args, json),
        "meter-presets-install" => write_verbs::meter_presets_install(&args, json),
        "meter-inspect" => write_verbs::meter_inspect(&args, json),
        "meter-plan" => write_verbs::meter_plan(&args, json),
        "meter-install" => write_verbs::meter_install(&args, json),
        "compare" => compare_media(&args, json),
        "core-copy-plan" => core_copy_plan(&args, json),
        "core-copy" => core_copy_execute(&args, json),
        "core-move" => core_move_execute(&args, json),
        "synth" => synthetic(&args, json),
        "plan" => sync_plan(&args, json),
        "sync" => sync_execute(&args, json),
        _ => Err(CliError::Usage(format!("unknown command: {command}"))),
    };
    let notices = tau_core::user_state::card::take_notices();
    if json && !notices.is_empty() {
        let list: Vec<String> = notices.iter().map(|n| q(n)).collect();
        eprintln!(r#"{{"notices":[{}]}}"#, list.join(","));
    } else {
        notices.iter().for_each(|n| eprintln!("note: {n}"));
    }
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(CliError::Usage(message)) => {
            if json {
                eprintln!(
                    r#"{{"error":{{"code":"usage","message":{}}}}}"#,
                    q(&message)
                );
            } else {
                eprintln!("error: {message}");
            }
            ExitCode::from(2)
        }
        Err(CliError::Engine(error)) => {
            if json {
                eprintln!(
                    r#"{{"error":{{"code":{},"message":{}}}}}"#,
                    q(&error.code().to_string()),
                    q(&error.message)
                );
            } else {
                eprintln!("error {}: {}", error.code(), error.message);
            }
            ExitCode::from(u8::try_from(error.code().as_u16()).unwrap_or(255))
        }
    }
}
fn compare_media(a: &[String], j: bool) -> Result<(), CliError> {
    let left = Path::new(a.first().ok_or("compare needs a left media root")?);
    let right = Path::new(value(a, "--with").ok_or("compare needs --with MEDIA_ROOT")?);
    let comparison = compare::media_roots(left, right)?;
    let count = |state| comparison.count(state);
    if j {
        println!(
            r#"{{"left":{},"right":{},"only_left":{},"only_right":{},"different":{},"identical":{}}}"#,
            q(&comparison.left.to_string_lossy()),
            q(&comparison.right.to_string_lossy()),
            count(compare::DifferenceState::OnlyLeft),
            count(compare::DifferenceState::OnlyRight),
            count(compare::DifferenceState::Different),
            count(compare::DifferenceState::Identical),
        );
    } else {
        println!(
            "{} only on left · {} only on right · {} different · {} identical",
            count(compare::DifferenceState::OnlyLeft),
            count(compare::DifferenceState::OnlyRight),
            count(compare::DifferenceState::Different),
            count(compare::DifferenceState::Identical),
        );
    }
    Ok(())
}
fn core_copy_plan(a: &[String], j: bool) -> Result<(), CliError> {
    let plan = make_core_copy_plan(a)?;
    show_plan(&plan, j);
    Ok(())
}
fn core_copy_execute(a: &[String], j: bool) -> Result<(), CliError> {
    yes(a)?;
    let plan = make_core_copy_plan(a)?;
    let confirmation = value(a, "--confirm").ok_or("core-copy needs --confirm PLAN-ID")?;
    let journal =
        PathBuf::from(value(a, "--manifest").ok_or("core-copy needs --manifest HOST_REPORT.json")?);
    let report = tau_core::journal::execute_to_journal(
        &plan,
        confirmation,
        "core_copy",
        &journal,
        &mut None,
    )?;
    if j {
        println!(
            r#"{{"plan_id":{},"copied":{},"unchanged":{},"index":{}}}"#,
            q(&report.plan_id),
            report.copied,
            report.unchanged,
            q(&report.index_path.to_string_lossy()),
        );
    } else {
        println!(
            "Core copy verified: {} copied · {} unchanged\nIndex: {}",
            report.copied,
            report.unchanged,
            report.index_path.display()
        );
    }
    Ok(())
}
fn core_move_execute(a: &[String], j: bool) -> Result<(), CliError> {
    yes(a)?;
    let plan = make_core_copy_plan(a)?;
    let source = PathBuf::from(a.first().ok_or("core-move needs a source media root")?);
    let confirmation = value(a, "--confirm").ok_or("core-move needs --confirm PLAN-ID")?;
    let delete_confirmation =
        value(a, "--confirm-delete").ok_or("core-move needs --confirm-delete PLAN-ID")?;
    let backup =
        PathBuf::from(value(a, "--backup-dir").ok_or("core-move needs --backup-dir HOST_FOLDER")?);
    let journal =
        PathBuf::from(value(a, "--manifest").ok_or("core-move needs --manifest HOST_REPORT.json")?);
    let report = tau_core::journal::execute_core_move_to_journal(
        &plan,
        confirmation,
        delete_confirmation,
        &source,
        &root_prefix(&source)?,
        &backup,
        &journal,
        &mut None,
    )?;
    if j {
        println!(
            r#"{{"plan_id":{},"copied":{},"deleted":{},"index":{}}}"#,
            q(&report.plan_id),
            report.copied,
            report.deleted,
            q(&report.index_path.to_string_lossy())
        );
    } else {
        println!(
            "Core move verified: {} copied · {} source files backed up and removed\nDestination index: {}",
            report.copied,
            report.deleted,
            report.index_path.display()
        );
    }
    Ok(())
}
fn cards(a: &[String], j: bool) -> Result<(), CliError> {
    let card = inspect_card(a.first().ok_or("cards needs a folder")?)?;
    if j {
        println!(
            r#"{{"root":{},"pocket_card":{},"cores":[{}]}}"#,
            q(&card.root.to_string_lossy()),
            card.is_pocket_card,
            card.cores
                .iter()
                .map(|c| format!(
                    r#"{{"id":{},"platform":{},"library_capable":{}}}"#,
                    q(&c.id),
                    q(&c.platform),
                    c.library_capable
                ))
                .collect::<Vec<_>>()
                .join(",")
        );
    } else {
        println!("{}\n{} core(s)", card.root.display(), card.cores.len());
        for c in card.cores {
            println!(
                "{} · {} · {}",
                c.id,
                c.platform,
                if c.library_capable {
                    "library"
                } else {
                    "legacy"
                }
            );
        }
    }
    Ok(())
}
fn scan(a: &[String], j: bool) -> Result<(), CliError> {
    let scan = scan_dir(
        Path::new(a.first().ok_or("scan needs a media root")?),
        a.iter().any(|x| x == "--playlists"),
    )?;
    if j {
        println!(
            r#"{{"tracks":{},"playlists":{},"warnings":{}}}"#,
            scan.entries.len(),
            scan.playlists.len(),
            warnings_array(&scan.warnings)
        );
    } else {
        println!(
            "{} tracks · {} playlists",
            scan.entries.len(),
            scan.playlists.len()
        );
        for w in &scan.warnings {
            eprintln!("warning: {w}");
        }
    }
    Ok(())
}
/// Writes an index file. Straight onto a card it replaces the library that the favorites and play counts belong to, so they are
/// copied first and moved after.
fn write_index(out: &Path, data: &[u8]) -> Result<(), TauError> {
    match out.parent() {
        Some(media_root) if tau_core::user_state::card::is_live_index(out) => {
            tau_core::user_state::card::replace_index(media_root, data)
        }
        _ => Ok(fs::write(out, data)?),
    }
}
fn index(a: &[String], j: bool) -> Result<(), CliError> {
    yes(a)?;
    let common = PathBuf::from(a.first().ok_or("index needs a media root")?);
    let out = PathBuf::from(value(a, "--out").ok_or("index needs --out FILE")?);
    let scan = scan_dir(&common, a.iter().any(|x| x == "--playlists"))?;
    let mut warns = scan.warnings;
    let data = build_index(
        &scan.entries,
        &scan.playlists,
        &root_prefix(&common)?,
        &mut warns,
    )?;
    parse(&data)?;
    write_index(&out, &data)?;
    if j {
        println!(
            r#"{{"written":{},"bytes":{},"warnings":{}}}"#,
            q(&out.to_string_lossy()),
            data.len(),
            warnings_array(&warns)
        );
    } else {
        println!(
            "Wrote verified index: {} ({} bytes)",
            out.display(),
            data.len()
        );
    }
    Ok(())
}
fn check(a: &[String], j: bool) -> Result<(), CliError> {
    let data = fs::read(a.first().ok_or("verify needs an index file")?).map_err(TauError::from)?;
    let root = value(a, "--root").map(PathBuf::from);
    let issues = verify(&data, root.as_deref())?;
    if j {
        println!(
            r#"{{"ok":{},"issues":{}}}"#,
            issues.is_empty(),
            array(&issues)
        );
    } else if issues.is_empty() {
        println!("Index is valid.");
    } else {
        for issue in &issues {
            println!("warning: {issue}");
        }
    }
    if issues.is_empty() {
        Ok(())
    } else {
        Err(CliError::Usage(format!(
            "{} verification issue(s)",
            issues.len()
        )))
    }
}
fn report(a: &[String], j: bool) -> Result<(), CliError> {
    let index =
        parse(fs::read(a.first().ok_or("report needs an index file")?).map_err(TauError::from)?)?;
    let cue_tracks = index.cue_track_count();
    let chaptered_tracks = index.chaptered_track_count();
    if j {
        println!(
            r#"{{"artists":{},"albums":{},"tracks":{},"playlists":{},"build_id":"{:08X}","format_version":{},"min_reader_version":{},"cue_tracks":{},"chaptered_tracks":{},"chapters":{}}}"#,
            index.counts.artists,
            index.counts.albums,
            index.counts.tracks,
            index.counts.playlists,
            index.build_id,
            index.format_version,
            index.min_reader_version,
            cue_tracks,
            chaptered_tracks,
            index.chapter_count,
        );
    } else {
        println!(
            "{} artists · {} albums · {} tracks · {} playlists\nbuild {:08X} · format v{} (min reader v{})",
            index.counts.artists,
            index.counts.albums,
            index.counts.tracks,
            index.counts.playlists,
            index.build_id,
            index.format_version,
            index.min_reader_version,
        );
        if index.format_version >= 2 || cue_tracks > 0 || index.chapter_count > 0 {
            println!(
                "v2 marks: {cue_tracks} cue tracks · {chaptered_tracks} chaptered tracks · {} chapters",
                index.chapter_count
            );
        }
    }
    Ok(())
}
fn diag(a: &[String], j: bool) -> Result<(), CliError> {
    let card = Path::new(a.first().ok_or("diag needs a card root")?);
    let limit = match value(a, "--limit") {
        Some(n) => n.parse::<usize>().map_err(|_| "--limit needs a number")?,
        None => 0,
    };
    let reading = diagnostics::read(card, limit)?;
    if let Some(dest) = value(a, "--zip") {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let zip = diagnostics::create_zip(&reading, card, Path::new(dest), now)?;
        if j {
            println!(r#"{{"zip":{}}}"#, q(&zip.to_string_lossy()));
        } else {
            println!(
                "{}\nwrote {}",
                diagnostics::summary_markdown(&reading),
                zip.display()
            );
        }
    } else if j {
        return Err(
            "--json needs --zip (the structured report is report.json inside the zip)".into(),
        );
    } else {
        println!("{}", diagnostics::summary_markdown(&reading));
    }
    Ok(())
}
fn synthetic(a: &[String], j: bool) -> Result<(), CliError> {
    yes(a)?;
    let tracks = num(a, "--tracks")?;
    let albums = num(a, "--albums")?;
    let artists = num(a, "--artists")?;
    let out = PathBuf::from(value(a, "--out").ok_or("synth needs --out FILE")?);
    let mut warns = Vec::new();
    let data = build_index(
        &synth(tracks, albums, artists),
        &[],
        tau_core::ROOT_PREFIX,
        &mut warns,
    )?;
    parse(&data)?;
    write_index(&out, &data)?;
    if j {
        println!(r#"{{"tracks":{tracks},"bytes":{}}}"#, data.len());
    } else {
        println!(
            "Wrote verified synthetic index: {} ({} bytes)",
            out.display(),
            data.len()
        );
    }
    Ok(())
}
fn sync_plan(a: &[String], j: bool) -> Result<(), CliError> {
    let plan = make_plan(a)?;
    show_plan(&plan, j);
    Ok(())
}
fn sync_execute(a: &[String], j: bool) -> Result<(), CliError> {
    yes(a)?;
    let plan = make_plan(a)?;
    let confirmation = value(a, "--confirm").ok_or("sync needs --confirm PLAN-ID")?;
    let path =
        PathBuf::from(value(a, "--manifest").ok_or("sync needs --manifest HOST_REPORT.json")?);
    let report = if plan.deletions.is_empty() {
        tau_core::journal::execute_to_journal(&plan, confirmation, "sync", &path, &mut None)
    } else {
        tau_core::journal::execute_mirror_to_journal(
            &plan,
            confirmation,
            value(a, "--confirm-delete"),
            value(a, "--backup-dir").map(Path::new),
            &path,
            &mut None,
        )
    }?;
    if j {
        println!(
            r#"{{"plan_id":{},"copied":{},"unchanged":{},"bytes_written":{},"art_sidecars_written":{},"index":{},"warnings":{}}}"#,
            q(&report.plan_id),
            report.copied,
            report.unchanged,
            report.bytes_written,
            report.art_sidecars_written,
            q(&report.index_path.to_string_lossy()),
            warnings_array(&report.warnings)
        );
    } else {
        println!(
            "Sync verified: {} copied · {} unchanged · {} bytes · {} art sidecars\nIndex: {}",
            report.copied,
            report.unchanged,
            report.bytes_written,
            report.art_sidecars_written,
            report.index_path.display()
        );
    }
    Ok(())
}
fn make_plan(a: &[String]) -> Result<SyncPlan, CliError> {
    let dest =
        PathBuf::from(value(a, "--dest").ok_or("sync needs --dest Assets/<platform>/common")?);
    Ok(sync::plan(
        &sources(a),
        &dest,
        &root_prefix(&dest)?,
        sync::PlanOptions {
            mirror: a.iter().any(|arg| arg == "--mirror"),
            embed_covers: a.iter().any(|arg| arg == "--embed-cover"),
            art_sidecar_pal256: !a.iter().any(|arg| arg == "--no-art-sidecar"),
            convert: convert_settings(a)?,
        },
        &mut None,
    )?)
}

/// Conversion and ReplayGain settings from the command line. The defaults are the app's: files the Pocket
/// cannot play are converted (Auto), ReplayGain is added where missing.
fn convert_settings(a: &[String]) -> Result<tau_core::convert::ConvertSettings, CliError> {
    use tau_core::convert::{ConvertSettings, Mode, Mp3Quality, ReplayGainMode};
    let mut s = ConvertSettings::product();
    if a.iter().any(|x| x == "--no-convert") {
        s.enabled = false;
    }
    if let Some(mode) = value(a, "--replaygain") {
        s.replaygain = match mode {
            "off" => ReplayGainMode::Off,
            "add" => ReplayGainMode::AddMissing,
            "rebuild" => ReplayGainMode::Rebuild,
            _ => return Err("--replaygain takes off, add or rebuild".into()),
        };
    }
    if let Some(mode) = value(a, "--convert-mode") {
        s.mode = match mode {
            "auto" => Mode::Auto,
            "manual" => Mode::Manual,
            _ => return Err("--convert-mode takes auto or manual".into()),
        };
    }
    if let Some(rate) = value(a, "--max-rate") {
        s.max_rate = rate
            .parse()
            .map_err(|_| "--max-rate takes 44100 or 48000")?;
    }
    if let Some(bits) = value(a, "--flac-bits") {
        s.flac_bits = bits.parse().map_err(|_| "--flac-bits takes 16 or 24")?;
    }
    s.reduce_playable = a.iter().any(|x| x == "--reduce-playable");
    if let Some(q) = value(a, "--mp3-quality") {
        s.mp3 = match q.split_at(1) {
            ("v", n) => Mp3Quality::Vbr(
                n.parse()
                    .map_err(|_| "--mp3-quality takes v0..v9 or b128..b320")?,
            ),
            ("b", n) => Mp3Quality::Cbr(
                n.parse()
                    .map_err(|_| "--mp3-quality takes v0..v9 or b128..b320")?,
            ),
            _ => return Err("--mp3-quality takes v0..v9 or b128..b320".into()),
        };
    }
    if let Some(p) = value(a, "--lame") {
        s.lame_path = Some(PathBuf::from(p));
    }
    Ok(s)
}
fn make_core_copy_plan(a: &[String]) -> Result<SyncPlan, CliError> {
    let source = PathBuf::from(a.first().ok_or("core-copy needs a source media root")?);
    let destination =
        PathBuf::from(value(a, "--dest").ok_or("core-copy needs --dest Assets/<platform>/common")?);
    Ok(sync::plan_core_copy(
        &source,
        &destination,
        &root_prefix(&destination)?,
        &mut None,
    )?)
}
fn show_plan(p: &SyncPlan, j: bool) {
    let count = |state| p.items.iter().filter(|item| item.state == state).count();
    let converted = p
        .items
        .iter()
        .filter(|i| i.transform.as_ref().is_some_and(|t| t.kind.is_some()))
        .count();
    let tagged = p
        .items
        .iter()
        .filter(|i| i.transform.as_ref().is_some_and(|t| t.kind.is_none()))
        .count();
    if j {
        let skipped: Vec<String> = p
            .skipped
            .iter()
            .map(|s| {
                format!(
                    r#"{{"file":{},"reason":{}}}"#,
                    q(&s.source.to_string_lossy()),
                    q(&s.reason)
                )
            })
            .collect();
        println!(
            r#"{{"plan_id":{},"destination":{},"new":{},"update":{},"same":{},"delete":{},"converted":{},"replaygain_added":{},"skipped":[{}],"bytes_to_write":{},"warnings":{}}}"#,
            q(&p.id),
            q(&p.destination.to_string_lossy()),
            count(CopyState::New),
            count(CopyState::Update),
            count(CopyState::Same),
            p.deletions.len(),
            converted,
            tagged,
            skipped.join(","),
            p.bytes_to_write,
            warnings_array(&p.warnings)
        );
    } else {
        println!(
            "Plan {}\nDestination: {}\n{} new · {} update · {} unchanged · {} delete · {} bytes to write\n{} converted for the Pocket · ReplayGain added to {} · {} left out",
            p.id,
            p.destination.display(),
            count(CopyState::New),
            count(CopyState::Update),
            count(CopyState::Same),
            p.deletions.len(),
            p.bytes_to_write,
            converted,
            tagged,
            p.skipped.len()
        );
        for s in &p.skipped {
            println!("  left out: {} ({})", s.source.display(), s.reason);
        }
        println!("To execute: tau sync ... --confirm {} --yes", p.id);
    }
}
pub(crate) fn value<'a>(a: &'a [String], key: &str) -> Option<&'a str> {
    a.iter()
        .position(|x| x == key)
        .and_then(|i| a.get(i + 1))
        .map(String::as_str)
}
fn sources(a: &[String]) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut skip = false;
    for arg in a {
        if skip {
            skip = false;
            continue;
        }
        if matches!(
            arg.as_str(),
            "--dest"
                | "--confirm"
                | "--confirm-delete"
                | "--manifest"
                | "--backup-dir"
                | "--replaygain"
                | "--convert-mode"
                | "--max-rate"
                | "--flac-bits"
                | "--mp3-quality"
                | "--lame"
        ) {
            skip = true;
            continue;
        }
        if arg != "--yes"
            && arg != "--mirror"
            && arg != "--embed-cover"
            && arg != "--art-sidecar"
            && arg != "--no-art-sidecar"
            && arg != "--no-convert"
            && arg != "--reduce-playable"
        {
            out.push(PathBuf::from(arg));
        }
    }
    out
}
fn num(a: &[String], key: &str) -> Result<usize, CliError> {
    value(a, key)
        .ok_or_else(|| format!("synth needs {key}"))?
        .parse()
        .map_err(|_| CliError::Usage(format!("invalid {key}")))
}
pub(crate) fn yes(a: &[String]) -> Result<(), CliError> {
    if a.iter().any(|x| x == "--yes") {
        Ok(())
    } else {
        Err("refusing to write without --yes; review the plan first".into())
    }
}
fn flag(a: &mut Vec<String>, f: &str) -> bool {
    if let Some(i) = a.iter().position(|x| x == f) {
        a.remove(i);
        true
    } else {
        false
    }
}
fn q(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}
fn array(v: &[String]) -> String {
    format!("[{}]", v.iter().map(|s| q(s)).collect::<Vec<_>>().join(","))
}
/// Renders structured warnings as `{"code": "...", "message": "..."}` objects
/// in `--json` mode, so a script can branch on `code` without parsing English.
fn warnings_array(warnings: &[Warning]) -> String {
    format!(
        "[{}]",
        warnings
            .iter()
            .map(|w| format!(
                r#"{{"code":{},"message":{}}}"#,
                q(w.code.as_str()),
                q(&w.message)
            ))
            .collect::<Vec<_>>()
            .join(",")
    )
}
