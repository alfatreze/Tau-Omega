//! The verbs that change a card (or a core's files), the command-line twins of the app's reviewed flows. All of them follow the
//! rule of the existing `sync` verb: run the `*-plan` form first (it writes nothing and prints a plan id), then run the write
//! form with `--confirm <plan-id> --yes`. Anything that replaces files also needs `--backup-dir <folder outside the card>`.
//! Plans and results are the engine's own structures, printed with `--json`.

use crate::{CliError, value, yes};
use serde::Serialize;
use std::{
    fs,
    path::{Path, PathBuf},
};
use tau_core::{
    TauError, assets, changes, halcyon, install_exec, install_plan, refresh, release_check, remove,
};

fn emit<T: Serialize>(j: bool, data: &T, text: impl FnOnce() -> String) -> Result<(), CliError> {
    if j {
        println!(
            "{}",
            serde_json::to_string_pretty(data).map_err(|e| CliError::Usage(e.to_string()))?
        );
    } else {
        println!("{}", text());
    }
    Ok(())
}

fn first<'a>(a: &'a [String], what: &str) -> Result<&'a Path, CliError> {
    a.first()
        .map(|s| Path::new(s.as_str()))
        .ok_or_else(|| CliError::Usage(format!("missing {what}")))
}

fn need<'a>(a: &'a [String], key: &str, verb: &str) -> Result<&'a str, CliError> {
    value(a, key).ok_or_else(|| CliError::Usage(format!("{verb} needs {key}")))
}

fn read_json<T: serde::de::DeserializeOwned>(path: &str) -> Result<T, CliError> {
    let bytes = fs::read(path).map_err(TauError::from)?;
    serde_json::from_slice(&bytes).map_err(|e| CliError::Usage(format!("{path}: {e}")))
}

/// `--backup-dir`, which must be outside `card` (a backup on the card is not a backup).
fn backup_dir(a: &[String], card: &Path, verb: &str) -> Result<PathBuf, CliError> {
    let dir = PathBuf::from(need(a, "--backup-dir", verb)?);
    let card = card.canonicalize().map_err(TauError::from)?;
    if tau_core::sync::backup_is_inside(&dir, &card) {
        return Err(CliError::Usage(
            "--backup-dir must be outside the card".into(),
        ));
    }
    Ok(dir)
}

fn docs_for(zip: &Path) -> Vec<tau_core::compat::CompatDoc> {
    release_check::sibling_manifest(zip).into_iter().collect()
}

// ---- remove a core ----

/// `tau remove-plan <card> --core <id> [--delete-media]`: what removing a core would delete. By default the library, music, covers and
/// theme file are kept. Writes nothing.
pub fn remove_plan(a: &[String], j: bool) -> Result<(), CliError> {
    let card = tau_core::inspect_card(first(a, "a card root")?)?;
    let plan = remove::plan_remove_with(
        &card,
        need(a, "--core", "remove-plan")?,
        !a.iter().any(|x| x == "--delete-media"),
        &[],
    )?;
    emit(j, &plan, || {
        format!(
            "plan {}: {} files, {} bytes{}",
            plan.id,
            plan.files_to_remove,
            plan.bytes_to_remove,
            if plan.media_kept { " (media kept)" } else { "" }
        )
    })
}

/// `tau remove <card> --core <id> [--delete-media] --confirm <plan-id> --yes`.
pub fn remove_core(a: &[String], j: bool) -> Result<(), CliError> {
    yes(a)?;
    let card = tau_core::inspect_card(first(a, "a card root")?)?;
    let plan = remove::plan_remove_with(
        &card,
        need(a, "--core", "remove")?,
        !a.iter().any(|x| x == "--delete-media"),
        &[],
    )?;
    let r = remove::execute_remove(&plan, need(a, "--confirm", "remove")?)?;
    emit(j, &r, || format!("removed: {r:?}"))
}

// ---- update a core from a zip ----

/// `tau update-plan <zip> --card <root> [--allow-downgrade]`: the reviewed update plan (what is new, replaced, kept, refused). Writes nothing.
pub fn update_plan(a: &[String], j: bool) -> Result<(), CliError> {
    let zip = first(a, "a package zip")?;
    let card = Path::new(need(a, "--card", "update-plan")?);
    let plan = install_plan::plan(
        zip,
        card,
        &docs_for(zip),
        a.iter().any(|x| x == "--allow-downgrade"),
        env!("CARGO_PKG_VERSION"),
    )?;
    emit(j, &plan, || {
        format!(
            "plan {}: {} new, {} replaced",
            plan.id, plan.files.new_files, plan.files.updated_files
        )
    })
}

