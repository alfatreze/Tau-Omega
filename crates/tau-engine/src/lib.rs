//! Pure portable domain core for Tau Omega (`native` + `wasm32-wasip1`, `D-023`, `D-027`).
//!
//! Contains zero UI code, zero network clients, and zero direct card-writing locks.

pub mod bound_artifacts;
pub mod device;
pub mod durability;
pub mod identity;
pub mod library_source;
pub mod patch;
pub mod platforms;
pub mod plugin;
pub mod policy;
pub mod staging;

#[cfg(test)]
mod ts_export_tests {
    #[cfg(feature = "ts")]
    #[test]
    fn export_bindings() {
        use ts_rs::TS;
        crate::bound_artifacts::BoundArtifactKind::export_all().unwrap();
        crate::bound_artifacts::BoundResolutionKind::export_all().unwrap();
        crate::bound_artifacts::BoundArtifactAction::export_all().unwrap();
        crate::bound_artifacts::BoundMovePlan::export_all().unwrap();
        crate::device::DeviceKind::export_all().unwrap();
        crate::device::FirmwareMethod::export_all().unwrap();
        crate::device::SystemProfile::export_all().unwrap();
        crate::device::CardDeviceInfo::export_all().unwrap();
        crate::platforms::PlatformSpec::export_all().unwrap();
        crate::durability::DurabilityStage::export_all().unwrap();
        crate::durability::ActivityKind::export_all().unwrap();
        crate::durability::ActivityStatus::export_all().unwrap();
        crate::durability::DurabilityEvidence::export_all().unwrap();
        crate::durability::ActivityRecord::export_all().unwrap();
        crate::identity::HashMethod::export_all().unwrap();
        crate::identity::ContentIdentity::export_all().unwrap();
        crate::identity::DatEntry::export_all().unwrap();
        crate::identity::DatMatch::export_all().unwrap();
        crate::patch::PatchFormat::export_all().unwrap();
        crate::patch::PatchPreview::export_all().unwrap();
        crate::patch::DerivationRecipe::export_all().unwrap();
        crate::policy::PolicyScope::export_all().unwrap();
        crate::policy::FieldProvenance::export_all().unwrap();
        crate::policy::PolicyEntry::export_all().unwrap();
        crate::library_source::LibrarySourceKind::export_all().unwrap();
        crate::library_source::LibrarySourceCapabilities::export_all().unwrap();
        crate::library_source::LibrarySourceConfig::export_all().unwrap();
        crate::library_source::LibraryItemSummary::export_all().unwrap();
        crate::library_source::VaultItemRecord::export_all().unwrap();
        crate::plugin::ExtensionTier::export_all().unwrap();
        crate::plugin::CoreExtensionTabManifest::export_all().unwrap();
        crate::plugin::CoreModuleDescriptor::export_all().unwrap();
    }
}
