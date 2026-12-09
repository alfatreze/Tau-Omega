//! Inspecting and pulling games from an open card back into the user's local library (D-039).
//! Card files are strictly read-only; destination files are never overwritten without numbering.

use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use tau_core::storage::check_capacity;
use tau_engine::{
    durability::{
        ActivityKind, ActivityRecord, ActivityStatus, DurabilityEvidence, DurabilityStage,
    },
    identity,
    library_source::{LibrarySourceConfig, LibrarySourceKind, VaultItemRecord},
    variants::{
        self, CardEntry, CardOnlyGame, CardOnlyRelease, PullFromCardFile, PullFromCardPlan,
        PullFromCardReport,
    },
};
use tau_host::HostStore;
use tau_providers::transfer;

use super::{Plugin, card_files, conversions, failed, pictures, publish, read_card};
use crate::{ErrorCode, TauError};

fn refused(code: ErrorCode, message: impl Into<String>) -> TauError {
    TauError {
        code,
        message: message.into(),
    }
}

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

fn file_name_of(rel: &str) -> String {
    Path::new(rel)
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| rel.to_string())
}

fn sanitize_local_filename(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => ' ',
            c if c.is_control() => ' ',
            c => c,
        })
        .collect();
    let compact = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    if compact.is_empty() {
        "game.bin".into()
    } else {
        compact
    }
}

/// Resolves a media path stored in a card catalog against `media_dir` / its parent platform folder.
fn media_on_card(root: &Path, plugin: &Plugin, card_rel: &str) -> Result<PathBuf, TauError> {
    let media_dir = Path::new(&plugin.library.media_dir);
    let media_leaf = media_dir.file_name().and_then(|s| s.to_str()).unwrap_or("");
    let core_leaf = Path::new(&plugin.library.core_dir)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("");
    let starts_with_folder = |leaf: &str| {
        !leaf.is_empty()
            && (card_rel.starts_with(&format!("{leaf}/")) || card_rel.starts_with(&format!("{leaf}\\")))
    };
    let rel = if starts_with_folder(media_leaf) || starts_with_folder(core_leaf) {
        media_dir
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .map(|p| p.join(card_rel).to_string_lossy().into_owned())
            .unwrap_or_else(|| format!("{}/{card_rel}", plugin.library.media_dir))
    } else {
        format!("{}/{card_rel}", plugin.library.media_dir)
    };
    publish::on_card(root, &rel)
}

/// Chooses the destination subfolder inside `source_id` by matching where existing items for `platform` live.
pub(crate) fn preferred_platform_subdir(
    store: &HostStore,
    source_id: &str,
    platform: &str,
    fallback_folders: &[String],
) -> String {
    if let Ok(existing) = store.vault_list_items(Some(platform), Some(source_id)) {
        let mut counts: BTreeMap<String, usize> = BTreeMap::new();
        for item in &existing {
            if let Some((top, _)) = item.rel_path.split_once('/') {
                let top = top.trim();
                if !top.is_empty() && !top.eq_ignore_ascii_case("unrecognized") {
                    *counts.entry(top.to_string()).or_insert(0) += 1;
                }
            }
        }
        if let Some((best, _)) = counts
            .into_iter()
            .max_by(|(a_name, a_cnt), (b_name, b_cnt)| a_cnt.cmp(b_cnt).then_with(|| b_name.cmp(a_name)))
        {
            return best;
        }
    }
    fallback_folders
        .iter()
        .map(|s| s.trim())
        .find(|s| !s.is_empty())
        .map(ToString::to_string)
        .unwrap_or_else(|| platform.to_string())
}

fn find_local_vault(store: &HostStore, source_id: &str) -> Result<LibrarySourceConfig, TauError> {
    let sources = store.library_source_list().map_err(failed)?;
    let src = sources
        .into_iter()
        .find(|s| s.id == source_id.trim())
        .ok_or_else(|| refused(ErrorCode::NotFound, format!("Unknown library source: {source_id}")))?;
    if src.kind != LibrarySourceKind::LocalVault {
        return Err(refused(
            ErrorCode::InvalidPathReference,
            "Card sync destination must be a local library folder.",
        ));
    }
    Ok(src)
}