/// `tau update <zip> --card <root> --confirm <plan-id> --backup-dir <outside> --yes [--allow-downgrade]`: backed-up install with a post-install check;
/// rolls back by itself on a failed step.
pub fn update_core(a: &[String], j: bool) -> Result<(), CliError> {
    yes(a)?;
    let zip = first(a, "a package zip")?;
    let card = Path::new(need(a, "--card", "update")?);
    let docs = docs_for(zip);
    let plan = install_plan::plan(
        zip,
        card,
        &docs,
        a.iter().any(|x| x == "--allow-downgrade"),
        env!("CARGO_PKG_VERSION"),
    )?;
    let backup = backup_dir(a, card, "update")?;
    let r = install_exec::execute(
        zip,
        card,
        &plan,
        need(a, "--confirm", "update")?,
        &backup,
        &docs,
    )?;
    emit(j, &r, || format!("updated: {r:?}"))
}

/// `tau update-undo <card-root> --backup <backup-dir> --yes`: puts the card back as it was before an `update` (or a Marketplace
/// install), from that run's backup folder alone (the folder `update` reported as `backup_dir`).
pub fn update_undo(a: &[String], j: bool) -> Result<(), CliError> {
    yes(a)?;
    let card = Path::new(first(a, "a card root")?);
    let backup = Path::new(need(a, "--backup", "update-undo")?);
    let r = install_exec::rollback(card, backup)?;
    emit(j, &r, || format!("undone: {r:?}"))
}

// ---- library refresh ----

/// `tau library-refresh <media-root> --confirm <plan-id> --backup-dir <outside> --yes`: runs a reviewed refresh (see `library-refresh-plan`).
pub fn library_refresh(a: &[String], j: bool) -> Result<(), CliError> {
    yes(a)?;
    let root = first(a, "a media root")?;
    let plan = refresh::plan_refresh(root)?;
    let backup = backup_dir(a, root, "library-refresh")?;
    let r = refresh::execute_refresh(
        root,
        &plan,
        need(a, "--confirm", "library-refresh")?,
        &backup,
    )?;
    emit(j, &r, || format!("refreshed: {r:?}"))
}

/// `tau covers <media-root> --confirm <plan-id> --yes`: writes the cover files `covers-plan` listed and rebuilds the index.
pub fn covers(a: &[String], j: bool) -> Result<(), CliError> {
    yes(a)?;
    let root = first(a, "a media root")?;
    let plan = tau_core::sync::plan_cover_files(root)?;
    let n = tau_core::sync::execute_cover_files(root, &plan, need(a, "--confirm", "covers")?)?;
    emit(j, &n, || format!("added {n} cover file(s)"))
}

// ---- workbench: add / remove / edit albums ----

fn request(a: &[String]) -> Result<changes::ChangeRequest, CliError> {
    let mut r: changes::ChangeRequest = match value(a, "--request") {
        Some(path) => read_json(path)?,
        None => changes::ChangeRequest::default(),
    };
    if let Some(l) = value(a, "--library") {
        r.library_root = Some(PathBuf::from(l));
    }
    for (i, x) in a.iter().enumerate() {
        match x.as_str() {
            "--add" => r.add_albums.extend(a.get(i + 1).cloned()),
            "--remove" => r.remove_albums.extend(a.get(i + 1).cloned()),
            _ => {}
        }
    }
    Ok(r)
}

/// `tau changes-plan <media-root> [--request request.json] [--library <dir>] [--add <album-id>]... [--remove <album-id>]...`: the combined add/remove/tag-edit
/// plan the app's workbench builds (the request file is a serialised `ChangeRequest`, which also carries tag and cover edits). Writes nothing.
pub fn changes_plan(a: &[String], j: bool) -> Result<(), CliError> {
    let plan = changes::plan_changes(first(a, "a media root")?, &request(a)?, &mut None)?;
    emit(j, &plan, || {
        format!(
            "plan {}: {} bytes to write, {} to remove, {} files",
            plan.id, plan.bytes_to_write, plan.bytes_to_remove, plan.files_total
        )
    })
}

