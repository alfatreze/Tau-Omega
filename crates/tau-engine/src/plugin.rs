//! Core extension trust tiers and UI tab manifest descriptors (`D-027`, `D-028`).

/// Backend extension trust tier from Tau Omega Architecture v3.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(rename_all = "snake_case"))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub enum ExtensionTier {
    /// Tier D: data-only declarative descriptor (Libretro `.info`-style manifest).
    Descriptor,
    /// Tier N: first-party in-workspace native Rust module (`tau-modules` / `tau-targets`).
    Native,
    /// Tier W: future plan-only WASM sandbox plugin (zero direct card writes).
    Wasm,
    /// Tier P: host-only staging processor confined to `ApprovedTempRoot`.
    StagingProcessor,
}

/// Declarative description of a core-scoped UI tab rendered ahead of `Files`.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct CoreExtensionTabManifest {
    pub id: String,
    pub label: String,
    pub icon: String,
    pub order_before_files: i32,
    pub requires_music_core: bool,
}

/// Full-stack descriptor linking a backend `tau-modules` plugin to frontend core tabs.
#[derive(Debug, Clone, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "ts", derive(ts_rs::TS))]
#[cfg_attr(feature = "ts", ts(export))]
pub struct CoreModuleDescriptor {
    pub id: String,
    pub name: String,
    pub description: String,
    pub tier: ExtensionTier,
    pub tabs: Vec<CoreExtensionTabManifest>,
}
