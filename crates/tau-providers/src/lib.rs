//! Capability-scoped source adapters and pluggable library backends (`D-027`, `D-030`).

pub mod metadata;

use std::{fs, path::Path};
use tau_engine::{
    library_source::{
        LibraryItemSummary, LibrarySourceAdapter, LibrarySourceCapabilities, LibrarySourceConfig,
        LibrarySourceKind,
    },
    platforms,
};

/// Capability trait for content identification (DATs, Hasheous, No-Intro / Redump).
pub trait IdentifySource: Send + Sync {
    fn provider_id(&self) -> &'static str;
}

/// Capability trait for structured game metadata (IGDB, ScreenScraper, Libretro DB).
pub trait DescribeSource: Send + Sync {
    fn provider_id(&self) -> &'static str;
}

/// Capability trait for artwork and media retrieval (Libretro Thumbnails, SteamGridDB).
pub trait MediaSource: Send + Sync {
    fn provider_id(&self) -> &'static str;
}

/// Summary of an external provider or source backend in Tau Omega's waterfall.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ProviderDescriptor {
    pub id: String,
    pub label: String,
    pub capabilities: Vec<String>,
    pub configured: bool,
}

/// Returns built-in source adapter descriptors supported or planned in Architecture v3.
pub fn builtin_providers() -> Vec<ProviderDescriptor> {
    vec![
        ProviderDescriptor {
            id: "local-vault".into(),
            label: "Local Host Vault".into(),
            capabilities: vec!["list_user_content".into()],
            configured: true,
        },
        ProviderDescriptor {
            id: "libretro".into(),
            label: "Libretro Thumbnails & DB".into(),
            capabilities: vec!["identify".into(), "describe".into(), "find_media".into()],
            configured: true,
        },
        ProviderDescriptor {
            id: "homebrew-hub".into(),
            label: "Homebrew Hub".into(),
            capabilities: vec!["catalog".into(), "describe".into(), "find_media".into()],
            configured: true,
        },
        ProviderDescriptor {
            id: "romm".into(),
            label: "RomM Server (Adapter)".into(),
            capabilities: vec![
                "list_user_content".into(),
                "describe".into(),
                "find_media".into(),
            ],
            configured: false,
        },
        ProviderDescriptor {
            id: "hasheous".into(),
            label: "Hasheous Content Index".into(),
            capabilities: vec!["identify".into(), "describe".into()],
            configured: true,
        },
        ProviderDescriptor {
            id: "igdb".into(),
            label: "IGDB Metadata".into(),
            capabilities: vec!["describe".into()],
            configured: false,
        },
        ProviderDescriptor {
            id: "screenscraper".into(),
            label: "ScreenScraper".into(),
            capabilities: vec!["identify".into(), "describe".into(), "find_media".into()],
            configured: false,
        },
        ProviderDescriptor {
            id: "steamgriddb".into(),
            label: "SteamGridDB Artwork".into(),
            capabilities: vec!["find_media".into()],
            configured: false,
        },
    ]
}

/// Self-contained local host library adapter implementing [`LibrarySourceAdapter`].
#[derive(Debug, Default, Clone, Copy)]
pub struct LocalVaultAdapter;

impl LibrarySourceAdapter for LocalVaultAdapter {
    fn kind(&self) -> LibrarySourceKind {
        LibrarySourceKind::LocalVault
    }

    fn capabilities(&self) -> LibrarySourceCapabilities {
        LibrarySourceCapabilities {
            offline_available: true,
            supports_collections: true,
            supports_saves_sync: true,
            requires_auth: false,
        }
    }

    fn list_items(&self, config: &LibrarySourceConfig) -> Result<Vec<LibraryItemSummary>, String> {
        let root = Path::new(&config.location);
        if !root.is_dir() {
            return Err(format!(
                "local vault folder does not exist: {}",
                config.location
            ));
        }
        let mut out = Vec::new();
        scan_dir_recursive(root, root, &config.id, &mut out)?;
        out.sort_by(|a, b| a.rel_path.cmp(&b.rel_path));
        Ok(out)
    }
}

fn scan_dir_recursive(
    root: &Path,
    dir: &Path,
    source_id: &str,
    out: &mut Vec<LibraryItemSummary>,
) -> Result<(), String> {
    let entries = fs::read_dir(dir).map_err(|e| e.to_string())?;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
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
            scan_dir_recursive(root, &path, source_id, out)?;
            continue;
        }
        if !meta.is_file() {
            continue;
        }
        let Some(ext) = path.extension().and_then(|s| s.to_str()) else {
            continue;
        };
        let ext_lc = ext.to_ascii_lowercase();
        let platform_id = platforms::PLATFORMS
            .iter()
            .find(|p| p.extensions.iter().any(|e| e.eq_ignore_ascii_case(&ext_lc)))
            .map(|p| p.id.to_string());
        if platform_id.is_none() {
            continue;
        }
        let rel = path
            .strip_prefix(root)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        let title = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| name.clone());
        out.push(LibraryItemSummary {
            source_id: source_id.to_string(),
            platform_id,
            title,
            rel_path: rel,
            bytes: meta.len(),
            sha256: None,
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tau_engine::staging::ApprovedTempRoot;

    #[test]
    fn local_vault_adapter_scans_canonical_roms_and_ignores_hidden_files() {
        let root = ApprovedTempRoot::new_in_system_temp("vault-scan").unwrap();
        let vault = root.resolve_rel(Path::new("vault/gb")).unwrap();
        fs::create_dir_all(&vault).unwrap();
        fs::write(vault.join("Tetris.gb"), b"ROMDATA").unwrap();
        fs::write(vault.join("._Tetris.gb"), b"junk").unwrap();
        fs::write(vault.join("readme.txt"), b"ignore").unwrap();

        let cfg = LibrarySourceConfig {
            id: "local-main".into(),
            kind: LibrarySourceKind::LocalVault,
            name: "Main Vault".into(),
            location: root
                .resolve_rel(Path::new("vault"))
                .unwrap()
                .to_string_lossy()
                .into_owned(),
            enabled: true,
            capabilities: LocalVaultAdapter.capabilities(),
        };

        let items = LocalVaultAdapter.list_items(&cfg).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].platform_id.as_deref(), Some("gb"));
        assert_eq!(items[0].title, "Tetris");
        assert_eq!(items[0].rel_path, "gb/Tetris.gb");
        assert_eq!(items[0].bytes, 7);
    }
}