/// `tau changes <media-root> <same options> --confirm <plan-id> --manifest <journal.json> [--backup-dir <outside>] --yes`.
pub fn changes_apply(a: &[String], j: bool) -> Result<(), CliError> {
    yes(a)?;
    let root = first(a, "a media root")?;
    let plan = changes::plan_changes(root, &request(a)?, &mut None)?;
    let backup = match value(a, "--backup-dir") {
        Some(_) => Some(backup_dir(a, root, "changes")?),
        None => None,
    };
    let journal = Path::new(need(a, "--manifest", "changes")?);
    let r = tau_core::journal::execute_changes_to_journal(
        &plan,
        need(a, "--confirm", "changes")?,
        backup.as_deref(),
        journal,
        None,
        &mut None,
    )?;
    emit(j, &r, || format!("applied: {r:?}"))
}

// ---- themes and Halcyon presets (tau-assets.bin) ----

/// `tau theme-check <theme.json>`: the readability report for one theme (the file is a serialised `ThemeInput`).
pub fn theme_check(a: &[String], j: bool) -> Result<(), CliError> {
    let t: assets::ThemeInput = read_json(&first(a, "a theme file")?.to_string_lossy())?;
    let r = assets::check_theme(&t);
    emit(j, &r, || {
        if r.problems.is_empty() {
            "passes every readability check".into()
        } else {
            r.problems.join("\n")
        }
    })
}

/// `tau theme-show <tau-assets.bin>`: the themes in an assets file.
pub fn theme_show(a: &[String], j: bool) -> Result<(), CliError> {
    let themes =
        assets::parse_assets(&fs::read(first(a, "a tau-assets.bin")?).map_err(TauError::from)?)?;
    emit(j, &themes, || {
        themes
            .iter()
            .map(|t| t.name.clone())
            .collect::<Vec<_>>()
            .join("\n")
    })
}

struct Edit {
    themes: Option<Vec<assets::ThemeInput>>,
    presets: Option<Vec<halcyon::HalcyonPreset>>,
}

fn edit(a: &[String], verb: &str) -> Result<Edit, CliError> {
    let themes = value(a, "--themes").map(read_json).transpose()?;
    let presets = value(a, "--presets").map(read_json).transpose()?;
    if themes.is_none() && presets.is_none() {
        return Err(CliError::Usage(format!(
            "{verb} needs --themes themes.json and/or --presets presets.json (an empty presets list removes the section)"
        )));
    }
    Ok(Edit { themes, presets })
}

impl Edit {
    fn as_edit(&self) -> assets::AssetsEdit<'_> {
        assets::AssetsEdit {
            themes: self.themes.as_deref(),
            presets: self.presets.as_deref(),
        }
    }
}

/// `tau assets-plan <media-root> [--themes themes.json] [--presets presets.json]`: plans replacing the themes and/or Halcyon presets in
/// `<media-root>/tau-assets.bin`, keeping every other section. The files are JSON lists of `ThemeInput` / `HalcyonPreset`. Writes nothing.
pub fn assets_plan(a: &[String], j: bool) -> Result<(), CliError> {
    let e = edit(a, "assets-plan")?;
    let plan = assets::plan_install_edit(e.as_edit(), first(a, "a media root")?)?;
    emit(j, &plan, || {
        format!(
            "plan {}: {} bytes, themes {:?}, presets {:?}",
            plan.id, plan.bytes, plan.themes, plan.presets
        )
    })
}

/// `tau assets-install <media-root> <same options> --confirm <plan-id> [--backup-dir <outside>] --yes`.
pub fn assets_install(a: &[String], j: bool) -> Result<(), CliError> {
    yes(a)?;
    let root = first(a, "a media root")?;
    let e = edit(a, "assets-install")?;
    let plan = assets::plan_install_edit(e.as_edit(), root)?;
    let backup = match value(a, "--backup-dir") {
        Some(_) => {
            let card = root.ancestors().nth(3).unwrap_or(root);
            Some(backup_dir(a, card, "assets-install")?)
        }
        None => None,
    };
    let r = assets::execute_install_edit(
        e.as_edit(),
        root,
        &plan,
        need(a, "--confirm", "assets-install")?,
        backup.as_deref(),
    )?;
    emit(j, &r, || {
        format!(
            "installed {} bytes to {}",
            r.bytes_written,
            r.destination.display()
        )
    })
}

// ---- meter presets (tau-presets/<meter id>/ files on the card) ----

fn registry(a: &[String], verb: &str) -> Result<tau_core::meter_presets::MeterRegistry, CliError> {
    let path = need(a, "--registry", verb)?;
    Ok(tau_core::meter_presets::MeterRegistry::from_json(
        &fs::read(path).map_err(TauError::from)?,
    )?)
}