/// Lists all games on the open card that are not present in the local library.
pub(super) fn card_only_games(
    store: &HostStore,
    plugin: &Plugin,
    card: &str,
    converted: &Path,
) -> Result<Vec<CardOnlyGame>, TauError> {
    let clean = card.trim();
    if clean.is_empty() || !Path::new(clean).is_dir() {
        return Ok(Vec::new());
    }
    let root = Path::new(clean);
    let (_state, on_card, card_controls) = read_card(plugin, Some(clean));
    if on_card.is_empty() {
        return Ok(Vec::new());
    }
    let library = store.plugin_library_load(&plugin.id).map_err(failed)?;
    let mut items = store
        .vault_list_items(Some(&plugin.library.platform), None)
        .map_err(failed)?;
    items.extend(conversions::present(&library, converted));
    let views = variants::view(&library, &items, &plugin.library.formats, &on_card);

    let mut present_game_ids: BTreeSet<String> = BTreeSet::new();
    let mut present_shas: BTreeSet<String> = BTreeSet::new();
    for game in views
        .iter()
        .filter(|g| g.releases.iter().any(|r| r.present))
    {
        present_game_ids.insert(game.game_id.clone());
        for release in &game.releases {
            present_shas.insert(release.release.sha256.to_ascii_lowercase());
            if let Some(entry) = on_card.get(&release.release.sha256) {
                present_game_ids.insert(entry.game_id.clone());
            }
        }
    }

    let mut grouped: BTreeMap<String, Vec<(String, &CardEntry)>> = BTreeMap::new();
    for (sha, entry) in &on_card {
        let lower_sha = sha.to_ascii_lowercase();
        if present_game_ids.contains(&entry.game_id) || present_shas.contains(&lower_sha) {
            continue;
        }
        grouped
            .entry(entry.game_id.clone())
            .or_default()
            .push((lower_sha, entry));
    }
    if grouped.is_empty() {
        return Ok(Vec::new());
    }

    let card_covers = plugin.backend.card_covers(&card_files(plugin, clean));
    let mut out = Vec::with_capacity(grouped.len());
    for (game_id, entries) in grouped {
        let first = entries[0].1;
        let mut releases = Vec::with_capacity(entries.len());
        let mut total_bytes = 0u64;
        for (sha, entry) in entries {
            let present_on_card = !entry.card_rel_path.is_empty()
                && media_on_card(root, plugin, &entry.card_rel_path)
                    .is_ok_and(|p| p.is_file());
            total_bytes = total_bytes.saturating_add(entry.bytes);
            releases.push(CardOnlyRelease {
                sha256: sha,
                card_rel_path: entry.card_rel_path.clone(),
                file_name: file_name_of(&entry.card_rel_path),
                format: entry.format.clone(),
                label: entry.label.clone(),
                bytes: entry.bytes,
                is_default: entry.is_default,
                present_on_card,
            });
        }
        releases.sort_by(|a, b| {
            (!a.is_default, &a.label, &a.file_name).cmp(&(!b.is_default, &b.label, &b.file_name))
        });
        let controls_json = card_controls.get(&game_id).cloned();
        let cover_data_url = card_covers.get(&game_id).and_then(pictures::data_url);
        out.push(CardOnlyGame {
            game_id: game_id.clone(),
            title: first.title.clone(),
            model: first.model.clone(),
            details: first.details.clone(),
            has_controls: controls_json.is_some(),
            controls_json,
            cover_data_url,
            total_bytes,
            releases,
        });
    }
    out.sort_by(|a, b| {
        (a.title.to_ascii_lowercase(), &a.game_id).cmp(&(b.title.to_ascii_lowercase(), &b.game_id))
    });
    Ok(out)
}

