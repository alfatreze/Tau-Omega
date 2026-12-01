//! Generic data-driven `DescriptorTargetDriver` (`D-029`).
//!
//! Handles `SystemOrCart` and SD-based targets (such as DSpico + Pico Loader)
//! declaratively from `HardwarePackManifest` + `StackPackManifest`.

use std::{collections::BTreeSet, fs, path::Path};
use tau_core::{ErrorCode, TauError};
use tau_engine::{
    platforms,
    staging::ApprovedTempRoot,
    target_pack::{
        BlankCardPrepPlan, HardwarePackManifest, StackPackManifest, TargetCardInspect,
        TargetLoaderFileStatus,
    },
};

fn rel_exists(card: &Path, rel: &str) -> bool {
    let trimmed = rel.trim_start_matches('/');
    !trimmed.is_empty() && card.join(trimmed).exists()
}

fn validate_rel_segment_path(rel: &str) -> Result<(), TauError> {
    if rel.trim().is_empty() {
        return Ok(());
    }
    let p = Path::new(rel);
    if p.is_absolute()
        || p.components().any(|c| {
            matches!(
                c,
                std::path::Component::ParentDir | std::path::Component::RootDir
            )
        })
    {
        return Err(TauError {
            code: ErrorCode::InvalidPathReference,
            message: format!("Unsafe relative path in pack descriptor: {rel}"),
        });
    }
    Ok(())
}

fn rom_extensions_for(hw: &HardwarePackManifest) -> BTreeSet<String> {
    let mut exts = BTreeSet::new();
    for pid in &hw.platforms {
        if let Some(spec) = platforms::find(pid) {
            for ext in spec.extensions {
                exts.insert(ext.to_ascii_lowercase());
            }
        }
    }
    exts
}

fn count_dir_roms_and_saves(
    dir: &Path,
    rom_exts: &BTreeSet<String>,
    save_ext: &str,
    seen_files: &mut BTreeSet<String>,
    rom_count: &mut u32,
    save_count: &mut u32,
) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') || name.starts_with('_') {
            continue;
        }
        let path = entry.path();
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            // Skip reserved system/stack folders when counting user ROMs.
            if matches!(
                name.to_ascii_lowercase().as_str(),
                "system" | "cores" | "disabled cores" | "assets" | "platforms" | "ttmenu"
            ) {
                continue;
            }
            count_dir_roms_and_saves(&path, rom_exts, save_ext, seen_files, rom_count, save_count);
            continue;
        }
        if !meta.is_file() {
            continue;
        }
        let canonical = fs::canonicalize(&path)
            .unwrap_or_else(|_| path.clone())
            .to_string_lossy()
            .into_owned();
        if !seen_files.insert(canonical) {
            continue;
        }
        if let Some(ext) = path.extension().and_then(|s| s.to_str()) {
            let lc = ext.to_ascii_lowercase();
            if lc == save_ext {
                *save_count += 1;
            } else if rom_exts.contains(&lc) {
                *rom_count += 1;
            }
        }
    }
}