fn desired(
    reg: &tau_core::meter_presets::MeterRegistry,
    sets: &[tau_core::preset_files::PresetSet],
) -> Result<std::collections::BTreeMap<u16, tau_core::preset_install::Folder>, CliError> {
    let mut out = std::collections::BTreeMap::new();
    for set in sets {
        let meter = reg
            .meters
            .iter()
            .find(|m| u16::from(m.id) == set.meter_id)
            .ok_or_else(|| {
                CliError::Usage(format!("the registry has no meter {}", set.meter_id))
            })?;
        let specs = tau_core::preset_files::param_specs(meter)?;
        out.insert(set.meter_id, set.card_folder(&specs)?);
    }
    Ok(out)
}

/// `tau meter-presets-show <media-root> --registry <meters_schema.json|lab-data.json> [--json]`: what the card holds for every meter that has
/// parameters, next to the factory set (the `PresetSet` JSON this prints is what `meter-presets-plan --sets` reads). Reads only.
pub fn meter_presets_show(a: &[String], j: bool) -> Result<(), CliError> {
    let root = first(a, "a media root")?;
    let reg = registry(a, "meter-presets-show")?;
    #[derive(Serialize)]
    struct Row {
        meter_id: u16,
        key: String,
        on_card: Option<tau_core::preset_files::PresetSet>,
        problem: Option<String>,
        factory_count: usize,
    }
    let mut rows = Vec::new();
    for m in reg.meters.iter().filter(|m| !m.params.is_empty()) {
        let id = u16::from(m.id);
        let specs = tau_core::preset_files::param_specs(m)?;
        let files = tau_core::preset_install::read_folder(root, id);
        let (on_card, problem) = if files.is_empty() {
            (None, None)
        } else {
            match tau_core::preset_files::PresetSet::from_card_files(id, &files, &specs) {
                Ok(s) => (Some(s), None),
                Err(e) => (None, Some(e.message)),
            }
        };
        rows.push(Row {
            meter_id: id,
            key: m.key.clone(),
            on_card,
            problem,
            factory_count: m.factory.len(),
        });
    }
    emit(j, &rows, || {
        rows.iter()
            .map(|r| match (&r.on_card, &r.problem) {
                (Some(s), _) => format!(
                    "{:>3} {:<16} {} presets: {}",
                    r.meter_id,
                    r.key,
                    s.presets.len(),
                    s.presets
                        .iter()
                        .map(|p| format!(
                            "{}{}:{}",
                            if p.hidden { "(hidden) " } else { "" },
                            p.id,
                            p.name
                        ))
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
                (None, Some(p)) => format!("{:>3} {:<16} unreadable: {p}", r.meter_id, r.key),
                (None, None) => format!(
                    "{:>3} {:<16} no folder (DEFAULT only; {} factory presets available)",
                    r.meter_id, r.key, r.factory_count
                ),
            })
            .collect::<Vec<_>>()
            .join("\n")
    })
}

/// `tau meter-presets-plan <media-root> --registry <file> --sets <sets.json>`: plans writing the given preset sets (a JSON list of
/// `PresetSet`, only the meters named are touched). Writes nothing and prints the plan id.
pub fn meter_presets_plan(a: &[String], j: bool) -> Result<(), CliError> {
    let root = first(a, "a media root")?;
    let reg = registry(a, "meter-presets-plan")?;
    let sets: Vec<tau_core::preset_files::PresetSet> =
        read_json(need(a, "--sets", "meter-presets-plan")?)?;
    let plan = tau_core::preset_install::plan(root, &desired(&reg, &sets)?)?;
    emit(j, &plan, || {
        format!(
            "plan {}: meters {:?}, {} write(s) ({} unchanged), removals {:?}, backs up {} file(s){}",
            plan.id,
            plan.meters,
            plan.writes
                .iter()
                .filter(|w| w.state != tau_core::preset_install::FileState::Unchanged)
                .count(),
            plan.unchanged,
            plan.removals,
            plan.backup.len(),
            plan.warnings
                .iter()
                .map(|w| format!("\nwarning: {w}"))
                .collect::<String>()
        )
    })
}

/// `tau meter-presets-install <media-root> --registry <file> --sets <sets.json> --confirm <plan-id> --backup-dir <outside the card> --yes`.
pub fn meter_presets_install(a: &[String], j: bool) -> Result<(), CliError> {
    yes(a)?;
    let root = first(a, "a media root")?;
    let reg = registry(a, "meter-presets-install")?;
    let sets: Vec<tau_core::preset_files::PresetSet> =
        read_json(need(a, "--sets", "meter-presets-install")?)?;
    let want = desired(&reg, &sets)?;
    let plan = tau_core::preset_install::plan(root, &want)?;
    let card = root.ancestors().nth(3).unwrap_or(root);
    let backup = backup_dir(a, card, "meter-presets-install")?;
    let r = tau_core::preset_install::execute(
        root,
        &want,
        &plan,
        need(a, "--confirm", "meter-presets-install")?,
        Some(&backup),
    )?;
    emit(j, &r, || {
        format!(
            "wrote {} file(s), removed {}{}",
            r.written,
            r.removed,
            r.backup
                .as_ref()
                .map(|b| format!(", backup at {}", b.display()))
                .unwrap_or_default()
        )
    })
}

/// `tau meter-inspect <file.tmeter>`: validates a `.tmeter` package and prints its metadata, hashes and trust notice.
pub fn meter_inspect(a: &[String], j: bool) -> Result<(), CliError> {
    let path = first(a, "a .tmeter package")?;
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let pkg = tau_core::meter_package::parse(&bytes)?;
    let s = pkg.summary;
    emit(j, &s, || {
        format!(
            "{} {} ({})\nauthor: {} | licence: {} | {}\nABI: {} | tau_min: {} | params_rev: {} | presets: {}\npackage sha256: {}\npack sha256:    {}\n[{}] {}",
            s.name,
            s.version,
            s.id,
            s.author,
            s.licence,
            if s.binary_only {
                "binary only"
            } else {
                "source included"
            },
            s.abi,
            if s.tau_min.is_empty() {
                "any"
            } else {
                &s.tau_min
            },
            s.params_rev,
            s.preset_count,
            s.package_sha256,
            s.pack_sha256,
            s.trust_label,
            s.warning_notice
        )
    })
}

/// `tau meter-plan <card-root> --package <file.tmeter> [--overwrite-presets]`: plans installing a `.tmeter` package onto the card.
pub fn meter_plan(a: &[String], j: bool) -> Result<(), CliError> {
    let card = first(a, "a card root")?;
    let pkg_path = need(a, "--package", "meter-plan")?;
    let bytes = std::fs::read(pkg_path).map_err(|e| e.to_string())?;
    let overwrite_presets = a.iter().any(|x| x == "--overwrite-presets");
    let action = tau_core::meter_install::MeterAction::InstallPackage {
        package_bytes: bytes,
        allow_source_change: false,
        overwrite_presets,
    };
    let plan = tau_core::meter_install::plan(card, &action, &std::collections::BTreeMap::new())?;
    emit(j, &plan, || {
        format!(
            "plan {} ({}): {} ({} bytes, {} meters), {} preset file(s) to write, {} backup(s){}",
            plan.id,
            plan.action_kind,
            plan.rel_path,
            plan.resulting_bytes,
            plan.rows.len(),
            plan.preset_files_to_write.len(),
            plan.backup_files.len(),
            plan.warnings
                .iter()
                .map(|w| format!("\nwarning: {w}"))
                .collect::<String>()
        )
    })
}

/// `tau meter-install <card-root> --package <file.tmeter> --confirm <plan-id> --backup-dir <outside> --yes [--overwrite-presets]`.
pub fn meter_install(a: &[String], j: bool) -> Result<(), CliError> {
    yes(a)?;
    let card = first(a, "a card root")?;
    let pkg_path = need(a, "--package", "meter-install")?;
    let bytes = std::fs::read(pkg_path).map_err(|e| e.to_string())?;
    let overwrite_presets = a.iter().any(|x| x == "--overwrite-presets");
    let backup = backup_dir(a, card, "meter-install")?;
    let action = tau_core::meter_install::MeterAction::InstallPackage {
        package_bytes: bytes,
        allow_source_change: true,
        overwrite_presets,
    };
    let r = tau_core::meter_install::execute(
        card,
        &action,
        &std::collections::BTreeMap::new(),
        need(a, "--confirm", "meter-install")?,
        &backup,
    )?;
    emit(j, &r, || {
        format!(
            "wrote {} ({} bytes), {} preset file(s){}",
            r.rel_path,
            r.bytes_written,
            r.presets_written,
            r.backup_dir
                .as_ref()
                .map(|b| format!(", backup at {}", b.display()))
                .unwrap_or_default()
        )
    })
}