/// Builds a dry-run plan to copy the selected card-only releases into `source_id`.
pub(super) fn plan(
    store: &HostStore,
    plugin: &Plugin,
    card: &str,
    source_id: &str,
    release_sha256s: &[String],
    converted: &Path,
) -> Result<PullFromCardPlan, TauError> {
    let clean_card = card.trim();
    if clean_card.is_empty() || !Path::new(clean_card).is_dir() {
        return Err(refused(ErrorCode::InvalidPathReference, "Open a card first."));
    }
    let root = Path::new(clean_card);
    let src = find_local_vault(store, source_id)?;
    let src_root = Path::new(&src.location);
    let mut blockers = Vec::new();
    let mut notes = Vec::new();
    if !src_root.is_dir() {
        blockers.push(format!(
            "Library folder {} is unavailable on disk.",
            src.location
        ));
    }

    let wanted_shas: BTreeSet<String> = release_sha256s
        .iter()
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .collect();
    if wanted_shas.is_empty() {
        blockers.push("Select at least one game or file to copy.".into());
    }

    let dest_folder = preferred_platform_subdir(
        store,
        &src.id,
        &plugin.library.platform,
        &plugin.library.folder_names,
    );
    let dest_dir = src_root.join(&dest_folder);

    let vault_shas: BTreeSet<String> = store
        .vault_list_items(None, Some(&src.id))
        .map_err(failed)?
        .into_iter()
        .filter_map(|i| i.raw_sha256.map(|s| s.to_ascii_lowercase()))
        .collect();

    let games = card_only_games(store, plugin, clean_card, converted)?;
    let mut files = Vec::new();
    let mut selected_games = BTreeSet::new();
    let (mut files_to_copy, mut already_in_library, mut missing_on_card, mut bytes_to_copy) =
        (0u32, 0u32, 0u32, 0u64);

    for game in &games {
        for rel in &game.releases {
            if !wanted_shas.contains(&rel.sha256) {
                continue;
            }
            selected_games.insert(game.game_id.clone());
            let clean_name = sanitize_local_filename(&rel.file_name);
            let card_path_ok = !rel.card_rel_path.is_empty()
                && media_on_card(root, plugin, &rel.card_rel_path)
                    .is_ok_and(|p| p.is_file());
            let (dest_name, status) = if !card_path_ok {
                missing_on_card += 1;
                (clean_name, "missing_on_card".to_string())
            } else if vault_shas.contains(&rel.sha256) {
                already_in_library += 1;
                (clean_name, "already_in_library".to_string())
            } else {
                let (picked_name, exists_same) = transfer::name_in(&dest_dir, &clean_name, &rel.sha256);
                if exists_same {
                    already_in_library += 1;
                    (picked_name, "already_in_library".to_string())
                } else {
                    let renamed = picked_name != clean_name;
                    files_to_copy += 1;
                    bytes_to_copy = bytes_to_copy.saturating_add(rel.bytes);
                    (
                        picked_name,
                        if renamed {
                            "rename_copy".to_string()
                        } else {
                            "copy".to_string()
                        },
                    )
                }
            };
            files.push(PullFromCardFile {
                sha256: rel.sha256.clone(),
                game_id: game.game_id.clone(),
                game_title: game.title.clone(),
                label: rel.label.clone(),
                card_rel_path: rel.card_rel_path.clone(),
                dest_rel_path: format!("{dest_folder}/{dest_name}"),
                bytes: rel.bytes,
                status,
            });
        }
    }

    if files.is_empty() && blockers.is_empty() {
        blockers.push("None of the selected files are available on this card.".into());
    }
    if bytes_to_copy > 0
        && src_root.is_dir()
        && !check_capacity(src_root, bytes_to_copy, publish::SPACE_MARGIN)?.fits
    {
        blockers.push("There is not enough free space in the selected library folder.".into());
    }
    if missing_on_card > 0 {
        notes.push(format!(
            "{missing_on_card} selected {} missing on the card and will be skipped.",
            if missing_on_card == 1 {
                "file is"
            } else {
                "files are"
            }
        ));
    }

    let mut digest_input = format!("{clean_card}\n{}\n{dest_folder}\n", src.id);
    for f in &files {
        digest_input.push_str(&format!(
            "{}|{}|{}|{}\n",
            f.sha256, f.card_rel_path, f.dest_rel_path, f.status
        ));
    }
    digest_input.push_str(&blockers.join("\n"));

    Ok(PullFromCardPlan {
        plan_id: publish::sha_of(digest_input.as_bytes()),
        source_id: src.id,
        source_name: src.name,
        dest_folder,
        files,
        games_count: selected_games.len() as u32,
        files_to_copy,
        already_in_library,
        missing_on_card,
        bytes_to_copy,
        blockers,
        notes,
    })
}