/// Read-only inspection of any card bound to a declarative `HardwarePackManifest` + optional `StackPackManifest`.
pub fn inspect_descriptor_card(
    card: &Path,
    hw: &HardwarePackManifest,
    revision_id: Option<&str>,
    stack: Option<&StackPackManifest>,
) -> TargetCardInspect {
    let mut loader_files = Vec::new();
    let mut optional_blobs = Vec::new();
    let mut cheat_db_present = false;

    if let Some(st) = stack {
        for rel in &st.required_loader_files {
            loader_files.push(TargetLoaderFileStatus {
                rel_path: rel.clone(),
                present: rel_exists(card, rel),
                required: true,
                note: String::new(),
            });
        }
        if let Some(cheat) = &st.cheat_db_path {
            cheat_db_present = rel_exists(card, cheat);
        }
        for blob in &st.required_blobs {
            optional_blobs.push(TargetLoaderFileStatus {
                rel_path: blob.dest_path.clone(),
                present: rel_exists(card, &blob.dest_path),
                required: blob.required,
                note: blob.note.clone(),
            });
        }
    }

    let rom_exts = rom_extensions_for(hw);
    let save_ext = stack
        .map(|s| s.save_adapter.extension.to_ascii_lowercase())
        .unwrap_or_else(|| "sav".into());
    let mut seen_files = BTreeSet::new();
    let mut rom_count = 0u32;
    let mut save_count = 0u32;

    let search_dirs: Vec<String> = stack
        .map(|s| s.rom_dirs.clone())
        .unwrap_or_else(|| vec![String::new()]);
    for rel_dir in search_dirs {
        let dir = if rel_dir.trim().is_empty() {
            card.to_path_buf()
        } else {
            card.join(rel_dir.trim_start_matches('/'))
        };
        count_dir_roms_and_saves(
            &dir,
            &rom_exts,
            &save_ext,
            &mut seen_files,
            &mut rom_count,
            &mut save_count,
        );
    }

    TargetCardInspect {
        hardware_id: hw.id.clone(),
        hardware_name: hw.name.clone(),
        revision_id: revision_id.map(ToString::to_string),
        stack_id: stack.map(|s| s.id.clone()),
        stack_name: stack.map(|s| s.name.clone()),
        topology: hw.topology,
        transports: hw.transports.clone(),
        loader_files,
        rom_count,
        save_count,
        cheat_db_present,
        optional_blobs,
        safety_notices: hw.safety_notices.clone(),
        firmware_hint: hw.firmware.notes.clone(),
    }
}

/// Computes the folders to prepare on a blank card without modifying anything on disk.
pub fn plan_prepare_blank_card(
    card: &Path,
    hw: &HardwarePackManifest,
    stack: Option<&StackPackManifest>,
) -> BlankCardPrepPlan {
    let mut dirs = BTreeSet::new();
    let mut notes = Vec::new();

    if let Some(st) = stack {
        for op in &st.provision_ops {
            if let tau_engine::target_pack::ProvisionOp::Mkdir { rel_path } = op {
                let clean = rel_path.trim().trim_start_matches('/');
                if !clean.is_empty() {
                    dirs.insert(clean.to_string());
                }
            }
        }
        for d in &st.rom_dirs {
            let clean = d.trim().trim_start_matches('/');
            if !clean.is_empty() {
                dirs.insert(clean.to_string());
            }
        }
        notes.push(format!(
            "Prepares canonical {} folder structure while leaving any existing files untouched.",
            st.name
        ));
    } else if hw.id == "analogue_pocket" {
        for d in ["Cores", "Assets", "Platforms", "Saves"] {
            dirs.insert(d.to_string());
        }
        notes.push("Prepares standard Analogue Pocket root directories.".into());
    } else if hw.id == "game_bub" {
        for d in ["cores", "system", "roms"] {
            dirs.insert(d.to_string());
        }
        notes.push("Prepares standard Game Bub root directories.".into());
    }

    let dirs_to_create = dirs
        .into_iter()
        .filter(|rel| !card.join(rel).is_dir())
        .collect();

    BlankCardPrepPlan {
        hardware_id: hw.id.clone(),
        stack_id: stack.map(|s| s.id.clone()),
        dirs_to_create,
        notes,
    }
}

/// Executes validated folder preparation for a blank/fresh SD card inside the card root.
pub fn execute_prepare_blank_card(
    card: &Path,
    hw: &HardwarePackManifest,
    stack: Option<&StackPackManifest>,
    _staging: &ApprovedTempRoot,
) -> Result<Vec<String>, TauError> {
    if !card.is_dir() {
        return Err(TauError {
            code: ErrorCode::NotFound,
            message: format!("Card folder does not exist: {}", card.display()),
        });
    }
    let plan = plan_prepare_blank_card(card, hw, stack);
    let mut created = Vec::new();
    for rel in plan.dirs_to_create {
        validate_rel_segment_path(&rel)?;
        let dest = card.join(&rel);
        fs::create_dir_all(&dest).map_err(|e| TauError {
            code: ErrorCode::Io,
            message: format!("Could not create /{rel}: {e}"),
        })?;
        created.push(rel);
    }
    Ok(created)
}