/// Copies the reviewed selection from the card into the local library folder, registers vault records,
/// preserves card game IDs + control mappings, and writes a durable activity log.
pub(super) fn execute(
    store: &HostStore,
    plugin: &Plugin,
    card: &str,
    source_id: &str,
    release_sha256s: &[String],
    confirmation: &str,
    converted: &Path,
) -> Result<PullFromCardReport, TauError> {
    let planned = plan(store, plugin, card, source_id, release_sha256s, converted)?;
    if planned.plan_id != confirmation {
        return Err(refused(
            ErrorCode::ConfirmationMismatch,
            "The card or library changed after this review. Review the selection again.",
        ));
    }
    if let Some(first) = planned.blockers.first() {
        return Err(refused(ErrorCode::InvalidPathReference, first.clone()));
    }

    let root = Path::new(card.trim());
    let src = find_local_vault(store, source_id)?;
    let src_root = Path::new(&src.location);
    let now = unix_now();
    let platform = plugin.library.platform.clone();

    let (_state, on_card, card_controls) = read_card(plugin, Some(card.trim()));
    let mut files_copied = 0u32;
    let mut already_present = 0u32;
    let mut bytes_written = 0u64;
    let mut touched_games = BTreeSet::new();

    for entry in &planned.files {
        match entry.status.as_str() {
            "missing_on_card" => continue,
            "already_in_library" => {
                already_present += 1;
                touched_games.insert(entry.game_id.clone());
                continue;
            }
            "copy" | "rename_copy" => {}
            _ => continue,
        }
        let card_src = media_on_card(root, plugin, &entry.card_rel_path)?;
        let dest_name = file_name_of(&entry.dest_rel_path);
        let dest_dir = src_root.join(&planned.dest_folder);
        let placed = transfer::copy_into(&card_src, &dest_dir, &dest_name).map_err(|e| TauError {
            code: ErrorCode::Io,
            message: format!("Failed copying {}: {e}", entry.card_rel_path),
        })?;
        let final_rel = format!("{}/{}", planned.dest_folder, placed.name);
        let dest_path = dest_dir.join(&placed.name);
        let bytes = fs::read(&dest_path)?;
        let ident = identity::compute_identity(&bytes, Some(&platform));
        if ident.raw_sha256 != entry.sha256 {
            if placed.written {
                let _ = fs::remove_file(&dest_path);
            }
            return Err(refused(
                ErrorCode::VerificationFailed,
                format!("{} did not read back with the expected checksum.", entry.game_title),
            ));
        }
        let stem = Path::new(&placed.name)
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| placed.name.clone());
        let record = VaultItemRecord {
            source_id: src.id.clone(),
            rel_path: final_rel.clone(),
            platform_id: Some(platform.clone()),
            title: stem,
            canonical_title: None,
            region: None,
            bytes: ident.bytes,
            hash_method: Some(ident.hash_method),
            raw_crc32: Some(ident.raw_crc32),
            raw_sha256: Some(ident.raw_sha256),
            normalized_crc32: Some(ident.normalized_crc32),
            normalized_sha256: Some(ident.normalized_sha256),
            dat_verified: false,
            updated_at_unix: now,
            internal_id: None,
            internal_title: None,
            parent_rel_path: None,
            mod_label: None,
            is_recognized: true,
            system_file: false,
        };
        store
            .file_system_choice_set(&src.id, &final_rel, Some(&platform))
            .map_err(failed)?;
        store.vault_upsert_item(&record).map_err(failed)?;

        if placed.written {
            files_copied += 1;
            bytes_written = bytes_written.saturating_add(ident.bytes);
        } else {
            already_present += 1;
        }
        touched_games.insert(entry.game_id.clone());
    }

    // Re-file into the plugin's library so card game IDs and existing details/controls carry over cleanly.
    let mut library = store.plugin_library_load(&plugin.id).map_err(failed)?;
    let items = store
        .vault_list_items(Some(&platform), None)
        .map_err(failed)?;
    let changes = variants::file_items_with_title_id(
        &library,
        &items,
        &plugin.library.formats,
        &on_card,
        |title, sha| plugin.backend.new_game_id_for_title(title, sha),
    );
    store
        .plugin_library_apply(&plugin.id, &changes)
        .map_err(failed)?;
    library.apply(&changes);

    let mut controls_imported = 0u32;
    for gid in &touched_games {
        if let Some(ctl_json) = card_controls.get(gid)
            && library
                .games
                .iter()
                .find(|g| &g.game_id == gid)
                .is_some_and(|g| g.controls_json.is_none())
        {
            store
                .plugin_set_controls(&plugin.id, gid, Some(ctl_json))
                .map_err(failed)?;
            controls_imported += 1;
        }
    }

    let card_label = root.file_name().map(|n| n.to_string_lossy().into_owned());
    let _ = store.activity_upsert(&ActivityRecord {
        id: format!("{}-pull-{}-{now}", plugin.id, &planned.plan_id[..12]),
        kind: ActivityKind::LibrarySync,
        title: format!("Synced {} games from card", plugin.library.title),
        detail: format!("{files_copied} files copied into {}", src.name),
        target_device: None,
        card_label,
        stage: DurabilityStage::Committed,
        status: ActivityStatus::Completed,
        created_at_unix: now,
        updated_at_unix: now,
        completed_at_unix: Some(now),
        error_code: None,
        error_message: None,
        evidence: DurabilityEvidence {
            bytes_written,
            verified_files: files_copied,
            verified_at_unix: Some(now),
            host_verified_only: true,
            ..DurabilityEvidence::default()
        },
    });

    Ok(PullFromCardReport {
        games_imported: touched_games.len() as u32,
        files_copied,
        already_present,
        bytes_written,
        controls_imported,
    })
}
